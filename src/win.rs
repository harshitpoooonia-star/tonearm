//! Windows: a DirectComposition tree behind the desktop icons. The system compositor turns the
//! record; this process only wakes for a new track, a click, or the arm's next step.
use crate::letters;
use tonearm::{apple, deck::*, face::*, glass::*, light::Art, log::log, lyrics::{FACES, typeface}, mine::*, pages::*, photo::{AGAIN, Photo, kept}, room::*, scene::*, settings::*, spotify::*, tape::{SHEET, Tape}, tour::Tour, tube::{self, LINK}};
use std::cell::RefCell;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Mutex;
use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::Foundation::{PropertyType, PropertyValue, TypedEventHandler, Uri};
use windows::Graphics::Imaging::*;
use windows::Media::Control::*;
use windows::Storage::Streams::{DataReader, DataWriter, IRandomAccessStreamReference, InMemoryRandomAccessStream, RandomAccessStreamReference};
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
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Time::SystemTimeToFileTime;
use windows::Win32::System::Threading::{CreateMutexW, GetCurrentThreadId};
use windows::Web::Http::Filters::HttpBaseProtocolFilter;
use windows::Web::Http::Headers::HttpCredentialsHeaderValue;
use windows::Web::Http::{HttpClient, HttpMethod, HttpRequestMessage, HttpStringContent};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetFocus, IsWindowEnabled, SetFocus, VK_ESCAPE};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;
use windows_numerics::{Matrix3x2, Matrix4x4};

#[path = "win_film.rs"]
mod film;
#[path = "win_snow.rs"]
mod snow;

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
const MSG_SEEK: u32 = WM_APP + 11;
const MSG_CLOSED: u32 = WM_APP + 12;
const MSG_DRESSED: u32 = WM_APP + 13;
const MSG_PLAYER: u32 = WM_APP + 14;
/// The browser's extension or YouTube's player has something to say.
const MSG_FILM: u32 = WM_APP + 15;
const MSG_FACE: u32 = WM_APP + 16;
const MSG_PHOTO: u32 = WM_APP + 17;
const TIMER_DECK: usize = 1;
const TIMER_FADE: usize = 2;
const TIMER_MEDIA: usize = 3;
const TIMER_ROOM: usize = 4;
const TIMER_CLOCK: usize = 5;
const TIMER_COVER: usize = 6;
const TIMER_SNOW: usize = 7;
const TIMER_TYPED: usize = 8;
/// Missing from the library.
const TBM_GETPOS: u32 = WM_USER;

/// The hidden window that owns the tray icon and timers. Hooks and media events only post to it.
static MAIN: AtomicIsize = AtomicIsize::new(0);
/// The app's window while it is open.
static WINDOW: AtomicIsize = AtomicIsize::new(0);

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
    /// In the app's window, not on the desktop.
    stage: bool,
    /// Where it was put. Ask `place` instead, a window can be moved.
    area: RECT,
    target: IDCompositionTarget,
    back: IDCompositionVisual,
    arm: IDCompositionVisual,
    label: IDCompositionVisual,
    spindle: IDCompositionVisual,
    lyric: IDCompositionVisual,
    tilt: IDCompositionVisual,
    /// For a video, where the sleeve is. Above the whole room, under the controls.
    film: IDCompositionVisual,
    /// Its `fit`.
    at: (f64, f64, f64),
    /// The controls and their glass, in the app's window.
    skin: Option<Skin>,
    /// Pictures on show, oldest first: `[back, arm, lyric]`.
    shown: [Vec<IDCompositionVisual>; 3],
}

