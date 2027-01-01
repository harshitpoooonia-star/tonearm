//! YouTube's player in the system's own web view, right above the room and below the glass. A minute after the last video
//! it is gone again, with its processes.
use super::*;
use objc2_web_kit::*;
use tonearm::tube::{self, HOST, PAGE as FILM_PAGE, Tab};

define_class!(
    /// Clicks go through to the room: one on the video opens its page in the browser.
    #[unsafe(super(WKWebView, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    struct Web;

    impl Web {
        #[unsafe(method(hitTest:))]
        fn hit(&self, _: CGPoint) -> *mut NSView {
            std::ptr::null_mut()
        }

        #[unsafe(method(acceptsFirstResponder))]
        fn first(&self) -> bool {
            false
        }
    }
);

define_class!(
    /// Hears what the page says.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    struct Ear;

    unsafe impl NSObjectProtocol for Ear {}

    unsafe impl WKScriptMessageHandler for Ear {
        #[unsafe(method(userContentController:didReceiveScriptMessage:))]
        fn said(&self, _: &WKUserContentController, m: &WKScriptMessage) {
            if let Ok(s) = unsafe { m.body() }.downcast::<NSString>() {
                heard(s.to_string());
            }
        }
    }

    unsafe impl WKNavigationDelegate for Ear {
        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        fn ended(&self, _: &WKWebView) {
            heard("gone ".into());
        }
    }
);

fn heard(said: String) {
    REEL.with_borrow_mut(|r| r.said.push(said));
    news();
}

#[derive(Default)]
struct Reel {
    web: Option<(Retained<Web>, Retained<Ear>)>,
    /// The page is there.
    open: bool,
    /// The room it lies on, what it was last asked to do, and whether it can be seen.
    on: Option<(Retained<NSView>, [String; 2], bool)>,
    /// Videos that YouTube wouldn't play here.
    no: Vec<String>,
    said: Vec<String>,
    /// The port for the browser is taken.
    deaf: bool,
    leave: Option<Retained<NSTimer>>,
}

thread_local!(static REEL: RefCell<Reel> = RefCell::default());
/// The controller, which lives as long as the app.
static TO: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// From any thread: has the main thread look at what is new.
fn news() {
    let to = TO.load(Relaxed) as *const AnyObject;
    unsafe {
        let _: () = msg_send![to, performSelectorOnMainThread: sel!(film:), withObject: std::ptr::null::<AnyObject>(), waitUntilDone: false];
    }
}

/// Opens or closes the door for the browser.
pub fn listen(on: bool, to: &Controller) {
    TO.store(to as *const Controller as usize, Relaxed);
    if !on {
        let had = LINK.tab().is_some();
        LINK.close();
        if had {
            news(); // its song is over for us
        }
        return;
    }
    let r = LINK.open(news);
    REEL.with_borrow_mut(|reel| {
        if let Err(e) = &r && !reel.deaf {
            log(&format!("can't hear the browser: {e}"));
        }
        reel.deaf = r.is_err();
    });
}

/// Another try for every video.
pub fn forgive() {
    REEL.with_borrow_mut(|r| r.no.clear());
}

/// Whether this room has a video on its sleeve.
pub fn is_on(view: &NSView) -> bool {
    REEL.with_borrow(|r| r.on.as_ref().is_some_and(|o| o.2 && *o.0 == *view))
}

