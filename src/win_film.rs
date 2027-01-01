//! YouTube's player in Windows' own browser engine, drawn into a place among our pictures. Edge WebView2 wants a thread
//! with a message loop that is its own, and a minute after the last video it is gone again, with all its processes.
use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::Mutex;
use tonearm::{log::log, mine::Mine, tube::{HOST, PAGE}};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows62::Win32::Foundation::*;
use windows62::Win32::System::Com::*;
use windows62::Win32::System::LibraryLoader::GetModuleHandleW;
use windows62::Win32::UI::Shell::SHCreateMemStream;
use windows62::Win32::UI::WindowsAndMessaging::*;
use windows62::core::{Error, HSTRING, IUnknown, Interface, PWSTR, Result, w};

/// Where and what to play.
pub struct Want {
    /// Our visual, counted, from another version of the library that it came with.
    visual: IUnknown,
    size: (i32, i32),
    /// Lays the player on the sleeve, and says what it plays.
    pub scripts: [String; 2],
}

// SAFETY: DirectComposition's objects may be used from every thread.
unsafe impl Send for Want {}

impl Want {
    /// `visual` is a COM object.
    pub fn new(visual: &impl windows::core::Interface, size: (i32, i32), scripts: [String; 2]) -> Option<Want> {
        // SAFETY: a COM pointer is the same in both versions of the library; the clone counts it.
        let visual = unsafe { IUnknown::from_raw_borrowed(&visual.as_raw())?.clone() };
        Some(Want { visual, size, scripts })
    }
}

enum Thread {
    None,
    Starting,
    /// Its window.
    At(isize),
}

static WANT: Mutex<(Option<Want>, Thread)> = Mutex::new((None, Thread::None));
/// What the page says: "ready" or "error" with the video, and then why.
pub static SAID: Mutex<Vec<String>> = Mutex::new(vec![]);

const LOOK: u32 = WM_APP;
const HIDE: usize = 1;
const LEAVE: usize = 2;

/// Plays this, or nothing. `news` is called, from another thread, when there is something in `SAID`.
pub fn ask(want: Option<Want>, news: fn()) {
    let mut w = WANT.lock().unwrap();
    let wanted = want.is_some();
    w.0 = want;
    match w.1 {
        // SAFETY: a message with nothing in it
        Thread::At(h) => unsafe { _ = PostMessageW(Some(HWND(h as *mut c_void)), LOOK, WPARAM(0), LPARAM(0)) },
        Thread::None if wanted => {
            w.1 = Thread::Starting;
            std::thread::spawn(move || {
                loop {
                    // SAFETY: everything in there stays on this thread
                    let r = unsafe { live(news) };
                    VIEW.take();
                    let mut w = WANT.lock().unwrap();
                    // a wish may have come while it was closing
                    if r.inspect_err(|e| log(&format!("no video: {:#x}", e.code().0))).is_err() || w.0.is_none() {
                        *w = (None, Thread::None);
                        return;
                    }
                    w.1 = Thread::Starting;
                }
            });
        }
        _ => {}
    }
}

#[derive(Default)]
struct View {
    window: HWND,
    control: Option<(ICoreWebView2CompositionController, ICoreWebView2Controller, ICoreWebView2)>,
    /// The page is there.
    open: bool,
    on: Option<IUnknown>,
}

thread_local!(static VIEW: RefCell<View> = RefCell::default());

unsafe fn live(news: fn()) -> Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let inst: HINSTANCE = GetModuleHandleW(None)?.into();
        // the second time it is there already
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(on_message), hInstance: inst, lpszClassName: w!("TonearmFilm"), ..Default::default() });
        let window = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("TonearmFilm"), None, WS_POPUP, 0, 0, 0, 0, None, None, Some(inst), None)?;
        VIEW.with_borrow_mut(|v| v.window = window);
        WANT.lock().unwrap().1 = Thread::At(window.0 as isize);
        make(window, news)?;
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if let Some((c, base, _)) = VIEW.with_borrow_mut(|v| v.control.take()) {
            _ = c.SetRootVisualTarget(None);
            _ = base.Close();
        }
        Ok(())
    }
}

/// Ends the thread, for now or for good.
fn give_up(window: HWND, what: &str, news: fn()) {
    log(&format!("no video: {what}"));
    WANT.lock().unwrap().0 = None;
    SAID.lock().unwrap().push("gone".into());
    news();
    // SAFETY: our own window
    unsafe { _ = DestroyWindow(window) };
}

unsafe fn make(window: HWND, news: fn()) -> Result<()> {
    let options = CoreWebView2EnvironmentOptions::default();
    // The tab in the browser has the media keys. And nothing above our hidden window hides what it plays.
    unsafe { options.set_additional_browser_arguments("--disable-features=HardwareMediaKeyHandling,CalculateNativeWinOcclusion --autoplay-policy=no-user-gesture-required".into()) };
    let folder = HSTRING::from(Mine::folder().join("WebView2").as_path());
    let made = CreateCoreWebView2CompositionControllerCompletedHandler::create(Box::new(move |r, c| {
        if let Err(e) = r.and_then(|_| unsafe { furnish(c.ok_or(Error::from(E_POINTER))?, news) }) {
            give_up(window, &format!("{:#x}", e.code().0), news);
        }
        Ok(())
    }));
    let there = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |r, e: Option<ICoreWebView2Environment>| {
        let go = || unsafe {
            r?;
            let e = e.ok_or(Error::from(E_POINTER))?;
            e.cast::<ICoreWebView2Environment3>()?.CreateCoreWebView2CompositionController(window, &made)
        };
        if let Err(e) = go() {
            give_up(window, &format!("{:#x}", e.code().0), news);
        }
        Ok(())
    }));
    let r = unsafe { CreateCoreWebView2EnvironmentWithOptions(None, &folder, &ICoreWebView2EnvironmentOptions::from(options), &there) };
    if let Err(e) = &r {
        // Windows 11 has it; an old Windows 10 may not
        give_up(window, &format!("WebView2 {:#x}", e.code().0), news);
    }
    Ok(())
}

