//! macOS: Core Animation layers just above the wallpaper. The window server turns the record;
//! this process only wakes for a new track, a click, or the arm's next step.
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, Message, class, define_class, msg_send, sel};
use objc2_app_kit::*;
use objc2_core_foundation::{CFData, CFRetained, CGFloat, CGPoint, CGRect, CGSize};
use objc2_core_graphics::*;
use objc2_foundation::*;
use objc2_quartz_core::*;
use tonearm::{apple, deck::*, light::Art, log::log, room::*, scene::*, settings::*, spotify::*};
use std::cell::{Cell, OnceCell, RefCell};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ptr::NonNull;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};
use std::time::Duration;

#[link(name = "ServiceManagement", kind = "framework")]
unsafe extern "C" {}

// ---------------------------------------------------------------- drawing

struct Display {
    window: Retained<NSWindow>,
    back: Retained<CALayer>,
    arm: Retained<CALayer>,
    label: Retained<CALayer>,
    spindle: Retained<CALayer>,
    lyric: Retained<CALayer>,
}

struct Screen {
    displays: Vec<Display>,
    target: Retained<Controller>,
    timer: Option<Retained<NSTimer>>,
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> CGRect {
    CGRect::new(CGPoint::new(x, y), CGSize::new(w, h))
}

/// Layer changes happen exactly as written, with no implied animations.
fn plainly(f: impl FnOnce()) {
    CATransaction::begin();
    CATransaction::setDisableActions(true);
    f();
    CATransaction::commit();
}

fn image(p: &Picture) -> Option<CFRetained<CGImage>> {
    let data = CFData::from_bytes(&p.bgra);
    let provider = CGDataProvider::with_cf_data(Some(&data))?;
    let space = unsafe { CGColorSpace::with_name(Some(kCGColorSpaceSRGB)) }?;
    let info = CGBitmapInfo(CGImageAlphaInfo::PremultipliedFirst.0 | CGImageByteOrderInfo::Order32Little.0);
    unsafe { CGImage::new(p.w, p.h, 8, 32, p.w * 4, Some(&space), info, Some(&provider), std::ptr::null(), true, CGColorRenderingIntent::RenderingIntentDefault) }
}

fn put(layer: &CALayer, image: &CGImage, fade: f64) {
    if fade > 0.0 && unsafe { layer.contents() }.is_some() {
        let t = CATransition::new();
        t.setType(unsafe { kCATransitionFade });
        t.setDuration(fade);
        layer.addAnimation_forKey(&t, Some(ns_string!("fade")));
    }
    unsafe { layer.setContents(Some(image.as_ref())) };
}

fn letters(line: &str, next: &str, size: f64) -> Option<Vec<u8>> {
    let (w, h) = LYRIC_SIZE;
    let mut px = vec![0u8; w * h];
    let c = unsafe { CGBitmapContextCreate(px.as_mut_ptr() as _, w, h, 8, w, CGColorSpace::new_device_gray().as_deref(), CGImageAlphaInfo::None.0) }?;
    let centred = NSMutableParagraphStyle::new();
    centred.setAlignment(NSTextAlignment::Center);
    let how = NSStringDrawingOptions::UsesLineFragmentOrigin;
    let parts: Vec<_> = [(line, size, 1.0), (next, size.min(82.0) * 0.55, 0.55)]
        .into_iter()
        .filter(|p| !p.0.is_empty())
        .map(|(text, size, grey)| {
            let (font, color) = (NSFont::systemFontOfSize_weight(size, unsafe { NSFontWeightSemibold }), NSColor::colorWithWhite_alpha(grey, 1.0));
            let keys = unsafe { [NSFontAttributeName, NSForegroundColorAttributeName, NSParagraphStyleAttributeName] };
            let looks = NSDictionary::<NSString, AnyObject>::from_slices(&keys, &[font.as_ref(), color.as_ref(), centred.as_ref()]);
            let t = unsafe { NSAttributedString::new_with_attributes(&NSString::from_str(text), &looks) };
            let tall = t.boundingRectWithSize_options_context(CGSize::new(w as f64, 0.0), how, None).size.height.ceil();
            (t, tall)
        })
        .collect();
    let all = parts.iter().map(|p| p.1 + 14.0).sum::<f64>() - 14.0;
    let mut top = h as f64 - ((h as f64 - all) / 2.0).max(0.0);
    NSGraphicsContext::saveGraphicsState_class();
    NSGraphicsContext::setCurrentContext(Some(&NSGraphicsContext::graphicsContextWithCGContext_flipped(&c, false)));
    for (t, tall) in &parts {
        t.drawWithRect_options_context(rect(0.0, top - tall, w as f64, *tall), how, None);
        top -= tall + 14.0;
    }
    NSGraphicsContext::restoreGraphicsState_class();
    drop(c);
    Some(px)
}

/// A flat layer laid into the room, in perspective.
fn tilted(on: &[(f32, f32); 4], (w, h): (usize, usize), parent: &CALayer) -> Retained<CALayer> {
    let (w, h, m) = (w as f64, h as f64, square_to_quad(on));
    let l = CALayer::new();
    l.setAnchorPoint(CGPoint::new(0.0, 0.0));
    l.setBounds(rect(0.0, 0.0, w, h));
    l.setPosition(CGPoint::new(0.0, 0.0));
    l.setTransform(CATransform3D {
        m11: m[0] / w, m12: m[3] / w, m13: 0.0, m14: m[6] / w,
        m21: m[1] / h, m22: m[4] / h, m23: 0.0, m24: m[7] / h,
        m31: 0.0, m32: 0.0, m33: 1.0, m34: 0.0,
        m41: m[2], m42: m[5], m43: 0.0, m44: 1.0,
    });
    parent.addSublayer(&l);
    l
}

impl Display {
    fn new(screen: &NSScreen, windowed: bool, mtm: MainThreadMarker) -> Self {
        // shortcut: one size, a third of the room's own; make it resizable if people ask
        let frame = if windowed { rect(0.0, 0.0, 960.0, 600.0) } else { screen.frame() };
        let style = if windowed { NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Miniaturizable } else { NSWindowStyleMask::Borderless };
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(NSWindow::alloc(mtm), frame, style, NSBackingStoreType::Buffered, false)
        };
        unsafe { window.setReleasedWhenClosed(false) };
        if windowed {
            window.setTitle(ns_string!("Tonearm"));
            window.center();
        } else {
            window.setLevel(CGWindowLevelForKey(CGWindowLevelKey::DesktopWindowLevelKey) as isize);
            window.setCollectionBehavior(NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::Stationary | NSWindowCollectionBehavior::IgnoresCycle);
            window.setIgnoresMouseEvents(true);
            window.setHasShadow(false);
            window.setCanHide(false); // hiding the app is about its window, not the desktop
        }
        window.setRestorable(false);
        window.setOpaque(false);
        window.setBackgroundColor(Some(&NSColor::clearColor()));

        let (k, x, y) = fit(frame.size.width, frame.size.height);
        let root = CALayer::new();
        root.setFrame(rect(0.0, 0.0, frame.size.width, frame.size.height));
        root.setMasksToBounds(true);
        // The room counts pixels from the top. Not set on the root, where AppKit manages it.
        let flip = CALayer::new();
        flip.setFrame(root.bounds());
        flip.setGeometryFlipped(true);
        root.addSublayer(&flip);
        let room = CALayer::new();
        room.setAnchorPoint(CGPoint::new(0.0, 0.0));
        room.setBounds(rect(0.0, 0.0, W as f64, H as f64));
        room.setPosition(CGPoint::new(x, y));
        room.setTransform(CATransform3D::new_scale(k, k, 1.0));
        flip.addSublayer(&room);