impl Display {
    fn place(&self) -> RECT {
        let (mut r, mut p) = (RECT::default(), POINT::default());
        unsafe {
            if !self.stage || GetClientRect(self.window, &mut r).is_err() || !ClientToScreen(self.window, &mut p).as_bool() {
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

/// What lies on the room in the app's window. Windows' own controls are below all of this, for the keyboard, the
/// mouse and screen readers; what they look like is drawn here.
struct Skin {
    panes: IDCompositionVisual,
    faces: IDCompositionVisual,
    write: letters::Write,
    behind: Option<Backdrop>,
    glass: Vec<([i32; 4], i32, Style, IDCompositionVisual)>,
    /// Each control as it was drawn last.
    drawn: Vec<(Item, State, IDCompositionVisual, IDCompositionSurface)>,
    /// Pictures to take away once a newer one covers them, or once they have faded out.
    gone: Vec<(IDCompositionVisual, IDCompositionVisual)>,
}

struct Screen {
    context: ID3D11DeviceContext,
    comp: IDCompositionDevice,
    turn: IDCompositionRotateTransform,
    displays: Vec<Display>,
    /// A display that should show the room could not, so try again.
    missing: bool,
    singing: bool,
    still: bool,
    /// Whose arm, label and lyrics the places below are for.
    player: usize,
    angle: f32,
    /// Degrees per second.
    speed: f32,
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
    fn new(off: &[String], set: &Values, desk: bool, window: HWND) -> Result<Self> {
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
            let mut s = Screen { context: context.ok_or(Error::from(E_FAIL))?, comp, turn, displays: vec![], missing: false, singing: false, still: !animate.as_bool(), player: 0, angle: 0.0, speed: 0.0, since: None };
            if !window.is_invalid() {
                let mut area = RECT::default();
                GetClientRect(window, &mut area)?;
                let d = s.display(window, None, area, true, set)?;
                s.displays.push(d);
            }
            s.desk(off, set, desk);
            s.comp.Commit()?;
            Ok(s)
        }
    }

    /// Puts the room on the desktop, or takes it off. The app's window stays as it is.
    fn desk(&mut self, off: &[String], set: &Values, desk: bool) {
        self.close(true);
        self.missing = false;
        // Explorer may not have a desktop yet, as when everything starts at login.
        let place = if desk { desktop() } else { Err(E_FAIL.into()) };
        for (area, _) in monitors().into_iter().filter(|m| desk && !off.contains(&m.1)) {
            match place.clone().and_then(|(host, icons)| unsafe { self.display(host, icons, area, false, set) }) {
                Ok(d) => self.displays.push(d),
                Err(e) => {
                    self.missing = true;
                    log(&format!("no room on a display: {:#x}", e.code().0));
                }
            }
        }
    }

    /// Takes the rooms down. A window has to let go of the old one before it can get another.
    fn close(&mut self, keep_stage: bool) {
        let (keep, gone) = std::mem::take(&mut self.displays).into_iter().partition(|d| keep_stage && d.stage);
        self.displays = keep;
        for d in gone {
            unsafe {
                let host = GetParent(d.window).ok();
                _ = d.target.SetRoot(None::<&IDCompositionVisual>);
                _ = DestroyWindow(d.window);
                if !d.stage {
                    _ = RedrawWindow(host, None, None, RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN);
                }
            }
        }
        unsafe { _ = self.comp.Commit() };
    }

    unsafe fn display(&self, host: HWND, icons: Option<HWND>, area: RECT, stage: bool, set: &Values) -> Result<Display> {
        unsafe {
            let mut at = POINT { x: area.left, y: area.top };
            if !stage {
                _ = ScreenToClient(host, &mut at);
            }
            let (w, h) = (area.right - area.left, area.bottom - area.top);
            let layered = if icons.is_some() { WS_EX_LAYERED } else { Default::default() };
            let ex = WS_EX_NOREDIRECTIONBITMAP | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | layered;
            let ex = if stage { WS_EX_NOREDIRECTIONBITMAP } else { ex };
            let window = CreateWindowExW(ex, w!("TonearmRoom"), None, WS_CHILD, at.x, at.y, w, h, Some(host), None, None, None)?;
            if let Some(icons) = icons {
                SetLayeredWindowAttributes(window, COLORREF(0), 255, LWA_ALPHA)?;
                SetWindowPos(window, Some(icons), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE)?;
            }
            _ = ShowWindow(window, SW_SHOWNOACTIVATE);

            let c = &self.comp;
            // in the app's window it covers the controls
            let target = c.CreateTargetForHwnd(if stage { host } else { window }, stage)?;
            let root = c.CreateVisual()?;
            let at = fit(w as f64, h as f64, if stage { &WHOLE } else { set });
            let (k, x, y) = at;
            root.SetTransform2(&Matrix3x2 { m11: k as f32, m12: 0.0, m21: 0.0, m22: k as f32, m31: x as f32, m32: y as f32 })?;
            root.SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR)?;
            root.SetBorderMode(DCOMPOSITION_BORDER_MODE_SOFT)?;
            let (back, lyric, arm, tilt, label, spindle) = (c.CreateVisual()?, c.CreateVisual()?, c.CreateVisual()?, c.CreateVisual()?, c.CreateVisual()?, c.CreateVisual()?);
            label.SetTransform(&self.turn)?;
            tilt.AddVisual(&label, true, None)?;
            for v in [&back, &lyric, &tilt, &spindle, &arm] {
                // "above no one in particular" means last, so this is back to front
                root.AddVisual(v, false, None)?;
            }
            let (top, film) = (c.CreateVisual()?, c.CreateVisual()?);
            top.AddVisual(&root, false, None)?;
            top.AddVisual(&film, false, None)?;
            target.SetRoot(&top)?;
            let skin = if stage {
                let (panes, faces) = (c.CreateVisual()?, c.CreateVisual()?);
                for v in [&panes, &faces] {
                    top.AddVisual(v, false, None)?;
                }
                Some(Skin { panes, faces, write: letters::Write::new()?, behind: None, glass: vec![], drawn: vec![], gone: vec![] })
            } else {
                None
            };
            let d = Display { window, stage, area, target, back, arm, label, spindle, lyric, tilt, film, at, skin, shown: Default::default() };
            self.arrange(&d)?;
            Ok(d)
        }
    }

    /// Puts arm, label, spindle and lyrics where this record player has them.
    unsafe fn arrange(&self, d: &Display) -> Result<()> {
        let p = &MACHINES[self.player];
        unsafe {
            d.arm.SetOffsetX2(p.crop[0] as f32)?;
            d.arm.SetOffsetY2(p.crop[1] as f32)?;
            d.spindle.SetOffsetX2(p.spindle[0] as f32)?;
            d.spindle.SetOffsetY2(p.spindle[1] as f32)?;
            d.tilt.SetEffect(&self.lay(&p.label, (LABEL_SIZE, LABEL_SIZE))?)?;
            d.lyric.SetEffect(&self.lay(&wall(p, (d.area.right - d.area.left) as f64, d.at), LYRIC_SIZE)?)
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
            self.draw(&s, p)?;
            Ok(s)
        }
    }

    /// A picture of the same size as the surface.
    fn draw(&self, s: &IDCompositionSurface, p: &Picture) -> Result<()> {
        unsafe {
            let mut o = POINT::default();
            let t: ID3D11Texture2D = s.BeginDraw(None, &mut o)?;
            let (x, y) = (o.x as u32, o.y as u32);
            let area = D3D11_BOX { left: x, top: y, front: 0, right: x + p.w as u32, bottom: y + p.h as u32, back: 1 };
            self.context.UpdateSubresource(&t, 0, Some(&area), p.bgra.as_ptr() as _, p.w as u32 * 4, 0);
            s.EndDraw()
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
        unsafe {
            for (from, old) in self.displays.iter_mut().filter_map(|d| d.skin.as_mut()).flat_map(|s| s.gone.drain(..)) {
                from.RemoveVisual(&old)?;
            }
            self.comp.Commit()
        }
    }

    /// Brings the controls and their glass in line with what the window shows.
    fn dress(&mut self) {
        let Some(n) = self.displays.iter().position(|d| d.skin.is_some()) else { return };
        let mut skin = self.displays[n].skin.take().unwrap();
        // a failed call means the graphics device went away; `lost` notices
        _ = unsafe { self.try_dress(&mut skin) };
        self.displays[n].skin = Some(skin);
        unsafe { _ = self.comp.Commit() };
    }

    /// A picture at a place of the window in pixels. It fades in unless the user wants no motion.
    unsafe fn put(&self, on: &IDCompositionVisual, s: &IDCompositionSurface, x: i32, y: i32, seconds: f32) -> Result<IDCompositionVisual> {
        unsafe {
            let v = self.comp.CreateVisual()?;
            v.SetContent(s)?;
            v.SetOffsetX2(x as f32)?;
            v.SetOffsetY2(y as f32)?;
            if seconds > 0.0 && !self.still {
                v.SetEffect(&self.fade(0.0, 1.0, seconds)?)?;
            }
            on.AddVisual(&v, false, None)?;
            Ok(v)
        }
    }

    /// Fades a picture out, or takes it away at once if the user wants no motion.
    unsafe fn drop_out(&self, on: &IDCompositionVisual, v: IDCompositionVisual, seconds: f32, gone: &mut Vec<(IDCompositionVisual, IDCompositionVisual)>) -> Result<()> {
        unsafe {
            if self.still {
                return on.RemoveVisual(&v);
            }
            v.SetEffect(&self.fade(1.0, 0.0, seconds)?)?;
        }
        gone.push((on.clone(), v));
        Ok(())
    }

    unsafe fn try_dress(&self, skin: &mut Skin) -> Result<()> {
        const QUICK: f32 = 0.18;
        let Some((items, states, k, wish)) = SHOWN.with(|s| s.try_borrow().ok().map(|s| (s.items.clone(), s.states.clone(), s.k, s.wish))) else { return Ok(()) };
        let px = |v: f64| (v * k).round() as i32;
        let panes = panes(&items);
        unsafe {
            let before = skin.gone.len();
            for (at, r, style, v) in std::mem::take(&mut skin.glass) {
                if panes.iter().any(|p| (p.1, p.2, p.3) == (at, r, style)) {
                    skin.glass.push((at, r, style, v));
                } else {
                    self.drop_out(&skin.panes, v, QUICK, &mut skin.gone)?;
                }
            }
            if let Some(behind) = &skin.behind {
                for (_, at, r, style) in &panes {
                    if !skin.glass.iter().any(|g| (g.0, g.1, g.2) == (*at, *r, *style)) {
                        let v = self.put(&skin.panes, &self.upload(&pane(behind, *at, *r, k, *style, wish))?, px((at[0] - MARGIN) as f64), px((at[1] - MARGIN) as f64), QUICK)?;
                        skin.glass.push((*at, *r, *style, v));
                    }
                }
            }
            let same = |a: &Item, b: &Item| (a.id, a.kind, a.at) == (b.id, b.kind, b.at);
            for (item, state, v, s) in std::mem::take(&mut skin.drawn) {
                if items.iter().any(|i| same(i, &item)) {
                    skin.drawn.push((item, state, v, s));
                } else {
                    self.drop_out(&skin.faces, v, QUICK, &mut skin.gone)?;
                }
            }
            for (n, item) in items.iter().enumerate() {
                let state = states.get(n).copied().unwrap_or_default();
                let old = skin.drawn.iter().position(|d| same(&d.0, item));
                let typed = matches!(item.kind, Kind::Edit | Kind::Note);
                if !typed && old.is_some_and(|o| skin.drawn[o].0 == *item && skin.drawn[o].1 == state) {
                    continue;
                }
                let picture = SHOWN.with(|s| face(item, state, &skin.write, &s.try_borrow().ok()?.cards, k, wish, panes.iter().any(|p| p.0 == n)));
                let Some(mut picture) = picture else { continue };
                if typed {
                    write_in(&mut picture, item, &skin.write, k, wish);
                }
                match old {
                    Some(o) => {
                        let d = &mut skin.drawn[o];
                        self.draw(&d.3, &picture)?; // the clock does this every second, so no new surface
                        (d.0, d.1) = (item.clone(), state);
                    }
                    None => {
                        let pad = px(PAD as f64);
                        let s = self.upload(&picture)?;
                        let v = self.put(&skin.faces, &s, px(item.at[0] as f64) - pad, px(item.at[1] as f64) - pad, QUICK)?;
                        if item.kind == Kind::Group {
                            // below the rows that lie on it
                            skin.faces.RemoveVisual(&v)?;
                            skin.faces.AddVisual(&v, true, None)?;
                        }
                        skin.drawn.push((item.clone(), state, v, s));
                    }
                }
            }
            // not on every tick of the clock, which would put the timer off for good
            if skin.gone.len() > before {
                SetTimer(Some(main_window()), TIMER_FADE, 1000, None);
            }
        }
        Ok(())
    }

    /// New light in the room, so the glass over it looks different, too.
    unsafe fn relight(&self, skin: &mut Skin, back: &Picture) -> Result<()> {
        let first = skin.behind.replace(Backdrop::new(back)).is_none();
        let (k, wish) = SHOWN.with_borrow(|s| (s.k, s.wish));
        let px = |v: i32| (v as f64 * k).round() as i32;
        for g in &mut skin.glass {
            let at = g.0;
            let p = pane(skin.behind.as_ref().unwrap(), at, g.1, k, g.2, wish);
            let new = unsafe { self.put(&skin.panes, &self.upload(&p)?, px(at[0] - MARGIN), px(at[1] - MARGIN), if first { 0.0 } else { 0.8 })? };
            // its shadow is see-through, so old ones left below would add up
            unsafe { self.drop_out(&skin.panes, std::mem::replace(&mut g.3, new), 0.8, &mut skin.gone)? };
        }
        Ok(())
    }

    fn try_room(&mut self, r: &Room) -> Result<()> {
        let other = r.player != self.player;
        if other {
            self.player = r.player;
            self.prune(1, 0)?;
            self.prune(2, 0)?;
            self.singing = false;
            self.displays.iter().try_for_each(|d| unsafe { self.arrange(d) })?;
        }
        self.show(0, &r.back, if other { 0.3 } else { 0.8 })?;
        let (label, spindle) = (self.upload(&r.label)?, self.upload(&r.spindle)?);
        for d in &self.displays {
            unsafe {
                d.label.SetContent(&label)?;
                d.spindle.SetContent(&spindle)?;
            }
        }
        if let Some(n) = self.displays.iter().position(|d| d.skin.is_some()) {
            let mut skin = self.displays[n].skin.take().unwrap();
            let lit = unsafe { self.relight(&mut skin, &r.back).and_then(|_| self.try_dress(&mut skin)) };
            self.displays[n].skin = Some(skin);
            lit?;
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

    fn try_spin(&mut self, turn: Option<f32>) -> Result<()> {
        if let Some(t) = self.since.take() {
            self.angle = (self.angle + t.elapsed().as_secs_f32() * self.speed) % 360.0;
        }
        unsafe {
            if let Some(turn) = turn.filter(|_| !self.still) {
                self.speed = 360.0 / turn;
                let a = self.comp.CreateAnimation()?;
                a.AddCubic(0.0, self.angle, self.speed, 0.0, 0.0)?;
                a.AddRepeat(turn as f64, turn as f64)?;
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
        for d in self.displays.iter().filter(|d| !d.stage) {
            unsafe {
                let Ok(icons) = GetParent(d.window).and_then(|p| FindWindowExW(Some(p), None, w!("SHELLDLL_DefView"), None)) else { continue };
                let above = GetWindow(d.window, GW_HWNDPREV).map(class_of).unwrap_or_default();
                if above != "SHELLDLL_DefView" && above != "TonearmRoom" {
                    _ = SetWindowPos(d.window, Some(icons), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                }
            }
        }
    }

    /// The displays that somebody can see: not the window when it is closed or minimised, and no desktop that a
    /// maximised or full-screen window hides.
    fn seen(&self) -> Vec<usize> {
        /// Places not hidden yet, and which display each one is. `None` once nothing else can hide it.
        type Left = Vec<(RECT, usize, Option<bool>)>;
        unsafe extern "system" fn each(w: HWND, out: LPARAM) -> BOOL {
            unsafe {
                let left = &mut *(out.0 as *mut Left);
                if w == app_window() {
                    left.iter_mut().filter(|a| a.2 == Some(true)).for_each(|a| a.2 = None); // what lies below our own window doesn't hide it
                }
                let ex = GetWindowLongW(w, GWL_EXSTYLE) as u32;
                let glass = WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0 | WS_EX_NOREDIRECTIONBITMAP.0;
                let mut r = RECT::default();
                if IsWindowVisible(w).as_bool() && !IsIconic(w).as_bool() && !is_shell(w) && !cloaked(w) && GetWindowRect(w, &mut r).is_ok() {
                    let zoomed = IsZoomed(w).as_bool();
                    left.retain(|(a, _, open)| {
                        let mid = POINT { x: (a.left + a.right) / 2, y: (a.top + a.bottom) / 2 };
                        let inside = r.left <= mid.x && mid.x < r.right && r.top <= mid.y && mid.y < r.bottom;
                        let full = r.left <= a.left && r.top <= a.top && r.right >= a.right && r.bottom >= a.bottom;
                        open.is_none() || !(inside && zoomed && ex & WS_EX_TRANSPARENT.0 == 0 || full && ex & glass == 0)
                    });
                }
                left.iter().any(|a| a.2.is_some()).into()
            }
        }
        let away = |d: &Display| unsafe { d.stage && (!IsWindowVisible(app_window()).as_bool() || IsIconic(app_window()).as_bool()) };
        let mut left: Left = self.displays.iter().enumerate().filter(|d| !away(d.1)).map(|(n, d)| (d.place(), n, Some(d.stage))).collect();
        unsafe { _ = EnumWindows(Some(each), LPARAM(&raw mut left as _)) };
        left.into_iter().map(|a| a.1).collect()
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        self.close(false);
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
    fn letters(&mut self, line: &str, next: &str, size: f64, style: u8) -> Vec<u8> {
        letters(line, next, size, style).unwrap_or_else(|| vec![0; LYRIC_SIZE.0 * LYRIC_SIZE.1])
    }
    fn lyric(&mut self, p: Option<&Picture>) {
        _ = self.try_lyric(p);
    }
    fn spin(&mut self, turn: Option<f32>) {
        _ = self.try_spin(turn);
    }
    fn wake(&mut self, after: Option<Duration>) {
        unsafe {
            match after {
                Some(t) => _ = SetTimer(Some(main_window()), TIMER_DECK, t.as_millis() as u32, None),
                None => _ = KillTimer(Some(main_window()), TIMER_DECK),
            }
        }
    }
    fn player(&mut self, play: bool) {
        post(MSG_PLAYER, play as usize, 0);
    }
    fn local(&self) -> u64 {
        let mut t = FILETIME::default();
        unsafe { _ = SystemTimeToFileTime(&GetLocalTime(), &mut t) };
        (((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) / 10_000_000).saturating_sub(11_644_473_600)
    }
}

fn letters(line: &str, next: &str, size: f64, style: u8) -> Option<Vec<u8>> {
    let (w, h) = (LYRIC_SIZE.0 as i32, LYRIC_SIZE.1 as i32);
    static OURS: std::sync::Once = std::sync::Once::new();
    OURS.call_once(|| FACES.iter().for_each(|f| {
        // Windows takes only fonts that carry a unique name and a version, too
        let mut n = 0;
        if unsafe { AddFontMemResourceEx(f.1.as_ptr() as _, f.1.len() as u32, None, &mut n) }.is_invalid() || n == 0 {
            log(&format!("Windows doesn't take the typeface {}", f.0));
        }
    }));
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
                let face = typeface(style, text);
                let (weight, name) = face.map_or((600, HSTRING::from("Segoe UI")), |f| (400, HSTRING::from(f)));
                let how = if text.chars().find(|c| c.is_alphabetic()).is_some_and(|c| matches!(c, '\u{590}'..='\u{8FF}')) { how | DT_RTLREADING } else { how };
                let font = CreateFontW(-(size as i32), 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, &name);
                let mut text: Vec<u16> = text.encode_utf16().collect();
                let mut r = RECT { right: w, ..Default::default() };
                SelectObject(dc, font.into());
                DrawTextW(dc, &mut text, &mut r, how | DT_CALCRECT);
                (text, font, grey, r.bottom, how)
            })
            .collect();
        let mut y = (h - parts.iter().map(|p| p.3 + 14).sum::<i32>() + 14).max(0) / 2;
        for (text, font, grey, tall, how) in &mut parts {
            SelectObject(dc, (*font).into());
            SetTextColor(dc, COLORREF(*grey));
            DrawTextW(dc, text, &mut RECT { left: 0, top: y, right: w, bottom: h }, *how);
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
    matches!(class_of(w).as_str(), "Progman" | "WorkerW" | "SHELLDLL_DefView" | "SysListView32" | "TonearmRoom") || is_their_desktop(w)
}

/// True for the desktop of a program that stands in for Explorer. RustyFiles, for one, has its own window for the icons,
/// see-through, over the one that Explorer would have. Its folders, Dock and menus are windows like any other.
fn is_their_desktop(w: HWND) -> bool {
    let of = |w: HWND| {
        let mut id = 0;
        unsafe { GetWindowThreadProcessId(w, Some(&mut id)) };
        id
    };
    let (mut r, mut m) = (RECT::default(), MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() });
    unsafe {
        GetWindowLongW(w, GWL_EXSTYLE) as u32 & (WS_EX_TOOLWINDOW.0 | WS_EX_TOPMOST.0) == WS_EX_TOOLWINDOW.0
            && FindWindowW(w!("Progman"), None).is_ok_and(|p| of(p) == of(w))
            && GetWindowRect(w, &mut r).is_ok()
            && GetMonitorInfoW(MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST), &mut m).as_bool()
            // RustyFiles leaves the last row free, or Windows would take it for a game
            && r.right - r.left >= m.rcMonitor.right - m.rcMonitor.left
            && r.bottom - r.top + 1 >= m.rcMonitor.bottom - m.rcMonitor.top
    }
}

/// True on an icon of the desktop, whose clicks are its own.
fn on_icon(p: POINT) -> bool {
    let (mut thing, mut part) = (None, Default::default());
    let role = unsafe { AccessibleObjectFromPoint(p, &mut thing, &mut part).ok().and(thing).and_then(|t| t.get_accRole(&part).ok()) };
    role.and_then(|r| i32::try_from(&r).ok()) == Some(ROLE_SYSTEM_LISTITEM as i32)
}

/// True while the window in front fills its whole display, as games and films do.
fn full_screen() -> bool {
    let (mut r, mut m) = (RECT::default(), MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() });
    unsafe {
        let w = GetForegroundWindow();
        let known = GetWindowRect(w, &mut r).is_ok() && GetMonitorInfoW(MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST), &mut m).as_bool();
        let a = m.rcMonitor;
        known && !is_shell(w) && !IsZoomed(w).as_bool() && r.left <= a.left && r.top <= a.top && r.right >= a.right && r.bottom >= a.bottom
    }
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

    /// Position and length. Some players never say where they are; those have no position, and the deck counts by itself.
    fn time(&self) -> Option<(Option<Duration>, Duration)> {
        let s = self.session.as_ref()?;
        let t = s.GetTimelineProperties().ok()?;
        // The position is from when the player last reported it, which can be long ago.
        let reported = t.LastUpdatedTime().ok()?.universal_time;
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos() as i64 / 100 + 116_444_736_000_000_000;
        let (position, length) = timeline(t.Position().ok()?.duration, t.EndTime().ok()?.duration, reported, now, self.playing());
        Some(((reported > 0).then_some(position), length))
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
        let same = (&title, &artist) == (&old.title, &old.artist);
        let (position, length) = self.time().unwrap_or_default();
        let position = position.unwrap_or(if same { old.position } else { Duration::ZERO });
        // Players often announce the title first and the picture a moment later: keep the old sleeve until then.
        let (art, art_id) = if art.is_none() && same { (old.art.clone(), old.art_id) } else { (art, art_id) };
        Some(Track { title, artist, album, words: String::new(), art_id, art, playing: self.playing(), position, length, wear: None })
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

/// A photo for the wall that the user has just chosen.
static PHOTOS: Mutex<Option<Photo>> = Mutex::new(None);

/// One question at a time.
static ASKING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Does this on a plain thread and waits for it. Pictures are read and written by services whose answers never
/// reach a thread that shows a dialog, while it waits.
fn elsewhere<T: Send>(f: impl FnOnce() -> Result<T> + Send) -> Result<T> {
    std::thread::scope(|s| s.spawn(f).join()).unwrap_or(Err(E_FAIL.into()))
}

/// Asks for a picture. On a thread of its own, since the question stays open for as long as the user likes.
fn ask_for_photo() {
    if ASKING.swap(true, Relaxed) {
        return;
    }
    let owner = app_window().0 as isize;
    std::thread::spawn(move || {
        let ask = || -> Result<Photo> {
            unsafe {
                CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
                let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
                d.SetTitle(w!("Choose a photo for the wall"))?;
                d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: w!("Pictures"), pszSpec: w!("*.jpg;*.jpeg;*.png;*.heic;*.webp;*.bmp;*.gif;*.tif;*.tiff") }])?;
                d.Show(Some(HWND(owner as _)))?;
                let name = d.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
                let path = name.to_string();
                CoTaskMemFree(Some(name.0 as _));
                let file = std::fs::read(path?).map_err(|_| Error::from(E_FAIL))?;
                elsewhere(|| photo(&file))
            }
        };
        match ask() {
            Ok(p) => {
                *PHOTOS.lock().unwrap() = Some(p);
                post(MSG_PHOTO, 0, 0);
            }
            Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => {}
            Err(e) => {
                log(&format!("the photo can't be opened: {:#x}", e.code().0));
                unsafe { MessageBoxW(Some(HWND(owner as _)), w!("Tonearm can't open this picture. Try another one, or save it as a JPEG first."), w!("Tonearm"), MB_ICONINFORMATION) };
            }
        }
        ASKING.store(false, Relaxed);
    });
}

/// Asks where the picture of a mixtape should go, and paints it there.
fn save_tape(tape: Tape, design: u8) {
    if ASKING.swap(true, Relaxed) {
        return;
    }
    let owner = app_window().0 as isize;
    std::thread::spawn(move || {
        let save = || -> Result<()> {
            unsafe {
                CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
                let d: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?;
                d.SetTitle(w!("Save the mixtape as a picture"))?;
                d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: w!("JPEG picture"), pszSpec: w!("*.jpg") }])?;
                d.SetDefaultExtension(w!("jpg"))?;
                d.SetFileName(&HSTRING::from(tape.file()))?;
                d.Show(Some(HWND(owner as _)))?;
                let name = d.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
                let path = name.to_string();
                CoTaskMemFree(Some(name.0 as _));
                let rgb = tape.sheet(design, &mut |t, size, style| letters(t, "", size, style).unwrap_or_else(|| vec![0; LYRIC_SIZE.0 * LYRIC_SIZE.1]));
                std::fs::write(path?, elsewhere(|| jpeg(&rgb, SHEET))?).map_err(|_| E_FAIL.into())
            }
        };
        match save() {
            Err(e) if e.code() != ERROR_CANCELLED.to_hresult() => {
                log(&format!("the mixtape can't be saved as a picture: {:#x}", e.code().0));
                unsafe { MessageBoxW(Some(HWND(owner as _)), w!("Tonearm can't save the picture there. Try another folder."), w!("Tonearm"), MB_ICONINFORMATION) };
            }
            _ => {}
        }
        ASKING.store(false, Relaxed);
    });
}

fn jpeg(rgb: &[u8], w: usize) -> Result<Vec<u8>> {
    let stream = InMemoryRandomAccessStream::new()?;
    let how = BitmapPropertySet::new()?;
    how.Insert(h!("ImageQuality"), &BitmapTypedValue::Create(&PropertyValue::CreateSingle(0.93)?, PropertyType::Single)?)?;
    let e = BitmapEncoder::CreateWithEncodingOptionsAsync(BitmapEncoder::JpegEncoderId()?, &stream, &how)?.join()?;
    let rgba: Vec<u8> = rgb.as_chunks::<3>().0.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect();
    e.SetPixelData(BitmapPixelFormat::Rgba8, BitmapAlphaMode::Ignore, w as u32, (rgb.len() / w / 3) as u32, 96.0, 96.0, &rgba)?;
    e.FlushAsync()?.join()?;
    let mut out = vec![0; stream.Size()? as usize];
    let r = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    r.LoadAsync(out.len() as u32)?.join()?;
    r.ReadBytes(&mut out)?;
    Ok(out)
}

/// Reads a picture file, the right way up.
fn photo(file: &[u8]) -> Result<Photo> {
    let stream = InMemoryRandomAccessStream::new()?;
    let writer = DataWriter::CreateDataWriter(&stream)?;
    writer.WriteBytes(file)?;
    writer.StoreAsync()?.join()?;
    stream.Seek(0)?;
    let d = BitmapDecoder::CreateAsync(&stream)?.join()?;
    let (w, h) = kept(d.PixelWidth()? as f64, d.PixelHeight()? as f64);
    let t = BitmapTransform::new()?;
    t.SetScaledWidth(w as u32)?;
    t.SetScaledHeight(h as u32)?;
    t.SetInterpolationMode(BitmapInterpolationMode::Fant)?;
    let px = d
        .GetPixelDataTransformedAsync(BitmapPixelFormat::Rgba8, BitmapAlphaMode::Ignore, &t, ExifOrientationMode::RespectExifOrientation, ColorManagementMode::ColorManageToSRgb)?
        .join()?
        .DetachPixelData()?;
    // a camera held upright writes its picture lying down
    let (w, h) = if d.OrientedPixelWidth()? == d.PixelWidth()? { (w, h) } else { (h, w) };
    if px.len() != w * h * 4 {
        return Err(E_FAIL.into());
    }
    Ok(Photo { w, h, rgb: px.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect() })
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
        let mut text = get();
        for wait in AGAIN {
            // 0x8019: the service did answer, it only has nothing
            if text.as_ref().map_or_else(|e| e.code().0 as u32 >> 16 == 0x8019, |_| true) {
                break;
            }
            std::thread::sleep(Duration::from_secs(wait));
            text = get();
        }
        let text = text.map(|t| t.to_string_lossy()).unwrap_or_default();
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
                Command::Play => s.TryPlayAsync()?.join(),
                Command::Pause => s.TryPauseAsync()?.join(),
                Command::Next => s.TrySkipNextAsync()?.join(),
                Command::Previous => s.TrySkipPreviousAsync()?.join(),
                Command::Seek(t) => s.TryChangePlaybackPositionAsync((t.as_nanos() / 100) as i64)?.join(),
            }
        };
        let done = s.as_ref().is_some_and(|s| try_here(s).unwrap_or(false));
        // Another player that refuses must not make Spotify jump instead.
        let spotify = s.as_ref().is_none_or(|s| s.SourceAppUserModelId().is_ok_and(|i| i.to_string_lossy().contains("Spotify")));
        if !done {
            log(if s.is_some() { "the player on this computer did not do what it was asked" } else { "no player on this computer to ask" });
        }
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
        Ok(p) if on => write(RUN, w!("Tonearm"), &format!("\"{}\"", p.display())),
        _ => unsafe { _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, w!("Tonearm")) },
    }
}

