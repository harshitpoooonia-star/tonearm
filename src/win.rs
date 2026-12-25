//! Windows: a DirectComposition tree behind the desktop icons. The system compositor turns the
//! record; this process only wakes for a new track, a click, or the arm's next step.
use tonearm::{apple, deck::*, light::Art, log::log, room::*, scene::*, settings::*, spotify::*};
use std::cell::RefCell;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Mutex;
use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::Foundation::{TypedEventHandler, Uri};
use windows::Graphics::Imaging::*;
use windows::Media::Control::*;
use windows::Storage::Streams::{IRandomAccessStreamReference, RandomAccessStreamReference};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Security::Credentials::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::{CreateMutexW, GetCurrentThreadId};
use windows::Web::Http::Filters::HttpBaseProtocolFilter;
use windows::Web::Http::Headers::HttpCredentialsHeaderValue;
use windows::Web::Http::{HttpClient, HttpMethod, HttpRequestMessage, HttpStringContent};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow, SystemParametersInfoForDpi};
use windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;
use windows_numerics::{Matrix3x2, Matrix4x4};

const MSG_TRAY: u32 = WM_APP;
const MSG_MEDIA: u32 = WM_APP + 1;
const MSG_WINDOWS: u32 = WM_APP + 2;
const MSG_CLICK: u32 = WM_APP + 3;
const MSG_TIME: u32 = WM_APP + 4;
const MSG_LYRICS: u32 = WM_APP + 5;
const MSG_SET: u32 = WM_APP + 6;
const MSG_SPOTIFY: u32 = WM_APP + 7;
const MSG_SHARP: u32 = WM_APP + 8;
const MSG_ROOM: u32 = WM_APP + 9;
const MSG_NEWS: u32 = WM_APP + 10;
const TIMER_DECK: usize = 1;
const TIMER_FADE: usize = 2;
const TIMER_MEDIA: usize = 3;
const TIMER_ROOM: usize = 4;

/// The hidden window that owns the tray icon and timers. Hooks and media events only post to it.
static MAIN: AtomicIsize = AtomicIsize::new(0);
/// The settings window while it is open.
static SETTINGS: AtomicIsize = AtomicIsize::new(0);

thread_local!(static APP: RefCell<Option<App>> = const { RefCell::new(None) });

fn main_window() -> HWND {
    HWND(MAIN.load(Relaxed) as _)
}

fn post(msg: u32, w: usize, l: isize) {
    unsafe { _ = PostMessageW(Some(main_window()), msg, WPARAM(w), LPARAM(l)) }
}

// ---------------------------------------------------------------- drawing

struct Display {
    window: HWND,
    /// Where it was put. Ask `place` instead, a window can be moved.
    area: RECT,
    _target: IDCompositionTarget,
    back: IDCompositionVisual,
    arm: IDCompositionVisual,
    label: IDCompositionVisual,
    spindle: IDCompositionVisual,
    lyric: IDCompositionVisual,
    /// Pictures on show, oldest first: `[back, arm, lyric]`.
    shown: [Vec<IDCompositionVisual>; 3],
}

impl Display {
    fn place(&self) -> RECT {
        let (mut r, mut p) = (RECT::default(), POINT::default());
        unsafe {
            if GetParent(self.window).is_ok() || GetClientRect(self.window, &mut r).is_err() || !ClientToScreen(self.window, &mut p).as_bool() {
                return self.area;
            }
            _ = OffsetRect(&mut r, p.x, p.y);
        }
        r
    }

    fn holder(&self, slot: usize) -> &IDCompositionVisual {
        [&self.back, &self.arm, &self.lyric][slot]
    }
}

struct Screen {
    context: ID3D11DeviceContext,
    comp: IDCompositionDevice,
    turn: IDCompositionRotateTransform,
    displays: Vec<Display>,
    /// A display that should show the room could not, so try again.
    missing: bool,
    windowed: bool,
    singing: bool,
    still: bool,
    angle: f32,
    since: Option<Instant>,
}

/// Behind the icons. Windows 11 24H2 moved this place, so both layouts are handled.
/// Returns the parent and, on the new layout, the icon view to stay under.
fn desktop() -> Result<(HWND, Option<HWND>)> {
    unsafe {
        let progman = FindWindowW(w!("Progman"), None)?;
        // Undocumented but stable since Windows 8: asks Explorer to split wallpaper and icons.
        SendMessageTimeoutW(progman, 0x052C, WPARAM(0xD), LPARAM(1), SMTO_NORMAL, 1000, None);
        let raised = GetWindowLongW(progman, GWL_EXSTYLE) as u32 & WS_EX_NOREDIRECTIONBITMAP.0 != 0;
        if raised && let Ok(icons) = FindWindowExW(Some(progman), None, w!("SHELLDLL_DefView"), None) {
            return Ok((progman, Some(icons)));
        }
        unsafe extern "system" fn find(w: HWND, out: LPARAM) -> BOOL {
            unsafe {
                if FindWindowExW(Some(w), None, w!("SHELLDLL_DefView"), None).is_ok()
                    && let Ok(behind) = FindWindowExW(None, Some(w), w!("WorkerW"), None)
                {
                    *(out.0 as *mut HWND) = behind;
                }
            }
            true.into()
        }
        let mut behind = HWND::default();
        _ = EnumWindows(Some(find), LPARAM(&raw mut behind as _));
        Ok((if behind.is_invalid() { progman } else { behind }, None))
    }
}

fn monitors() -> Vec<(RECT, String)> {
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> BOOL {
        let mut i = MONITORINFOEXW::default();
        i.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        unsafe {
            if GetMonitorInfoW(m, &raw mut i as _).as_bool() {
                let end = i.szDevice.iter().position(|c| *c == 0).unwrap_or(0);
                (*(out.0 as *mut Vec<(RECT, String)>)).push((i.monitorInfo.rcMonitor, String::from_utf16_lossy(&i.szDevice[..end])));
            }
        }
        true.into()
    }
    let mut v = Vec::new();
    unsafe { _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&raw mut v as _)) };
    v
}