        let layer = |r: CGRect, parent: &CALayer| {
            let l = CALayer::new();
            l.setFrame(r);
            parent.addSublayer(&l);
            l
        };
        let back = layer(rect(0.0, 0.0, W as f64, H as f64), &room);
        let lyric = tilted(&LYRIC, LYRIC_SIZE, &room);
        let [x0, y0, x1, y1] = CROP.map(|v| v as f64);
        let arm = layer(rect(x0, y0, x1 - x0, y1 - y0), &room);
        let n = LABEL_SIZE as f64;
        let tilt = tilted(&LABEL, (LABEL_SIZE, LABEL_SIZE), &room);
        let label = layer(rect(0.0, 0.0, n, n), &tilt);
        let [x0, y0, x1, y1] = SPINDLE.map(|v| v as f64);
        let spindle = layer(rect(x0, y0, x1 - x0, y1 - y0), &room);

        let view = NSView::initWithFrame(NSView::alloc(mtm), rect(0.0, 0.0, frame.size.width, frame.size.height));
        view.setLayer(Some(&root));
        view.setWantsLayer(true);
        window.setContentView(Some(&view));
        window.orderFrontRegardless();
        Display { window, back, arm, label, spindle, lyric }
    }
}

const TURN: &str = "transform.rotation.z";

impl Stage for Screen {
    fn room(&mut self, r: &Room) {
        let (Some(back), Some(label), Some(spindle)) = (image(&r.back), image(&r.label), image(&r.spindle)) else { return };
        plainly(|| {
            for d in &self.displays {
                put(&d.back, &back, 0.8);
                put(&d.label, &label, 0.8);
                put(&d.spindle, &spindle, 0.8);
            }
        });
    }

    fn arm(&mut self, p: &Picture, quick: bool) {
        let Some(arm) = image(p) else { return };
        plainly(|| self.displays.iter().for_each(|d| put(&d.arm, &arm, if quick { 0.06 } else { 0.5 })));
    }

    fn letters(&mut self, line: &str, next: &str, size: f64) -> Vec<u8> {
        letters(line, next, size).unwrap_or_else(|| vec![0; LYRIC_SIZE.0 * LYRIC_SIZE.1])
    }

    fn lyric(&mut self, p: Option<&Picture>) {
        let words = p.and_then(image);
        plainly(|| {
            for d in &self.displays {
                let t = CATransition::new();
                t.setType(unsafe { kCATransitionFade });
                t.setDuration(0.25);
                d.lyric.addAnimation_forKey(&t, Some(ns_string!("fade")));
                unsafe { d.lyric.setContents(words.as_deref().map(|w| w.as_ref())) };
            }
        });
    }

    fn spin(&mut self, on: bool) {
        let path = NSString::from_str(TURN);
        let still = NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion();
        plainly(|| {
            for d in &self.displays {
                if on && !still {
                    let from = d.label.valueForKeyPath(&path).and_then(|v| v.downcast::<NSNumber>().ok()).map_or(0.0, |v| v.doubleValue());
                    let a = CABasicAnimation::animationWithKeyPath(Some(&path));
                    unsafe {
                        a.setFromValue(Some(&NSNumber::new_f64(from)));
                        a.setToValue(Some(&NSNumber::new_f64(from + std::f64::consts::TAU)));
                    }
                    a.setDuration(1.8); // 33 1/3 rpm
                    a.setRepeatCount(f32::INFINITY);
                    // Plenty for a slow label, and half the work of the default rate.
                    a.setPreferredFrameRateRange(CAFrameRateRange { minimum: 24.0, maximum: 30.0, preferred: 30.0 });
                    d.label.addAnimation_forKey(&a, Some(ns_string!("turn")));
                } else {
                    // stop where it is, not where it started
                    if let Some(now) = unsafe { d.label.presentationLayer() }.and_then(|p| p.valueForKeyPath(&path)) {
                        unsafe { d.label.setValue_forKeyPath(Some(&now), &path) };
                    }
                    d.label.removeAnimationForKey(ns_string!("turn"));
                }
            }
        });
    }

    fn wake(&mut self, after: Option<Duration>) {
        if let Some(t) = self.timer.take() {
            t.invalidate();
        }
        self.timer = after.map(|t| {
            let s = t.as_secs_f64();
            let timer = unsafe { NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(s, &self.target, sel!(tick:), None, false) };
            timer.setTolerance((s * 0.1).min(0.1)); // lets the system group our wake with others, and keeps lyrics on time
            timer
        });
    }
}

// ---------------------------------------------------------------- what is playing

#[derive(Clone, Copy, PartialEq)]
enum Player {
    Spotify,
    Music,
}

/// Whether macOS lets us talk to a player.
const UNKNOWN: u8 = 0;
const ASKING: u8 = 1;
const ALLOWED: u8 = 2;
const REFUSED: u8 = 3;

#[link(name = "CoreServices", kind = "framework")]
unsafe extern "C" {
    fn AEDeterminePermissionToAutomateTarget(target: *const std::ffi::c_void, class: u32, id: u32, ask: u8) -> i32;
}

impl Player {
    fn id(self) -> &'static str {
        match self {
            Player::Spotify => "com.spotify.client",
            Player::Music => "com.apple.Music",
        }
    }

    fn trust(self) -> &'static AtomicU8 {
        static TRUST: [AtomicU8; 2] = [AtomicU8::new(UNKNOWN), AtomicU8::new(UNKNOWN)];
        &TRUST[self as usize]
    }

    /// Asking a closed app a question would open it.
    fn running(self) -> bool {
        !NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(self.id())).is_empty()
    }

    fn ask(self, what: &str) -> Option<Retained<NSAppleEventDescriptor>> {
        // without permission this would stop the whole app behind macOS's question
        if !self.running() || self.trust().load(Relaxed) != ALLOWED {
            return None;
        }
        let source = format!("with timeout of 3 seconds\ntell application id \"{}\"\n{what}\nend tell\nend timeout", self.id());
        let script = NSAppleScript::initWithSource(NSAppleScript::alloc(), &NSString::from_str(&source))?;
        let mut error = None;
        let r = unsafe { script.executeAndReturnError(Some(&mut error)) };
        error.is_none().then_some(r)
    }
}

enum Cover {
    None,
    Link(String),
    /// The player has no picture, but Apple's catalogue may.
    Search(String),
    Data(Retained<NSData>),
}

fn text(d: &NSAppleEventDescriptor, i: isize) -> String {
    d.descriptorAtIndex(i).and_then(|d| d.stringValue()).map(|s| s.to_string()).unwrap_or_default()
}

fn number(d: &NSAppleEventDescriptor, i: isize) -> f64 {
    d.descriptorAtIndex(i).map_or(0.0, |d| d.doubleValue())
}

fn seconds(v: f64) -> Duration {
    Duration::try_from_secs_f64(v).unwrap_or_default()
}

/// The track, without its picture, and where to get the picture.
fn query(p: Player) -> Option<(Track, Cover)> {
    let d = p.ask(match p {
        Player::Spotify => "set t to current track\nreturn {player state is playing, name of t, artist of t, (duration of t) / 1000, player position, artwork url of t, album of t}",
        Player::Music => {
            "set t to current track\nset a to \"\"\ntry\nset a to raw data of artwork 1 of t\nend try\nset p to 0\ntry\nset p to player position\nend try\nset w to \"\"\ntry\nset w to lyrics of t\nend try\nreturn {player state is playing, name of t, artist of t, duration of t, p, a, album of t, w}"
        }
    })?;
    let playing = d.descriptorAtIndex(1)?.booleanValue() != 0;
    let track = Track { title: text(&d, 2), artist: text(&d, 3), album: text(&d, 7), words: text(&d, 8), playing, length: seconds(number(&d, 4)), position: seconds(number(&d, 5)), ..Default::default() };
    let cover = match p {
        Player::Spotify => Some(text(&d, 6)).filter(|u| u.starts_with("https://")).map_or(Cover::None, Cover::Link),
        Player::Music => d.descriptorAtIndex(6).map(|d| d.data()).filter(|d| d.length() > 64).map_or(Cover::None, Cover::Data),
    };
    Some((track, cover))
}