/// Plays this tab's video on that room's sleeve, or nothing.
pub fn follow(tab: Option<Tab>, d: Option<&Display>, to: &Controller) {
    REEL.with_borrow_mut(|r| {
        r.hear();
        let want = tab.filter(|t| !r.no.contains(&t.id)).zip(d).and_then(|(t, d)| {
            let ([x, y, w, h], on) = tube::sleeve(d.at);
            let all = d.view.frame();
            let at = rect(all.origin.x + x as f64, all.origin.y + all.size.height - (y + h) as f64, w as f64, h as f64);
            (w.min(h) >= tube::LEAST).then(|| (d.view.clone(), at, [tube::place(on), t.script()]))
        });
        match want {
            Some((view, at, scripts)) => {
                if r.on.as_ref().is_some_and(|o| o.0 == view && o.1 == scripts) {
                    return;
                }
                if let Some(t) = r.leave.take() {
                    t.invalidate();
                }
                let web = r.web.get_or_insert_with(|| make(to.mtm())).0.clone();
                let same = r.on.take().filter(|o| o.0 == view);
                if same.is_none() {
                    web.removeFromSuperview();
                    web.setAlphaValue(0.0);
                    if let Some(v) = unsafe { view.superview() } {
                        v.addSubview_positioned_relativeTo(&web, NSWindowOrderingMode::Above, Some(&view));
                    }
                }
                web.setFrame(at);
                r.on = Some((view, scripts, same.is_some_and(|o| o.2)));
                r.go();
            }
            None if r.on.is_some() => {
                r.on = None;
                r.run("stop()");
                r.fade(0.0, 0.4);
                r.leave = Some(unsafe { NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(60.0, to, sel!(filmOver:), None, false) });
            }
            None => {}
        }
    });
}

/// Nothing has played for a minute.
pub fn over() {
    REEL.with_borrow_mut(Reel::close);
}

impl Reel {
    fn close(&mut self) {
        (self.on, self.open) = (None, false);
        if let Some((w, _)) = self.web.take() {
            w.removeFromSuperview();
        }
    }

    fn hear(&mut self) {
        for said in std::mem::take(&mut self.said) {
            match said.split_once(' ').unwrap_or((&said, "")) {
                ("open", _) => {
                    self.open = true;
                    self.go();
                }
                ("ready", _) => {
                    if let Some(o) = self.on.as_mut().filter(|o| !o.2) {
                        o.2 = true;
                        self.fade(1.0, 0.5);
                    }
                }
                ("error", said) => {
                    let (id, why) = said.split_once(' ').unwrap_or((said, ""));
                    log(&format!("YouTube won't play this video here: {why}"));
                    self.no.push(id.into());
                }
                ("gone", _) => {
                    log("no video: its process ended");
                    self.close(); // the next song starts a new one
                }
                _ => {}
            }
        }
    }

    fn go(&self) {
        if let Some(o) = self.on.as_ref().filter(|_| self.open) {
            o.1.iter().for_each(|s| self.run(s));
        }
    }

    fn run(&self, script: &str) {
        if let Some((w, _)) = &self.web {
            unsafe { w.evaluateJavaScript_completionHandler(&NSString::from_str(script), None) };
        }
    }

    fn fade(&self, to: f64, seconds: f64) {
        if let Some((w, _)) = &self.web {
            NSAnimationContext::beginGrouping();
            NSAnimationContext::currentContext().setDuration(seconds);
            let soft: Retained<NSView> = unsafe { msg_send![&**w, animator] };
            soft.setAlphaValue(to);
            NSAnimationContext::endGrouping();
        }
    }
}

fn make(mtm: MainThreadMarker) -> (Retained<Web>, Retained<Ear>) {
    unsafe {
        let ear: Retained<Ear> = msg_send![Ear::alloc(mtm), init];
        let c = WKWebViewConfiguration::new(mtm);
        c.setMediaTypesRequiringUserActionForPlayback(WKAudiovisualMediaTypes::None);
        c.userContentController().addScriptMessageHandler_name(ProtocolObject::from_ref(&*ear), ns_string!("tonearm"));
        let w: Retained<Web> = msg_send![Web::alloc(mtm), initWithFrame: rect(0.0, 0.0, 480.0, 480.0), configuration: &*c];
        // the room shows around the tilted sleeve
        w.setValue_forKey(Some(&NSNumber::new_bool(false)), ns_string!("drawsBackground"));
        w.setNavigationDelegate(Some(ProtocolObject::from_ref(&*ear)));
        w.loadHTMLString_baseURL(&NSString::from_str(FILM_PAGE), NSURL::URLWithString(&NSString::from_str(&format!("https://{HOST}/"))).as_deref());
        (w, ear)
    }
}
