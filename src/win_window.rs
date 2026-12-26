//! Tonearm's window on Windows: the list from `pages` as real system controls, so Tab, Enter and screen readers work,
//! painted in the room's colours. In high contrast mode Windows paints them itself.
use crate::win::{post, send};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};
use tonearm::pages::{self, Item, Kind, SIZE};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::GdiPlus::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Accessibility::HIGHCONTRASTW;
use windows::Win32::UI::Controls::NMCUSTOMDRAW;
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;
use std::result::Result::Ok; // the drawing library has one of its own

/// Added to a command to make a control's id, because Windows keeps the small ones for Enter and Esc.
const ID: usize = 3000;
const STYLE: WINDOW_STYLE = WINDOW_STYLE(WS_CAPTION.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0 | WS_CLIPCHILDREN.0);
// 0xRRGGBB
const BACK: u32 = 0x17161A;
const TEXT: u32 = 0xF2EFEA;
const GREY: u32 = 0xA8A3AC;
const WARM: u32 = 0xE8A04B;
const PLATE: u32 = 0x2C2A31;

static OPEN: AtomicIsize = AtomicIsize::new(0);

/// The window, or an invalid handle while it is closed.
pub fn handle() -> HWND {
    HWND(OPEN.load(Relaxed) as _)
}

pub struct Window {
    h: HWND,
    dpi: i32,
    fonts: [HFONT; 3],
    items: Vec<Item>,
    controls: Vec<HWND>,
}

fn plain() -> bool {
    let mut c = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    unsafe { SystemParametersInfoW(SPI_GETHIGHCONTRAST, c.cbSize, Some(&raw mut c as _), Default::default()).is_ok() && c.dwFlags.0 & 1 == 1 }
}

/// Windows wants its colours the other way round.
fn colour(c: u32) -> COLORREF {
    COLORREF(c.swap_bytes() >> 8)
}

fn brush() -> HBRUSH {
    static B: OnceLock<isize> = OnceLock::new();
    HBRUSH(*B.get_or_init(|| unsafe { CreateSolidBrush(colour(BACK)).0 as isize }) as _)
}

pub fn register(inst: HINSTANCE) {
    unsafe {
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(on_window),
            hInstance: inst,
            hIcon: LoadIconW(Some(inst), PCWSTR(1 as _)).unwrap_or_default(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hbrBackground: if plain() { HBRUSH((COLOR_BTNFACE.0 + 1) as _) } else { brush() },
            lpszClassName: w!("TonearmWindow"),
            ..Default::default()
        });
        // Loading this library is what gives the window today's buttons.
        windows::core::link!("comctl32.dll" "system" fn InitCommonControls());
        InitCommonControls();
        let mut token = 0;
        GdiplusStartup(&mut token, &GdiplusStartupInput { GdiplusVersion: 1, ..Default::default() }, std::ptr::null_mut());
    }
}

impl Window {
    pub fn new() -> Result<Self> {
        unsafe {
            let inst = GetModuleHandleW(None)?;
            let h = CreateWindowExW(Default::default(), w!("TonearmWindow"), w!("Tonearm"), STYLE, CW_USEDEFAULT, CW_USEDEFAULT, 100, 100, None, None, Some(inst.into()), None)?;
            OPEN.store(h.0 as isize, Relaxed);
            windows::core::link!("dwmapi.dll" "system" fn DwmSetWindowAttribute(w: HWND, a: u32, v: *const i32, n: u32) -> HRESULT);
            _ = DwmSetWindowAttribute(h, 20, &1, 4); // a dark title bar
            let mut w = Window { h, dpi: 96, fonts: Default::default(), items: vec![], controls: vec![] };
            w.measure();
            Ok(w)
        }
    }