impl Screen {
    fn new(off: &[String], windowed: bool, hidden: bool) -> Result<Self> {
        unsafe {
            let mut device = None;
            let mut context = None;
            for kind in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
                if D3D11CreateDevice(None, kind, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut context)).is_ok() {
                    break;
                }
            }
            let device = device.ok_or(Error::from(E_FAIL))?;
            let comp: IDCompositionDevice = DCompositionCreateDevice(&device.cast::<IDXGIDevice>()?)?;
            let turn = comp.CreateRotateTransform()?;
            turn.SetCenterX2(LABEL_SIZE as f32 / 2.0)?;
            turn.SetCenterY2(LABEL_SIZE as f32 / 2.0)?;
            let mut animate = BOOL(1);
            _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&raw mut animate as _), Default::default());
            log(&format!("animations allowed by Windows: {}", animate.as_bool()));
            let mut s = Screen { context: context.ok_or(Error::from(E_FAIL))?, comp, turn, displays: vec![], missing: false, windowed, singing: false, still: !animate.as_bool() || std::env::var("TONEARM_TEST").is_ok_and(|t| t == "still"), angle: 0.0, since: None };
            // Explorer may not have a desktop yet, as when everything starts at login.
            let place = if windowed { Ok((HWND::default(), None)) } else { desktop() };
            for (area, name) in monitors().into_iter().take(if hidden { 0 } else if windowed { 1 } else { usize::MAX }) {
                if windowed || !off.contains(&name) {
                    match place.clone().and_then(|(host, icons)| s.display(host, icons, area)) {
                        Ok(d) => s.displays.push(d),
                        Err(e) => {
                            s.missing = true;
                            log(&format!("no room on a display: {:#x}", e.code().0));
                        }
                    }
                }
            }
            s.comp.Commit()?;
            Ok(s)
        }
    }

    unsafe fn display(&self, host: HWND, icons: Option<HWND>, mut area: RECT) -> Result<Display> {
        unsafe {
            let mut at = POINT { x: area.left, y: area.top };
            if !self.windowed {
                _ = ScreenToClient(host, &mut at);
            }
            let (mut w, mut h) = (area.right - area.left, area.bottom - area.top);
            let layered = if icons.is_some() { WS_EX_LAYERED } else { Default::default() };
            let ex = WS_EX_NOREDIRECTIONBITMAP | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | layered;
            let window = if self.windowed {
                // shortcut: one size, a third of the room's own; make it resizable if people ask
                let style = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
                let window = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP, w!("TonearmRoom"), w!("Tonearm"), style, CW_USEDEFAULT, CW_USEDEFAULT, 960, 600, None, None, None, None)?;
                let dpi = GetDpiForWindow(window);
                (w, h) = (960 * dpi as i32 / 96, 600 * dpi as i32 / 96);
                area = RECT { left: 0, top: 0, right: w, bottom: h };
                let mut r = area;
                AdjustWindowRectExForDpi(&mut r, style, false, WS_EX_NOREDIRECTIONBITMAP, dpi)?;
                SetWindowPos(window, None, 0, 0, r.right - r.left, r.bottom - r.top, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE)?;
                window
            } else {
                CreateWindowExW(ex, w!("TonearmRoom"), None, WS_CHILD, at.x, at.y, w, h, Some(host), None, None, None)?
            };
            if let Some(icons) = icons {
                SetLayeredWindowAttributes(window, COLORREF(0), 255, LWA_ALPHA)?;
                SetWindowPos(window, Some(icons), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE)?;
            }
            _ = ShowWindow(window, SW_SHOWNOACTIVATE);

            let c = &self.comp;
            let target = c.CreateTargetForHwnd(window, false)?;
            let root = c.CreateVisual()?;
            let (k, x, y) = fit(w as f64, h as f64);
            root.SetTransform2(&Matrix3x2 { m11: k as f32, m12: 0.0, m21: 0.0, m22: k as f32, m31: x as f32, m32: y as f32 })?;
            root.SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR)?;
            root.SetBorderMode(DCOMPOSITION_BORDER_MODE_SOFT)?;
            let (back, lyric, arm, tilt, label, spindle) = (c.CreateVisual()?, c.CreateVisual()?, c.CreateVisual()?, c.CreateVisual()?, c.CreateVisual()?, c.CreateVisual()?);
            arm.SetOffsetX2(CROP[0] as f32)?;
            arm.SetOffsetY2(CROP[1] as f32)?;
            spindle.SetOffsetX2(SPINDLE[0] as f32)?;
            spindle.SetOffsetY2(SPINDLE[1] as f32)?;
            tilt.SetEffect(&self.lay(&LABEL, (LABEL_SIZE, LABEL_SIZE))?)?;
            lyric.SetEffect(&self.lay(&LYRIC, LYRIC_SIZE)?)?;
            label.SetTransform(&self.turn)?;
            tilt.AddVisual(&label, true, None)?;
            for v in [&back, &lyric, &arm, &tilt, &spindle] {
                // "above no one in particular" means last, so this is back to front
                root.AddVisual(v, false, None)?;
            }
            target.SetRoot(&root)?;
            Ok(Display { window, area, _target: target, back, arm, label, spindle, lyric, shown: Default::default() })
        }
    }

    /// Lays a flat picture into the room, in perspective.
    unsafe fn lay(&self, on: &[(f32, f32); 4], (w, h): (usize, usize)) -> Result<IDCompositionMatrixTransform3D> {
        let m = square_to_quad(on).map(|v| v as f32);
        let (x, y) = (1.0 / w as f32, 1.0 / h as f32);
        unsafe {
            let t = self.comp.CreateMatrixTransform3D()?;
            t.SetMatrix(&Matrix4x4 {
                m11: m[0] * x, m12: m[3] * x, m13: 0.0, m14: m[6] * x,
                m21: m[1] * y, m22: m[4] * y, m23: 0.0, m24: m[7] * y,
                m31: 0.0, m32: 0.0, m33: 1.0, m34: 0.0,
                m41: m[2], m42: m[5], m43: 0.0, m44: 1.0,
            })?;
            Ok(t)
        }
    }

    fn upload(&self, p: &Picture) -> Result<IDCompositionSurface> {
        unsafe {
            let s = self.comp.CreateSurface(p.w as u32, p.h as u32, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_ALPHA_MODE_PREMULTIPLIED)?;
            let mut o = POINT::default();
            let t: ID3D11Texture2D = s.BeginDraw(None, &mut o)?;
            let (x, y) = (o.x as u32, o.y as u32);
            let area = D3D11_BOX { left: x, top: y, front: 0, right: x + p.w as u32, bottom: y + p.h as u32, back: 1 };
            self.context.UpdateSubresource(&t, 0, Some(&area), p.bgra.as_ptr() as _, p.w as u32 * 4, 0);
            s.EndDraw()?;
            Ok(s)
        }
    }

    unsafe fn fade(&self, from: f32, to: f32, seconds: f32) -> Result<IDCompositionEffectGroup> {
        unsafe {
            let a = self.comp.CreateAnimation()?;
            a.AddCubic(0.0, from, (to - from) / seconds, 0.0, 0.0)?;
            a.End(seconds as f64, to)?;
            let g = self.comp.CreateEffectGroup()?;
            g.SetOpacity(&a)?;
            Ok(g)
        }
    }

    /// Fades a picture in over the one before it. The compositor runs the fade.
    fn show(&mut self, slot: usize, p: &Picture, seconds: f32) -> Result<()> {
        unsafe {
            let surface = self.upload(p)?;
            let fade = self.fade(0.0, 1.0, seconds)?;
            for d in &mut self.displays {
                let v = self.comp.CreateVisual()?;
                v.SetContent(&surface)?;
                if !d.shown[slot].is_empty() || slot == 2 {
                    v.SetEffect(&fade)?;
                }
                d.holder(slot).AddVisual(&v, false, None)?;
                d.shown[slot].push(v);
            }
            self.prune(slot, 2)?;
            SetTimer(Some(main_window()), TIMER_FADE, 1000, None);
            Ok(())
        }
    }

    /// Frees pictures that are fully covered by a newer one.
    fn prune(&mut self, slot: usize, keep: usize) -> Result<()> {
        for d in &mut self.displays {
            while d.shown[slot].len() > keep {
                let old = d.shown[slot].remove(0);
                unsafe { d.holder(slot).RemoveVisual(&old)? };
            }
        }
        Ok(())
    }

    fn settle(&mut self) -> Result<()> {
        self.prune(0, 1)?;
        self.prune(1, 1)?;
        self.prune(2, self.singing as usize)?;
        unsafe { self.comp.Commit() }
    }

    fn try_room(&mut self, r: &Room) -> Result<()> {
        self.show(0, &r.back, 0.8)?;
        let (label, spindle) = (self.upload(&r.label)?, self.upload(&r.spindle)?);
        for d in &self.displays {
            unsafe {
                d.label.SetContent(&label)?;
                d.spindle.SetContent(&spindle)?;
            }
        }
        unsafe { self.comp.Commit() }
    }

    /// Unlike the other pictures, a line is see-through, so the one before it has to fade out.
    fn try_lyric(&mut self, p: Option<&Picture>) -> Result<()> {
        self.prune(2, self.singing as usize)?;
        unsafe {
            let out = self.fade(1.0, 0.0, 0.25)?;
            for old in self.displays.iter().flat_map(|d| &d.shown[2]) {
                old.SetEffect(&out)?;
            }
            self.singing = p.is_some();
            match p {
                Some(p) => self.show(2, p, 0.25)?,
                None => _ = SetTimer(Some(main_window()), TIMER_FADE, 1000, None),
            }
            self.comp.Commit()
        }
    }

    fn try_spin(&mut self, on: bool) -> Result<()> {
        const SPEED: f32 = 200.0; // 33 1/3 rpm in degrees per second
        if let Some(t) = self.since.take() {
            self.angle = (self.angle + t.elapsed().as_secs_f32() * SPEED) % 360.0;
        }
        unsafe {
            if on && !self.still {
                let a = self.comp.CreateAnimation()?;
                let test = std::env::var("TONEARM_TEST").unwrap_or_default();
                if let Some(n) = test.strip_prefix("step").and_then(|n| n.parse::<u32>().ok()) {
                    let count = (1.8 * n as f64).round() as u32;
                    for i in 0..count {
                        a.AddCubic(1.8 * i as f64 / count as f64, self.angle + 360.0 * i as f32 / count as f32, 0.0, 0.0, 0.0)?;
                    }
                } else {
                    a.AddCubic(0.0, self.angle, SPEED, 0.0, 0.0)?;
                }
                a.AddRepeat(1.8, 1.8)?;
                if test == "tiny" {
                    for d in &self.displays {
                        d.label.SetClip2(&windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F { left: 300.0, top: 188.0, right: 308.0, bottom: 196.0 })?;
                    }
                }
                self.turn.SetAngle(&a)?;
                self.since = Some(Instant::now());
            } else {
                self.turn.SetAngle2(self.angle)?;
            }
            self.comp.Commit()
        }
    }

    /// Explorer can put a new wallpaper on top of the room. Puts the room back right under the icons.
    fn surface(&self) {
        for d in &self.displays {
            unsafe {
                let Ok(icons) = GetParent(d.window).and_then(|p| FindWindowExW(Some(p), None, w!("SHELLDLL_DefView"), None)) else { continue };
                let above = GetWindow(d.window, GW_HWNDPREV).map(class_of).unwrap_or_default();
                if above != "SHELLDLL_DefView" && above != "TonearmRoom" {
                    _ = SetWindowPos(d.window, Some(icons), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                }
            }
        }
    }

    /// True when a maximised or full-screen window hides every display we draw on.
    fn covered(&self) -> bool {
        unsafe extern "system" fn each(w: HWND, out: LPARAM) -> BOOL {
            unsafe {
                let left = &mut *(out.0 as *mut Vec<RECT>);
                if class_of(w) == "TonearmRoom" {
                    return false.into(); // what lies below our own window doesn't hide it
                }
                let ex = GetWindowLongW(w, GWL_EXSTYLE) as u32;
                let glass = WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0 | WS_EX_NOREDIRECTIONBITMAP.0;
                let mut r = RECT::default();
                if IsWindowVisible(w).as_bool() && !IsIconic(w).as_bool() && !is_shell(w) && !cloaked(w) && GetWindowRect(w, &mut r).is_ok() {
                    let zoomed = IsZoomed(w).as_bool();
                    left.retain(|a| {
                        let mid = POINT { x: (a.left + a.right) / 2, y: (a.top + a.bottom) / 2 };
                        let inside = r.left <= mid.x && mid.x < r.right && r.top <= mid.y && mid.y < r.bottom;
                        let full = r.left <= a.left && r.top <= a.top && r.right >= a.right && r.bottom >= a.bottom;
                        !(inside && zoomed && ex & WS_EX_TRANSPARENT.0 == 0 || full && ex & glass == 0)
                    });
                }
                (!left.is_empty()).into()
            }
        }
        if self.windowed && self.displays.iter().any(|d| unsafe { IsIconic(d.window).as_bool() }) {
            return true;
        }
        let mut left: Vec<RECT> = self.displays.iter().map(Display::place).collect();
        unsafe { _ = EnumWindows(Some(each), LPARAM(&raw mut left as _)) };
        left.is_empty()
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        for d in &self.displays {
            unsafe {
                let host = GetParent(d.window).ok();
                _ = DestroyWindow(d.window);
                if host.is_none() {
                    continue; // it was a window of its own
                }
                _ = RedrawWindow(host, None, None, RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN);
            }
        }
    }
}