/// Without permission to ask the player, its announcement still says what is playing.
fn announced(info: &NSDictionary) -> Track {
    let get = |k: &str| info.objectForKey(&NSString::from_str(k));
    let s = |k: &str| get(k).and_then(|v| v.downcast::<NSString>().ok()).map(|s| s.to_string()).unwrap_or_default();
    let n = |k: &str| get(k).and_then(|v| v.downcast::<NSNumber>().ok()).map_or(0.0, |v| v.doubleValue());
    Track {
        title: s("Name"),
        artist: s("Artist"),
        album: s("Album"),
        playing: s("Player State") == "Playing",
        length: seconds(n("Duration").max(n("Total Time")) / 1000.0),
        position: seconds(n("Playback Position")),
        ..Default::default()
    }
}

fn id_of(bytes: &[u8]) -> u64 {
    let mut h = DefaultHasher::new();
    bytes.hash(&mut h);
    h.finish().max(1)
}

fn decode(data: &NSData) -> Option<Art> {
    let rep = NSBitmapImageRep::imageRepWithData(data)?;
    let cg = rep.CGImage()?;
    let (w, h) = (CGImage::width(Some(&cg)) as f64, CGImage::height(Some(&cg)) as f64);
    let size = (w.min(h) as usize).min(640);
    if size == 0 {
        return None;
    }
    let mut px = vec![0u8; size * size * 4];
    let space = unsafe { CGColorSpace::with_name(Some(kCGColorSpaceSRGB)) }?;
    let c = unsafe { CGBitmapContextCreate(px.as_mut_ptr() as _, size, size, 8, size * 4, Some(&space), CGImageAlphaInfo::NoneSkipLast.0) }?;
    CGContext::set_interpolation_quality(Some(&c), CGInterpolationQuality::High);
    let k = size as CGFloat / w.min(h);
    CGContext::draw_image(Some(&c), rect((size as f64 - w * k) / 2.0, (size as f64 - h * k) / 2.0, w * k, h * k), Some(&cg));
    drop(c);
    Some(Art { size, rgb: px.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect() })
}

// ---------------------------------------------------------------- Spotify on other devices

struct Native;

static SPOTIFY: Remote<Native> = Remote::new(Native);

#[link(name = "Security", kind = "framework")]
unsafe extern "C" {
    static kSecClass: &'static NSString;
    static kSecClassGenericPassword: &'static NSString;
    static kSecAttrService: &'static NSString;
    static kSecValueData: &'static NSString;
    static kSecReturnData: &'static NSString;
    fn SecItemAdd(q: &NSDictionary<NSString, AnyObject>, out: *mut *mut NSData) -> i32;
    fn SecItemDelete(q: &NSDictionary<NSString, AnyObject>) -> i32;
    fn SecItemCopyMatching(q: &NSDictionary<NSString, AnyObject>, out: *mut *mut NSData) -> i32;
    fn CC_SHA256(data: *const u8, n: u32, out: *mut u8) -> *mut u8;
    fn getentropy(out: *mut u8, n: usize) -> i32;
}

/// Our one keychain entry, plus one more property of it.
fn vault(more: Option<(&NSString, &AnyObject)>) -> Retained<NSDictionary<NSString, AnyObject>> {
    let mut keys = unsafe { vec![kSecClass, kSecAttrService] };
    let mut values: Vec<&AnyObject> = vec![unsafe { kSecClassGenericPassword }.as_ref(), ns_string!("Tonearm Spotify").as_ref()];
    if let Some((k, v)) = more {
        keys.push(k);
        values.push(v);
    }
    NSDictionary::from_slices(&keys, &values)
}

impl System for Native {
    fn http(&self, method: &str, url: &str, bearer: Option<&str>, form: &str) -> (u16, String) {
        let Some(url) = NSURL::URLWithString(&NSString::from_str(url)) else { return Default::default() };
        let q = NSMutableURLRequest::requestWithURL(&url);
        q.setHTTPMethod(&NSString::from_str(method));
        if method != "GET" {
            q.setHTTPBody(Some(&NSData::with_bytes(form.as_bytes())));
        }
        q.setValue_forHTTPHeaderField(Some(ns_string!("application/x-www-form-urlencoded")), ns_string!("Content-Type"));
        if let Some(t) = bearer {
            q.setValue_forHTTPHeaderField(Some(&NSString::from_str(&format!("Bearer {t}"))), ns_string!("Authorization"));
        }
        let (tell, hear) = std::sync::mpsc::channel();
        let done = RcBlock::new(move |data: *mut NSData, r: *mut NSURLResponse, _: *mut NSError| {
            let status = unsafe { r.as_ref() }.and_then(|r| r.downcast_ref::<NSHTTPURLResponse>()).map_or(0, |r| r.statusCode() as u16);
            let body = unsafe { data.as_ref() }.map(|d| String::from_utf8_lossy(&d.to_vec()).into_owned()).unwrap_or_default();
            _ = tell.send((status, body));
        });
        let session = NSURLSession::sessionWithConfiguration(&NSURLSessionConfiguration::ephemeralSessionConfiguration());
        unsafe { session.dataTaskWithRequest_completionHandler(&q, &done) }.resume();
        session.finishTasksAndInvalidate();
        hear.recv_timeout(Duration::from_secs(30)).unwrap_or_default()
    }

    fn random(&self) -> [u8; 32] {
        let mut b = [0; 32];
        // Signing in without real randomness would not be safe.
        assert_eq!(unsafe { getentropy(b.as_mut_ptr(), 32) }, 0);
        b
    }

    fn sha256(&self, data: &[u8]) -> [u8; 32] {
        let mut b = [0; 32];
        unsafe { CC_SHA256(data.as_ptr(), data.len() as u32, b.as_mut_ptr()) };
        b
    }

    fn browse(&self, url: &str) {
        _ = std::process::Command::new("/usr/bin/open").arg(url).status();
    }

    fn keep(&self, secret: Option<&str>) -> bool {
        let gone = unsafe { SecItemDelete(&vault(None)) } == 0;
        let Some(s) = secret else { return gone };
        let data = NSData::with_bytes(s.as_bytes());
        unsafe { SecItemAdd(&vault(Some((kSecValueData, data.as_ref()))), std::ptr::null_mut()) == 0 }
    }

    fn kept(&self) -> Option<String> {
        let mut out = std::ptr::null_mut();
        let yes = NSNumber::new_bool(true);
        let status = unsafe { SecItemCopyMatching(&vault(Some((kSecReturnData, yes.as_ref()))), &mut out) };
        let data = unsafe { Retained::from_raw(out) }.filter(|_| status == 0)?;
        Some(String::from_utf8_lossy(&data.to_vec()).into_owned())
    }
}

// ---------------------------------------------------------------- the app

struct App {
    deck: Deck,
    screen: Screen,
    off: Vec<String>,
    /// The user put the room away for now.
    hidden: bool,
    /// The first time ever that it runs.
    first: bool,
    /// The run before this one ended without a goodbye.
    broke: bool,
    update: Option<String>,
}

