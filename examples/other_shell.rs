//! Stands in for Explorer on the build machines, as RustyFiles does on real ones: the windows that Explorer has for the
//! desktop, without icons, and over them a see-through one of its own that gets every click. "A folder" is one of its folders.
#[cfg(windows)]
fn main() -> windows::core::Result<()> {
    use windows::Win32::{Foundation::*, UI::{HiDpi::*, WindowsAndMessaging::*}};
    use windows::core::{PCWSTR, w};
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
    static READY: AtomicBool = AtomicBool::new(false);
    unsafe extern "system" fn plain(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        // a click brings a window to the front, but a desktop stays where it is
        if msg == WM_WINDOWPOSCHANGING && READY.load(Relaxed) {
            unsafe { (*(l.0 as *mut WINDOWPOS)).flags |= SWP_NOZORDER };
        }
        unsafe { DefWindowProcW(h, msg, w, l) }
    }
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
        let (wide, high) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let window = |class: PCWSTR, title: PCWSTR, ex: WINDOW_EX_STYLE, style: WINDOW_STYLE, w: i32, h: i32, parent: Option<HWND>| {
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(plain), lpszClassName: class, ..Default::default() });
            CreateWindowExW(ex, class, title, style, 0, 0, w, h, parent, None, None, None)
        };
        let progman = window(w!("Progman"), w!("Program Manager"), WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP, WS_POPUP | WS_VISIBLE, wide, high, None)?;
        window(w!("SHELLDLL_DefView"), w!(""), Default::default(), WS_CHILD | WS_VISIBLE, 0, 0, Some(progman))?;
        let desk = window(w!("OtherShell"), w!("The desktop"), WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP, WS_POPUP | WS_VISIBLE, wide, high - 1, None)?;
        let folder = window(w!("OtherShell"), w!("A folder"), Default::default(), WS_POPUP | WS_VISIBLE, 100, 100, None)?;
        for h in [folder, desk, progman] {
            SetWindowPos(h, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE)?;
        }
        READY.store(true, Relaxed);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}

#[cfg(not(windows))]
fn main() {}