impl Stage for Screen {
    // A failed call means the graphics device went away; `lost` notices and rebuilds.
    fn room(&mut self, r: &Room) {
        _ = self.try_room(r);
    }
    fn arm(&mut self, p: &Picture, quick: bool) {
        _ = self.show(1, p, if quick { 0.06 } else { 0.5 });
        unsafe { _ = self.comp.Commit() };
    }
    fn letters(&mut self, line: &str, next: &str, size: f64) -> Vec<u8> {
        letters(line, next, size).unwrap_or_else(|| vec![0; LYRIC_SIZE.0 * LYRIC_SIZE.1])
    }
    fn lyric(&mut self, p: Option<&Picture>) {
        _ = self.try_lyric(p);
    }
    fn spin(&mut self, on: bool) {
        _ = self.try_spin(on);
    }
    fn wake(&mut self, after: Option<Duration>) {
        unsafe {
            match after {
                Some(t) => _ = SetTimer(Some(main_window()), TIMER_DECK, t.as_millis() as u32, None),
                None => _ = KillTimer(Some(main_window()), TIMER_DECK),
            }
        }
    }
}

fn letters(line: &str, next: &str, size: f64) -> Option<Vec<u8>> {
    let (w, h) = (LYRIC_SIZE.0 as i32, LYRIC_SIZE.1 as i32);
    unsafe {
        let dc = CreateCompatibleDC(None);
        let head = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let Ok(sheet) = CreateDIBSection(Some(dc), &BITMAPINFO { bmiHeader: head, ..Default::default() }, DIB_RGB_COLORS, &mut bits, None, 0) else {
            _ = DeleteDC(dc);
            return None;
        };
        let blank = SelectObject(dc, sheet.into());
        SetBkMode(dc, TRANSPARENT);
        let how = DT_CENTER | DT_WORDBREAK | DT_NOPREFIX;
        let mut parts: Vec<_> = [(line, size, 0xFFFFFF), (next, size.min(82.0) * 0.55, 0x8C8C8C)]
            .into_iter()
            .filter(|p| !p.0.is_empty())
            .map(|(text, size, grey)| {
                let font = CreateFontW(-(size as i32), 0, 0, 0, 600, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, w!("Segoe UI"));
                let mut text: Vec<u16> = text.encode_utf16().collect();
                let mut r = RECT { right: w, ..Default::default() };
                SelectObject(dc, font.into());
                DrawTextW(dc, &mut text, &mut r, how | DT_CALCRECT);
                (text, font, grey, r.bottom)
            })
            .collect();
        let mut y = (h - parts.iter().map(|p| p.3 + 14).sum::<i32>() + 14).max(0) / 2;
        for (text, font, grey, tall) in &mut parts {
            SelectObject(dc, (*font).into());
            SetTextColor(dc, COLORREF(*grey));
            DrawTextW(dc, text, &mut RECT { left: 0, top: y, right: w, bottom: h }, how);
            y += *tall + 14;
        }
        _ = GdiFlush();
        let px = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize).as_chunks::<4>().0.iter().map(|p| p[1]).collect();
        SelectObject(dc, blank);
        SelectObject(dc, GetStockObject(SYSTEM_FONT));
        parts.iter().for_each(|p| _ = DeleteObject(p.1.into()));
        _ = DeleteObject(sheet.into());
        _ = DeleteDC(dc);
        Some(px)
    }
}

fn class_of(w: HWND) -> String {
    let mut b = [0u16; 64];
    let n = unsafe { GetClassNameW(w, &mut b) } as usize;
    String::from_utf16_lossy(&b[..n])
}

fn is_shell(w: HWND) -> bool {
    matches!(class_of(w).as_str(), "Progman" | "WorkerW" | "SHELLDLL_DefView" | "SysListView32" | "TonearmRoom")
}

/// Windows keeps suspended apps "visible" but cloaked.
fn cloaked(w: HWND) -> bool {
    windows::core::link!("dwmapi.dll" "system" fn DwmGetWindowAttribute(w: HWND, a: u32, v: *mut u32, n: u32) -> HRESULT);
    let mut v = 0;
    unsafe { DwmGetWindowAttribute(w, 14, &mut v, 4).is_ok() && v != 0 }
}

// ---------------------------------------------------------------- what is playing

struct Media {
    manager: GlobalSystemMediaTransportControlsSessionManager,
    session: Option<GlobalSystemMediaTransportControlsSession>,
}

impl Media {
    fn new() -> Result<Self> {
        let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()?.join()?;
        manager.CurrentSessionChanged(&TypedEventHandler::new(|_, _| {
            post(MSG_MEDIA, 1, 0);
            Ok(())
        }))?;
        let mut m = Media { manager, session: None };
        m.follow();
        Ok(m)
    }

    /// Listens to whichever player Windows considers current.
    fn follow(&mut self) {
        self.session = self.manager.GetCurrentSession().ok();
        if let Some(s) = &self.session {
            _ = s.MediaPropertiesChanged(&TypedEventHandler::new(|_, _| {
                post(MSG_MEDIA, 0, 0);
                Ok(())
            }));
            _ = s.PlaybackInfoChanged(&TypedEventHandler::new(|_, _| {
                post(MSG_MEDIA, 0, 0);
                Ok(())
            }));
            _ = s.TimelinePropertiesChanged(&TypedEventHandler::new(|_, _| {
                post(MSG_TIME, 0, 0);
                Ok(())
            }));
        }
    }

    fn time(&self) -> Option<(Duration, Duration)> {
        let s = self.session.as_ref()?;
        let t = s.GetTimelineProperties().ok()?;
        // The position is from when the player last reported it, which can be long ago.
        let reported = t.LastUpdatedTime().ok()?.universal_time;
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos() as i64 / 100 + 116_444_736_000_000_000;
        Some(timeline(t.Position().ok()?.duration, t.EndTime().ok()?.duration, reported, now, self.playing()))
    }