/// The newer version that was found.
static UPDATE: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

impl App {
    fn play(&mut self, t: Track) {
        self.deck.play(t, clock(), &mut self.screen);
    }

    fn save(&self) {
        let d = NSUserDefaults::standardUserDefaults();
        for (r, v) in ROWS.iter().zip(self.deck.set) {
            d.setInteger_forKey(v as isize, &NSString::from_str(r.key));
        }
        unsafe { d.setObject_forKey(Some(&NSString::from_str(&self.off.join("|"))), ns_string!("DisplaysOff")) };
    }

    fn changed(&mut self) {
        self.save();
        self.deck.refresh(clock(), &mut self.screen);
    }

    fn rebuild(&mut self, mtm: MainThreadMarker) {
        for d in self.screen.displays.drain(..) {
            d.window.close();
        }
        let windowed = self.deck.set[WINDOWED] == 1;
        for s in NSScreen::screens(mtm).iter().take(if self.hidden { 0 } else if windowed { 1 } else { usize::MAX }) {
            if windowed || !self.off.contains(&s.localizedName().to_string()) {
                self.screen.displays.push(Display::new(&s, windowed, mtm));
            }
        }
        self.deck.redraw(clock(), &mut self.screen);
    }

    fn notice(&self) -> Option<(String, &'static str)> {
        notice(refused(), self.broke, self.update.as_deref(), self.deck.track.title.is_empty())
    }

    fn look_again(&mut self) {
        let covered = !self.screen.displays.iter().any(|d| d.window.occlusionState().contains(NSWindowOcclusionState::Visible));
        self.deck.cover(covered, clock(), &mut self.screen);
    }
}

#[derive(Default)]
struct State {
    app: RefCell<Option<App>>,
    player: Cell<Option<Player>>,
    /// The picture being fetched, so a late answer for an old track is ignored.
    wanted: Cell<u64>,
    item: OnceCell<Retained<NSStatusItem>>,
    monitor: OnceCell<Retained<AnyObject>>,
    settings: RefCell<Option<Retained<NSWindow>>>,
    /// When the player was last asked where it is in the track.
    asked: Cell<Duration>,
    /// What the window says is playing.
    told: RefCell<(String, bool, Option<(String, &'static str)>)>,
}

/// Tags of the settings controls. The others are menu commands.
const ROW: isize = 200;
const CONNECT: isize = 10;
const DISCONNECT: isize = 11;
const OPEN_DASHBOARD: isize = 12;
const CLIENT: isize = 20;
const STATUS: isize = 21;
const TITLE: isize = 22;
const NOTICE: isize = 23;

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = State]
    struct Controller;

    unsafe impl NSObjectProtocol for Controller {}

    unsafe impl NSApplicationDelegate for Controller {
        #[unsafe(method(applicationDidFinishLaunching:))]
        fn launched(&self, _: &NSNotification) {
            self.start();
        }

        /// A click on the Dock icon, or opening the app again.
        #[unsafe(method(applicationShouldHandleReopen:hasVisibleWindows:))]
        fn reopened(&self, _: &NSApplication, _: bool) -> bool {
            if self.ivars().app.try_borrow().is_ok_and(|a| a.as_ref().is_some_and(|a| a.hidden)) {
                self.run(6);
            }
            self.front();
            true
        }

        #[unsafe(method(applicationWillTerminate:))]
        fn leaving(&self, _: &NSNotification) {
            log(tonearm::log::QUIT);
        }
    }

    unsafe impl NSMenuDelegate for Controller {
        #[unsafe(method(menuNeedsUpdate:))]
        fn menu_needs_update(&self, menu: &NSMenu) {
            self.fill(menu);
        }
    }

    impl Controller {
        #[unsafe(method(tick:))]
        fn tick(&self, _: &NSTimer) {
            self.sync();
            self.with(|a| a.deck.tick(clock(), &mut a.screen));
        }

        #[unsafe(method(spotify:))]
        fn spotify(&self, n: &NSNotification) {
            self.heard(Player::Spotify, n);
        }

        #[unsafe(method(music:))]
        fn music(&self, n: &NSNotification) {
            self.heard(Player::Music, n);
        }

        #[unsafe(method(occlusion:))]
        fn occlusion(&self, _: &NSNotification) {
            self.with(App::look_again);
        }

        #[unsafe(method(screens:))]
        fn screens(&self, _: &NSNotification) {
            let mtm = self.mtm();
            self.with(|a| a.rebuild(mtm));
        }

        #[unsafe(method(command:))]
        fn command(&self, item: &NSMenuItem) {
            self.run(item.tag());
        }

        /// macOS has said whether we may talk to a player.
        #[unsafe(method(allowed:))]
        fn allowed(&self, _: Option<&AnyObject>) {
            self.look();
            self.with(|_| ()); // says so if it was refused
        }

        #[unsafe(method(woke:))]
        fn woke(&self, _: &NSNotification) {
            self.look();
        }

        /// The answer about a newer version is in.
        #[unsafe(method(news:))]
        fn news(&self, _: Option<&AnyObject>) {
            self.with(|a| a.update = UPDATE.lock().unwrap().take());
        }

        /// Closing the room's own window puts the room away.
        #[unsafe(method(closing:))]
        fn closing(&self, n: &NSNotification) {
            let w = n.object().and_then(|o| o.downcast::<NSWindow>().ok());
            self.with(|a| a.hidden |= a.screen.displays.iter().any(|d| Some(&d.window) == w.as_ref()));
        }

        /// A sign-in has ended one way or the other: show how it went.
        #[unsafe(method(signedIn:))]
        fn signed_in(&self, _: Option<&AnyObject>) {
            self.settings();
        }

        #[unsafe(method(setting:))]
        fn setting(&self, c: &NSControl) {
            let (tag, list) = (c.tag(), c.downcast_ref::<NSPopUpButton>());
            let v = list.map_or(c.integerValue(), |l| l.indexOfSelectedItem());
            match ROWS.get((tag - ROW) as usize) {
                Some(r) if (0..r.options.len() as isize).contains(&v) => self.with(|a| {
                    a.deck.set[(tag - ROW) as usize] = v as u8;
                    a.changed();
                    if tag - ROW == WINDOWED as isize {
                        a.hidden = false;
                        a.rebuild(self.mtm());
                    }
                }),
                _ => self.run(tag),
            }
        }
    }
);