    /// Sizes the window for the display it is on: at that display's scale, or smaller if it would not fit.
    pub fn measure(&mut self) {
        unsafe {
            let dpi = GetDpiForWindow(self.h) as i32;
            let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            _ = GetMonitorInfoW(MonitorFromWindow(self.h, MONITOR_DEFAULTTONEAREST), &mut m);
            let (w, tall) = (m.rcWork.right - m.rcWork.left, m.rcWork.bottom - m.rcWork.top);
            self.dpi = dpi.min((tall - 40 * dpi / 96) * 96 / SIZE.1).min((w - 16) * 96 / SIZE.0).max(48);
            for (f, (size, weight)) in self.fonts.iter_mut().zip([(22, 600), (14, 400), (12, 400)]) {
                _ = DeleteObject((*f).into());
                *f = CreateFontW(-size * self.dpi / 96, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"));
            }
            let mut r = RECT { left: 0, top: 0, right: self.px(SIZE.0), bottom: self.px(SIZE.1) };
            _ = AdjustWindowRectExForDpi(&mut r, STYLE, false, Default::default(), dpi as u32);
            let (rw, rh) = (r.right - r.left, r.bottom - r.top);
            _ = SetWindowPos(self.h, None, m.rcWork.left + (w - rw) / 2, m.rcWork.top + (tall - rh) / 2, rw, rh, SWP_NOZORDER | SWP_NOACTIVATE);
        }
        self.items.clear();
    }

    fn px(&self, v: i32) -> i32 {
        v * self.dpi / 96
    }

    /// Where the live room goes, in pixels inside the window.
    pub fn room(&self) -> Option<RECT> {
        let [x, y, w, h] = self.items.iter().find(|i| i.kind == Kind::Room)?.at.map(|v| self.px(v));
        Some(RECT { left: x, top: y, right: x + w, bottom: y + h })
    }

    pub fn field(&self) -> String {
        let mut b = [0u16; 128];
        let n = unsafe { GetDlgItemTextW(self.h, (ID + pages::CLIENT) as i32, &mut b) } as usize;
        String::from_utf16_lossy(&b[..n])
    }

    pub fn front(&self) {
        unsafe {
            _ = ShowWindow(self.h, if IsIconic(self.h).as_bool() { SW_RESTORE } else { SW_SHOW });
            _ = SetForegroundWindow(self.h);
        }
    }

    pub fn close(self) {
        OPEN.store(0, Relaxed);
        unsafe {
            _ = DestroyWindow(self.h);
            self.fonts.iter().for_each(|f| _ = DeleteObject((*f).into()));
        }
    }

    /// Changes only what differs, so nothing flickers and the keyboard stays where it is.
    pub fn show(&mut self, items: Vec<Item>) {
        let same = items.len() == self.items.len() && items.iter().zip(&self.items).all(|(a, b)| a.same(b));
        unsafe {
            if !same {
                let focus = GetDlgCtrlID(GetFocus()) as usize;
                send(self.h, WM_SETREDRAW, 0, 0);
                self.controls.drain(..).for_each(|c| _ = DestroyWindow(c));
                for (n, i) in items.iter().enumerate() {
                    // arrow keys move among the choices of one setting
                    let group = |i: &Item| matches!(i.kind, Kind::Choice | Kind::Scene(_)).then_some(i.id / 10);
                    let first = n == 0 || group(i).is_none() || group(i) != group(&items[n - 1]);
                    self.controls.push(self.control(i, first).unwrap_or_default());
                }
                send(self.h, WM_SETREDRAW, 1, 0);
                let at = |id: usize| items.iter().position(|i| i.id + ID == id && i.id > 0);
                let main = items.iter().position(|i| i.kind == Kind::Primary);
                SetWindowLongPtrW(self.h, GWLP_USERDATA, main.map_or(0, |n| (ID + items[n].id) as isize));
                if let Some(n) = at(focus).filter(|n| items[*n].kind != Kind::Field).or(main) {
                    _ = SetFocus(Some(self.controls[n]));
                }
                _ = RedrawWindow(Some(self.h), None, None, RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN);
            }
            for (n, (i, c)) in items.iter().zip(&self.controls).enumerate() {
                if same && i.text != self.items[n].text {
                    _ = SetWindowTextW(*c, &HSTRING::from(&i.text));
                }
                if matches!(i.kind, Kind::Check | Kind::Choice | Kind::Scene(_)) && send(*c, BM_GETCHECK, 0, 0) != i.on as isize {
                    send(*c, BM_SETCHECK, i.on as usize, 0);
                }
            }
        }
        self.items = items;
    }

    fn control(&self, i: &Item, first: bool) -> Result<HWND> {
        const NO_PREFIX: u32 = 0x80;
        const DOTS: u32 = 0x4000;
        let (class, style, font, mark) = match i.kind {
            Kind::Room => return Ok(HWND::default()), // the screen puts it there
            Kind::Heading => (w!("STATIC"), NO_PREFIX | DOTS, 0, 0),
            Kind::Text => (w!("STATIC"), NO_PREFIX, 1, 0),
            Kind::Small => (w!("STATIC"), NO_PREFIX, 2, 5),
            Kind::Button => (w!("BUTTON"), WS_TABSTOP.0, 1, 1),
            Kind::Primary => (w!("BUTTON"), WS_TABSTOP.0 | BS_DEFPUSHBUTTON as u32, 1, 2),
            Kind::Check => (w!("BUTTON"), WS_TABSTOP.0 | BS_AUTOCHECKBOX as u32, 1, 3),
            Kind::Choice => (w!("BUTTON"), WS_TABSTOP.0 | BS_AUTORADIOBUTTON as u32 | BS_PUSHLIKE as u32, 1, 4),
            Kind::Scene(n) => (w!("BUTTON"), WS_TABSTOP.0 | BS_AUTORADIOBUTTON as u32 | BS_PUSHLIKE as u32, 2, 10 + n as isize),
            Kind::Field => (w!("EDIT"), WS_TABSTOP.0 | WS_BORDER.0 | ES_AUTOHSCROLL as u32, 1, 0),
        };
        let [x, y, w, h] = i.at.map(|v| self.px(v));
        let style = WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style) | if first { WS_GROUP } else { Default::default() };
        unsafe {
            let c = CreateWindowExW(Default::default(), class, &HSTRING::from(&i.text), style, x, y, w, h, Some(self.h), Some(HMENU((ID + i.id) as _)), Some(GetModuleHandleW(None)?.into()), None)?;
            SetWindowLongPtrW(c, GWLP_USERDATA, mark);
            send(c, WM_SETFONT, self.fonts[font].0 as usize, 0);
            if i.kind == Kind::Field {
                send(c, 0x1501, 1, w!("Client ID").0 as isize); // EM_SETCUEBANNER
            }
            Ok(c)
        }
    }
}