    fn playing(&self) -> bool {
        let status = || self.session.as_ref()?.GetPlaybackInfo().ok()?.PlaybackStatus().ok();
        status() == Some(GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
    }

    fn track(&self, old: &Track) -> Option<Track> {
        let s = self.session.as_ref()?;
        let p = s.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
        let (title, artist) = (p.Title().ok()?.to_string_lossy(), p.Artist().unwrap_or_default().to_string_lossy());
        let app = s.SourceAppUserModelId().unwrap_or_default().to_string_lossy();
        let album = p.AlbumTitle().unwrap_or_default().to_string_lossy();
        let (artist, album) = if app.contains("AppleMusic") { apple::untangle(artist, album) } else { (artist, album) };
        let art = cover(&p, app.contains("Spotify")).ok();
        let art_id = art.as_ref().map_or(0, |a| {
            let mut h = DefaultHasher::new();
            a.rgb.hash(&mut h);
            h.finish()
        });
        let (position, length) = self.time().unwrap_or_default();
        // Players often announce the title first and the picture a moment later: keep the old sleeve until then.
        let (art, art_id) = if art.is_none() && (&title, &artist) == (&old.title, &old.artist) { (old.art.clone(), old.art_id) } else { (art, art_id) };
        Some(Track { title, artist, album, words: String::new(), art_id, art, playing: self.playing(), position, length })
    }
}

fn cover(p: &GlobalSystemMediaTransportControlsSessionMediaProperties, spotify: bool) -> Result<Art> {
    picture(&p.Thumbnail()?, spotify)
}

fn picture(from: &IRandomAccessStreamReference, spotify: bool) -> Result<Art> {
    let stream = from.OpenReadAsync()?.join()?;
    let d = BitmapDecoder::CreateAsync(&stream)?.join()?;
    let (w, h) = (d.PixelWidth()?, d.PixelHeight()?);
    // Spotify pads its cover to 300x300 with a logo strip underneath
    let (x, y, side) = if spotify && (w, h) == (300, 300) { (33, 0, 233) } else { ((w - w.min(h)) / 2, (h - w.min(h)) / 2, w.min(h)) };
    let size = side.min(640);
    let k = size as f64 / side as f64;
    let t = BitmapTransform::new()?;
    t.SetScaledWidth((w as f64 * k).round() as u32)?;
    t.SetScaledHeight((h as f64 * k).round() as u32)?;
    t.SetInterpolationMode(BitmapInterpolationMode::Fant)?;
    t.SetBounds(BitmapBounds { X: (x as f64 * k) as u32, Y: (y as f64 * k) as u32, Width: size, Height: size })?;
    let px = d
        .GetPixelDataTransformedAsync(BitmapPixelFormat::Rgba8, BitmapAlphaMode::Ignore, &t, ExifOrientationMode::IgnoreExifOrientation, ColorManagementMode::ColorManageToSRgb)?
        .join()?
        .DetachPixelData()?;
    if size == 0 || px.len() != (size * size * 4) as usize {
        return Err(E_FAIL.into());
    }
    Ok(Art { size: size as usize, rgb: px.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect() })
}

/// A finer cover from Spotify, and the track picture it belongs to.
static SHARP: Mutex<Option<(u64, Art)>> = Mutex::new(None);

/// Windows only gets a 233 pixel cover from Spotify, which is coarse on a large display.
fn sharpen(id: u64, title: String) {
    std::thread::spawn(move || {
        if !SPOTIFY.connected() {
            return;
        }
        // Spotify's service can be a moment behind its app.
        let link = SPOTIFY.cover(&title).or_else(|| {
            std::thread::sleep(Duration::from_secs(2));
            SPOTIFY.cover(&title)
        });
        let get = |u: String| picture(&RandomAccessStreamReference::CreateFromUri(&Uri::CreateUri(&HSTRING::from(u))?)?.cast()?, false);
        if let Some(Ok(art)) = link.map(get) {
            *SHARP.lock().unwrap() = Some((id, art));
            post(MSG_SHARP, 0, 0);
        }
    });
}

/// The answer to the last lyrics lookup: its address and what came back.
static ANSWER: Mutex<Option<(String, String)>> = Mutex::new(None);

fn look_up(url: String) {
    std::thread::spawn(move || {
        let get = || -> Result<HSTRING> {
            let c = HttpClient::new()?;
            c.DefaultRequestHeaders()?.UserAgent()?.TryParseAdd(h!("Tonearm/0.3"))?;
            c.GetStringAsync(&Uri::CreateUri(&HSTRING::from(&url))?)?.join()
        };
        let text = get().map(|t| t.to_string_lossy()).unwrap_or_default();
        *ANSWER.lock().unwrap() = Some((url, text));
        post(MSG_LYRICS, 0, 0);
    });
}

// ---------------------------------------------------------------- Spotify on other devices

struct Native;

static SPOTIFY: Remote<Native> = Remote::new(Native);

const VAULT: PCWSTR = w!("Tonearm Spotify");

impl System for Native {
    fn http(&self, method: &str, url: &str, bearer: Option<&str>, form: &str) -> (u16, String) {
        let ask = || -> Result<(u16, String)> {
            let quiet = HttpBaseProtocolFilter::new()?;
            quiet.SetAllowUI(false)?; // or Windows answers a refusal with a password box
            let q = HttpRequestMessage::Create(&HttpMethod::Create(&HSTRING::from(method))?, &Uri::CreateUri(&HSTRING::from(url))?)?;
            if method != "GET" {
                q.SetContent(&HttpStringContent::CreateFromStringWithEncodingAndMediaType(&HSTRING::from(form), windows::Storage::Streams::UnicodeEncoding::Utf8, h!("application/x-www-form-urlencoded"))?)?;
            }
            if let Some(t) = bearer {
                q.Headers()?.SetAuthorization(&HttpCredentialsHeaderValue::CreateFromSchemeWithToken(h!("Bearer"), &HSTRING::from(t))?)?;
            }
            let r = HttpClient::Create(&quiet)?.SendRequestAsync(&q)?.join()?;
            Ok((r.StatusCode()?.0 as u16, r.Content()?.ReadAsStringAsync()?.join()?.to_string_lossy()))
        };
        ask().unwrap_or_default()
    }

    fn random(&self) -> [u8; 32] {
        windows::core::link!("bcrypt.dll" "system" fn BCryptGenRandom(a: isize, out: *mut u8, n: u32, flags: u32) -> i32);
        let mut b = [0; 32];
        // 2: the system's preferred generator. Signing in without real randomness would not be safe.
        assert_eq!(unsafe { BCryptGenRandom(0, b.as_mut_ptr(), 32, 2) }, 0);
        b
    }

    fn sha256(&self, data: &[u8]) -> [u8; 32] {
        windows::core::link!("bcrypt.dll" "system" fn BCryptHash(a: isize, key: *const u8, k: u32, data: *const u8, n: u32, out: *mut u8, m: u32) -> i32);
        let mut b = [0; 32];
        assert_eq!(unsafe { BCryptHash(0x41, std::ptr::null(), 0, data.as_ptr(), data.len() as u32, b.as_mut_ptr(), 32) }, 0); // 0x41: SHA-256
        b
    }

    fn browse(&self, url: &str) {
        unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(url), None, None, SW_SHOWNORMAL) };
    }

    fn keep(&self, secret: Option<&str>) -> bool {
        let Some(s) = secret else { return unsafe { CredDeleteW(VAULT, CRED_TYPE_GENERIC, None).is_ok() } };
        let c = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: PWSTR(VAULT.0 as _),
            CredentialBlobSize: s.len() as u32,
            CredentialBlob: s.as_ptr() as _,
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            ..Default::default()
        };
        unsafe { CredWriteW(&c, 0).is_ok() }
    }

    fn kept(&self) -> Option<String> {
        unsafe {
            let mut c = std::ptr::null_mut();
            CredReadW(VAULT, CRED_TYPE_GENERIC, None, &mut c).ok()?;
            let s = String::from_utf8_lossy(std::slice::from_raw_parts((*c).CredentialBlob, (*c).CredentialBlobSize as usize)).into_owned();
            CredFree(c as _);
            Some(s)
        }
    }
}

/// Asks the player on this computer first. Spotify's own service is for when that is not possible.
fn control(s: Option<GlobalSystemMediaTransportControlsSession>, c: Command) {
    std::thread::spawn(move || {
        let try_here = |s: &GlobalSystemMediaTransportControlsSession| -> Result<bool> {
            match c {
                Command::PlayPause => s.TryTogglePlayPauseAsync()?.join(),
                Command::Next => s.TrySkipNextAsync()?.join(),
                Command::Previous => s.TrySkipPreviousAsync()?.join(),
                Command::Seek(t) => s.TryChangePlaybackPositionAsync((t.as_nanos() / 100) as i64)?.join(),
            }
        };
        let done = s.as_ref().is_some_and(|s| try_here(s).unwrap_or(false));
        // Another player that refuses must not make Spotify jump instead.
        let spotify = s.as_ref().is_none_or(|s| s.SourceAppUserModelId().is_ok_and(|i| i.to_string_lossy().contains("Spotify")));
        if !done && spotify && SPOTIFY.connected() {
            SPOTIFY.send(c);
        }
        post(MSG_TIME, 1, 0);
    });
}

// ---------------------------------------------------------------- settings

const KEY: PCWSTR = w!("Software\\Tonearm");
const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");

fn read(key: PCWSTR, name: impl Param<PCWSTR>) -> Option<String> {
    let mut b = [0u16; 1024];
    let mut n = size_of_val(&b) as u32;
    unsafe { RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as _), Some(&mut n)).ok().ok()? };
    Some(String::from_utf16_lossy(&b[..(n as usize / 2).saturating_sub(1)]))
}