impl Controller {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(State::default());
        unsafe { msg_send![super(this), init] }
    }

    fn with(&self, f: impl FnOnce(&mut App)) {
        let mut words = None;
        if let Ok(mut a) = self.ivars().app.try_borrow_mut()
            && let Some(a) = a.as_mut()
        {
            f(a);
            words = a.deck.lookup();
            self.tell(a.deck.track.name(), a.deck.track.playing, a.notice());
        }
        if let Some(url) = words {
            self.look_up(url);
        }
    }

    /// Brings an open window in line with the player.
    fn tell(&self, name: String, playing: bool, notice: Option<(String, &'static str)>) {
        let now = (name, playing, notice);
        if *self.ivars().told.borrow() == now {
            return;
        }
        if let Some(v) = self.ivars().settings.borrow().as_ref().and_then(|w| w.contentView()) {
            if let Some(t) = v.viewWithTag(TITLE).and_then(|v| v.downcast::<NSTextField>().ok()) {
                t.setStringValue(&NSString::from_str(title(&now.0)));
            }
            if let Some(b) = v.viewWithTag(1).and_then(|v| v.downcast::<NSButton>().ok()) {
                b.setTitle(if playing { ns_string!("Pause") } else { ns_string!("Play") });
            }
            let (text, help) = now.2.clone().unwrap_or_default();
            if let Some(t) = v.viewWithTag(NOTICE).and_then(|v| v.downcast::<NSTextField>().ok()) {
                t.setStringValue(&NSString::from_str(&text));
            }
            if let Some(b) = v.viewWithTag(16).and_then(|v| v.downcast::<NSButton>().ok()) {
                b.setTitle(&NSString::from_str(help));
                b.setHidden(help.is_empty());
            }
        }
        self.ivars().told.replace(now);
    }

    /// The button next to the notice.
    fn help(&self) {
        let news = self.ivars().app.try_borrow().is_ok_and(|a| a.as_ref().is_some_and(|a| a.update.is_some()));
        let broke = self.ivars().app.try_borrow().is_ok_and(|a| a.as_ref().is_some_and(|a| a.broke));
        if refused() {
            Native.browse("x-apple.systempreferences:com.apple.preference.security?Privacy_Automation");
        } else if news {
            Native.browse(PAGE);
        } else if broke {
            self.run(9);
            self.with(|a| a.broke = false);
        } else {
            // Music is on every Mac
            _ = std::process::Command::new("/bin/sh").args(["-c", "open -b com.spotify.client || open -b com.apple.Music"]).spawn();
        }
    }

    /// Asks macOS, which asks the user the first time. That can take as long as the user likes, so not on the main thread.
    fn may_ask(&self, p: Player) {
        if !p.running() || matches!(p.trust().load(Relaxed), ASKING | ALLOWED) {
            return;
        }
        p.trust().store(ASKING, Relaxed);
        self.on_the_side(sel!(allowed:), move || {
            let target = NSAppleEventDescriptor::descriptorWithBundleIdentifier(&NSString::from_str(p.id()));
            let desc: *const std::ffi::c_void = unsafe { msg_send![&target, aeDesc] };
            const ANY: u32 = u32::from_be_bytes(*b"****");
            let answer = unsafe { AEDeterminePermissionToAutomateTarget(desc, ANY, ANY, 1) };
            log(&format!("permission to ask {}: {answer}", p.id()));
            p.trust().store(match answer { 0 => ALLOWED, -1743 => REFUSED, _ => UNKNOWN }, Relaxed);
        });
    }

    /// Finds out what is playing from the players that are open.
    fn look(&self) {
        for p in [Player::Spotify, Player::Music] {
            if let Some((t, c)) = query(p) {
                let playing = t.playing;
                self.ivars().player.set(Some(p));
                self.show(t, c);
                if playing {
                    break;
                }
            }
        }
    }

    /// Shows the window, new or already open.
    fn front(&self) {
        let open = self.ivars().settings.borrow().clone().filter(|w| w.isVisible());
        let Some(w) = open else { return self.settings() };
        #[allow(deprecated)] // the replacement needs macOS 14
        NSApplication::sharedApplication(self.mtm()).activateIgnoringOtherApps(true);
        w.makeKeyAndOrderFront(None);
    }

    /// The menus every Mac app has. Without Edit, not even Command-V works in the window.
    fn menus(&self) {
        let mtm = self.mtm();
        let bar = NSMenu::new(mtm);
        let mine = [("Settings…", Some(sel!(command:)), ","), ("", None, ""), ("Hide Tonearm", Some(sel!(hide:)), "h"), ("Quit Tonearm", Some(sel!(terminate:)), "q")];
        let edit = [("Cut", Some(sel!(cut:)), "x"), ("Copy", Some(sel!(copy:)), "c"), ("Paste", Some(sel!(paste:)), "v"), ("Select All", Some(sel!(selectAll:)), "a")];
        let window = [("Minimize", Some(sel!(performMiniaturize:)), "m"), ("Close", Some(sel!(performClose:)), "w")];
        for (name, rows) in [("Tonearm", &mine[..]), ("Edit", &edit), ("Window", &window)] {
            let m = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str(name));
            for (text, does, key) in rows {
                if does.is_none() {
                    m.addItem(&NSMenuItem::separatorItem(mtm));
                    continue;
                }
                let i = unsafe { m.addItemWithTitle_action_keyEquivalent(&NSString::from_str(text), *does, &NSString::from_str(key)) };
                if *does == Some(sel!(command:)) {
                    unsafe { i.setTarget(Some(self)) };
                    i.setTag(5);
                }
            }
            let top = NSMenuItem::new(mtm);
            top.setSubmenu(Some(&m));
            bar.addItem(&top);
        }
        NSApplication::sharedApplication(mtm).setMainMenu(Some(&bar));
    }

    // Not inside `with`: that one is generic, and calling itself from its own closure would never stop compiling.
    fn look_up(&self, url: String) {
        let (me, link) = (self.retain(), url.clone());
        self.fetch(&link, move |d| me.with(|a| a.deck.answer(&url, &String::from_utf8_lossy(&d.to_vec()), clock(), &mut a.screen)));
    }

    fn run(&self, tag: isize) {
        let mtm = self.mtm();
        match tag {
            1 => self.act(Touch::PlayPause),
            2 => self.act(Touch::Next),
            3 => self.control(Command::Previous),
            4 => self.act(Touch::Lamp),
            5 => self.front(),
            6 => self.with(|a| {
                a.hidden = !a.hidden;
                a.rebuild(mtm);
            }),
            15 => {
                set_at_login(false);
                self.with(|a| {
                    a.deck.set = load(|_| None);
                    a.off.clear();
                    a.save();
                    a.rebuild(mtm);
                });
                self.settings();
            }
            16 => self.help(),
            8 => NSApplication::sharedApplication(mtm).terminate(None),
            9 => Native.browse(&tonearm::log::path().with_file_name("").to_string_lossy()),
            CONNECT => self.connect(),
            DISCONNECT => self.on_the_side(sel!(signedIn:), || SPOTIFY.disconnect()),
            OPEN_DASHBOARD => Native.browse(DASHBOARD),
            7 => set_at_login(!at_login()),
            100..200 => {
                let Some(s) = NSScreen::screens(mtm).iter().nth(tag as usize - 100) else { return };
                let name = s.localizedName().to_string();
                self.with(|a| {
                    match a.off.iter().position(|n| *n == name) {
                        Some(i) => _ = a.off.remove(i),
                        None => a.off.push(name),
                    }
                    a.save();
                    a.rebuild(mtm);
                });
            }
            _ => {}
        }
    }

    /// Players don't announce it when someone jumps around in a track, so while there are lyrics, ask now and then.
    fn sync(&self) {
        let sung = self.ivars().app.try_borrow().is_ok_and(|a| a.as_ref().is_some_and(|a| a.deck.singing()));
        let now = clock();
        if sung && now.saturating_sub(self.ivars().asked.get()) > Duration::from_secs(10) {
            self.ivars().asked.set(now);
            if let Some(at) = self.ivars().player.get().and_then(|p| p.ask("get player position")) {
                self.with(|a| a.deck.seek(seconds(at.doubleValue()), a.deck.track.length, clock()));
            }
        }
    }

    fn settings(&self) {
        let mtm = self.mtm();
        if let Some(w) = self.ivars().settings.take() {
            w.close();
        }
        let Some((set, off, first, notice)) = self.ivars().app.try_borrow().ok().and_then(|a| a.as_ref().map(|a| (a.deck.set, a.off.clone(), a.first, a.notice()))) else { return };
        let screens = NSScreen::screens(mtm);
        let notes = ROWS.iter().filter(|r| !r.note.is_empty()).count();
        let connected = SPOTIFY.connected();
        // the room on the left, everything else on the right
        let left = 36.0 * ROWS.len() as f64 + 42.0 * notes as f64;
        let right = 36.0 * (screens.len() + 1) as f64 + if connected { 100.0 } else { 176.0 };
        let top = 150.0;
        let tall = top + left.max(right) + 64.0;
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(NSWindow::alloc(mtm), rect(0.0, 0.0, 880.0, tall), NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Miniaturizable, NSBackingStoreType::Buffered, false)
        };
        unsafe { window.setReleasedWhenClosed(false) };
        window.setRestorable(false);
        window.setTitle(ns_string!("Tonearm"));
        let Some(view) = window.contentView() else { return };
        let mut y = tall - top - 26.0;
        let check = |text: &str, x: f64, y: f64, tag: isize, on: bool| {
            let b = unsafe { NSButton::checkboxWithTitle_target_action(&NSString::from_str(text), Some(self), Some(sel!(setting:)), mtm) };
            b.setFrame(rect(x, y, 400.0, 24.0));
            b.setTag(tag);
            b.setIntegerValue(on as isize);
            view.addSubview(&b);
        };
        for (i, r) in ROWS.iter().enumerate() {
            let label = NSString::from_str(r.label);
            if r.options == ON_OFF {
                check(r.label, 20.0, y, ROW + i as isize, set[i] == 1);
            } else {
                let l = NSTextField::labelWithString(&label, mtm);
                l.setFrame(rect(20.0, y + 1.0, 170.0, 20.0));
                view.addSubview(&l);
                let p = NSPopUpButton::initWithFrame_pullsDown(NSPopUpButton::alloc(mtm), rect(200.0, y - 2.0, 220.0, 26.0), false);
                r.options.iter().for_each(|o| p.addItemWithTitle(&NSString::from_str(o)));
                p.selectItemAtIndex(set[i] as isize);
                p.setTag(ROW + i as isize);
                unsafe {
                    p.setTarget(Some(self));
                    p.setAction(Some(sel!(setting:)));
                }
                p.setAccessibilityLabel(Some(&label));
                view.addSubview(&p);
            }
            y -= 36.0;
            if !r.note.is_empty() {
                let n = NSTextField::wrappingLabelWithString(&NSString::from_str(r.note), mtm);
                n.setFont(Some(&NSFont::systemFontOfSize(11.0)));
                n.setTextColor(Some(&NSColor::secondaryLabelColor()));
                n.setFrame(rect(20.0, y - 10.0, 400.0, 34.0));
                view.addSubview(&n);
                y -= 42.0;
            }
        }
        let mut y = tall - top - 26.0;
        for (i, s) in screens.iter().enumerate() {
            let n = s.localizedName().to_string();
            check(&format!("Show on {n}"), 460.0, y, 100 + i as isize, !off.contains(&n));
            y -= 36.0;
        }
        check("Start Tonearm when I log in", 460.0, y, 7, at_login());
        let words = |text: &str, x: f64, y: f64, tall: f64, small: bool| {
            let l = NSTextField::wrappingLabelWithString(&NSString::from_str(text), mtm);
            if small {
                l.setFont(Some(&NSFont::systemFontOfSize(11.0)));
                l.setTextColor(Some(&NSColor::secondaryLabelColor()));
            }
            l.setFrame(rect(x, y, 400.0, tall));
            view.addSubview(&l);
            l
        };
        let button = |text: &str, x: f64, y: f64, w: f64, tag: isize| {
            let b = unsafe { NSButton::buttonWithTitle_target_action(&NSString::from_str(text), Some(self), Some(sel!(setting:)), mtm) };
            b.setFrame(rect(x, y, w, 28.0));
            b.setTag(tag);
            view.addSubview(&b);
        };
        y -= 32.0;
        words("Spotify on other devices", 460.0, y, 20.0, false);
        if connected {
            y -= 32.0;
            button("Disconnect", 456.0, y, 110.0, DISCONNECT);
        } else {
            y -= 62.0;
            words(&format!("Optional, needs Premium. Controls Spotify on your phone or speakers. In the dashboard, create an app with the redirect address {REDIRECT} and paste its Client ID here."), 460.0, y, 58.0, true);
            y -= 34.0;
            let id = NSTextField::textFieldWithString(ns_string!(""), mtm);
            id.setPlaceholderString(Some(ns_string!("Client ID")));
            id.setFrame(rect(460.0, y + 2.0, 200.0, 24.0));
            id.setTag(CLIENT);
            view.addSubview(&id);
            button("Connect", 664.0, y, 90.0, CONNECT);
            button("Dashboard", 756.0, y, 108.0, OPEN_DASHBOARD);
        }
        y -= 34.0;
        words(&SPOTIFY.status(), 460.0, y, 30.0, true).setTag(STATUS);
        let (name, playing, _) = self.ivars().told.borrow().clone();
        let t = NSTextField::labelWithString(&NSString::from_str(title(&name)), mtm);
        t.setFont(Some(&NSFont::boldSystemFontOfSize(14.0)));
        t.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        t.setFrame(rect(20.0, tall - 40.0, if first { 290.0 } else { 840.0 }, 22.0));
        t.setTag(TITLE);
        view.addSubview(&t);
        button("Previous", 14.0, tall - 80.0, 96.0, 3);
        button(if playing { "Pause" } else { "Play" }, 108.0, tall - 80.0, 96.0, 1);
        button("Next", 202.0, tall - 80.0, 96.0, 2);
        if first {
            words(WELCOME, 330.0, tall - 76.0, 56.0, false);
        }
        let (text, help) = notice.unwrap_or_default();
        words(&text, 20.0, tall - 128.0, 36.0, false).setTag(NOTICE);
        button(help, 680.0, tall - 124.0, 184.0, 16);
        if let Some(b) = view.viewWithTag(16) {
            b.setHidden(help.is_empty());
        }
        words("Closing this window leaves the turntable on your desktop. Click Tonearm in the Dock or the menu bar to get back here.", 20.0, 14.0, 32.0, true);
        if let Some(b) = view.subviews().lastObject() {
            b.setFrame(rect(20.0, 14.0, 420.0, 32.0));
        }
        button("Reset to Defaults", 456.0, 16.0, 142.0, 15);
        button("Open Log Folder", 600.0, 16.0, 136.0, 9);
        button("Quit Tonearm", 740.0, 16.0, 124.0, 8);
        window.center();
        #[allow(deprecated)] // the replacement needs macOS 14
        NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
        window.makeKeyAndOrderFront(None);
        window.makeFirstResponder(None); // not the Client ID box: its blinking caret costs more than the whole room
        self.ivars().settings.replace(Some(window));
    }

    fn start(&self) {
        let mtm = self.mtm();
        let d = NSUserDefaults::standardUserDefaults();
        let set = load(|k| {
            let k = NSString::from_str(k);
            d.objectForKey(&k).map(|_| d.integerForKey(&k).clamp(0, 255) as u8)
        });
        let off = d.stringForKey(ns_string!("DisplaysOff")).map(|s| s.to_string()).unwrap_or_default();
        let off = off.split('|').filter(|s| !s.is_empty()).map(Into::into).collect();
        let screen = Screen { displays: vec![], target: self.retain(), timer: None };
        *self.ivars().app.borrow_mut() = Some(App { deck: Deck::new(set), screen, off, hidden: false, first: d.objectForKey(ns_string!("Scene")).is_none(), broke: BROKE.load(Relaxed) == 1, update: None });

        let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
        if let Some(b) = item.button(mtm) {
            b.setImage(NSImage::imageWithSystemSymbolName_accessibilityDescription(ns_string!("record.circle"), Some(ns_string!("Tonearm"))).as_deref());
        }
        let menu = NSMenu::new(mtm);
        menu.setAutoenablesItems(false);
        menu.setDelegate(Some(ProtocolObject::from_ref(self)));
        item.setMenu(Some(&menu));
        _ = self.ivars().item.set(item);

        unsafe {
            let players = NSDistributedNotificationCenter::defaultCenter();
            players.addObserver_selector_name_object(self, sel!(spotify:), Some(ns_string!("com.spotify.client.PlaybackStateChanged")), None);
            players.addObserver_selector_name_object(self, sel!(music:), Some(ns_string!("com.apple.Music.playerInfo")), None);
            let c = NSNotificationCenter::defaultCenter();
            c.addObserver_selector_name_object(self, sel!(occlusion:), Some(NSWindowDidChangeOcclusionStateNotification), None);
            c.addObserver_selector_name_object(self, sel!(closing:), Some(NSWindowWillCloseNotification), None);
            NSWorkspace::sharedWorkspace().notificationCenter().addObserver_selector_name_object(self, sel!(woke:), Some(NSWorkspaceDidWakeNotification), None);
            c.addObserver_selector_name_object(self, sel!(screens:), Some(NSApplicationDidChangeScreenParametersNotification), None);
        }
        // Sees clicks other apps receive, so nothing of ours ever sits on top of the desktop icons.
        let me = self.retain();
        let block = RcBlock::new(move |e: NonNull<NSEvent>| me.clicked(unsafe { e.as_ref() }));
        if let Some(m) = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(NSEventMask::LeftMouseDown, &block) {
            _ = self.ivars().monitor.set(m);
        }
        // and clicks in the room's own window, when it has one
        let me = self.retain();
        let block = RcBlock::new(move |e: NonNull<NSEvent>| {
            me.clicked(unsafe { e.as_ref() });
            e.as_ptr()
        });
        if let Some(m) = unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::LeftMouseDown, &block) } {
            std::mem::forget(m); // for as long as the app runs
        }

        self.with(|a| a.rebuild(mtm));
        self.menus();
        if !opened_at_login() {
            self.settings();
        }
        for p in [Player::Spotify, Player::Music] {
            self.may_ask(p);
        }
        self.with(|a| a.save());
        if set[UPDATES] == 1 {
            self.on_the_side(sel!(news:), || *UPDATE.lock().unwrap() = newer(&Native.http("GET", LATEST, None, "").1));
        }
        log("running");
    }

    fn heard(&self, p: Player, n: &NSNotification) {
        let Some(info) = n.userInfo() else { return };
        // the dictionary is only read, and only with string keys
        let said = announced(unsafe { info.cast_unchecked() });
        // A second player pausing or closing must not take over from the one that is playing.
        let other = self.ivars().player.get().is_some_and(|q| q != p);
        let busy = self.ivars().app.try_borrow().is_ok_and(|a| a.as_ref().is_some_and(|a| a.deck.track.playing));
        if other && busy && !said.playing {
            return;
        }
        self.ivars().player.set(Some(p));
        self.may_ask(p);
        let (t, c) = query(p).unwrap_or((said, Cover::None));
        self.show(t, c);
    }

    fn show(&self, mut t: Track, c: Cover) {
        let c = match c {
            Cover::None if self.ivars().player.get() == Some(Player::Music) && !t.title.is_empty() => Cover::Search(apple::search(&t)),
            c => c,
        };
        let id = match &c {
            Cover::None => 0,
            Cover::Link(u) | Cover::Search(u) => id_of(u.as_bytes()),
            Cover::Data(d) => id_of(&d.to_vec()),
        };
        self.ivars().wanted.set(id);
        let same = self.ivars().app.try_borrow().ok().and_then(|a| a.as_ref().filter(|a| a.deck.track.art_id == id).map(|a| a.deck.track.art.clone()));
        if let Some(art) = same {
            (t.art_id, t.art) = (id, art);
            return self.with(|a| a.play(t));
        }
        match c {
            Cover::Data(d) => {
                t.art = decode(&d);
                t.art_id = if t.art.is_some() { id } else { 0 };
                self.with(|a| a.play(t));
            }
            Cover::None => self.with(|a| a.play(t)),
            Cover::Link(u) => {
                self.keep_sleeve(t);
                self.fetch_cover(&u, id);
            }
            Cover::Search(u) => {
                let (me, asked) = (self.retain(), t.clone());
                self.keep_sleeve(t);
                self.fetch(&u, move |d| match apple::cover(&String::from_utf8_lossy(&d.to_vec()), &asked) {
                    Some(link) => me.fetch_cover(&link, id),
                    None => me.sleeve(id, None),
                });
            }
        }
    }

    /// Plays a track with the old sleeve still up, until the new one has arrived.
    fn keep_sleeve(&self, mut t: Track) {
        self.with(|a| {
            (t.art_id, t.art) = (a.deck.track.art_id, a.deck.track.art.clone());
            a.play(t);
        });
    }

    fn fetch_cover(&self, link: &str, id: u64) {
        let me = self.retain();
        self.fetch(link, move |data| me.sleeve(id, decode(data)));
    }

    /// Changes the sleeve, or blanks it, unless another track has started meanwhile.
    fn sleeve(&self, id: u64, art: Option<Art>) {
        if self.ivars().wanted.get() == id {
            self.with(|a| {
                let mut t = a.deck.now_playing(clock());
                (t.art_id, t.art) = (if art.is_some() { id } else { 0 }, art);
                a.play(t);
            });
        }
    }

    fn fetch(&self, link: &str, got: impl Fn(&NSData) + 'static) {
        let Some(url) = NSURL::URLWithString(&NSString::from_str(link)) else { return };
        let session = unsafe {
            NSURLSession::sessionWithConfiguration_delegate_delegateQueue(&NSURLSessionConfiguration::ephemeralSessionConfiguration(), None, Some(&NSOperationQueue::mainQueue()))
        };
        let done = RcBlock::new(move |data: *mut NSData, _: *mut NSURLResponse, _: *mut NSError| {
            // a failed request counts as an empty answer
            got(unsafe { data.as_ref() }.unwrap_or(&NSData::new()));
        });
        unsafe { session.dataTaskWithURL_completionHandler(&url, &done) }.resume();
        session.finishTasksAndInvalidate();
    }

    /// Asks the player on this Mac first. Spotify's own service is for when that is not possible.
    fn control(&self, c: Command) {
        let p = self.ivars().player.get().filter(|p| p.running());
        let what = match c {
            Command::PlayPause => "playpause".into(),
            Command::Next => "next track".into(),
            Command::Previous => "previous track".into(),
            Command::Seek(t) => format!("set player position to {}", t.as_secs()),
        };
        if p.is_some_and(|p| p.ask(&what).is_some()) {
            if let Command::Seek(t) = c {
                self.with(|a| {
                    a.deck.seek(t, a.deck.track.length, clock());
                    a.deck.tick(clock(), &mut a.screen);
                });
            }
        } else if p.is_some_and(|p| p.trust().load(Relaxed) == REFUSED) {
            self.front(); // it says what to do about it
        } else if p != Some(Player::Music) {
            // the keychain and the network can both take a while
            std::thread::spawn(move || SPOTIFY.connected() && SPOTIFY.send(c));
        }
    }

    fn connect(&self) {
        let Some(view) = self.ivars().settings.borrow().as_ref().and_then(|w| w.contentView()) else { return };
        let find = |tag| view.viewWithTag(tag);
        let client = find(CLIENT).and_then(|v| v.downcast::<NSTextField>().ok()).map(|t| t.stringValue().to_string()).unwrap_or_default();
        if let Some(b) = find(CONNECT).and_then(|v| v.downcast::<NSButton>().ok()) {
            b.setEnabled(false);
        }
        if let Some(t) = find(STATUS).and_then(|v| v.downcast::<NSTextField>().ok()) {
            t.setStringValue(ns_string!("Waiting for you to sign in, in your browser."));
        }
        self.on_the_side(sel!(signedIn:), move || _ = SPOTIFY.connect(&client, Duration::from_secs(300)));
    }

    /// Does something slow on the side, then calls this method on the main thread.
    fn on_the_side(&self, then: objc2::runtime::Sel, f: impl FnOnce() + Send + 'static) {
        // The controller lives as long as the app, so its address stays good on the other thread.
        let me = self as *const Self as usize;
        std::thread::spawn(move || {
            f();
            let me = me as *const AnyObject;
            unsafe {
                let _: () = msg_send![me, performSelectorOnMainThread: then, withObject: std::ptr::null::<AnyObject>(), waitUntilDone: false];
            }
        });
    }

    fn act(&self, t: Touch) {
        match t {
            Touch::PlayPause => self.control(Command::PlayPause),
            Touch::Next => self.control(Command::Next),
            Touch::Seek(done) => {
                let to = self.ivars().app.try_borrow().ok().and_then(|a| a.as_ref()?.deck.moment(done));
                self.control(to.map_or(Command::PlayPause, Command::Seek));
            }
            Touch::Lamp => {
                self.with(|a| {
                    a.deck.set[LAMP_ON] ^= 1;
                    a.changed();
                });
                let on = self.ivars().app.try_borrow().is_ok_and(|a| a.as_ref().is_some_and(|a| a.deck.set[LAMP_ON] == 1));
                let shown = self.ivars().settings.borrow().as_ref().and_then(|w| w.contentView()?.viewWithTag(ROW + LAMP_ON as isize));
                if let Some(b) = shown.and_then(|v| v.downcast::<NSButton>().ok()) {
                    b.setIntegerValue(on as isize);
                }
            }
        }
    }

    fn clicked(&self, _: &NSEvent) {
        let mtm = self.mtm();
        let p = NSEvent::mouseLocation();
        let under = NSWindow::windowNumberAtPoint_belowWindowWithWindowNumber(p, 0, mtm);
        let ours = |a: &App| a.screen.displays.iter().any(|d| d.window.windowNumber() == under);
        if !on_desktop(under) && !self.ivars().app.try_borrow().is_ok_and(|a| a.as_ref().is_some_and(ours)) {
            return;
        }
        let hit = self.ivars().app.try_borrow().ok().and_then(|a| {
            a.as_ref()?.screen.displays.iter().find_map(|d| {
                let f = d.window.contentRectForFrameRect(d.window.frame());
                let (px, py) = (p.x - f.origin.x, f.origin.y + f.size.height - p.y);
                let within = (0.0..f.size.width).contains(&px) && (0.0..f.size.height).contains(&py);
                let (k, x, y) = fit(f.size.width, f.size.height);
                within.then(|| touch((px - x) / k, (py - y) / k)).flatten()
            })
        });
        if let Some(t) = hit {
            self.act(t);
        }
    }

    fn fill(&self, menu: &NSMenu) {
        let mtm = self.mtm();
        menu.removeAllItems();
        let Some((name, look, hidden)) = self.ivars().app.try_borrow().ok().and_then(|a| a.as_ref().map(|a| (a.deck.track.name(), a.deck.look(), a.hidden))) else { return };
        let item = |text: &str, tag: isize, on: bool| {
            let i = unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(mtm), &NSString::from_str(text), Some(sel!(command:)), ns_string!("")) };
            unsafe { i.setTarget(Some(self)) };
            i.setTag(tag);
            i.setState(if on { NSControlStateValueOn } else { NSControlStateValueOff });
            i.setEnabled(tag != 0);
            i
        };
        let line = || menu.addItem(&NSMenuItem::separatorItem(mtm));
        menu.addItem(&item(if name.is_empty() { "Nothing playing" } else { &name }, 0, false));
        line();
        menu.addItem(&item(if look.playing { "Pause" } else { "Play" }, 1, false));
        menu.addItem(&item("Next", 2, false));
        menu.addItem(&item("Previous", 3, false));
        line();
        menu.addItem(&item("Lamp", 4, look.lamp));
        menu.addItem(&item(if hidden { "Show the Room" } else { "Hide the Room" }, 6, false));
        menu.addItem(&item("Settings…", 5, false));
        line();
        let quit = unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(mtm), ns_string!("Quit Tonearm"), Some(sel!(terminate:)), ns_string!("q")) };
        menu.addItem(&quit);
    }
}