struct Pen(*mut GpGraphics);

impl Pen {
    fn shape(&self, r: RECT, round: i32) -> *mut GpPath {
        let mut p = std::ptr::null_mut();
        let (x, y, w, h, d) = (r.left, r.top, r.right - r.left - 1, r.bottom - r.top - 1, round * 2);
        unsafe {
            GdipCreatePath(FillModeAlternate, &mut p);
            for (cx, cy, from) in [(x, y, 180.0), (x + w - d, y, 270.0), (x + w - d, y + h - d, 0.0), (x, y + h - d, 90.0)] {
                GdipAddPathArcI(p, cx, cy, d, d, from, 90.0);
            }
            GdipClosePathFigure(p);
        }
        p
    }

    fn fill(&self, r: RECT, round: i32, c: u32) {
        let (p, mut b) = (self.shape(r, round), std::ptr::null_mut());
        unsafe {
            GdipCreateSolidFill(0xFF000000 | c, &mut b);
            GdipFillPath(self.0, b as _, p);
            GdipDeleteBrush(b as _);
            GdipDeletePath(p);
        }
    }

    fn line(&self, r: RECT, round: i32, width: f32, c: u32) {
        let (p, mut b) = (self.shape(r, round), std::ptr::null_mut());
        unsafe {
            GdipCreatePen1(0xFF000000 | c, width, UnitPixel, &mut b);
            GdipDrawPath(self.0, b, p);
            GdipDeletePen(b);
            GdipDeletePath(p);
        }
    }

    fn tick(&self, r: RECT, c: u32) {
        let (w, mut b) = ((r.right - r.left) as f32, std::ptr::null_mut());
        let at = |x: f32, y: f32| PointF { X: r.left as f32 + w * x, Y: r.top as f32 + w * y };
        unsafe {
            GdipCreatePen1(0xFF000000 | c, w / 8.0, UnitPixel, &mut b);
            GdipDrawLines(self.0, b, [at(0.24, 0.5), at(0.43, 0.68), at(0.75, 0.32)].as_ptr(), 3);
            GdipDeletePen(b);
        }
    }
}

/// The pictures on the room buttons.
fn scenes() -> &'static [usize; 3] {
    static ALL: OnceLock<[usize; 3]> = OnceLock::new();
    ALL.get_or_init(|| {
        std::array::from_fn(|n| {
            let p = Box::leak(Box::new(pages::scene(n))); // drawn for as long as the app runs
            let mut b = std::ptr::null_mut();
            unsafe { GdipCreateBitmapFromScan0(p.w as i32, p.h as i32, p.w as i32 * 4, 0x22009, Some(p.bgra.as_ptr()), &mut b) }; // 32 bits, no alpha
            b as usize
        })
    })
}