/// Something Windows says about itself.
fn read_machine(name: PCWSTR) -> String {
    let mut b = [0u16; 64];
    let mut n = size_of_val(&b) as u32;
    let key = w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion");
    unsafe { _ = RegGetValueW(HKEY_LOCAL_MACHINE, key, name, RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as _), Some(&mut n)) };
    String::from_utf16_lossy(&b).trim_end_matches('\0').into()
}

fn write(key: PCWSTR, name: impl Param<PCWSTR>, value: &str) {
    let v: Vec<u16> = value.encode_utf16().chain([0]).collect();
    unsafe { _ = RegSetKeyValueW(HKEY_CURRENT_USER, key, name, REG_SZ.0, Some(v.as_ptr() as _), v.len() as u32 * 2) };
}

fn at_login() -> bool {
    read(RUN, w!("Tonearm")).is_some()
}

fn set_at_login(on: bool) {
    match std::env::current_exe() {
        Ok(p) if on => write(RUN, w!("Tonearm"), &format!("\"{}\" --quiet", p.display())),
        _ => unsafe { _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, w!("Tonearm")) },
    }
}

/// Control ids in the settings window. The others are menu commands.
const ROW: usize = 200;
const CONNECT: usize = 10;
const DISCONNECT: usize = 11;
const OPEN_DASHBOARD: usize = 12;
const CLIENT: usize = 20;
const STATUS: usize = 21;
const TITLE: usize = 22;
const NOTICE: usize = 23;
/// Added to a menu command to make a button's id, because Windows keeps 1 and 2 for Enter and Esc.
const BUTTON: usize = 30;
/// SS_NOPREFIX and SS_ENDELLIPSIS: a title as it is, cut off with dots.
const SS_PLAIN: u32 = 0x4080;
const SS_NOPREFIX: u32 = 0x80;

fn send(h: HWND, msg: u32, w: usize, l: isize) -> isize {
    unsafe { SendMessageW(h, msg, Some(WPARAM(w)), Some(LPARAM(l))).0 }
}

/// Brings an open settings window in line with the values.
fn show_values(v: &Values) {
    let h = HWND(SETTINGS.load(Relaxed) as _);
    for (i, r) in ROWS.iter().enumerate() {
        if let Ok(c) = unsafe { GetDlgItem(Some(h), (ROW + i) as i32) } {
            send(c, if r.options == ON_OFF { BM_SETCHECK } else { CB_SETCURSEL }, v[i] as usize, 0);
        }
    }
}

/// Brings an open window in line with the player and what there is to tell.
fn show_track(name: &str, playing: bool, notice: Option<(String, &str)>) {
    let h = HWND(SETTINGS.load(Relaxed) as _);
    if !h.is_invalid() {
        unsafe {
            _ = SetDlgItemTextW(h, TITLE as i32, &HSTRING::from(if name.is_empty() { "Nothing playing" } else { name }));
            _ = SetDlgItemTextW(h, (BUTTON + 1) as i32, if playing { w!("Pause") } else { w!("Play") });
            let (text, help) = notice.unwrap_or_default();
            _ = SetDlgItemTextW(h, NOTICE as i32, &HSTRING::from(text));
            if let Ok(b) = GetDlgItem(Some(h), (BUTTON + 16) as i32) {
                _ = SetWindowTextW(b, &HSTRING::from(help));
                _ = ShowWindow(b, if help.is_empty() { SW_HIDE } else { SW_SHOW });
            }
        }
    }
}

// shortcut: laid out once for the display it opens on, add WM_DPICHANGED if people drag it between displays
fn settings(a: &App) -> Result<()> {
    let (v, off) = (&a.deck.set, &a.off);
    unsafe {
        let open = HWND(SETTINGS.load(Relaxed) as _);
        if !open.is_invalid() {
            _ = ShowWindow(open, SW_RESTORE);
            return SetForegroundWindow(open).ok();
        }
        let inst: HINSTANCE = GetModuleHandleW(None)?.into();
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let h = CreateWindowExW(Default::default(), w!("TonearmSettings"), w!("Tonearm"), style, CW_USEDEFAULT, CW_USEDEFAULT, 100, 100, None, None, Some(inst), None)?;
        SETTINGS.store(h.0 as isize, Relaxed);
        let dpi = GetDpiForWindow(h);
        let px = |v: i32| v * dpi as i32 / 96;
        let mut m = NONCLIENTMETRICSW { cbSize: size_of::<NONCLIENTMETRICSW>() as u32, ..Default::default() };
        SystemParametersInfoForDpi(SPI_GETNONCLIENTMETRICS.0, m.cbSize, Some(&raw mut m as _), 0, dpi)?;
        let font = CreateFontIndirectW(&m.lfMessageFont);
        SetWindowLongPtrW(h, GWLP_USERDATA, font.0 as isize);
        let add = |class: PCWSTR, text: &str, style: u32, (x, y, w, tall): (i32, i32, i32, i32), id: usize| -> Result<HWND> {
            let c = CreateWindowExW(Default::default(), class, &HSTRING::from(text), WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style), px(x), px(y), px(w), px(tall), Some(h), Some(HMENU(id as _)), Some(inst), None)?;
            send(c, WM_SETFONT, font.0 as usize, 1);
            Ok(c)
        };
        let push = |text: &str, x: i32, y: i32, w: i32, id: usize| add(w!("BUTTON"), text, WS_TABSTOP.0, (x, y, w, 28), id);
        let check = |text: &str, x: i32, y: i32, id: usize, on: bool| -> Result<()> {
            let c = add(w!("BUTTON"), text, BS_AUTOCHECKBOX as u32 | WS_TABSTOP.0, (x, y, 400, 24), id)?;
            send(c, BM_SETCHECK, on as usize, 0);
            Ok(())
        };
        // what is playing, then the room on the left and everything else on the right
        add(w!("STATIC"), "", SS_PLAIN, (20, 18, if a.first { 290 } else { 840 }, 22), TITLE)?;
        push("Previous", 20, 46, 90, BUTTON + 3)?;
        push("Play", 118, 46, 90, BUTTON + 1)?;
        push("Next", 216, 46, 90, BUTTON + 2)?;
        add(w!("STATIC"), "", SS_NOPREFIX, (20, 90, 640, 38), NOTICE)?;
        push("", 680, 92, 180, BUTTON + 16)?;
        if a.first {
            add(w!("STATIC"), WELCOME, 0, (330, 18, 530, 56), 0)?;
        }
        const TOP: i32 = 142;
        let mut y = TOP;
        for (i, r) in ROWS.iter().enumerate() {
            if r.options == ON_OFF {
                check(r.label, 20, y, ROW + i, v[i] == 1)?;
            } else {
                add(w!("STATIC"), r.label, 0, (20, y + 4, 170, 22), 0)?;
                let c = add(w!("COMBOBOX"), "", CBS_DROPDOWNLIST as u32 | WS_TABSTOP.0 | WS_VSCROLL.0, (200, y, 220, 240), ROW + i)?;
                for o in r.options {
                    send(c, CB_ADDSTRING, 0, HSTRING::from(*o).as_ptr() as isize);
                }
                send(c, CB_SETCURSEL, v[i] as usize, 0);
            }
            y += 36;
            if !r.note.is_empty() {
                add(w!("STATIC"), r.note, 0, (20, y, 400, 38), 0)?;
                y += 46;
            }
        }
        let left = y;
        let mut y = TOP;
        for (i, (r, name)) in monitors().iter().enumerate() {
            check(&format!("Show on display {} ({} x {})", i + 1, r.right - r.left, r.bottom - r.top), 460, y, 100 + i, !off.contains(name))?;
            y += 36;
        }
        check("Start Tonearm when I log in", 460, y, 7, at_login())?;
        y += 40;
        add(w!("STATIC"), "Spotify on other devices", 0, (460, y, 400, 22), 0)?;
        y += 24;
        let status = SPOTIFY.status();
        if SPOTIFY.connected() {
            push("Disconnect", 460, y, 110, DISCONNECT)?;
        } else {
            add(w!("STATIC"), &format!("Optional, needs Premium. Controls Spotify on your phone or speakers, and gets sharper covers. In the dashboard, create an app with the redirect address {REDIRECT} and paste its Client ID here."), 0, (460, y, 400, 74), 0)?;
            y += 78;
            add(w!("EDIT"), "", ES_AUTOHSCROLL as u32 | WS_TABSTOP.0 | WS_BORDER.0, (460, y + 2, 230, 24), CLIENT)?;
            push("Connect", 698, y, 76, CONNECT)?;
            push("Dashboard", 780, y, 80, OPEN_DASHBOARD)?;
        }
        y += 34;
        add(w!("STATIC"), &status, 0, (460, y, 400, 38), STATUS)?;
        let y = left.max(y + 48) + 8;
        add(w!("STATIC"), "Closing this window leaves the turntable on your desktop. Click its icon by the clock to get back here.", 0, (20, y, 420, 38), 0)?;
        push("Reset to Defaults", 460, y, 140, BUTTON + 15)?;
        push("Open Log Folder", 608, y, 124, BUTTON + 9)?;
        push("Quit Tonearm", 740, y, 120, BUTTON + 8)?;
        a.tell();
        let mut r = RECT { left: 0, top: 0, right: px(880), bottom: px(y + 52) };
        AdjustWindowRectExForDpi(&mut r, style, false, Default::default(), dpi)?;
        SetWindowPos(h, None, 0, 0, r.right - r.left, r.bottom - r.top, SWP_NOMOVE | SWP_NOZORDER)?;
        _ = ShowWindow(h, SW_SHOW);
        _ = SetForegroundWindow(h);
        Ok(())
    }
}