/// The desktop and its icons live below every normal window, on negative levels.
fn on_desktop(window: isize) -> bool {
    let Some(list) = CGWindowListCopyWindowInfo(CGWindowListOption::OptionIncludingWindow, window as u32) else { return false };
    let list: &NSArray = unsafe { &*(CFRetained::as_ptr(&list).as_ptr() as *const NSArray) };
    list.firstObject()
        .and_then(|d| d.downcast::<NSDictionary>().ok())
        .and_then(|d| d.objectForKey(ns_string!("kCGWindowLayer")))
        .and_then(|v| v.downcast::<NSNumber>().ok())
        .is_some_and(|n| n.integerValue() < 0)
}

fn title(name: &str) -> &str {
    if name.is_empty() { "Nothing playing" } else { name }
}

fn refused() -> bool {
    [Player::Spotify, Player::Music].iter().any(|p| p.trust().load(Relaxed) == REFUSED)
}

static BROKE: AtomicU8 = AtomicU8::new(0);

/// macOS says so in the event that starts the app.
fn opened_at_login() -> bool {
    let code = u32::from_be_bytes;
    let e = NSAppleEventManager::sharedAppleEventManager().currentAppleEvent();
    let reason = |e: Retained<NSAppleEventDescriptor>| -> Option<Retained<NSAppleEventDescriptor>> { unsafe { msg_send![&e, paramDescriptorForKeyword: code(*b"prdt")] } };
    e.and_then(reason).is_some_and(|d| d.enumCodeValue() == code(*b"lgit"))
}