// ---------------------------------------------------------------- the window

/// Added to a command to make a control's id, because Windows keeps 1 and 2 for Enter and Esc.
const CONTROL: usize = 3000;
/// SS_NOPREFIX: the words as they are.
const SS_NOPREFIX: u32 = 0x80;

/// What the window shows now. Never borrowed while Windows is asked to do something.
#[derive(Default)]
struct Shown {
    items: Vec<Item>,
    /// What the mouse and the keyboard do to each of them.
    states: Vec<State>,
    /// Screen pixels to a point of the layout.
    k: f64,
    /// For what people type.
    font: HFONT,
    wish: Wish,
    paper: HBRUSH,
    cards: Vec<Picture>,
    /// The needle is being moved, so the clock must not move it back.
    dragging: bool,
    /// The window that shows what a symbol means.
    tip: HWND,
}

/// Our colours, or the user's own when they need high contrast.
fn wish() -> Wish {
    unsafe {
        let mut h = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
        _ = SystemParametersInfoW(SPI_GETHIGHCONTRAST, h.cbSize, Some(&raw mut h as _), Default::default());
        if h.dwFlags.contains(HCF_HIGHCONTRASTON) {
            let sys = |i| swap(GetSysColor(i));
            return Wish { solid: true, edges: true, panel: sys(COLOR_WINDOW), ink: sys(COLOR_WINDOWTEXT), faint: sys(COLOR_WINDOWTEXT), gold: sys(COLOR_HIGHLIGHT), on_gold: sys(COLOR_HIGHLIGHTTEXT) };
        }
        // Settings, Personalisation, Colours, Transparency effects
        let (mut on, mut n) = (1u32, 4u32);
        _ = RegGetValueW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"), w!("EnableTransparency"), RRF_RT_REG_DWORD, None, Some(&raw mut on as _), Some(&mut n));
        Wish::new(on == 0, false)
    }
}