unsafe extern "system" fn on_settings(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let (id, code) = (w.0 & 0xFFFF, (w.0 >> 16) as u32);
    match msg {
        WM_COMMAND => {
            let c = HWND(l.0 as _);
            match ROWS.get(id.wrapping_sub(ROW)) {
                Some(r) if r.options == ON_OFF => post(MSG_SET, id - ROW, send(c, BM_GETCHECK, 0, 0)),
                Some(_) if code == CBN_SELCHANGE => post(MSG_SET, id - ROW, send(c, CB_GETCURSEL, 0, 0)),
                None if id == IDCANCEL.0 as usize => unsafe { _ = DestroyWindow(h) },
                None if id == CONNECT => unsafe {
                    let mut b = [0u16; 128];
                    let n = GetDlgItemTextW(h, CLIENT as i32, &mut b) as usize;
                    let client = String::from_utf16_lossy(&b[..n]);
                    _ = EnableWindow(c, false);
                    _ = SetDlgItemTextW(h, STATUS as i32, w!("Waiting for you to sign in, in your browser."));
                    std::thread::spawn(move || {
                        SPOTIFY.connect(&client, Duration::from_secs(300));
                        post(MSG_SPOTIFY, 0, 0);
                    });
                },
                None if id == DISCONNECT => {
                    std::thread::spawn(|| {
                        SPOTIFY.disconnect();
                        post(MSG_SPOTIFY, 0, 0);
                    });
                }
                None if id == OPEN_DASHBOARD => Native.browse(DASHBOARD),
                None if (BUTTON + 1..BUTTON + 20).contains(&id) => post(WM_COMMAND, id - BUTTON, 0),
                None if id == 7 || id >= 100 => post(WM_COMMAND, id, 0),
                _ => {}
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            SETTINGS.store(0, Relaxed);
            unsafe { _ = DeleteObject(HGDIOBJ(GetWindowLongPtrW(h, GWLP_USERDATA) as _)) };
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(h, msg, w, l) },
    }
}

// ---------------------------------------------------------------- the app

struct App {
    deck: Deck,
    screen: Screen,
    media: Option<Media>,
    off: Vec<String>,
    /// The thread that listens for clicks.
    clicks: Option<u32>,
    /// When the needle was last moved by hand, so the player's next word on it is heard at once.
    sought: Option<Instant>,
    /// The user put the room away for now.
    hidden: bool,
    /// The first time ever that it runs.
    first: bool,
    /// The run before this one ended without a goodbye.
    broke: bool,
    update: Option<String>,
}

impl App {
    fn save(&self) {
        for (r, v) in ROWS.iter().zip(self.deck.set) {
            write(KEY, &HSTRING::from(r.key), &v.to_string());
        }
        write(KEY, w!("DisplaysOff"), &self.off.join("|"));
    }

    fn notice(&self) -> Option<(String, &'static str)> {
        notice(false, self.broke, self.update.as_deref(), self.deck.track.title.is_empty())
    }

    fn tell(&self) {
        show_track(&self.deck.track.name(), self.deck.track.playing, self.notice());
    }

    /// The button next to the notice.
    fn help(&mut self) {
        if self.update.is_some() {
            Native.browse(PAGE);
        } else if self.broke {
            self.command(9);
            self.broke = false;
            self.tell();
        } else {
            // the app if it is there, else the web player, which Tonearm sees just as well
            let app = unsafe { RegGetValueW(HKEY_CLASSES_ROOT, w!("spotify"), w!("URL Protocol"), RRF_RT_ANY, None, None, None).is_ok() };
            Native.browse(if app { "spotify:" } else { "https://open.spotify.com" });
        }
    }

    /// Brings the room into view, for someone who opened Tonearm again and wants to see it.
    fn reveal(&mut self) {
        if self.hidden || self.lost() {
            self.hidden = false;
            self.rebuild();
        }
        let Some(d) = self.screen.displays.first() else {
            _ = settings(self); // it is off on every display
            return;
        };
        unsafe {
            if self.screen.windowed {
                _ = ShowWindow(d.window, SW_RESTORE);
                _ = SetForegroundWindow(d.window);
            } else if let Ok(bar) = FindWindowW(w!("Shell_TrayWnd"), None) {
                // the taskbar's own "Show the desktop", which only ever minimises
                _ = PostMessageW(Some(bar), WM_COMMAND, WPARAM(419), LPARAM(0));
            }
        }
        balloon("Tonearm is running", "Click this icon for play controls and settings.");
    }

    fn changed(&mut self) {
        self.save();
        show_values(&self.deck.set);
        self.deck.refresh(clock(), &mut self.screen);
        self.words();
    }

    fn words(&mut self) {
        self.deck.lookup().into_iter().for_each(look_up);
    }

    /// Asks the player where it is, since people jump around in tracks.
    fn sync(&mut self) {
        if let Some((p, n)) = self.media.as_ref().and_then(Media::time) {
            self.deck.seek(p, n, clock());
        }
        self.deck.tick(clock(), &mut self.screen);
    }

    fn rebuild(&mut self) {
        match Screen::new(&self.off, self.deck.set[WINDOWED] == 1, self.hidden) {
            Ok(s) => {
                self.screen = s;
                self.deck.redraw(clock(), &mut self.screen);
                self.windows_moved();
            }
            Err(e) => {
                self.screen.missing = true;
                log(&format!("no graphics: {:#x}", e.code().0));
            }
        }
        // Explorer or the display driver may still be restarting.
        if self.screen.missing {
            unsafe { SetTimer(Some(main_window()), TIMER_ROOM, 3000, None) };
        }
    }

    /// Explorer drops the room when it renews the desktop, and may cover it with a new wallpaper.
    fn mend(&mut self) {
        if !self.hidden && (self.screen.missing || self.lost()) {
            log("putting the room back");
            self.rebuild();
        } else {
            self.screen.surface();
        }
    }

    fn lost(&self) -> bool {
        unsafe { !self.screen.comp.CheckDeviceState().is_ok_and(|ok| ok.as_bool()) || self.screen.displays.iter().any(|d| !IsWindow(Some(d.window)).as_bool()) }
    }

    fn windows_moved(&mut self) {
        self.screen.surface();
        let covered = self.screen.covered();
        self.deck.cover(covered, clock(), &mut self.screen);
        self.words();
        // Watch the mouse only while the desktop itself has focus.
        let on_desktop = !self.hidden && !self.screen.windowed && unsafe { is_shell(GetForegroundWindow()) };
        match (on_desktop, self.clicks) {
            (true, None) => self.clicks = listen(),
            (false, Some(thread)) => {
                unsafe { _ = PostThreadMessageW(thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
                self.clicks = None;
            }
            _ => {}
        }
    }

    fn media_changed(&mut self) {
        let t = self.media.as_ref().and_then(|m| m.track(&self.deck.track)).unwrap_or_default();
        tray(NIM_MODIFY, &t.name());
        if self.lost() {
            self.rebuild();
        }
        let (old, id, title) = (self.deck.track.art_id, t.art_id, t.title.clone());
        self.deck.play(t, clock(), &mut self.screen);
        self.tell();
        self.words();
        let spotify = || self.media.as_ref()?.session.as_ref()?.SourceAppUserModelId().ok().filter(|i| i.to_string_lossy().contains("Spotify"));
        if id != old && id != 0 && spotify().is_some() {
            sharpen(id, title);
        }
    }

    fn act(&mut self, t: Touch) {
        let s = self.media.as_ref().and_then(|m| m.session.as_ref());
        match (t, s) {
            (Touch::Lamp, _) => {
                self.deck.set[LAMP_ON] ^= 1;
                self.changed();
            }
            (Touch::PlayPause, s) => control(s.cloned(), Command::PlayPause),
            (Touch::Next, s) => control(s.cloned(), Command::Next),
            (Touch::Seek(done), s) => {
                let s = s.cloned();
                let to = self.deck.moment(done);
                self.sought = Some(Instant::now());
                control(s, to.map_or(Command::PlayPause, Command::Seek));
            }
        }
    }

    fn click(&mut self, p: POINT) {
        let Some(d) = self.screen.displays.iter().map(Display::place).find(|r| unsafe { PtInRect(r, p).as_bool() }) else { return };
        let (k, x, y) = fit((d.right - d.left) as f64, (d.bottom - d.top) as f64);
        if let Some(t) = touch(((p.x - d.left) as f64 - x) / k, ((p.y - d.top) as f64 - y) / k) {
            self.act(t);
        }
    }

    fn command(&mut self, id: u32) {
        match id {
            1 => self.act(Touch::PlayPause),
            2 => self.act(Touch::Next),
            3 => control(self.media.as_ref().and_then(|m| m.session.clone()), Command::Previous),
            4 => self.act(Touch::Lamp),
            5 => _ = settings(self),
            6 if self.hidden => self.reveal(),
            6 => {
                self.hidden = true;
                self.rebuild();
            }
            9 => Native.browse(&tonearm::log::path().with_file_name("").to_string_lossy()),
            14 => self.reveal(),
            15 => {
                self.deck.set = load(|_| None);
                self.off.clear();
                set_at_login(false);
                self.save();
                self.rebuild();
                unsafe { _ = DestroyWindow(HWND(SETTINGS.load(Relaxed) as _)) };
                _ = settings(self);
            }
            16 => self.help(),
            7 => set_at_login(!at_login()),
            100.. => {
                if let Some((_, name)) = monitors().into_iter().nth(id as usize - 100) {
                    match self.off.iter().position(|n| *n == name) {
                        Some(i) => _ = self.off.remove(i),
                        None => self.off.push(name),
                    }
                    self.save();
                    self.rebuild();
                }
            }
            _ => {}
        }
    }
}

/// Runs with the app borrowed; a message that arrives in the middle of another one waits its turn.
fn with(msg: (u32, WPARAM, LPARAM), f: impl FnOnce(&mut App)) {
    APP.with(|a| match a.try_borrow_mut() {
        Ok(mut a) => _ = a.as_mut().map(f),
        Err(_) => post(msg.0, msg.1.0, msg.2.0),
    })
}

fn tray(what: NOTIFY_ICON_MESSAGE, tip: &str) {
    unsafe {
        let mut n = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: main_window(),
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: MSG_TRAY,
            ..Default::default()
        };
        // The icon belongs to the executable, so there is nothing to free.
        n.hIcon = LoadIconW(GetModuleHandleW(None).ok().map(Into::into), PCWSTR(1 as _)).unwrap_or_default();
        let tip = if tip.is_empty() { "Tonearm" } else { tip };
        for (d, s) in n.szTip.iter_mut().take(127).zip(tip.encode_utf16()) {
            *d = s;
        }
        _ = Shell_NotifyIconW(what, &n);
    }
}

/// A word from the tray icon.
fn balloon(title: &str, text: &str) {
    unsafe {
        let mut n = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: main_window(), uID: 1, uFlags: NIF_INFO, dwInfoFlags: NIIF_RESPECT_QUIET_TIME, ..Default::default() };
        n.szInfoTitle.iter_mut().take(63).zip(title.encode_utf16()).for_each(|(d, s)| *d = s);
        n.szInfo.iter_mut().take(255).zip(text.encode_utf16()).for_each(|(d, s)| *d = s);
        _ = Shell_NotifyIconW(NIM_MODIFY, &n);
    }
}

fn menu() {
    let Some((title, look, hidden)) = APP.with(|a| a.try_borrow().ok()?.as_ref().map(|a| (a.deck.track.name(), a.deck.look(), a.hidden))) else { return };
    unsafe {
        let Ok(m) = CreatePopupMenu() else { return };
        let add = |m: HMENU, id: usize, text: &str, on: bool| {
            let t = HSTRING::from(text.replace('&', "&&"));
            _ = AppendMenuW(m, if on { MF_CHECKED } else { MF_STRING }, id, &t);
        };
        let line = || _ = AppendMenuW(m, MF_SEPARATOR, 0, None);
        let title = if title.is_empty() { "Nothing playing" } else { &title };
        _ = AppendMenuW(m, MF_GRAYED, 0, &HSTRING::from(title.replace('&', "&&")));
        line();
        add(m, 1, if look.playing { "Pause" } else { "Play" }, false);
        add(m, 2, "Next", false);
        add(m, 3, "Previous", false);
        line();
        add(m, 4, "Lamp", look.lamp);
        add(m, 6, if hidden { "Show the room" } else { "Hide the room" }, false);
        add(m, 5, "Settings...", false);
        line();
        add(m, 8, "Quit Tonearm", false);
        let mut p = POINT::default();
        _ = GetCursorPos(&mut p);
        _ = SetForegroundWindow(main_window());
        let id = TrackPopupMenu(m, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, p.x, p.y, None, main_window(), None).0;
        _ = DestroyMenu(m);
        if id > 0 {
            post(WM_COMMAND, id as usize, 0);
        }
    }
}

unsafe extern "system" fn on_window_event(_: HWINEVENTHOOK, _: u32, _: HWND, object: i32, _: i32, _: u32, _: u32) {
    if object == OBJID_WINDOW.0 {
        post(MSG_WINDOWS, 0, 0);
    }
}

/// Listens for clicks on a thread that does nothing else. Windows drops a click, and in time the listener,
/// when the answer takes too long, and the main thread is busy when it draws or asks a player something.
fn listen() -> Option<u32> {
    let (tell, hear) = std::sync::mpsc::channel();
    std::thread::spawn(move || unsafe {
        let mut msg = MSG::default();
        _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE); // gives the thread its queue, so it can be told to stop
        let hook = SetWindowsHookExW(WH_MOUSE_LL, Some(on_mouse), None, 0).ok();
        _ = tell.send(hook.map(|_| GetCurrentThreadId()));
        if let Some(hook) = hook {
            while GetMessageW(&mut msg, None, 0, 0).0 > 0 {}
            _ = UnhookWindowsHookEx(hook);
        }
    });
    hear.recv().ok().flatten()
}