/// Paints a button. What it is stands in its user data, see `control`.
unsafe fn paint(d: &NMCUSTOMDRAW) {
    unsafe {
        let c = d.hdr.hwndFrom;
        let mark = GetWindowLongPtrW(c, GWLP_USERDATA);
        let (state, r) = (d.uItemState.0, d.rc);
        let (down, off, focus, hot) = (state & 1 != 0, state & 4 != 0, state & 0x10 != 0, state & 0x40 != 0);
        // Windows hides the focus frame until someone uses the keyboard
        let focus = focus && send(c, WM_QUERYUISTATE, 0, 0) as u32 & UISF_HIDEFOCUS == 0;
        let on = send(c, BM_GETCHECK, 0, 0) == 1;
        let one = (r.bottom - r.top).max(24) / 24;
        FillRect(d.hdc, &r, brush());
        let mut g = std::ptr::null_mut();
        GdipCreateFromHDC(d.hdc, &mut g);
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        GdipSetInterpolationMode(g, InterpolationModeHighQualityBicubic);
        let pen = Pen(g);
        let inner = |v: i32| RECT { left: r.left + v, top: r.top + v, right: r.right - v, bottom: r.bottom - v };
        let lift = |c: u32| if down { c - 0x080808 } else if hot { c + 0x0A0A0A } else { c };
        let (mut words, mut ink, mut how) = (r, TEXT, DT_CENTER);
        match mark {
            3 => {
                let side = (r.bottom - r.top) * 3 / 4;
                let top = r.top + (r.bottom - r.top - side) / 2;
                let b = RECT { left: r.left + 1, top, right: r.left + 1 + side, bottom: top + side };
                pen.fill(b, side / 5, if on { lift(WARM) } else { lift(PLATE) });
                if on {
                    pen.tick(b, BACK);
                } else {
                    pen.line(b, side / 5, 1.0, 0x6F6A75);
                }
                (words.left, how) = (b.right + side / 2, DT_LEFT);
            }
            10.. => {
                let tall = (r.right - r.left) * 7 / 12;
                let b = RECT { bottom: r.top + tall, ..r };
                GdipDrawImageRectI(g, scenes()[(mark - 10) as usize] as _, b.left, b.top, b.right - b.left, tall);
                if on || hot || focus {
                    pen.line(b, 2, 2.0, if on || focus { WARM } else { GREY });
                }
                (words.top, ink) = (b.bottom, if on { WARM } else { TEXT });
            }
            _ => {
                let fill = match mark { 2 => WARM, 4 if on => 0x5A4326, _ => PLATE };
                pen.fill(r, 6 * one, lift(fill));
                ink = match mark { 2 => BACK, 4 if on => 0xFFD9A3, _ => TEXT };
            }
        }
        if focus && mark < 10 {
            pen.line(if mark == 3 { r } else { inner(2) }, 5 * one, 1.5 * one as f32, if mark == 2 { BACK } else { WARM });
        }
        GdipDeleteGraphics(g);
        let mut text = [0u16; 128];
        let n = GetWindowTextW(c, &mut text) as usize;
        let old = SelectObject(d.hdc, HGDIOBJ(send(c, WM_GETFONT, 0, 0) as _));
        SetBkMode(d.hdc, TRANSPARENT);
        SetTextColor(d.hdc, colour(if off { 0x77727C } else { ink }));
        DrawTextW(d.hdc, &mut text[..n], &mut words, how | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS);
        SelectObject(d.hdc, old);
    }
}

unsafe extern "system" fn on_window(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_COMMAND => {
            let (id, code) = (w.0 & 0xFFFF, w.0 >> 16);
            if id == IDCANCEL.0 as usize {
                post(WM_COMMAND, pages::ESCAPE, 0);
            } else if id > ID && code == 0 {
                post(WM_COMMAND, id - ID, 0);
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            post(WM_COMMAND, pages::CLOSE, 0);
            LRESULT(0)
        }
        // Enter presses the page's main button, wherever the keyboard is
        DM_GETDEFID => LRESULT(match unsafe { GetWindowLongPtrW(h, GWLP_USERDATA) } { 0 => 0, id => id | 0x534B << 16 }),
        WM_NOTIFY if !plain() => {
            let d = unsafe { &*(l.0 as *const NMCUSTOMDRAW) };
            if d.hdr.code as i32 == -12 && d.dwDrawStage.0 == 1 {
                unsafe { paint(d) };
                return LRESULT(4); // painted, nothing left for Windows to do
            }
            LRESULT(0)
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN | WM_CTLCOLOREDIT if !plain() => unsafe {
            let dc = HDC(w.0 as _);
            let small = GetWindowLongPtrW(HWND(l.0 as _), GWLP_USERDATA) == 5;
            SetTextColor(dc, colour(if small { GREY } else { TEXT }));
            SetBkColor(dc, colour(BACK));
            LRESULT(brush().0 as isize)
        },
        WM_SETFOCUS => {
            // the window itself got the keyboard, as after switching back to it: give it to the main button
            unsafe { _ = GetDlgItem(Some(h), GetWindowLongPtrW(h, GWLP_USERDATA) as i32).and_then(|c| SetFocus(Some(c))) };
            LRESULT(0)
        }
        WM_ACTIVATE => {
            post(crate::win::MSG_WINDOWS, 0, 0);
            unsafe { DefWindowProcW(h, msg, w, l) }
        }
        WM_DPICHANGED => {
            post(crate::win::MSG_DPI, 0, 0);
            unsafe { DefWindowProcW(h, msg, w, l) }
        }
        // the room rests while the window is minimised
        WM_SIZE => {
            post(crate::win::MSG_WINDOWS, 0, 0);
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(h, msg, w, l) },
    }
}