thread_local!(static SHOWN: RefCell<Shown> = RefCell::default());

/// 0xRRGGBB to Windows' 0xBBGGRR and back.
fn swap(c: u32) -> u32 {
    c.swap_bytes() >> 8
}

fn app_window() -> HWND {
    HWND(WINDOW.load(Relaxed) as _)
}

fn send(h: HWND, msg: u32, w: usize, l: isize) -> isize {
    unsafe { SendMessageW(h, msg, Some(WPARAM(w)), Some(LPARAM(l))).0 }
}

fn control_of(id: usize) -> Option<HWND> {
    unsafe { GetDlgItem(Some(app_window()), (CONTROL + id) as i32).ok() }
}

/// The item that a control was made for. Controls keep its number.
fn item_of(h: HWND) -> Option<Item> {
    let i = unsafe { GetWindowLongPtrW(h, GWLP_USERDATA) } as usize;
    SHOWN.with(|s| s.try_borrow().ok()?.items.get(i.checked_sub(1)?).cloned())
}

/// Sets up the window for the display it is on: its size, letters and colours.
fn dress(h: HWND, at: Option<POINT>) -> Result<()> {
    unsafe {
        let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        _ = GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut m);
        let work = m.rcWork;
        // smaller on a display it would not fit
        let fits = ((work.right - work.left) as f64 / SIZE.0 as f64).min((work.bottom - work.top) as f64 / SIZE.1 as f64);
        let k = (GetDpiForWindow(h) as f64 / 96.0).min(fits.max(0.5));
        let (w, tall) = ((SIZE.0 as f64 * k) as i32, (SIZE.1 as f64 * k) as i32);
        let at = at.unwrap_or(POINT { x: (work.left + work.right - w) / 2, y: (work.top + work.bottom - tall) / 2 });
        let wish = wish();
        let new = Shown {
            k,
            font: CreateFontW(-(13.0 * k).round() as i32, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, w!("Inter")),
            wish,
            paper: CreateSolidBrush(COLORREF(if wish.edges { swap(wish.panel) } else { 0 })),
            cards: CARDS.iter().map(|c| decode_picture(c)).collect(),
            ..Default::default()
        };
        bare(h);
        undress(SHOWN.replace(new));
        windows::core::link!("dwmapi.dll" "system" fn DwmSetWindowAttribute(w: HWND, a: u32, v: *const u32, n: u32) -> HRESULT);
        windows::core::link!("dwmapi.dll" "system" fn DwmExtendFrameIntoClientArea(w: HWND, m: *const MARGINS) -> HRESULT);
        _ = DwmSetWindowAttribute(h, 20, &1, 4); // dark
        _ = DwmSetWindowAttribute(h, 33, &2, 4); // round corners, where Windows has them
        _ = DwmExtendFrameIntoClientArea(h, &MARGINS { cyBottomHeight: 1, ..Default::default() }); // keeps the shadow
        SetWindowPos(h, None, at.x, at.y, w, tall, SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED)
    }
}

fn undress(old: Shown) {
    unsafe {
        _ = DeleteObject(old.font.into());
        _ = DeleteObject(old.paper.into());
        _ = DestroyWindow(old.tip);
    }
}

/// Takes all controls off the window, but not the room.
fn bare(h: HWND) {
    unsafe {
        let mut next = GetWindow(h, GW_CHILD).ok();
        while let Some(c) = next {
            next = GetWindow(c, GW_HWNDNEXT).ok();
            if class_of(c) != "TonearmRoom" {
                _ = DestroyWindow(c);
            }
        }
    }
}