unsafe extern "system" fn on_mouse(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if code >= 0 && w.0 as u32 == WM_LBUTTONDOWN {
            let p = (*(l.0 as *const MSLLHOOKSTRUCT)).pt;
            post(MSG_CLICK, p.x as u32 as usize, p.y as isize);
        }
        CallNextHookEx(None, code, w, l)
    }
}

unsafe extern "system" fn on_message(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    static TASKBAR: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    let taskbar = *TASKBAR.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) });
    let m = (msg, w, l);
    match msg {
        WM_TIMER => {
            with(m, |a| match w.0 {
                TIMER_DECK => {
                    if a.lost() {
                        return a.rebuild();
                    }
                    a.windows_moved();
                    a.sync();
                }
                TIMER_FADE => unsafe {
                    _ = KillTimer(Some(h), TIMER_FADE);
                    _ = a.screen.settle();
                },
                TIMER_ROOM => {
                    unsafe { _ = KillTimer(Some(h), TIMER_ROOM) };
                    a.mend();
                }
                _ => {
                    unsafe { _ = KillTimer(Some(h), TIMER_MEDIA) };
                    a.media_changed();
                }
            });
            LRESULT(0)
        }
        MSG_MEDIA => {
            with(m, |a| {
                if w.0 == 1 && let Some(m) = &mut a.media {
                    m.follow();
                }
                // One track change arrives as a burst of events: answer the burst once.
                unsafe { SetTimer(Some(h), TIMER_MEDIA, 150, None) };
            });
            LRESULT(0)
        }
        MSG_TIME => {
            // only lyrics and a moved needle need to know at once, the arm finds out at its next step
            with(m, |a| if a.deck.set[LYRICS] > 0 || a.sought.is_some_and(|t| t.elapsed() < Duration::from_secs(3)) { a.sync() });
            LRESULT(0)
        }
        MSG_SPOTIFY => {
            // show how it went
            with(m, |a| {
                unsafe { _ = DestroyWindow(HWND(SETTINGS.load(Relaxed) as _)) };
                _ = settings(a);
            });
            LRESULT(0)
        }
        MSG_SHARP => {
            with(m, |a| {
                if let Some((id, art)) = SHARP.lock().unwrap().take() {
                    a.deck.sharpen(id, art, clock(), &mut a.screen);
                }
            });
            LRESULT(0)
        }
        MSG_LYRICS => {
            with(m, |a| {
                if let Some((url, text)) = ANSWER.lock().unwrap().take() {
                    a.deck.answer(&url, &text, clock(), &mut a.screen);
                }
            });
            LRESULT(0)
        }
        // a room window has gone, or there is a new wallpaper: look once Explorer has finished
        MSG_ROOM | WM_SETTINGCHANGE => {
            if msg == MSG_ROOM || w.0 as u32 == SPI_SETDESKWALLPAPER.0 {
                with(m, |a| unsafe {
                    if msg == WM_SETTINGCHANGE || a.lost() {
                        SetTimer(Some(h), TIMER_ROOM, 1000, None);
                    }
                });
            }
            LRESULT(0)
        }
        WM_ENDSESSION => {
            if w.0 != 0 {
                log("quit, Windows is closing the session");
            }
            LRESULT(0)
        }
        // back from sleep: the player may have moved on, and the graphics driver may have restarted
        WM_POWERBROADCAST => {
            if w.0 as u32 == PBT_APMRESUMEAUTOMATIC {
                unsafe {
                    SetTimer(Some(h), TIMER_ROOM, 2000, None);
                    SetTimer(Some(h), TIMER_MEDIA, 2500, None);
                }
            }
            LRESULT(1)
        }
        MSG_NEWS => {
            with(m, |a| {
                a.update = UPDATE.lock().unwrap().take();
                if let Some(v) = &a.update {
                    balloon(&format!("Tonearm {v} is available"), "Click this icon to see it. Nothing is installed by itself.");
                }
                a.tell();
            });
            LRESULT(0)
        }
        MSG_SET => {
            // any program can post here, so check
            if ROWS.get(w.0).is_some_and(|r| (0..r.options.len() as isize).contains(&l.0)) {
                with(m, |a| {
                    a.deck.set[w.0] = l.0 as u8;
                    a.changed();
                    if w.0 == WINDOWED {
                        a.hidden = false;
                        a.rebuild();
                    }
                });
            }
            LRESULT(0)
        }
        MSG_WINDOWS => {
            with(m, App::windows_moved);
            LRESULT(0)
        }
        MSG_CLICK => {
            let p = POINT { x: w.0 as u32 as i32, y: l.0 as i32 };
            if is_shell(unsafe { WindowFromPoint(p) }) {
                with(m, |a| a.click(p));
            }
            LRESULT(0)
        }
        MSG_TRAY => {
            match l.0 as u32 {
                WM_RBUTTONUP => menu(),
                WM_LBUTTONUP => post(WM_COMMAND, 5, 0),
                _ => {}
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            if w.0 == 8 {
                log("quit by the user");
                unsafe { _ = DestroyWindow(h) };
            } else {
                with(m, |a| a.command(w.0 as u32));
            }
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => {
            with(m, App::rebuild);
            LRESULT(0)
        }
        WM_DESTROY => {
            tray(NIM_DELETE, "");
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        _ if msg == taskbar => {
            tray(NIM_ADD, "");
            with(m, App::rebuild);
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(h, msg, w, l) },
    }
}

/// The newer version that was found.
static UPDATE: Mutex<Option<String>> = Mutex::new(None);

/// A room window. Explorer takes the one on the desktop along when it renews the desktop.
unsafe extern "system" fn on_room(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_NCDESTROY => post(MSG_ROOM, 0, 0),
        // the rest only happens to a room in a window of its own
        WM_CLOSE => {
            post(WM_COMMAND, 6, 0);
            return LRESULT(0);
        }
        WM_LBUTTONDOWN => {
            let mut p = POINT { x: l.0 as i16 as i32, y: (l.0 >> 16) as i16 as i32 };
            unsafe { _ = ClientToScreen(h, &mut p) };
            post(MSG_CLICK, p.x as u32 as usize, p.y as isize);
        }
        WM_SIZE => post(MSG_WINDOWS, 0, 0),
        _ => {}
    }
    unsafe { DefWindowProcW(h, m, w, l) }
}

/// Crashes outside our own code, as in a graphics driver: write down which file, then let Windows do its usual.
fn watch() {
    #[repr(C)]
    struct Record {
        code: u32,
        flags: u32,
        next: *const Record,
        address: *const u16,
    }
    #[repr(C)]
    struct Pointers {
        record: *const Record,
        context: *const u8,
    }
    windows::core::link!("kernel32.dll" "system" fn SetUnhandledExceptionFilter(f: unsafe extern "system" fn(*const Pointers) -> i32) -> *const u8);
    unsafe extern "system" fn crashed(p: *const Pointers) -> i32 {
        unsafe {
            let r = &*(*p).record;
            let (mut m, mut b) = (HMODULE::default(), [0u16; 512]);
            _ = GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, PCWSTR(r.address), &mut m);
            let n = GetModuleFileNameW(Some(m), &mut b) as usize;
            let file = String::from_utf16_lossy(&b[..n]);
            log(&format!("CRASH {:#x} in {} +{:#x}", r.code, file.rsplit('\\').next().unwrap_or_default(), (r.address as usize).wrapping_sub(m.0 as usize)));
        }
        0
    }
    tonearm::log::watch();
    unsafe { SetUnhandledExceptionFilter(crashed) };
}