/// Crashes inside Apple's frameworks end in an exception: write down which.
fn watch() {
    unsafe extern "C" {
        fn NSSetUncaughtExceptionHandler(f: extern "C" fn(&NSException));
    }
    extern "C" fn crashed(e: &NSException) {
        log(&format!("CRASH {}: {}", e.name(), e.reason().map(|r| r.to_string()).unwrap_or_default()));
    }
    tonearm::log::watch();
    unsafe { NSSetUncaughtExceptionHandler(crashed) };
}

fn login_item() -> Retained<AnyObject> {
    unsafe { msg_send![class!(SMAppService), mainAppService] }
}

fn at_login() -> bool {
    let status: isize = unsafe { msg_send![&login_item(), status] };
    status == 1
}

fn set_at_login(on: bool) {
    let (s, none) = (login_item(), std::ptr::null_mut::<*mut NSError>());
    let _: bool = unsafe { if on { msg_send![&s, registerAndReturnError: none] } else { msg_send![&s, unregisterAndReturnError: none] } };
}

pub fn run() {
    watch();
    BROKE.store(tonearm::log::broke() as u8, Relaxed);
    log(&format!("Tonearm {} starts, macOS {}", env!("CARGO_PKG_VERSION"), NSProcessInfo::processInfo().operatingSystemVersionString()));
    let mtm = MainThreadMarker::new().expect("started on the main thread");
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    let c = Controller::new(mtm);
    app.setDelegate(Some(ProtocolObject::from_ref(&*c)));
    app.run();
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