/// Brings the window in line with what there is to show.
fn show_items(items: Vec<Item>) {
    let h = app_window();
    if h.is_invalid() {
        return;
    }
    let same = SHOWN.with_borrow_mut(|s| {
        let same = same_places(&s.items, &items);
        s.items.clone_from(&items);
        if !same {
            s.states = vec![State::default(); items.len()];
        }
        same
    });
    unsafe {
        if !same {
            let focus = GetDlgCtrlID(GetFocus());
            _ = SendMessageW(h, WM_SETREDRAW, Some(WPARAM(0)), None);
            bare(h);
            tips(h);
            for (i, item) in items.iter().enumerate() {
                if let Err(e) = make(h, i, item) {
                    log(&format!("no control: {:#x}", e.code().0));
                }
            }
            // the same button if it is still there, so Enter goes on and on
            let main = main_item(&items).and_then(control_of);
            // the room gets the clicks that nothing else wants
            if let Ok(room) = FindWindowExW(Some(h), None, w!("TonearmRoom"), None) {
                _ = SetWindowPos(room, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
            if let Some(c) = GetDlgItem(Some(h), focus).ok().filter(|_| focus > 0).or(main) {
                _ = SetFocus(Some(c));
            }
            _ = SendMessageW(h, WM_SETREDRAW, Some(WPARAM(1)), None);
            _ = RedrawWindow(Some(h), None, None, RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN);
        }
        let mut next = GetWindow(h, GW_CHILD).ok();
        while let Some(c) = next {
            next = GetWindow(c, GW_HWNDNEXT).ok();
            if let Some(i) = item_of(c) {
                fill(c, &i);
            }
        }
    }
}

/// What Enter does where no button has the keyboard.
fn main_item(items: &[Item]) -> Option<usize> {
    items.iter().find(|i| i.kind == Kind::Primary).or(items.iter().find(|i| i.id == PLAY)).map(|i| i.id)
}

/// The window for the words that explain a symbol.
unsafe fn tips(h: HWND) {
    windows::core::link!("uxtheme.dll" "system" fn SetWindowTheme(w: HWND, a: PCWSTR, b: PCWSTR) -> HRESULT);
    unsafe {
        let new = CreateWindowExW(WS_EX_TOPMOST, w!("tooltips_class32"), None, WS_POPUP | WINDOW_STYLE(TTS_NOPREFIX | TTS_ALWAYSTIP), 0, 0, 0, 0, Some(h), None, None, None).unwrap_or_default();
        _ = SetWindowTheme(new, w!("DarkMode_Explorer"), PCWSTR::null());
        _ = DestroyWindow(SHOWN.with_borrow_mut(|s| std::mem::replace(&mut s.tip, new)));
    }
}

unsafe fn tip(h: HWND, c: HWND, text: &str, msg: u32) {
    let mut text: Vec<u16> = text.encode_utf16().chain([0]).collect();
    let t = TTTOOLINFOW { cbSize: size_of::<TTTOOLINFOW>() as u32, uFlags: TTF_IDISHWND | TTF_SUBCLASS, hwnd: h, uId: c.0 as usize, lpszText: PWSTR(text.as_mut_ptr()), ..Default::default() };
    send(SHOWN.with_borrow(|s| s.tip), msg, 0, &raw const t as isize);
}

/// What a screen reader says for a control that has no words of its own.
unsafe fn name(c: HWND, what: GUID, text: &str) {
    unsafe {
        if let Ok(s) = CoCreateInstance::<_, IAccPropServices>(&CAccPropServices, None, CLSCTX_INPROC_SERVER) {
            _ = s.SetHwndPropStr(c, OBJID_CLIENT.0 as u32, CHILDID_SELF, what, &HSTRING::from(text));
        }
    }
}

/// Which option of its item a radio button is.
fn option_of(c: HWND, i: &Item) -> usize {
    (unsafe { GetDlgCtrlID(c) } as usize).saturating_sub(CONTROL + i.id)
}

/// The words in a control, with plain line ends.
fn text_of(c: HWND) -> String {
    unsafe {
        let mut b = vec![0u16; GetWindowTextLengthW(c) as usize + 1];
        let n = GetWindowTextW(c, &mut b) as usize;
        String::from_utf16_lossy(&b[..n]).replace("\r\n", "\n")
    }
}

fn fill(c: HWND, i: &Item) {
    unsafe {
        match i.kind {
            Kind::Check | Kind::Card(_) | Kind::Choice(_) => {
                let on = if let Kind::Choice(_) = i.kind { i.value == option_of(c, i) } else { i.value == 1 };
                if (send(c, BM_GETCHECK, 0, 0) == 1) != on {
                    send(c, BM_SETCHECK, on as usize, 0);
                }
            }
            Kind::Slider if !SHOWN.with_borrow(|s| s.dragging) => _ = send(c, TBM_SETPOS, 1, i.value as isize),
            Kind::Slider => {}
            Kind::Edit if i.id == CLIENT => {}
            _ => {
                if text_of(c) != i.text {
                    _ = SetWindowTextW(c, &HSTRING::from(i.text.replace('\n', "\r\n")));
                    if matches!(i.kind, Kind::Symbol | Kind::Image(_)) {
                        tip(app_window(), c, &i.text, TTM_UPDATETIPTEXTW);
                    }
                }
            }
        }
        if IsWindowEnabled(c).as_bool() != i.live {
            _ = EnableWindow(c, i.live);
        }
    }
}

fn make(h: HWND, n: usize, i: &Item) -> Result<()> {
    let (k, font) = SHOWN.with_borrow(|s| (s.k, s.font));
    let px = |v: i32| (v as f64 * k).round() as i32;
    let [x, y, w, tall] = i.at;
    let add = |class: PCWSTR, text: &str, style: u32, [x, y, w, tall]: [i32; 4], id: usize| -> Result<HWND> {
        unsafe {
            let c = CreateWindowExW(Default::default(), class, &HSTRING::from(text), WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style), px(x), px(y), px(x + w) - px(x), px(y + tall) - px(y), Some(h), Some(HMENU(id as _)), None, None)?;
            SetWindowLongPtrW(c, GWLP_USERDATA, n as isize + 1);
            Ok(c)
        }
    };
    let (tab, group) = (WS_TABSTOP.0, WS_GROUP.0);
    let radio = |first: bool, on: bool| BS_AUTORADIOBUTTON as u32 | if first { group } else { 0 } | if on { tab } else { 0 };
    let id = CONTROL + i.id;
    match i.kind {
        // only to look at
        Kind::Pane | Kind::Panel | Kind::Group => {}
        // the words are for a screen reader, and for a sleeve without a cover
        Kind::Image(_) => unsafe {
            let c = add(w!("BUTTON"), &i.text, tab | group, i.at, id)?;
            tip(h, c, &i.text, TTM_ADDTOOLW);
        },
        // a switch between two looks, so that a screen reader says which one it is
        Kind::Symbol => unsafe {
            let c = add(w!("BUTTON"), &i.text, tab | group, i.at, id)?;
            tip(h, c, &i.text, TTM_ADDTOOLW);
        },
        Kind::Button | Kind::Primary => _ = add(w!("BUTTON"), &i.text, tab | group, i.at, id)?,
        Kind::Check => _ = add(w!("BUTTON"), &i.text, BS_AUTOCHECKBOX as u32 | tab | group, i.at, id)?,
        Kind::Card(_) => {
            let before = n > 0 && SHOWN.with_borrow(|s| matches!(s.items[n - 1].kind, Kind::Card(_)));
            _ = add(w!("BUTTON"), &i.text, radio(!before, i.value == 1), i.at, id)?;
        }
        Kind::Choice(row) => {
            let o = ROWS[row].options;
            for (j, text) in o.iter().enumerate() {
                let (from, to) = (w * j as i32 / o.len() as i32, w * (j as i32 + 1) / o.len() as i32);
                let c = add(w!("BUTTON"), text, radio(j == 0, i.value == j), [x + from, y, to - from, tall], id + j)?;
                unsafe { name(c, PROPID_ACC_DESCRIPTION, i.label()) };
            }
        }
        Kind::Slider => {
            let c = add(w!("msctls_trackbar32"), i.label(), TBS_NOTICKS | TBS_FIXEDLENGTH | tab | group, i.at, id)?;
            unsafe { name(c, PROPID_ACC_NAME, i.label()) };
            send(c, TBM_SETRANGE, 0, (NOTCHES as isize) << 16);
            send(c, TBM_SETTHUMBLENGTH, px(18) as usize, 0);
            send(c, TBM_SETLINESIZE, 0, 10);
            send(c, TBM_SETPAGESIZE, 0, 50);
        }
        Kind::Edit | Kind::Note => {
            let (style, inset) = if i.kind == Kind::Edit { (ES_AUTOHSCROLL as u32, EDIT_IN) } else { ((ES_MULTILINE | ES_WANTRETURN | ES_AUTOVSCROLL) as u32, NOTE_IN) };
            let at = [x + inset.0, y + inset.1, w - 2 * inset.0, tall - 2 * inset.1];
            let c = add(w!("EDIT"), &i.text.replace('\n', "\r\n"), style | tab | group, at, id)?;
            send(c, WM_SETFONT, font.0 as usize, 0);
            send(c, EM_LIMITTEXT, if i.id == CLIENT { 128 } else { room_for(i.id) }, 0);
            unsafe {
                name(c, PROPID_ACC_NAME, i.label());
                _ = SetWindowSubclass(c, Some(on_edit), 1, 0);
            }
        }
        _ => _ = add(w!("STATIC"), &i.text, SS_NOPREFIX | group, i.at, id)?,
    }
    Ok(())
}

/// How far the words lie inside a box to type in, in points.
const EDIT_IN: (i32, i32) = (12, 6);
const NOTE_IN: (i32, i32) = (12, 10);

/// Tells that a box to type in may look different. Windows draws the cursor and new letters without asking anybody.
unsafe extern "system" fn on_edit(h: HWND, msg: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    let done = unsafe { DefSubclassProc(h, msg, w, l) };
    let looks = matches!(msg, WM_PAINT | WM_KEYDOWN | WM_KEYUP | WM_CHAR | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_LBUTTONDBLCLK | WM_SETTEXT | WM_SETFOCUS | WM_KILLFOCUS | WM_PASTE | WM_CUT | WM_UNDO | WM_MOUSEWHEEL | WM_IME_COMPOSITION);
    if looks || msg == WM_MOUSEMOVE && w.0 & 1 == 1 {
        note_state(h, State { focus: (unsafe { GetFocus() } == h).then_some(0), ..Default::default() });
        post(MSG_FACE, 0, 0);
    }
    done
}

/// Puts what was typed into the picture of its box, with the selection and the cursor.
fn write_in(p: &mut Picture, i: &Item, write: &letters::Write, k: f64, wish: Wish) {
    let Some(c) = control_of(i.id) else { return };
    let px = |v: i32| (v as f64 * k).round() as i32;
    let inset = if i.kind == Kind::Edit { EDIT_IN } else { NOTE_IN };
    let (left, top) = (px(PAD) + px(i.at[0] + inset.0) - px(i.at[0]), px(PAD) + px(i.at[1] + inset.1) - px(i.at[1]));
    unsafe {
        let mut r = RECT::default();
        _ = GetClientRect(c, &mut r);
        let (w, h) = (r.right, r.bottom);
        if w <= 0 || h <= 0 {
            return;
        }
        let mut sheet = if GetWindowTextLengthW(c) == 0 {
            // what belongs in here, until there is something
            let words = Words { text: i.label(), size: (13.0 * k) as f32, line: (18.0 * k).round() as f32, bold: false, time: false, symbol: false, side: 0.0, wrap: false };
            let rows = h.max(px(18)) as usize;
            let up = if i.kind == Kind::Edit { (rows as i32 - h) / 2 + 1 } else { 0 };
            let ink = write.draw(&words, w as usize, rows);
            let f = [wish.faint & 255, wish.faint >> 8 & 255, wish.faint >> 16 & 255];
            (0..(w * h) as usize).map(|n| ink.get(n + (up * w).max(0) as usize).map_or(0, |v| *v as u32)).map(|a| [(f[0] * a / 255) as u8, (f[1] * a / 255) as u8, (f[2] * a / 255) as u8, a as u8]).collect::<Vec<_>>()
        } else {
            let dc = CreateCompatibleDC(None);
            let head = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
            let mut bits = std::ptr::null_mut();
            let Ok(sheet) = CreateDIBSection(Some(dc), &BITMAPINFO { bmiHeader: head, ..Default::default() }, DIB_RGB_COLORS, &mut bits, None, 0) else {
                _ = DeleteDC(dc);
                return;
            };
            let blank = SelectObject(dc, sheet.into());
            send(c, WM_PRINT, dc.0 as usize, (PRF_CLIENT | PRF_ERASEBKGND) as isize);
            _ = GdiFlush();
            // white on black, so the brightest colour says how much covers the glass
            let px = std::slice::from_raw_parts(bits as *const [u8; 4], (w * h) as usize).iter().map(|p| [p[0], p[1], p[2], if wish.edges { 255 } else { p[0].max(p[1]).max(p[2]) }]).collect();
            SelectObject(dc, blank);
            _ = DeleteObject(sheet.into());
            _ = DeleteDC(dc);
            px
        };
        let mut at = POINT::default();
        if GetFocus() == c && GetCaretPos(&mut at).is_ok() {
            let g = wish.gold;
            for y in at.y.max(0)..(at.y + px(16)).min(h) {
                for x in at.x.clamp(0, w - 1)..(at.x + px(1) + 1).min(w) {
                    sheet[(y * w + x) as usize] = [g as u8, (g >> 8) as u8, (g >> 16) as u8, 255];
                }
            }
        }
        for (n, s) in sheet.iter().enumerate() {
            let (x, y) = (left + n as i32 % w, top + n as i32 / w);
            if (x as usize) < p.w && (y as usize) < p.h {
                p.bgra[(y as usize * p.w + x as usize) * 4..][..4].iter_mut().zip(s).for_each(|(d, v)| *d = (*v as u32 + *d as u32 * (255 - s[3] as u32) / 255).min(255) as u8);
            }
        }
    }
}

/// Keeps what is happening to a control, and has it drawn again if that changes how it looks.
fn note_state(c: HWND, new: State) {
    let n = unsafe { GetWindowLongPtrW(c, GWLP_USERDATA) } as usize;
    let changed = SHOWN.with(|s| {
        let Ok(mut s) = s.try_borrow_mut() else { return true };
        let Some(old) = n.checked_sub(1).and_then(|n| s.states.get_mut(n)) else { return false };
        std::mem::replace(old, new) != new
    });
    if changed {
        post(MSG_FACE, 0, 0);
    }
}

/// Windows wants to draw a control, so something about it changed. It is covered: only keep what happened to it.
unsafe fn look(d: &NMCUSTOMDRAW, i: &Item) {
    let h = d.hdr.hwndFrom;
    let state = d.uItemState.0;
    unsafe { FillRect(d.hdc, &d.rc, SHOWN.with_borrow(|s| s.paper)) };
    let part = if matches!(i.kind, Kind::Choice(_)) { option_of(h, i) } else { 0 };
    let (hot, down) = (state & CDIS_HOT.0 != 0, state & CDIS_SELECTED.0 != 0);
    let focus = state & CDIS_FOCUS.0 != 0 && send(h, WM_QUERYUISTATE, 0, 0) & 1 == 0; // only after using the keyboard
    // the options of a choice share one picture: one may lose the mouse after the next one got it
    let old = SHOWN.with_borrow(|s| (unsafe { GetWindowLongPtrW(h, GWLP_USERDATA) } as usize).checked_sub(1).and_then(|n| s.states.get(n).copied())).unwrap_or_default();
    let keep = |old: Option<usize>, on: bool| if on { Some(part) } else { old.filter(|p| *p != part) };
    note_state(h, State { hot: keep(old.hot, hot), down: if hot || old.hot == Some(part) { down } else { old.down }, focus: keep(old.focus, focus) });
}

unsafe fn look_slider(d: &NMCUSTOMDRAW) -> LRESULT {
    let h = d.hdr.hwndFrom;
    match d.dwDrawStage {
        CDDS_PREPAINT => return LRESULT(CDRF_NOTIFYITEMDRAW as isize),
        CDDS_ITEMPREPAINT => {}
        _ => return LRESULT(CDRF_DODEFAULT as isize),
    }
    if d.dwItemSpec == TBCD_THUMB as usize {
        let dragging = SHOWN.with_borrow(|s| s.dragging);
        let focus = unsafe { GetFocus() } == h && send(h, WM_QUERYUISTATE, 0, 0) & 1 == 0;
        if dragging {
            // the clock doesn't move it now, so the hand has to
            let to = send(h, TBM_GETPOS, 0, 0) as usize;
            SHOWN.with_borrow_mut(|s| s.items.iter_mut().filter(|i| i.kind == Kind::Slider).for_each(|i| i.value = to));
            post(MSG_FACE, 0, 0);
        }
        note_state(h, State { hot: (d.uItemState.0 & CDIS_HOT.0 != 0).then_some(0), down: dragging, focus: focus.then_some(0) });
    }
    LRESULT(CDRF_SKIPDEFAULT as isize)
}

/// What lies at a place of the window: a control's or a pane's glass, which the room below must not feel.
fn glass_at(h: HWND, x: i32, y: i32) -> bool {
    let mut p = POINT { x, y };
    unsafe { _ = ScreenToClient(h, &mut p) };
    SHOWN.with(|s| s.try_borrow().is_ok_and(|s| panes(&s.items).iter().any(|(_, a, ..)| {
        let at = |v: i32| (v as f64 * s.k) as i32;
        (at(a[0])..at(a[0] + a[2])).contains(&p.x) && (at(a[1])..at(a[1] + a[3])).contains(&p.y)
    })))
}

unsafe extern "system" fn on_window(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    static LAST: AtomicIsize = AtomicIsize::new(0); // had the keyboard when the window was left
    let (id, code) = (w.0 & 0xFFFF, (w.0 >> 16) as u32 & 0xFFFF);
    unsafe {
        match msg {
            WM_COMMAND => {
                if id == IDOK.0 as usize {
                    let f = GetFocus();
                    let press = item_of(f).filter(|i| matches!(i.kind, Kind::Button | Kind::Primary | Kind::Symbol | Kind::Image(_))).map(|_| f);
                    let main = || SHOWN.with_borrow(|s| main_item(&s.items)).and_then(control_of);
                    if let Some(b) = press.or_else(main) {
                        send(b, BM_CLICK, 0, 0);
                    }
                } else if id == IDCANCEL.0 as usize {
                    if control_of(NOW).is_some() {
                        post(WM_COMMAND, NOW, 0); // Esc leaves the settings
                    }
                } else if id > CONTROL && code == EN_CHANGE {
                    // written down at once, since the box may be gone when the app gets to it
                    typed(id - CONTROL, &text_of(HWND(l.0 as _)));
                    SetTimer(Some(main_window()), TIMER_TYPED, 250, None); // the room may follow, once the typing rests
                } else if id > CONTROL && code == BN_CLICKED {
                    post(WM_COMMAND, id - CONTROL, 0);
                }
                LRESULT(0)
            }
            WM_NOTIFY => {
                let d = &*(l.0 as *const NMCUSTOMDRAW);
                if d.hdr.code == NM_CUSTOMDRAW {
                    match item_of(d.hdr.hwndFrom) {
                        Some(i) if i.kind == Kind::Slider => return look_slider(d),
                        Some(i) if d.dwDrawStage == CDDS_PREPAINT => {
                            look(d, &i);
                            return LRESULT(CDRF_SKIPDEFAULT as isize);
                        }
                        _ => {}
                    }
                }
                LRESULT(0)
            }
            WM_HSCROLL => {
                let dragging = id as u32 == TB_THUMBTRACK;
                SHOWN.with_borrow_mut(|s| s.dragging = dragging);
                if id as u32 == TB_ENDTRACK {
                    post(MSG_SEEK, send(HWND(l.0 as _), TBM_GETPOS, 0, 0) as usize, 0);
                }
                LRESULT(0)
            }
            WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORBTN => {
                let (wish, brush) = SHOWN.with_borrow(|s| (s.wish, s.paper));
                let paper = if wish.edges { wish.panel } else { 0 };
                // what people type is copied from the control, the rest is covered
                SetTextColor(HDC(w.0 as _), COLORREF(swap(if msg == WM_CTLCOLOREDIT { wish.ink } else { paper })));
                SetBkColor(HDC(w.0 as _), COLORREF(swap(paper)));
                LRESULT(brush.0 as isize)
            }
            // the room fills the whole window, so there is no title bar: its empty top moves the window
            WM_NCCALCSIZE if w.0 != 0 => LRESULT(0),
            WM_NCHITTEST => {
                let mut r = RECT::default();
                _ = GetWindowRect(h, &mut r);
                let (x, y) = (l.0 as i16 as i32, (l.0 >> 16) as i16 as i32);
                let top = (y - r.top) as f64 <= TOP as f64 * SHOWN.with_borrow(|s| s.k);
                LRESULT(if top && !glass_at(h, x, y) { HTCAPTION } else { HTCLIENT } as isize)
            }
            WM_SETTINGCHANGE => {
                if SHOWN.with_borrow(|s| s.wish) != wish() {
                    _ = PostMessageW(Some(h), WM_SYSCOLORCHANGE, WPARAM(0), LPARAM(0));
                }
                DefWindowProcW(h, msg, w, l)
            }
            WM_ERASEBKGND => {
                let mut r = RECT::default();
                _ = GetClientRect(h, &mut r);
                FillRect(HDC(w.0 as _), &r, SHOWN.with_borrow(|s| s.paper));
                LRESULT(1)
            }
            WM_ACTIVATE => {
                if w.0 & 0xFFFF == 0 {
                    LAST.store(GetFocus().0 as isize, Relaxed);
                }
                DefWindowProcW(h, msg, w, l)
            }
            WM_SETFOCUS => {
                let last = HWND(LAST.load(Relaxed) as _);
                if IsChild(h, last).as_bool() {
                    _ = SetFocus(Some(last));
                }
                LRESULT(0)
            }
            WM_SIZE => {
                post(MSG_WINDOWS, 0, 0); // minimised or back
                LRESULT(0)
            }
            WM_DPICHANGED => {
                let r = &*(l.0 as *const RECT);
                _ = dress(h, Some(POINT { x: r.left, y: r.top }));
                post(MSG_DRESSED, 0, 0);
                LRESULT(0)
            }
            WM_SYSCOLORCHANGE => {
                let mut r = RECT::default();
                _ = GetWindowRect(h, &mut r);
                _ = dress(h, Some(POINT { x: r.left, y: r.top }));
                post(MSG_DRESSED, 0, 0);
                LRESULT(0)
            }
            WM_DESTROY => {
                WINDOW.store(0, Relaxed);
                undress(SHOWN.take());
                post(MSG_CLOSED, 0, 0);
                LRESULT(0)
            }
            _ => DefWindowProcW(h, msg, w, l),
        }
    }
}

// ---------------------------------------------------------------- the app

struct App {
    deck: Deck,
    mine: Mine,
    screen: Screen,
    snow: snow::Snow,
    media: Option<Media>,
    off: Vec<String>,
    /// The thread that listens for clicks.
    clicks: Option<u32>,
    reel: Reel,
    /// How often the picture of this song has not come.
    failed: usize,
    /// When the needle was last moved by hand, so the player's next word on it is heard at once.
    sought: Option<Instant>,
    page: Page,
    /// While the introduction plays, the deck is its own.
    tour: Option<Tour>,
    /// The browser is open for Spotify's sign-in.
    signing: bool,
    /// The run before this one ended without a goodbye.
    broke: bool,
    update: Option<String>,
}

/// The video on the sleeve.
#[derive(Default)]
struct Reel {
    /// Where it is, what it was last asked to do, and whether it can be seen.
    on: Option<(IDCompositionVisual, [String; 2], bool)>,
    /// Videos that YouTube wouldn't play here. An empty one stands for all, where there is nothing to play them with.
    no: Vec<String>,
    /// The port for the browser is taken.
    deaf: bool,
}

impl App {
    fn save(&self) {
        for (r, v) in ROWS.iter().zip(self.deck.set) {
            write(KEY, &HSTRING::from(r.key), &v.to_string());
        }
        write(KEY, w!("DisplaysOff"), &self.off.join("|"));
    }

    /// Brings the window in line with everything else.
    fn show(&mut self) {
        self.mine.absorb();
        if self.tour.is_none() && self.mine.lend(&mut self.deck, &mut self.screen) {
            self.deck.refresh(clock(), &mut self.screen);
        }
        let h = app_window();
        let t = &self.deck.track;
        let moving = self.tour.is_none() && t.playing && !t.length.is_zero() || self.page == Page::Listen && self.deck.running().is_some();
        let timer = !h.is_invalid() && moving && unsafe { !IsIconic(h).as_bool() };
        unsafe {
            if timer {
                SetTimer(Some(main_window()), TIMER_CLOCK, 1000, None);
            } else {
                _ = KillTimer(Some(main_window()), TIMER_CLOCK);
            }
        }
        if h.is_invalid() {
            return;
        }
        let displays = || monitors().iter().enumerate().map(|(i, (r, name))| (format!("Display {} ({}×{})", i + 1, r.right - r.left, r.bottom - r.top), !self.off.contains(name))).collect();
        show_items(page(self.page, &Facts {
            mac: false,
            set: &self.deck.set,
            track: t,
            at: self.deck.at(clock()),
            notice: notice(false, self.broke, self.update.as_deref(), t.title.is_empty()),
            login: &at_login,
            displays: &displays,
            spotify: &|| (SPOTIFY.connected(), if self.signing { WAITING.into() } else { SPOTIFY.status() }),
            trust: [UNKNOWN; 2],
            mine: &self.mine,
            side: self.deck.side.as_ref(),
            now: clock(),
            today: self.screen.local() / 86400,
        }));
        self.screen.dress();
    }

    fn turn_to(&mut self, p: Page) {
        self.mine.absorb();
        self.mine.turned(p);
        self.page = p;
        self.show();
        self.windows_moved();
    }

    /// Shows the window, new or already open.
    fn open(&mut self) -> Result<()> {
        unsafe {
            let mut h = app_window();
            if h.is_invalid() {
                let style = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
                h = CreateWindowExW(WS_EX_CONTROLPARENT, w!("TonearmWindow"), w!("Tonearm"), style, CW_USEDEFAULT, CW_USEDEFAULT, 100, 100, None, None, Some(GetModuleHandleW(None)?.into()), None)?;
                dress(h, None)?;
                WINDOW.store(h.0 as isize, Relaxed);
                self.rebuild();
                self.show();
                _ = ShowWindow(h, SW_SHOWNORMAL); // Windows gives the first call the wish of whoever started us
            }
            _ = ShowWindow(h, if IsIconic(h).as_bool() { SW_RESTORE } else { SW_SHOW });
            _ = SetForegroundWindow(h);
            self.windows_moved();
            Ok(())
        }
    }

    fn begin_tour(&mut self) {
        self.mine.put_down(clock());
        self.deck = Deck::new(self.deck.set);
        self.tour = Some(Tour::begin(&mut self.deck, clock(), &mut self.screen));
        if self.deck.set[DESKTOP] == 1 {
            self.arrange(); // the desktop is only for real music
        }
        self.turn_to(Page::Tour(0));
    }

    fn go(&mut self, step: usize) {
        if let Some(t) = &mut self.tour {
            t.go(step, &mut self.deck, clock(), &mut self.screen);
            self.turn_to(Page::Tour(step));
        }
    }

    fn end_tour(&mut self) {
        self.tour = None;
        write(KEY, &HSTRING::from(TOURED), "1");
        self.deck = Deck::new(self.deck.set);
        self.page = Page::Now;
        self.arrange();
        self.media_changed();
        self.turn_to(Page::Now);
    }

    fn choose(&mut self, row: usize, value: u8) {
        let before = self.deck.set;
        self.deck.set[row] = value;
        self.save();
        match &mut self.tour {
            Some(t) => t.changed(row, &mut self.deck, clock(), &mut self.screen),
            None => self.deck.refresh(clock(), &mut self.screen),
        }
        if row == DESKTOP || self.deck.set[DESKTOP] == 1 && (row == OWN || moves(&before, &self.deck.set)) {
            self.arrange();
        }
        self.words();
        self.weather();
        if row == FILM {
            self.reel.no.clear(); // another try for everything
        }
        self.film();
        if row == DIARY && self.tour.is_none() {
            self.hear();
            if self.page == Page::Diary || value == 0 && self.mine.kept() {
                return self.command(DIARY_PAGE); // it asks what to do with what is there
            }
        }
        self.show();
    }

    /// Tells the diary, if there is one, what the player does.
    fn hear(&mut self) {
        self.mine.follow(self.deck.set[DIARY] == 1, &self.deck.track, clock(), self.screen.local());
    }

    /// The button next to the notice.
    fn help(&mut self) {
        if self.update.is_some() {
            Native.browse(PAGE);
        } else if self.broke {
            self.command(LOGS);
            self.broke = false;
            self.show();
        } else {
            // the app if it is there, else the web player, which Tonearm sees just as well
            Native.browse(if has_spotify() { "spotify:" } else { "https://open.spotify.com" });
        }
    }

    fn weather(&mut self) {
        let playing = self.tour.is_none() && self.deck.track.playing;
        self.snow.follow(&self.screen, self.deck.set[SNOW] == 1, playing);
    }

    /// Brings the video on the sleeve in line with everything else.
    fn film(&mut self) {
        if self.deck.set[FILM] == 1 {
            let r = LINK.open(|| post(MSG_FILM, 0, 0));
            if let Err(e) = &r && !self.reel.deaf {
                log(&format!("can't hear the browser: {e}"));
            }
            self.reel.deaf = r.is_err();
        } else {
            LINK.close();
        }
        let no = &self.reel.no;
        let tab = LINK.tab().filter(|t| t.film && t.playing && self.tour.is_none() && self.deck.film() && !self.screen.still && !no.contains(&t.id) && !no.contains(&String::new()) && tube::same_song(t, &self.deck.track.title));
        let place = tab.and_then(|t| {
            // in the window if it is open and shows the sleeve, and never twice
            let free = |d: &&Display| if d.stage { SHOWN.with_borrow(|s| tube::clear(&s.items)) } else { self.deck.set[SNOW] == 0 };
            let d = self.screen.seen().into_iter().map(|n| &self.screen.displays[n]).find(free)?;
            let ([x, y, w, h], on) = tube::sleeve(d.at);
            (w.min(h) >= tube::LEAST).then(|| (d.film.clone(), [x, y, w, h], [tube::place(on), t.script()]))
        });
        match place {
            Some((v, at, scripts)) => {
                if self.reel.on.as_ref().is_some_and(|o| o.0 == v && o.1 == scripts) {
                    return;
                }
                let shown = self.reel.on.take_if(|o| o.0 == v).is_some_and(|o| o.2);
                self.dark();
                unsafe {
                    _ = v.SetOffsetX2(at[0] as f32);
                    _ = v.SetOffsetY2(at[1] as f32);
                    if !shown {
                        _ = self.screen.fade(0.0, 0.0, 1.0).and_then(|f| v.SetEffect(&f));
                    }
                    _ = self.screen.comp.Commit();
                }
                film::ask(film::Want::new(&v, (at[2], at[3]), scripts.clone()), || post(MSG_FILM, 0, 0));
                self.reel.on = Some((v, scripts, shown));
            }
            None if self.reel.on.is_some() => {
                self.dark();
                film::ask(None, || {});
            }
            None => {}
        }
    }

    /// The cover comes back.
    fn dark(&mut self) {
        if let Some((v, _, true)) = self.reel.on.take() {
            unsafe {
                _ = self.screen.fade(1.0, 0.0, 0.4).and_then(|f| v.SetEffect(&f));
                _ = self.screen.comp.Commit();
            }
        }
    }

    /// What the player on the sleeve has said since.
    fn hear_film(&mut self) {
        for said in film::SAID.lock().unwrap().drain(..) {
            match (said.split_once(' ').unwrap_or((&said, "")), &mut self.reel.on) {
                (("ready", _), Some((v, _, shown @ false))) => unsafe {
                    *shown = true;
                    _ = self.screen.fade(0.0, 1.0, 0.5).and_then(|f| v.SetEffect(&f));
                    _ = self.screen.comp.Commit();
                },
                (("error", said), _) => {
                    let (id, why) = said.split_once(' ').unwrap_or((said, ""));
                    log(&format!("YouTube won't play this video here: {why}"));
                    self.reel.no.push(id.into());
                }
                (("gone", _), _) => self.reel.no.push(String::new()),
                _ => {}
            }
        }
    }

    fn words(&mut self) {
        self.deck.lookup().into_iter().for_each(look_up);
    }

    /// Asks the player where it is, since people jump around in tracks.
    fn sync(&mut self) {
        if let Some((Some(p), n)) = self.media.as_ref().filter(|_| self.tour.is_none()).and_then(Media::time) {
            self.deck.seek(p, n, clock());
        }
        self.deck.tick(clock(), &mut self.screen);
    }

    /// After a change to where the room is on the desktop. The app's window stays as it is.
    fn arrange(&mut self) {
        self.screen.desk(&self.off, &self.deck.set, self.deck.set[DESKTOP] == 1 && self.tour.is_none());
        self.deck.redraw(clock(), &mut self.screen);
        self.windows_moved();
        if self.screen.missing {
            unsafe { SetTimer(Some(main_window()), TIMER_ROOM, 3000, None) };
        }
    }

    fn rebuild(&mut self) {
        self.snow.close(); // it was drawn with the old graphics
        self.screen.close(false);
        match Screen::new(&self.off, &self.deck.set, self.deck.set[DESKTOP] == 1 && self.tour.is_none(), app_window()) {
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
        if self.screen.missing || self.lost() {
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
        let covered = self.screen.seen().is_empty();
        self.deck.cover(covered, clock(), &mut self.screen);
        self.words();
        self.weather();
        self.film();
        // Watch the mouse while there is a room on the desktop. Waiting for the desktop to get the focus is too late:
        // the click that gives it the focus is the click on the record. Nor does Windows tell when a maximised window
        // becomes small again. Only games and films, which fill the screen, are left in peace.
        let clickable = self.screen.displays.iter().any(|d| !d.stage) && !(covered && full_screen());
        match (clickable, self.clicks) {
            (true, None) => self.clicks = listen(),
            (false, Some(thread)) => {
                unsafe { _ = PostThreadMessageW(thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
                self.clicks = None;
            }
            _ => {}
        }
    }

    fn media_changed(&mut self) {
        let mut t = self.media.as_ref().and_then(|m| m.track(&self.deck.now_playing(clock()))).unwrap_or_default();
        tray(NIM_MODIFY, &t.name());
        if self.tour.is_some() {
            return; // the deck is taken, it hears about the player afterwards
        }
        if self.lost() {
            self.rebuild();
        }
        let (old, id, title) = (self.deck.track.art_id, t.art_id, t.title.clone());
        t.wear = self.mine.wear(&t);
        if (&t.title, &t.artist) != (&self.deck.track.title, &self.deck.track.artist) || t.art_id != 0 {
            self.failed = 0;
        }
        if t.art_id == 0 && !t.title.is_empty() && let Some(wait) = AGAIN.get(self.failed) {
            unsafe { SetTimer(Some(main_window()), TIMER_COVER, *wait as u32 * 1000, None) };
        }
        self.deck.play(t, clock(), &mut self.screen);
        self.hear();
        self.show();
        self.words();
        self.weather();
        self.film();
        let spotify = || self.media.as_ref()?.session.as_ref()?.SourceAppUserModelId().ok().filter(|i| i.to_string_lossy().contains("Spotify"));
        if id != old && id != 0 && spotify().is_some() {
            sharpen(id, title);
        }
    }

    fn act(&mut self, t: Touch) {
        let Some(t) = self.deck.meant(t) else { return };
        let s = self.media.as_ref().and_then(|m| m.session.as_ref());
        match (t, s) {
            (Touch::Lamp, _) => self.choose(LAMP_ON, self.deck.set[LAMP_ON] ^ 1),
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
        let under = unsafe { WindowFromPoint(p) };
        let inside = |d: &&Display| if d.window == under { true } else { !d.stage && class_of(under) != "TonearmRoom" && unsafe { PtInRect(&d.area, p).as_bool() } };
        let Some(d) = self.screen.displays.iter().find(inside).filter(|d| d.stage || !on_icon(p)).map(|d| (d.place(), if d.stage { &WHOLE } else { &self.deck.set }, d.film.clone())) else { return };
        let (d, set, on) = d;
        let (k, x, y) = fit((d.right - d.left) as f64, (d.bottom - d.top) as f64, set);
        let (x, y) = (((p.x - d.left) as f64 - x) / k, ((p.y - d.top) as f64 - y) / k);
        if let Some(tour) = &mut self.tour {
            if let Some(t) = touch(self.deck.player(), x, y) {
                tour.touch(t, &mut self.deck, clock(), &mut self.screen);
            }
        } else if let Some(t) = self.deck.aim(x, y) {
            if t == Touch::Next && self.reel.on.as_ref().is_some_and(|o| o.2 && on == o.0) {
                return LINK.order("show"); // a click on a video goes to its page
            }
            self.act(t);
        }
    }

    fn command(&mut self, id: usize) {
        match id {
            PLAY => self.act(Touch::PlayPause),
            NEXT => self.act(Touch::Next),
            PREVIOUS if self.deck.meant(Touch::Next).is_none() => {}
            PREVIOUS => control(self.media.as_ref().and_then(|m| m.session.clone()), Command::Previous),
            LAMP_SWITCH => self.act(Touch::Lamp),
            OPEN => _ = self.open(),
            ON_DESKTOP => self.choose(DESKTOP, self.deck.set[DESKTOP] ^ 1),
            LOGIN => {
                set_at_login(!at_login());
                self.show();
            }
            LOGS => Native.browse(&tonearm::log::path().with_file_name("").to_string_lossy()),
            CONNECT => {
                let client = control_of(CLIENT).map(text_of).unwrap_or_default();
                self.signing = true;
                self.show();
                std::thread::spawn(move || {
                    SPOTIFY.connect(&client, Duration::from_secs(300));
                    post(MSG_SPOTIFY, 0, 0);
                });
            }
            DISCONNECT => {
                std::thread::spawn(|| {
                    SPOTIFY.disconnect();
                    post(MSG_SPOTIFY, 0, 0);
                });
            }
            DASHBOARD_PAGE => Native.browse(DASHBOARD),
            EXTENSION => {
                let dir = Mine::folder().join(tube::EXTENSION);
                match tube::unpack(&dir) {
                    Ok(()) => Native.browse(&dir.to_string_lossy()),
                    Err(e) => log(&format!("no extension: {e}")),
                }
                Native.browse(tube::GUIDE);
            }
            RESET => {
                self.deck.set = load(|_| None);
                self.off.clear();
                set_at_login(false);
                self.save();
                self.arrange();
                self.show();
            }
            PHOTO => ask_for_photo(),
            SAVE_TAPE => save_tape(self.mine.tape.clone(), self.deck.set[DESIGN]),
            HELP => self.help(),
            _ if (LINE..LINE + LINES).contains(&id) => {
                if let Some(m) = self.deck.chalk.get(id - LINE) {
                    self.act(Touch::Seek(*m));
                }
            }
            FIND_SPOTIFY | FIND_APPLE => {
                if let Some((app, web)) = self.mine.find(id) {
                    Native.browse(if id == FIND_SPOTIFY && !has_spotify() { &web } else { &app });
                }
            }
            MINIMIZE => unsafe { _ = ShowWindow(app_window(), SW_MINIMIZE) },
            CLOSE => unsafe { _ = PostMessageW(Some(app_window()), WM_CLOSE, WPARAM(0), LPARAM(0)) },
            SETTINGS | ROOMS | RECORD_PLAYERS | NOW => {
                if self.tour.is_none() {
                    self.turn_to(match id {
                        NOW => Page::Now,
                        ROOMS => Page::Rooms,
                        RECORD_PLAYERS => Page::Players,
                        _ => Page::Settings,
                    });
                }
                _ = self.open();
            }
            TOUR => self.begin_tour(),
            FORWARD | BACK | SKIP => match self.tour.as_ref().map(|t| t.step) {
                Some(n) if id == BACK => self.go(n.saturating_sub(1)),
                Some(n) if id == FORWARD && n + 1 < STEPS => self.go(n + 1),
                Some(_) => self.end_tour(),
                None => {}
            },
            _ if let Some((row, value)) = chosen(id) => self.choose(row, value),
            _ if ROWS.get(id.wrapping_sub(FLIP)).is_some_and(|r| r.options == ON_OFF) => self.choose(id - FLIP, self.deck.set[id - FLIP] ^ 1),
            DISPLAY..FLIP => {
                if let Some((_, name)) = monitors().into_iter().nth(id - DISPLAY) {
                    match self.off.iter().position(|n| *n == name) {
                        Some(i) => _ = self.off.remove(i),
                        None => self.off.push(name),
                    }
                    self.save();
                    self.arrange();
                    self.show();
                }
            }
            _ if self.tour.is_none() => match self.mine.command(id, &mut self.deck, clock(), &mut self.screen) {
                Some(p) => {
                    self.turn_to(p);
                    _ = self.open();
                }
                None => self.show(),
            },
            _ => {}
        }
    }
}

/// Something on this computer opens links to Spotify's app.
fn has_spotify() -> bool {
    unsafe { RegGetValueW(HKEY_CLASSES_ROOT, w!("spotify"), w!("URL Protocol"), RRF_RT_ANY, None, None, None).is_ok() }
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
    let Some((title, look, set, own)) = APP.with(|a| a.try_borrow().ok()?.as_ref().map(|a| (if a.tour.is_some() { String::new() } else { a.deck.track.name() }, a.deck.look(), a.deck.set, a.tour.is_none().then(|| a.deck.running().is_some())))) else { return };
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
        add(m, PLAY, if look.playing { "Pause" } else { "Play" }, false);
        add(m, NEXT, "Next", false);
        add(m, PREVIOUS, "Previous", false);
        line();
        add(m, LAMP_SWITCH, "Lamp", look.lamp);
        if let Ok(rooms) = CreatePopupMenu() {
            ROWS[SCENE].options.iter().enumerate().for_each(|(i, name)| add(rooms, choice(SCENE, i), name, set[SCENE] as usize == i));
            _ = AppendMenuW(m, MF_POPUP, rooms.0 as usize, w!("Room"));
        }
        if let Ok(players) = CreatePopupMenu() {
            ROWS[PLAYER].options.iter().enumerate().for_each(|(i, name)| add(players, choice(PLAYER, i), name, set[PLAYER] as usize == i));
            _ = AppendMenuW(m, MF_POPUP, players.0 as usize, w!("Record player"));
        }
        add(m, ON_DESKTOP, "Turntable on the desktop", set[DESKTOP] == 1);
        line();
        if let Some(running) = own {
            for (id, text) in own_menu(running) {
                add(m, *id, text, false);
            }
            line();
        }
        add(m, OPEN, "Open Tonearm", false);
        add(m, SETTINGS, "Settings...", false);
        line();
        add(m, QUIT, "Quit Tonearm", false);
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
            // Asked now, before a window that this click closes is gone. The app's own window reports its clicks itself.
            let under = WindowFromPoint(p);
            if is_shell(under) && GetAncestor(under, GA_ROOT) != app_window() {
                post(MSG_CLICK, p.x as u32 as usize, p.y as isize);
            }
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
                    let side = a.deck.running().is_some();
                    a.sync();
                    if side && a.deck.running().is_none() {
                        a.show();
                    }
                }
                TIMER_FADE => unsafe {
                    _ = KillTimer(Some(h), TIMER_FADE);
                    _ = a.screen.settle();
                },
                TIMER_CLOCK => a.show(),
                TIMER_SNOW => a.snow.look(&a.screen),
                TIMER_TYPED => {
                    unsafe { _ = KillTimer(Some(h), TIMER_TYPED) };
                    a.show();
                }
                TIMER_COVER => {
                    unsafe { _ = KillTimer(Some(h), TIMER_COVER) };
                    a.failed += 1;
                    a.media_changed();
                }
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
            with(m, |a| if a.deck.set[LYRICS] > 0 || a.deck.running().is_some() || a.sought.is_some_and(|t| t.elapsed() < Duration::from_secs(3)) { a.sync() });
            LRESULT(0)
        }
        MSG_SPOTIFY => {
            // show how it went
            with(m, |a| {
                a.signing = false;
                a.show();
            });
            LRESULT(0)
        }
        MSG_SEEK => {
            with(m, |a| if a.tour.is_none() { a.act(Touch::Seek(w.0.min(NOTCHES) as f32 / NOTCHES as f32)) });
            LRESULT(0)
        }
        MSG_PLAYER => {
            with(m, |a| control(a.media.as_ref().and_then(|m| m.session.clone()), if w.0 == 1 { Command::Play } else { Command::Pause }));
            LRESULT(0)
        }
        MSG_CLOSED => {
            with(m, |a| {
                a.mine.absorb();
                if a.tour.is_none() {
                    a.page = Page::Now;
                    a.mine.turned(Page::Now);
                }
                a.rebuild();
                if read(KEY, w!("Hinted")).is_none() {
                    write(KEY, w!("Hinted"), "1");
                    balloon("Tonearm is still running", "Click this icon to open it again. Right-click it to quit.");
                }
            });
            LRESULT(0)
        }
        MSG_DRESSED => {
            with(m, |a| {
                a.rebuild();
                a.show();
            });
            LRESULT(0)
        }
        MSG_FILM => {
            with(m, |a| {
                a.hear_film();
                a.film();
                if a.page == Page::Settings {
                    a.show(); // it says whether there is a browser
                }
            });
            LRESULT(0)
        }
        MSG_FACE => {
            with(m, |a| a.screen.dress());
            LRESULT(0)
        }
        MSG_PHOTO => {
            with(m, |a| {
                if let Some(p) = PHOTOS.lock().unwrap().take() {
                    a.mine.hang(Some(p));
                    a.turn_to(Page::Now); // it hangs behind the page
                }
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
                    a.words();
                }
            });
            LRESULT(0)
        }
        // a room window has gone, or there is a new wallpaper: look once Explorer has finished
        MSG_ROOM | WM_SETTINGCHANGE => {
            if msg == WM_SETTINGCHANGE && w.0 as u32 == SPI_SETWORKAREA.0 {
                with(m, App::weather); // the taskbar has moved
            }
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
                with(m, |a| {
                    a.mine.absorb();
                    a.mine.put_down(clock());
                });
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
                a.show();
            });
            LRESULT(0)
        }
        MSG_SET => {
            // any program can post here, so check
            if ROWS.get(w.0).is_some_and(|r| (0..r.options.len() as isize).contains(&l.0)) {
                with(m, |a| a.choose(w.0, l.0 as u8));
            }
            LRESULT(0)
        }
        MSG_WINDOWS => {
            with(m, |a| {
                a.windows_moved();
                a.show();
            });
            LRESULT(0)
        }
        MSG_CLICK => {
            let p = POINT { x: w.0 as u32 as i32, y: l.0 as i32 };
            with(m, |a| a.click(p));
            LRESULT(0)
        }
        MSG_TRAY => {
            match l.0 as u32 {
                WM_RBUTTONUP => menu(),
                WM_LBUTTONUP => post(WM_COMMAND, OPEN, 0),
                _ => {}
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            if w.0 == QUIT {
                log("quit by the user");
                unsafe { _ = DestroyWindow(h) };
            } else {
                with(m, |a| a.command(w.0));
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
unsafe extern "system" fn on_snow(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(h, m, w, l) }
}

unsafe extern "system" fn on_room(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_NCDESTROY => post(MSG_ROOM, 0, 0),
        // only in the app's window, on the desktop the icons get the clicks
        WM_LBUTTONDOWN => {
            let mut p = POINT { x: l.0 as i16 as i32, y: (l.0 >> 16) as i16 as i32 };
            unsafe { _ = ClientToScreen(h, &mut p) };
            if !glass_at(h, p.x, p.y) {
                post(MSG_CLICK, p.x as u32 as usize, p.y as isize);
            }
        }
        // the top of the app's window moves it
        WM_NCHITTEST if unsafe { GetParent(h) }.is_ok_and(|p| p == app_window()) => {
            if send(app_window(), m, w.0, l.0) == HTCAPTION as isize {
                return LRESULT(HTTRANSPARENT as isize);
            }
        }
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
            // already running: have it open its window
            let h = FindWindowW(w!("Tonearm"), w!("Tonearm"))?;
            let mut id = 0;
            GetWindowThreadProcessId(h, Some(&mut id));
            _ = AllowSetForegroundWindow(id);
            return PostMessageW(Some(h), WM_COMMAND, WPARAM(OPEN), LPARAM(0));
        }
        watch();
        let broke = tonearm::log::broke();
        log(&format!("Tonearm {} starts, {} displays, Windows {}", env!("CARGO_PKG_VERSION"), monitors().len(), read_machine(w!("CurrentBuildNumber"))));
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let inst: HINSTANCE = GetModuleHandleW(None)?.into();
        for (name, f) in [(w!("Tonearm"), on_message as unsafe extern "system" fn(_, _, _, _) -> _), (w!("TonearmRoom"), on_room), (w!("TonearmWindow"), on_window), (w!("TonearmSnow"), on_snow)] {
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(f), hInstance: inst, hIcon: LoadIconW(Some(inst), PCWSTR(1 as _)).unwrap_or_default(), hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), lpszClassName: name, ..Default::default() });
        }
        // Loading this library is what gives the window today's buttons and slider.
        windows::core::link!("comctl32.dll" "system" fn InitCommonControls());
        InitCommonControls();
        let one = 0;
        AddFontMemResourceEx(letters::REGULAR.as_ptr() as _, letters::REGULAR.len() as u32, None, &one);
        let h = CreateWindowExW(Default::default(), w!("Tonearm"), w!("Tonearm"), WS_POPUP, 0, 0, 0, 0, None, None, Some(inst), None)?;
        MAIN.store(h.0 as isize, Relaxed);

        let set = load(|k| read(KEY, &HSTRING::from(k))?.parse().ok());
        let off: Vec<String> = read(KEY, w!("DisplaysOff")).unwrap_or_default().split('|').filter(|s| !s.is_empty()).map(Into::into).collect();
        let screen = Screen::new(&off, &WHOLE, false, HWND::default())?;
        let media = Media::new().inspect_err(|e| log(&format!("no media controls: {:#x}", e.code().0))).ok();
        let mut app = App { deck: Deck::new(set), mine: Mine::open(Mine::folder()), screen, snow: Default::default(), media, off, clicks: None, reel: Reel::default(), sought: None, failed: 0, page: Page::Now, tour: None, signing: false, broke, update: None };
        tray(NIM_ADD, "");
        if read(KEY, &HSTRING::from(TOURED)).is_none() {
            app.begin_tour(); // before there is a window, so that it is the first thing in it
        }
        app.open()?; // however Tonearm was started, at login too
        app.media_changed();
        if at_login() {
            set_at_login(true); // the program may have moved since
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
            let s = app_window();
            // a click beside the slider's handle brings the handle there, not one step closer
            if msg.message == WM_LBUTTONDOWN && control_of(SEEK) == Some(msg.hwnd) {
                let (mut r, x) = (RECT::default(), msg.lParam.0 as i16 as i32);
                send(msg.hwnd, TBM_GETCHANNELRECT, 0, &raw mut r as isize);
                let to = (x - r.left) as f64 / (r.right - r.left).max(1) as f64 * NOTCHES as f64;
                send(msg.hwnd, TBM_SETPOS, 1, to.clamp(0.0, NOTCHES as f64) as isize);
            }
            // or a box with several lines would close the window
            if msg.message == WM_KEYDOWN && msg.wParam.0 == VK_ESCAPE.0 as usize && !s.is_invalid() && IsChild(s, msg.hwnd).as_bool() {
                if control_of(NOW).is_some() {
                    post(WM_COMMAND, NOW, 0);
                }
                continue;
            }
            // gives the window its Tab, arrow, Enter and Esc keys
            if s.is_invalid() || !IsDialogMessageW(s, &msg).as_bool() {
                DispatchMessageW(&msg);
            }
        }
        if let Some(mut a) = APP.take() {
            a.mine.absorb();
            a.mine.put_down(clock());
        } // takes the room off the desktop before we go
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
    fn a_photo_stands_upright() {
        let p = super::photo(include_bytes!("../tests/photo.jpg")).expect("read");
        assert_eq!((p.w, p.h), (800, 533));
        let (sky, ground) = (&p.rgb[..3], &p.rgb[p.rgb.len() - 3..]);
        assert!(sky[0] > 120 && sky[2] > 140 && ground.iter().all(|v| *v < 60), "{sky:?} above {ground:?}");
    }

    #[test]
    fn the_system_hashes_and_draws_lots() {
        tonearm::spotify::check_system(&super::Native);
    }
}