fn start() -> Result<()> {
    unsafe {
        let once = CreateMutexW(None, true, w!("Local\\Tonearm"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            // already running: have it show the room
            let h = FindWindowW(w!("Tonearm"), w!("Tonearm"))?;
            let mut id = 0;
            GetWindowThreadProcessId(h, Some(&mut id));
            _ = AllowSetForegroundWindow(id);
            return PostMessageW(Some(h), WM_COMMAND, WPARAM(14), LPARAM(0));
        }
        watch();
        let broke = tonearm::log::broke();
        log(&format!("Tonearm {} starts, {} displays, Windows {}", env!("CARGO_PKG_VERSION"), monitors().len(), read_machine(w!("CurrentBuildNumber"))));
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let inst: HINSTANCE = GetModuleHandleW(None)?.into();
        for (name, f) in [(w!("Tonearm"), on_message as unsafe extern "system" fn(_, _, _, _) -> _), (w!("TonearmRoom"), on_room)] {
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(f), hInstance: inst, hIcon: LoadIconW(Some(inst), PCWSTR(1 as _)).unwrap_or_default(), hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), lpszClassName: name, ..Default::default() });
        }
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(on_settings),
            hInstance: inst,
            hIcon: LoadIconW(Some(inst), PCWSTR(1 as _)).unwrap_or_default(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hbrBackground: HBRUSH((COLOR_BTNFACE.0 + 1) as _),
            lpszClassName: w!("TonearmSettings"),
            ..Default::default()
        });
        // Loading this library is what gives the settings window today's buttons and lists.
        windows::core::link!("comctl32.dll" "system" fn InitCommonControls());
        InitCommonControls();
        let h = CreateWindowExW(Default::default(), w!("Tonearm"), w!("Tonearm"), WS_POPUP, 0, 0, 0, 0, None, None, Some(inst), None)?;
        MAIN.store(h.0 as isize, Relaxed);

        let set = load(|k| read(KEY, &HSTRING::from(k))?.parse().ok());
        let off: Vec<String> = read(KEY, w!("DisplaysOff")).unwrap_or_default().split('|').filter(|s| !s.is_empty()).map(Into::into).collect();
        let screen = Screen::new(&off, set[WINDOWED] == 1, false)?;
        let media = Media::new().inspect_err(|e| log(&format!("no media controls: {:#x}", e.code().0))).ok();
        let mut app = App { deck: Deck::new(set), screen, media, off, clicks: None, sought: None, hidden: false, first: read(KEY, w!("Scene")).is_none(), broke, update: None };
        tray(NIM_ADD, "");
        app.media_changed();
        app.windows_moved();
        if app.screen.missing {
            SetTimer(Some(h), TIMER_ROOM, 3000, None);
        }
        if at_login() {
            set_at_login(true); // the program may have moved since
        }
        if !std::env::args().any(|a| a == "--quiet") {
            _ = settings(&app);
        }
        app.save();
        if app.deck.set[UPDATES] == 1 {
            std::thread::spawn(|| {
                if let Some(v) = newer(&Native.http("GET", LATEST, None, "").1) {
                    *UPDATE.lock().unwrap() = Some(v);
                    post(MSG_NEWS, 0, 0);
                }
            });
        }
        APP.set(Some(app));
        log("running");

        // Foreground, end of a move or resize, minimise and restore: enough to know when the desktop is hidden.
        for (a, b) in [(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND), (EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZEEND), (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND)] {
            SetWinEventHook(a, b, None, Some(on_window_event), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            // gives the settings window its Tab, arrow and Esc keys
            let s = HWND(SETTINGS.load(Relaxed) as _);
            if s.is_invalid() || !IsDialogMessageW(s, &msg).as_bool() {
                DispatchMessageW(&msg);
            }
        }
        APP.set(None); // takes the room off the desktop before we go
        _ = CloseHandle(once);
        Ok(())
    }
}

pub fn run() {
    if let Err(e) = start() {
        log(&format!("could not start: {:#x}", e.code().0));
        let text = HSTRING::from(format!("Tonearm could not start.\n\n{}", e.message()));
        unsafe { MessageBoxW(None, &text, w!("Tonearm"), MB_ICONERROR) };
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_system_draws_the_words_in_the_middle() {
        tonearm::lyrics::check_letters(super::letters);
    }

    #[test]
    fn the_system_hashes_and_draws_lots() {
        tonearm::spotify::check_system(&super::Native);
    }
}