unsafe fn furnish(c: ICoreWebView2CompositionController, news: fn()) -> Result<()> {
    unsafe {
        let base: ICoreWebView2Controller = c.cast()?;
        // one pixel of the page is one of the screen
        let fine: ICoreWebView2Controller3 = c.cast()?;
        fine.SetShouldDetectMonitorScaleChanges(false)?;
        fine.SetRasterizationScale(1.0)?;
        fine.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR::default())?;
        let web = base.CoreWebView2()?;
        let s = web.Settings()?;
        s.SetAreDevToolsEnabled(false)?;
        s.SetAreDefaultContextMenusEnabled(false)?;
        s.SetIsStatusBarEnabled(false)?;
        let environment = web.cast::<ICoreWebView2_2>()?.Environment()?;
        let mut token = 0;
        let here = HSTRING::from(format!("https://{HOST}/"));
        web.AddWebResourceRequestedFilter(&here, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)?;
        web.add_WebResourceRequested(&WebResourceRequestedEventHandler::create(Box::new(move |_, a| {
            let page = SHCreateMemStream(Some(PAGE.as_bytes()));
            a.ok_or(Error::from(E_POINTER))?.SetResponse(&environment.CreateWebResourceResponse(page.as_ref(), 200, w!("OK"), w!("Content-Type: text/html; charset=utf-8"))?)
        })), &mut token)?;
        web.add_WebMessageReceived(&WebMessageReceivedEventHandler::create(Box::new(move |_, a| {
            let mut text = PWSTR::null();
            a.ok_or(Error::from(E_POINTER))?.TryGetWebMessageAsString(&mut text)?;
            SAID.lock().unwrap().push(take_pwstr(text));
            news();
            Ok(())
        })), &mut token)?;
        // our page only: a click can't get to it, but a page inside it might try
        web.add_NewWindowRequested(&NewWindowRequestedEventHandler::create(Box::new(|_, a| a.ok_or(Error::from(E_POINTER))?.SetHandled(true))), &mut token)?;
        web.add_NavigationCompleted(&NavigationCompletedEventHandler::create(Box::new(|_, _| {
            VIEW.with_borrow_mut(|v| v.open = true);
            look();
            Ok(())
        })), &mut token)?;
        web.add_ProcessFailed(&ProcessFailedEventHandler::create(Box::new(move |_, a| {
            let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
            a.ok_or(Error::from(E_POINTER))?.ProcessFailedKind(&mut kind)?;
            if [COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED, COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED, COREWEBVIEW2_PROCESS_FAILED_KIND_FRAME_RENDER_PROCESS_EXITED].contains(&kind) {
                give_up(VIEW.with_borrow(|v| v.window), "its process ended", news);
            }
            Ok(())
        })), &mut token)?;
        web.Navigate(&here)?;
        VIEW.with_borrow_mut(|v| v.control = Some((c, base, web)));
        Ok(())
    }
}

/// Does what is wanted now.
fn look() {
    let Some((c, base, web, window)) = VIEW.with_borrow(|v| v.control.clone().filter(|_| v.open).map(|(c, b, w)| (c, b, w, v.window))) else { return };
    let run = |s: &str| unsafe { _ = web.ExecuteScript(&HSTRING::from(s), None) };
    let want = WANT.lock().unwrap();
    // SAFETY: on the thread that made them
    unsafe {
        match &want.0 {
            Some(w) => {
                _ = KillTimer(Some(window), HIDE);
                _ = KillTimer(Some(window), LEAVE);
                if VIEW.with_borrow(|v| v.on.as_ref() != Some(&w.visual)) {
                    _ = c.SetRootVisualTarget(&w.visual).inspect_err(|e| log(&format!("no place for a video: {:#x}", e.code().0)));
                    VIEW.with_borrow_mut(|v| v.on = Some(w.visual.clone()));
                }
                _ = base.SetBounds(RECT { left: 0, top: 0, right: w.size.0, bottom: w.size.1 });
                _ = base.SetIsVisible(true);
                w.scripts.iter().for_each(|s| run(s));
            }
            None => {
                run("stop()");
                SetTimer(Some(window), HIDE, 600, None); // after it has faded out
                SetTimer(Some(window), LEAVE, 60_000, None);
            }
        }
    }
}

unsafe extern "system" fn on_message(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        LOOK => look(),
        WM_TIMER => unsafe {
            _ = KillTimer(Some(h), w.0);
            if WANT.lock().unwrap().0.is_some() {
            } else if w.0 == LEAVE {
                _ = DestroyWindow(h);
            } else if let Some((_, base, _)) = VIEW.with_borrow(|v| v.control.clone()) {
                _ = base.SetIsVisible(false);
            }
        },
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        _ => return unsafe { DefWindowProcW(h, m, w, l) },
    }
    LRESULT(0)
}
