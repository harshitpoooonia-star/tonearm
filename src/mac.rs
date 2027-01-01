//! macOS: Core Animation layers just above the wallpaper. The window server turns the record;
//! this process only wakes for a new track, a click, or the arm's next step.
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, ProtocolObject};
use objc2::{AnyThread, ClassType, DefinedClass, MainThreadMarker, MainThreadOnly, Message, class, define_class, msg_send, sel};
use objc2_app_kit::*;
use objc2_core_foundation::{CFData, CFRetained, CFString, CFType, CGFloat, CGPoint, CGRect, CGSize};
use objc2_core_graphics::*;
use objc2_foundation::*;
use objc2_io_surface::*;
use objc2_quartz_core::*;
use tonearm::{apple, deck::*, face::{Letters, PAD, State as Look, Words, face}, glass::{Backdrop, MARGIN, Style, Wish, pane, panes}, light::Art, log::log, lyrics::{FACES, typeface}, mine::*, pages::*, photo::{self, AGAIN, Photo}, room::*, scene::*, settings::*, spotify::*, tape::SHEET, tour::Tour, tube::{self, LINK}};
use std::alloc::{self, GlobalAlloc, Layout};
use std::cell::{Cell, OnceCell, RefCell};
use std::ffi::c_void;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ptr::NonNull;
use std::rc::Rc;
use std::sync::{LazyLock, Mutex};
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};
use std::time::Duration;

#[path = "mac_film.rs"]
mod film;
#[path = "mac_snow.rs"]
mod snow;

#[link(name = "ServiceManagement", kind = "framework")]
unsafe extern "C" {}

// ---------------------------------------------------------------- memory

/// Pictures go straight to the system and back. macOS 26 keeps large freed blocks and counts them as the app's: 27 to 71 MB here.
struct Memory;

#[global_allocator]
static MEMORY: Memory = Memory;

const LARGE: usize = 1 << 20;

unsafe extern "C" {
    fn mmap(at: *mut c_void, size: usize, protection: i32, flags: i32, file: i32, offset: i64) -> *mut c_void;
    fn munmap(at: *mut c_void, size: usize) -> i32;
}

unsafe impl GlobalAlloc for Memory {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        if l.size() < LARGE {
            return unsafe { alloc::System.alloc(l) };
        }
        // readable and writable, private and anonymous; pages are 4096 bytes or more, which no type here exceeds
        let p = unsafe { mmap(std::ptr::null_mut(), l.size(), 3, 0x1002, -1, 0) };
        if p as isize == -1 { std::ptr::null_mut() } else { p as _ }
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        if l.size() < LARGE { unsafe { alloc::System.alloc_zeroed(l) } } else { unsafe { self.alloc(l) } }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        if l.size() < LARGE { unsafe { alloc::System.dealloc(p, l) } } else { unsafe { munmap(p as _, l.size()) }; }
    }
}

// ---------------------------------------------------------------- drawing

struct Display {
    window: Retained<NSWindow>,
    view: Retained<NSView>,
    /// In the app's window, not on the desktop.
    stage: bool,
    back: Retained<CALayer>,
    arm: Retained<CALayer>,
    label: Retained<CALayer>,
    spindle: Retained<CALayer>,
    lyric: Retained<CALayer>,
    tilt: Retained<CALayer>,
    /// Its `fit`.
    at: (f64, f64, f64),
}

struct Screen {
    displays: Vec<Display>,
    player: usize,
    /// The room behind our own glass, and how often it has changed.
    behind: Option<Backdrop>,
    lit: usize,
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

/// The same in memory that the window server reads too. Of a `CGImage` macOS 26 keeps a second copy, 20 MB for the room.
fn shared(p: &Picture) -> Option<Retained<IOSurface>> {
    let n = |v: usize| NSNumber::new_usize(v);
    unsafe {
        let keys = [IOSurfacePropertyKeyWidth, IOSurfacePropertyKeyHeight, IOSurfacePropertyKeyBytesPerElement, IOSurfacePropertyKeyPixelFormat];
        let (w, h, bytes, bgra) = (n(p.w), n(p.h), n(4), n(u32::from_be_bytes(*b"BGRA") as usize));
        let s = IOSurface::initWithProperties(IOSurface::alloc(), &NSDictionary::from_slices(&keys, &[w.as_ref(), h.as_ref(), bytes.as_ref(), bgra.as_ref()]))?;
        let srgb = CGColorSpace::with_name(Some(kCGColorSpaceSRGB)).and_then(|c| c.property_list())?;
        // the same objects under their other names
        s.setAttachment_forKey(&*(&raw const *srgb as *const AnyObject), &*(kIOSurfaceColorSpace as *const CFString as *const NSString));
        if s.lockWithOptions_seed(IOSurfaceLockOptions::empty(), std::ptr::null_mut()) != 0 {
            return None;
        }
        let (to, row) = (s.baseAddress().as_ptr() as *mut u8, s.bytesPerRow() as usize);
        p.bgra.chunks_exact(p.w * 4).enumerate().for_each(|(y, line)| line.as_ptr().copy_to_nonoverlapping(to.add(y * row), line.len()));
        s.unlockWithOptions_seed(IOSurfaceLockOptions::empty(), std::ptr::null_mut());
        Some(s)
    }
}

fn put(layer: &CALayer, image: &AnyObject, fade: f64) {
    if fade > 0.0 && unsafe { layer.contents() }.is_some() {
        let t = CATransition::new();
        t.setType(unsafe { kCATransitionFade });
        t.setDuration(fade);
        layer.addAnimation_forKey(&t, Some(ns_string!("fade")));
    }
    unsafe { layer.setContents(Some(image)) };
}

#[link(name = "CoreText", kind = "framework")]
unsafe extern "C" {
    fn CTFontManagerCreateFontDescriptorFromData(data: &NSData) -> *mut NSFontDescriptor;
}

/// One of the typefaces that come with the app.
fn ours(name: Option<&str>, size: f64) -> Option<Retained<NSFont>> {
    let file = FACES.iter().find(|f| Some(f.0) == name)?.1;
    let made = unsafe { Retained::from_raw(CTFontManagerCreateFontDescriptorFromData(&NSData::with_bytes(file))) }?;
    NSFont::fontWithDescriptor_size(&made, size)
}

fn letters(line: &str, next: &str, size: f64, style: u8) -> Option<Vec<u8>> {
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
            let (font, color) = (ours(typeface(style, text), size).unwrap_or_else(|| NSFont::systemFontOfSize_weight(size, unsafe { NSFontWeightSemibold })), NSColor::colorWithWhite_alpha(grey, 1.0));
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

/// A flat layer that `lay` puts into the room.
fn tilted((w, h): (usize, usize), parent: &CALayer) -> Retained<CALayer> {
    let l = CALayer::new();
    l.setAnchorPoint(CGPoint::new(0.0, 0.0));
    l.setBounds(rect(0.0, 0.0, w as f64, h as f64));
    l.setPosition(CGPoint::new(0.0, 0.0));
    parent.addSublayer(&l);
    l
}

/// Lays a flat layer into the room, in perspective.
fn lay(l: &CALayer, on: &Quad, (w, h): (usize, usize)) {
    let (w, h, m) = (w as f64, h as f64, square_to_quad(on));
    l.setTransform(CATransform3D {
        m11: m[0] / w, m12: m[3] / w, m13: 0.0, m14: m[6] / w,
        m21: m[1] / h, m22: m[4] / h, m23: 0.0, m24: m[7] / h,
        m31: 0.0, m32: 0.0, m33: 1.0, m34: 0.0,
        m41: m[2], m42: m[5], m43: 0.0, m44: 1.0,
    });
}

impl Display {
    /// A window of its own just above the wallpaper.
    fn desktop(screen: &NSScreen, set: &Values, mtm: MainThreadMarker) -> Self {
        let frame = screen.frame();
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(NSWindow::alloc(mtm), frame, NSWindowStyleMask::Borderless, NSBackingStoreType::Buffered, false)
        };
        unsafe { window.setReleasedWhenClosed(false) };
        window.setLevel(CGWindowLevelForKey(CGWindowLevelKey::DesktopWindowLevelKey) as isize);
        window.setCollectionBehavior(NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::Stationary | NSWindowCollectionBehavior::IgnoresCycle);
        window.setIgnoresMouseEvents(true);
        window.setHasShadow(false);
        window.setCanHide(false); // hiding the app is about its window, not the desktop
        window.setRestorable(false);
        window.setOpaque(false);
        window.setBackgroundColor(Some(&NSColor::clearColor()));
        let d = Display::new(window.clone(), rect(0.0, 0.0, frame.size.width, frame.size.height), false, set, mtm);
        // the room draws its own layers, so a video can't go into it, only beside it
        let holder = NSView::initWithFrame(NSView::alloc(mtm), d.view.frame());
        holder.addSubview(&d.view);
        window.setContentView(Some(&holder));
        window.orderFrontRegardless();
        d
    }

    /// The room in the app's own window.
    fn stage(window: &Retained<NSWindow>, mtm: MainThreadMarker) -> Self {
        let d = Display::new(window.clone(), rect(0.0, 0.0, SIZE.0 as f64, SIZE.1 as f64), true, &WHOLE, mtm);
        if let Some(v) = window.contentView() {
            v.addSubview_positioned_relativeTo(&d.view, NSWindowOrderingMode::Below, None);
        }
        d
    }

    /// Where it is on the screen.
    fn place(&self) -> CGRect {
        self.window.convertRectToScreen(self.view.convertRect_toView(self.view.bounds(), None))
    }

    fn new(window: Retained<NSWindow>, frame: CGRect, stage: bool, set: &Values, mtm: MainThreadMarker) -> Self {
        let at = fit(frame.size.width, frame.size.height, set);
        let (k, x, y) = at;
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
        let (lyric, tilt) = (tilted(LYRIC_SIZE, &room), tilted((LABEL_SIZE, LABEL_SIZE), &room));
        let n = LABEL_SIZE as f64;
        let label = layer(rect(0.0, 0.0, n, n), &tilt);
        let (spindle, arm) = (layer(rect(0.0, 0.0, 0.0, 0.0), &room), layer(rect(0.0, 0.0, 0.0, 0.0), &room));

        let view = NSView::initWithFrame(NSView::alloc(mtm), frame);
        view.setLayer(Some(&root));
        view.setWantsLayer(true);
        Display { window, view, stage, back, arm, label, spindle, lyric, tilt, at }
    }

    /// Puts arm, label, spindle and lyrics where this record player has them.
    fn arrange(&self, p: &Machine) {
        for (l, r) in [(&self.arm, p.crop), (&self.spindle, p.spindle)] {
            let [x0, y0, x1, y1] = r.map(|v| v as f64);
            l.setFrame(rect(x0, y0, x1 - x0, y1 - y0));
        }
        lay(&self.lyric, &wall(p, self.view.frame().size.width, self.at), LYRIC_SIZE);
        lay(&self.tilt, &p.label, (LABEL_SIZE, LABEL_SIZE));
    }
}

fn sorry(what: &str, instead: &str, mtm: MainThreadMarker) {
    let a = NSAlert::new(mtm);
    a.setMessageText(&NSString::from_str(what));
    a.setInformativeText(&NSString::from_str(instead));
    a.runModal();
}

const TURN: &str = "transform.rotation.z";

impl Stage for Screen {
    fn room(&mut self, r: &Room) {
        let (Some(back), Some(label), Some(spindle)) = (shared(&r.back), shared(&r.label), shared(&r.spindle)) else { return };
        let other = std::mem::replace(&mut self.player, r.player) != r.player;
        plainly(|| {
            for d in &self.displays {
                d.arrange(&MACHINES[r.player]);
                if other {
                    // the old arm and words don't belong in the new places
                    unsafe { (d.arm.setContents(None), d.lyric.setContents(None)) };
                }
                let fade = if other { 0.3 } else { 0.8 };
                put(&d.back, &back, fade);
                put(&d.label, &label, if other { 0.0 } else { fade });
                put(&d.spindle, &spindle, if other { 0.0 } else { fade });
            }
        });
        if !real_glass() && self.displays.iter().any(|d| d.stage) {
            self.behind = Some(Backdrop::new(&r.back));
            self.lit += 1;
        }
    }

    fn arm(&mut self, p: &Picture, quick: bool) {
        let Some(arm) = shared(p) else { return };
        plainly(|| self.displays.iter().for_each(|d| put(&d.arm, &arm, if quick { 0.06 } else { 0.5 })));
    }

    fn letters(&mut self, line: &str, next: &str, size: f64, style: u8) -> Vec<u8> {
        letters(line, next, size, style).unwrap_or_else(|| vec![0; LYRIC_SIZE.0 * LYRIC_SIZE.1])
    }

    fn lyric(&mut self, p: Option<&Picture>) {
        // macOS cuts off light that is brighter than its own opacity, and with it the glow of the neon
        let words = p.and_then(|p| {
            let mut bgra = p.bgra.clone();
            bgra.as_chunks_mut::<4>().0.iter_mut().for_each(|c| c[3] = c[0].max(c[1]).max(c[2]).max(c[3]));
            shared(&Picture { w: p.w, h: p.h, bgra })
        });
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

    fn spin(&mut self, turn: Option<f32>) {
        let path = NSString::from_str(TURN);
        let still = NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion();
        plainly(|| {
            for d in &self.displays {
                if let Some(turn) = turn.filter(|_| !still) {
                    let from = d.label.valueForKeyPath(&path).and_then(|v| v.downcast::<NSNumber>().ok()).map_or(0.0, |v| v.doubleValue());
                    let a = CABasicAnimation::animationWithKeyPath(Some(&path));
                    unsafe {
                        a.setFromValue(Some(&NSNumber::new_f64(from)));
                        a.setToValue(Some(&NSNumber::new_f64(from + std::f64::consts::TAU)));
                    }
                    a.setDuration(turn as f64);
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

    /// Once this turn is over: the player's answer changes the deck, which is busy now.
    fn player(&mut self, play: bool) {
        let then = if play { sel!(play:) } else { sel!(pause:) };
        unsafe {
            let _: () = msg_send![&*self.target, performSelectorOnMainThread: then, withObject: std::ptr::null::<AnyObject>(), waitUntilDone: false];
        }
    }

    fn local(&self) -> u64 {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs();
        now.saturating_add_signed(NSTimeZone::localTimeZone().secondsFromGMT() as i64)
    }
}

// ---------------------------------------------------------------- what is playing

#[derive(Clone, Copy, PartialEq)]
enum Player {
    Spotify,
    Music,
    /// YouTube in a browser, through our extension there.
    Tab,
}

#[link(name = "CoreServices", kind = "framework")]
unsafe extern "C" {
    fn AEDeterminePermissionToAutomateTarget(target: *const std::ffi::c_void, class: u32, id: u32, ask: u8) -> i32;
}

const NOT_RUNNING: i32 = -600;
const PRIVACY: &str = "x-apple.systempreferences:com.apple.preference.security?Privacy_Automation";

impl Player {
    fn id(self) -> &'static str {
        match self {
            Player::Spotify => "com.spotify.client",
            Player::Music => "com.apple.Music",
            Player::Tab => "a browser",
        }
    }

    fn trust(self) -> &'static AtomicU8 {
        static TRUST: [AtomicU8; 3] = [AtomicU8::new(UNKNOWN), AtomicU8::new(UNKNOWN), AtomicU8::new(ALLOWED)];
        &TRUST[self as usize]
    }

    /// Has macOS ask the user, the first time. Waits for the answer, however long that takes.
    fn permission(self) -> i32 {
        let target = NSAppleEventDescriptor::descriptorWithBundleIdentifier(&NSString::from_str(self.id()));
        let desc: *const std::ffi::c_void = unsafe { msg_send![&target, aeDesc] };
        const ANY: u32 = u32::from_be_bytes(*b"****");
        unsafe { AEDeterminePermissionToAutomateTarget(desc, ANY, ANY, 1) }
    }

    fn answered(self, answer: i32) {
        log(&format!("permission to ask {}: {answer}", self.id()));
        self.trust().store(match answer { 0 => ALLOWED, -1743 => REFUSED, _ => UNKNOWN }, Relaxed);
    }

    /// Asking a closed app a question would open it.
    fn running(self) -> bool {
        if self == Player::Tab {
            return LINK.tab().is_some();
        }
        !NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(self.id())).is_empty()
    }

    fn ask(self, what: &str) -> Option<Retained<NSAppleEventDescriptor>> {
        // without permission this would stop the whole app behind macOS's question
        if self == Player::Tab || !self.running() || self.trust().load(Relaxed) != ALLOWED {
            return None;
        }
        let source = format!("with timeout of 3 seconds\ntell application id \"{}\"\n{what}\nend tell\nend timeout", self.id());
        answer(&source)
    }
}

/// Nothing when the script fails, as when a player is open without a track. The library's own version of this call
/// expects an answer always, and ends the app when there is none.
fn answer(source: &str) -> Option<Retained<NSAppleEventDescriptor>> {
    let script = NSAppleScript::initWithSource(NSAppleScript::alloc(), &NSString::from_str(source))?;
    unsafe { msg_send![&script, executeAndReturnError: std::ptr::null_mut::<*mut NSDictionary>()] }
}

#[test]
fn a_failing_script_is_no_answer() {
    assert!(answer("error \"no track\"").is_none());
    assert_eq!(answer("return 7").map(|d| d.int32Value()), Some(7));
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
    if p == Player::Tab {
        let t = LINK.tab()?;
        let track = Track { playing: t.playing, length: t.length, position: t.position(), title: t.title, artist: t.artist, album: t.album, ..Default::default() };
        return Some((track, if t.cover.is_empty() { Cover::None } else { Cover::Link(t.cover) }));
    }
    let d = p.ask(match p {
        Player::Spotify => "set t to current track\nreturn {player state is playing, name of t, artist of t, (duration of t) / 1000, player position, artwork url of t, album of t}",
        _ => {
            "set t to current track\nset a to \"\"\ntry\nset a to raw data of artwork 1 of t\nend try\nset p to 0\ntry\nset p to player position\nend try\nset w to \"\"\ntry\nset w to lyrics of t\nend try\nreturn {player state is playing, name of t, artist of t, duration of t, p, a, album of t, w}"
        }
    })?;
    let playing = d.descriptorAtIndex(1)?.booleanValue() != 0;
    let track = Track { title: text(&d, 2), artist: text(&d, 3), album: text(&d, 7), words: text(&d, 8), playing, length: seconds(number(&d, 4)), position: seconds(number(&d, 5)), ..Default::default() };
    let cover = match p {
        Player::Spotify => Some(text(&d, 6)).filter(|u| u.starts_with("https://")).map_or(Cover::None, Cover::Link),
        _ => d.descriptorAtIndex(6).map(|d| d.data()).filter(|d| d.length() > 64).map_or(Cover::None, Cover::Data),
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

/// Draws a picture this large into a space of its own.
fn paint(cg: &CGImage, w: usize, h: usize, at: CGRect) -> Option<Vec<u8>> {
    let mut px = vec![0u8; w * h * 4];
    let space = unsafe { CGColorSpace::with_name(Some(kCGColorSpaceSRGB)) }?;
    let c = unsafe { CGBitmapContextCreate(px.as_mut_ptr() as _, w, h, 8, w * 4, Some(&space), CGImageAlphaInfo::NoneSkipLast.0) }?;
    CGContext::set_interpolation_quality(Some(&c), CGInterpolationQuality::High);
    CGContext::draw_image(Some(&c), at, Some(cg));
    drop(c);
    Some(px.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect())
}

fn decode(data: &NSData) -> Option<Art> {
    let cg = NSBitmapImageRep::imageRepWithData(data)?.CGImage()?;
    let (w, h) = (CGImage::width(Some(&cg)) as f64, CGImage::height(Some(&cg)) as f64);
    let size = (w.min(h) as usize).min(640);
    if size == 0 {
        return None;
    }
    let k = size as CGFloat / w.min(h);
    Some(Art { size, rgb: paint(&cg, size, size, rect((size as f64 - w * k) / 2.0, (size as f64 - h * k) / 2.0, w * k, h * k))? })
}

#[link(name = "ImageIO", kind = "framework")]
unsafe extern "C" {
    static kCGImageSourceCreateThumbnailFromImageAlways: &'static NSString;
    static kCGImageSourceCreateThumbnailWithTransform: &'static NSString;
    static kCGImageSourceThumbnailMaxPixelSize: &'static NSString;
    fn CGImageSourceCreateWithData(data: &NSData, how: *const c_void) -> Option<CFRetained<CFType>>;
    fn CGImageSourceCreateThumbnailAtIndex(source: &CFType, n: usize, how: &NSDictionary<NSString, NSNumber>) -> Option<CFRetained<CGImage>>;
}

/// Reads a picture file of any kind the system knows, the right way up.
fn photo(file: &NSData) -> Option<Photo> {
    unsafe {
        let source = CGImageSourceCreateWithData(file, std::ptr::null())?;
        let keys = [kCGImageSourceCreateThumbnailFromImageAlways, kCGImageSourceCreateThumbnailWithTransform, kCGImageSourceThumbnailMaxPixelSize];
        let values = [NSNumber::new_bool(true), NSNumber::new_bool(true), NSNumber::new_usize(photo::KEPT)];
        let cg = CGImageSourceCreateThumbnailAtIndex(&source, 0, &NSDictionary::from_slices(&keys, &[&*values[0], &*values[1], &*values[2]]))?;
        let (w, h) = (CGImage::width(Some(&cg)), CGImage::height(Some(&cg)));
        Some(Photo { w, h, rgb: paint(&cg, w, h, rect(0.0, 0.0, w as f64, h as f64))? })
    }
}

fn jpeg(rgb: &[u8], w: usize) -> Option<Retained<NSData>> {
    let h = rgb.len() / w / 3;
    unsafe {
        let r = NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(), std::ptr::null_mut(), w as isize, h as isize, 8, 3, false, false, NSCalibratedRGBColorSpace, (w * 3) as isize, 24,
        )?;
        std::ptr::copy_nonoverlapping(rgb.as_ptr(), r.bitmapData(), rgb.len());
        let r = r.bitmapImageRepByRetaggingWithColorSpace(&NSColorSpace::sRGBColorSpace())?;
        let quality = NSNumber::new_f64(0.93);
        r.representationUsingType_properties(NSBitmapImageFileType::JPEG, &NSDictionary::<NSString, AnyObject>::from_slices(&[NSImageCompressionFactor], &[quality.as_ref()]))
    }
}

// ---------------------------------------------------------------- Spotify on other devices

struct Native;

static SPOTIFY: Remote<Native> = Remote::new(Native);
/// What the keychain holds, once asked. The settings show it on every change, and the keychain takes its time.
static KEPT: Mutex<Option<Option<String>>> = Mutex::new(None);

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
        let mut known = KEPT.lock().unwrap();
        *known = None;
        let gone = unsafe { SecItemDelete(&vault(None)) } == 0;
        let Some(s) = secret else { return gone };
        let data = NSData::with_bytes(s.as_bytes());
        unsafe { SecItemAdd(&vault(Some((kSecValueData, data.as_ref()))), std::ptr::null_mut()) == 0 }
    }

    fn kept(&self) -> Option<String> {
        KEPT.lock().unwrap().get_or_insert_with(|| {
            let mut out = std::ptr::null_mut();
            let yes = NSNumber::new_bool(true);
            let status = unsafe { SecItemCopyMatching(&vault(Some((kSecReturnData, yes.as_ref()))), &mut out) };
            let data = unsafe { Retained::from_raw(out) }.filter(|_| status == 0)?;
            Some(String::from_utf8_lossy(&data.to_vec()).into_owned())
        }).clone()
    }
}

// ---------------------------------------------------------------- the app

struct App {
    deck: Deck,
    mine: Mine,
    screen: Screen,
    off: Vec<String>,
    /// The app's window while it is open.
    window: Option<Retained<NSWindow>>,
    page: Page,
    /// While the introduction plays, the deck is its own.
    tour: Option<Tour>,
    /// The browser is open for Spotify's sign-in.
    signing: bool,
    /// The run before this one ended without a goodbye.
    broke: bool,
    /// macOS has just failed to open its dialog for files.
    stuck: bool,
    update: Option<String>,
}

/// The newer version that was found.
static UPDATE: Mutex<Option<String>> = Mutex::new(None);

impl App {
    fn play(&mut self, mut t: Track) {
        t.wear = self.mine.wear(&t);
        self.put_on(t);
    }

    /// `wear` is about the sleeve that shows, which may still be the last one.
    fn put_on(&mut self, t: Track) {
        self.deck.play(t, clock(), &mut self.screen);
        self.hear();
    }

    /// Tells the diary, if there is one, what the player does.
    fn hear(&mut self) {
        self.mine.follow(self.deck.set[DIARY] == 1, &self.deck.track, clock(), self.screen.local());
    }

    fn save(&self) {
        let d = NSUserDefaults::standardUserDefaults();
        for (r, v) in ROWS.iter().zip(self.deck.set) {
            d.setInteger_forKey(v as isize, &NSString::from_str(r.key));
        }
        unsafe { d.setObject_forKey(Some(&NSString::from_str(&self.off.join("|"))), ns_string!("DisplaysOff")) };
    }

    fn rebuild(&mut self, mtm: MainThreadMarker) {
        for d in self.screen.displays.drain(..) {
            if d.stage { d.view.removeFromSuperview() } else { d.window.close() }
        }
        if let Some(w) = &self.window {
            self.screen.displays.push(Display::stage(w, mtm));
        }
        if self.deck.set[DESKTOP] == 1 && self.tour.is_none() {
            for s in NSScreen::screens(mtm).iter().filter(|s| !self.off.contains(&s.localizedName().to_string())) {
                self.screen.displays.push(Display::desktop(&s, &self.deck.set, mtm));
            }
        }
        self.deck.redraw(clock(), &mut self.screen);
    }

    fn notice(&self) -> Option<(String, &'static str)> {
        if self.stuck {
            return Some(("macOS didn't open its window for files. It often works the second time.".into(), "OK"));
        }
        notice(refused(), self.broke, self.update.as_deref(), self.deck.track.title.is_empty())
    }

    fn look_again(&mut self) {
        let covered = !self.screen.displays.iter().any(|d| d.window.occlusionState().contains(NSWindowOcclusionState::Visible));
        self.deck.cover(covered, clock(), &mut self.screen);
    }
}

type Pane = ([i32; 4], i32, Style);

/// What the controls in the window lie on.
#[derive(Default)]
struct Glass {
    panes: Vec<(Pane, Retained<NSView>)>,
    /// macOS 26 draws all of its glass in one go.
    /// Which light our own panes were drawn in.
    lit: usize,
}

#[derive(Default)]
struct State {
    app: RefCell<Option<App>>,
    player: Cell<Option<Player>>,
    /// The picture being fetched, so a late answer for an old track is ignored.
    wanted: Cell<u64>,
    item: OnceCell<Retained<NSStatusItem>>,
    monitor: OnceCell<Retained<AnyObject>>,
    /// What the window shows, and the controls made for it.
    shown: RefCell<Vec<(Item, Retained<NSView>)>>,
    glass: RefCell<Glass>,
    cards: OnceCell<Vec<Picture>>,
    time: RefCell<Option<Retained<NSTimer>>>,
    /// When the player was last asked where it is in the track.
    asked: Cell<Duration>,
}

define_class!(
    /// A text field whose focus ring follows the hollow it lies in. Its own is a small box around the words.
    #[unsafe(super(NSTextField))]
    #[thread_kind = MainThreadOnly]
    struct Field;

    impl Field {
        #[unsafe(method(focusRingMaskBounds))]
        fn ring(&self) -> CGRect {
            unsafe { self.superview() }.map_or(self.bounds(), |v| self.convertRect_fromView(v.bounds(), Some(&v)))
        }

        #[unsafe(method(drawFocusRingMask))]
        fn draw_ring(&self) {
            let at = self.focusRingMaskBounds();
            NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(at, at.size.height / 2.0, at.size.height / 2.0).fill();
        }
    }
);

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
        /// Perhaps back from System Settings, where the login item can be changed too.
        #[unsafe(method(applicationDidBecomeActive:))]
        fn active(&self, _: &NSNotification) {
            *AT_LOGIN.lock().unwrap() = None;
            self.refresh();
        }

        #[unsafe(method(applicationShouldHandleReopen:hasVisibleWindows:))]
        fn reopened(&self, _: &NSApplication, _: bool) -> bool {
            self.open();
            true
        }

        #[unsafe(method(applicationWillTerminate:))]
        fn leaving(&self, _: &NSNotification) {
            log(tonearm::log::QUIT);
            if let Ok(mut a) = self.ivars().app.try_borrow_mut()
                && let Some(a) = a.as_mut()
            {
                a.mine.absorb();
                a.mine.put_down(clock());
            }
        }
    }

    unsafe impl NSControlTextEditingDelegate for Controller {
        #[unsafe(method(controlTextDidChange:))]
        fn line_changed(&self, n: &NSNotification) {
            if let Some(t) = n.object().and_then(|o| o.downcast::<NSTextField>().ok()) {
                self.typing(t.tag() as usize, &t.stringValue());
            }
        }

        #[unsafe(method(control:textView:doCommandBySelector:))]
        fn line_key(&self, _: &NSControl, _: &NSTextView, does: objc2::runtime::Sel) -> bool {
            let esc = does == sel!(cancelOperation:);
            if esc {
                self.run(NOW);
            }
            esc
        }
    }

    unsafe impl NSTextFieldDelegate for Controller {}

    unsafe impl NSTextDelegate for Controller {
        #[unsafe(method(textDidChange:))]
        fn note_changed(&self, n: &NSNotification) {
            let Some(t) = n.object().and_then(|o| o.downcast::<NSTextView>().ok()) else { return };
            let id = self.ivars().shown.borrow().iter().find(|s| s.0.kind == Kind::Note).map(|s| s.0.id); // no page has two
            if let Some(id) = id {
                self.typing(id, &t.string());
            }
        }
    }

    unsafe impl NSTextViewDelegate for Controller {
        /// Tab leaves the box, as in every other one.
        #[unsafe(method(textView:doCommandBySelector:))]
        fn note_key(&self, t: &NSTextView, does: objc2::runtime::Sel) -> objc2::runtime::Bool {
            if does == sel!(cancelOperation:) {
                self.run(NOW);
            } else if let Some(w) = t.window().filter(|_| does == sel!(insertTab:)) {
                w.selectNextKeyView(None);
            } else if let Some(w) = t.window().filter(|_| does == sel!(insertBacktab:)) {
                w.selectPreviousKeyView(None);
            } else {
                return false.into();
            }
            true.into()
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

        /// Asked for by the deck: a side begins or ends.
        #[unsafe(method(play:))]
        fn go_on(&self, _: Option<&AnyObject>) {
            self.control(Command::Play);
        }

        #[unsafe(method(pause:))]
        fn pause(&self, _: Option<&AnyObject>) {
            self.control(Command::Pause);
        }

        #[unsafe(method(spotify:))]
        fn spotify(&self, n: &NSNotification) {
            self.heard(Player::Spotify, n);
        }

        #[unsafe(method(music:))]
        fn music(&self, n: &NSNotification) {
            self.heard(Player::Music, n);
        }

        /// The tab in the browser or YouTube's player has something to say.
        #[unsafe(method(film:))]
        fn tab(&self, _: Option<&AnyObject>) {
            self.heard_tab();
        }

        #[unsafe(method(filmOver:))]
        fn film_over(&self, _: &NSTimer) {
            film::over();
        }

        #[unsafe(method(occlusion:))]
        fn occlusion(&self, _: &NSNotification) {
            self.with(App::look_again);
        }

        #[unsafe(method(time:))]
        fn time(&self, _: &NSTimer) {
            self.bring_in_line(false);
        }

        #[unsafe(method(screens:))]
        fn screens(&self, _: &NSNotification) {
            let mtm = self.mtm();
            self.with(|a| a.rebuild(mtm));
        }

        #[unsafe(method(command:))]
        fn command(&self, item: &NSMenuItem) {
            self.run(item.tag() as usize);
        }

        /// macOS has said whether we may talk to a player.
        #[unsafe(method(allowed:))]
        fn allowed(&self, _: Option<&AnyObject>) {
            self.look();
            self.refresh(); // says so if it was refused
        }

        /// Less transparency or more contrast, or back.
        #[unsafe(method(wishes:))]
        fn wishes(&self, _: &NSNotification) {
            self.undress();
            self.refresh();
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

        /// Closing the window leaves the app in the menu bar and the Dock.
        #[unsafe(method(closing:))]
        fn closing(&self, n: &NSNotification) {
            let w = n.object().and_then(|o| o.downcast::<NSWindow>().ok());
            // the desktop's windows close while the app is borrowed, and are none of our business here
            if w.is_none() || !self.ivars().app.try_borrow().is_ok_and(|a| a.as_ref().is_some_and(|a| a.window == w)) {
                return;
            }
            self.undress();
            let mtm = self.mtm();
            self.with(|a| {
                a.window = None;
                if a.tour.is_none() {
                    a.page = Page::Now;
                    a.mine.turned(Page::Now);
                }
                a.rebuild(mtm);
                a.look_again();
            });
        }

        /// A sign-in has ended one way or the other: show how it went.
        #[unsafe(method(signedIn:))]
        fn signed_in(&self, _: Option<&AnyObject>) {
            self.with(|a| a.signing = false);
        }

        #[unsafe(method(rested:))]
        fn rested(&self, _: Option<&AnyObject>) {
            self.with(|_| {});
        }

        /// A control in the window.
        #[unsafe(method(pressed:))]
        fn pressed(&self, c: &NSControl) {
            let id = c.tag() as usize;
            if id == SEEK {
                self.act(Touch::Seek(c.doubleValue() as f32 / NOTCHES as f32));
            } else {
                self.run(id + c.downcast_ref::<NSSegmentedControl>().map_or(0, |s| s.selectedSegment().max(0) as usize));
            }
            self.refresh(); // also where nothing changed, the control itself has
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
            a.mine.absorb();
            f(a);
            if a.tour.is_none() && a.mine.lend(&mut a.deck, &mut a.screen) {
                a.deck.refresh(clock(), &mut a.screen);
            }
            words = a.deck.lookup();
            snow::follow(a.deck.set[SNOW] == 1, a.tour.is_none() && a.deck.track.playing, self.mtm());
        }
        self.refresh();
        self.film();
        if let Some(url) = words {
            self.look_up(url);
        }
    }

    /// Brings the video on the sleeve in line with everything else.
    fn film(&self) {
        let Ok(a) = self.ivars().app.try_borrow() else { return };
        let Some(a) = a.as_ref() else { return };
        film::listen(a.deck.set[FILM] == 1, self);
        let still = || NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion();
        let tab = LINK.tab().filter(|t| t.film && t.playing && a.tour.is_none() && self.ivars().player.get() == Some(Player::Tab) && a.deck.film() && tube::same_song(t, &a.deck.track.title) && !still());
        // in the window if it is open and shows the sleeve, and never twice
        let free = |d: &&Display| {
            let clear = || if d.stage { tube::clear(&self.ivars().shown.borrow().iter().map(|s| s.0.clone()).collect::<Vec<_>>()) } else { a.deck.set[SNOW] == 0 };
            d.window.occlusionState().contains(NSWindowOcclusionState::Visible) && clear()
        };
        let d = tab.as_ref().and_then(|_| a.screen.displays.iter().find(free));
        film::follow(tab, d, self);
    }

    fn heard_tab(&self) {
        let tab = LINK.tab();
        let ours = self.ivars().player.get() == Some(Player::Tab);
        let busy = self.ivars().app.try_borrow().is_ok_and(|a| a.as_ref().is_some_and(|a| a.deck.track.playing));
        match tab {
            _ if self.touring() => {}
            // a paused tab must not take over from the player that is playing
            Some(t) if ours || t.playing || !busy => {
                self.ivars().player.set(Some(Player::Tab));
                if let Some((t, c)) = query(Player::Tab) {
                    return self.show(t, c);
                }
            }
            None if ours => {
                self.ivars().player.set(None);
                self.show(Track::default(), Cover::None);
                return self.look();
            }
            _ => {}
        }
        self.with(|_| {});
    }

    // ------------------------------------------------------------ the window

    /// Brings the window in line with everything else.
    fn refresh(&self) {
        self.bring_in_line(true);
    }

    /// `all` also corrects controls that were clicked without anything coming of it. Once a second that is too much work.
    fn bring_in_line(&self, all: bool) {
        let (mtm, begun) = (self.mtm(), clock());
        // or a box would get its old words back while someone types
        if let Ok(mut a) = self.ivars().app.try_borrow_mut() && let Some(a) = a.as_mut() {
            a.mine.absorb();
        }
        let (mut items, h) = {
            let Ok(a) = self.ivars().app.try_borrow() else { return };
            let Some(a) = a.as_ref() else { return };
            let Some(w) = &a.window else { return self.tell_time(false) };
            let t = &a.deck.track;
            let moving = match a.page {
                Page::Tour(_) => false,
                p => t.playing && !t.length.is_zero() || p == Page::Listen && a.deck.running().is_some(),
            };
            self.tell_time(moving && w.occlusionState().contains(NSWindowOcclusionState::Visible));
            let displays = || NSScreen::screens(mtm).iter().map(|s| s.localizedName().to_string()).map(|n| (n.clone(), !a.off.contains(&n))).collect();
            let items = page(a.page, &Facts {
                mac: true,
                set: &a.deck.set,
                track: t,
                at: a.deck.at(clock()),
                notice: a.notice(),
                login: &at_login,
                displays: &displays,
                spotify: &|| (SPOTIFY.connected(), if a.signing { WAITING.into() } else { SPOTIFY.status() }),
                trust: [Player::Spotify, Player::Music].map(|p| p.trust().load(Relaxed)),
                mine: &a.mine,
                side: a.deck.side.as_ref(),
                now: clock(),
                today: a.screen.local() / 86400,
            });
            (items, w.contentView())
        };
        let known = clock().saturating_sub(begun).as_millis();
        let Some(view) = h else { return };
        let shown = &self.ivars().shown;
        let same = same_places(&shown.borrow().iter().map(|s| s.0.clone()).collect::<Vec<_>>(), &items);
        self.lay_glass(&view, &items);
        if !same {
            let mut old = shown.take();
            // what stays where it is keeps its control, and with it the keyboard
            let glass = panes(&items);
            let made: Vec<_> = items.iter().enumerate().map(|(n, i)| match old.iter().position(|(o, _)| (o.id, o.kind, o.at) == (i.id, i.kind, i.at)) {
                Some(at) => old.swap_remove(at),
                None => {
                    let v = self.make(i, glass.iter().any(|g| g.0 == n));
                    view.addSubview(&v);
                    appear(&v);
                    (i.clone(), v)
                }
            }).collect();
            old.iter().for_each(|(_, v)| v.removeFromSuperview());
            shown.replace(made);
        }
        if same && !all {
            // drawing the slider costs more than all the rest: move it in steps of four points
            for (s, i) in shown.borrow().iter().zip(&mut items).filter(|(_, i)| i.kind == Kind::Slider) {
                if i.live == s.0.live && i.value.abs_diff(s.0.value) < NOTCHES / 60 {
                    i.value = s.0.value;
                }
            }
        }
        // not borrowed while AppKit works, it may call back
        let stale = shown.borrow().iter().zip(&items).filter(|(s, i)| all || !same || s.0 != **i).map(|(s, i)| (s.1.clone(), i)).collect::<Vec<_>>();
        stale.iter().for_each(|(v, i)| fill(v, i));
        drop(stale);
        shown.borrow_mut().iter_mut().zip(items).for_each(|(s, i)| s.0 = i);
        let took = clock().saturating_sub(begun).as_millis();
        if took > 250 {
            log(&format!("the window took {took} ms, {known} of them to find out what to show"));
        }
    }

    /// The time next to the slider, once a second and only while someone can see it.
    fn tell_time(&self, on: bool) {
        let mut t = self.ivars().time.borrow_mut();
        if on && t.is_none() {
            let timer = unsafe { NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(1.0, self, sel!(time:), None, true) };
            timer.setTolerance(0.2);
            *t = Some(timer);
        } else if !on && let Some(t) = t.take() {
            t.invalidate();
        }
    }

    fn undress(&self) {
        self.ivars().shown.take().iter().for_each(|(_, v)| v.removeFromSuperview());
        let g = self.ivars().glass.take();
        g.panes.iter().map(|p| &p.1).for_each(|v| v.removeFromSuperview());
    }

    /// Puts glass where this page needs it: the system's own from macOS 26 on, ours before.
    fn lay_glass(&self, view: &NSView, items: &[Item]) {
        let mtm = self.mtm();
        let Ok(a) = self.ivars().app.try_borrow() else { return };
        let Some(screen) = a.as_ref().map(|a| &a.screen) else { return };
        let Ok(mut g) = self.ivars().glass.try_borrow_mut() else { return };
        let k = view.window().map_or(2.0, |w| w.backingScaleFactor());
        // a button on the bare room brings its own there
        let wanted: Vec<Pane> = panes(items).into_iter().filter(|p| !real_glass() || !matches!(items[p.0].kind, Kind::Button | Kind::Primary)).map(|p| (p.1, p.2, p.3)).collect();
        g.panes.retain(|(p, v)| {
            let stays = wanted.contains(p);
            if !stays {
                v.removeFromSuperview();
            }
            stays
        });
        let relit = g.lit != screen.lit;
        g.lit = screen.lit;
        for p in wanted {
            let (at, radius, style) = p;
            let old = g.panes.iter().find(|o| o.0 == p).map(|o| o.1.clone());
            if real_glass() {
                if old.is_some() {
                    continue;
                }
                let v = NSGlassEffectView::new(mtm);
                v.setFrame(frame(at, 0));
                v.setCornerRadius(radius as f64);
                // Not in one container for them all: that spans the window, so the turning record would stir the glass
                // 30 times a second. Above the room, below every control.
                view.addSubview_positioned_relativeTo(&v, NSWindowOrderingMode::Above, screen.displays.iter().find(|d| d.stage).map(|d| &*d.view));
                g.panes.push((p, v.into_super()));
            } else if let Some(behind) = screen.behind.as_ref().filter(|_| relit || old.is_none()) {
                let new = old.is_none();
                let v = old.unwrap_or_else(|| {
                    let v = plate(frame(at, MARGIN), mtm);
                    view.addSubview_positioned_relativeTo(&v, NSWindowOrderingMode::Above, screen.displays.iter().find(|d| d.stage).map(|d| &*d.view));
                    v
                });
                if let (Some(l), Some(s)) = (v.layer(), shared(&pane(behind, at, radius, k, style, wish()))) {
                    plainly(|| put(&l, &s, if new { 0.0 } else { 0.8 }));
                }
                if new {
                    appear(&v);
                    g.panes.push((p, v));
                }
            }
        }
    }

    /// Somebody types. Written down at once, since the box may be gone before the app gets to it.
    fn typing(&self, id: usize, text: &NSString) {
        typed(id, &text.to_string());
        // the room may follow, once the typing rests
        unsafe {
            let _: () = msg_send![class!(NSObject), cancelPreviousPerformRequestsWithTarget: self, selector: sel!(rested:), object: std::ptr::null::<AnyObject>()];
            let _: () = msg_send![self, performSelector: sel!(rested:), withObject: std::ptr::null::<AnyObject>(), afterDelay: 0.25f64];
        }
    }

    /// `bare`: it lies on the room, not on glass.
    fn make(&self, i: &Item, bare: bool) -> Retained<NSView> {
        let mtm = self.mtm();
        let (tag, wish) = (i.id as isize, wish());
        let label = NSString::from_str(i.label());
        // where people write: a hollow in the glass, since the system's own field is an opaque box
        let hollow = |inner: &NSView, radius: f64| {
            let sheet = plate(frame(i.at, 0), mtm); // a scroll view has its own ideas about its layer
            sheet.addSubview(inner);
            if let Some(l) = sheet.layer() {
                l.setCornerRadius(radius);
                l.setBackgroundColor(Some(&NSColor::colorWithWhite_alpha(0.0, 0.24).CGColor()));
                l.setBorderColor(Some(&color(wish.ink).colorWithAlphaComponent(if wish.edges { 1.0 } else { 0.18 }).CGColor()));
                l.setBorderWidth(1.0);
            }
            sheet
        };
        let v: Retained<NSView> = match i.kind {
            // the glass itself is made by `lay_glass`
            Kind::Pane | Kind::Panel => {
                let v = NSView::new(mtm);
                v.setHidden(true);
                v
            }
            Kind::Group | Kind::Dots => {
                let v = plate(frame(i.at, PAD), mtm);
                if i.kind == Kind::Dots {
                    v.setAccessibilityElement(true);
                    v.setAccessibilityRole(Some(unsafe { NSAccessibilityStaticTextRole }));
                }
                return v;
            }
            Kind::Title | Kind::Track | Kind::Heading | Kind::Body | Kind::Small | Kind::Line | Kind::Time => {
                let l = words(i.kind, &i.text, mtm);
                l.setFrame(line(i.at, &l, matches!(i.kind, Kind::Track | Kind::Line | Kind::Time)));
                return l.into_super().into_super();
            }
            Kind::Symbol => {
                let b = NSButton::new(mtm);
                b.setButtonType(if keeps(i.id) { NSButtonType::Toggle } else { NSButtonType::MomentaryPushIn });
                b.setBordered(false);
                b.setImagePosition(NSCellImagePosition::ImageOnly);
                b.setContentTintColor(Some(&color(wish.ink)));
                b.setWantsLayer(true);
                b.into_super().into_super()
            }
            Kind::Button | Kind::Primary => {
                let b = NSButton::new(mtm);
                b.setButtonType(NSButtonType::MomentaryPushIn);
                let main = i.kind == Kind::Primary;
                if main {
                    b.setKeyEquivalent(ns_string!("\r"));
                }
                if real_glass() {
                    b.setBezelStyle(if bare { NSBezelStyle::Glass } else { NSBezelStyle::Push });
                    b.setControlSize(if i.at[3] > 34 { NSControlSize::ExtraLarge } else { NSControlSize::Large });
                    b.setBorderShape(NSControlBorderShape::Capsule);
                    b.setBezelColor(main.then(|| color(wish.gold)).as_deref());
                } else {
                    b.setBordered(false);
                    b.setWantsLayer(true);
                    if let Some(l) = b.layer() {
                        l.setCornerRadius(i.at[3] as f64 / 2.0);
                        let fill = if main { color(wish.gold) } else { color(wish.ink).colorWithAlphaComponent(0.13) };
                        l.setBackgroundColor(Some(&if bare { NSColor::clearColor() } else { fill }.CGColor()));
                        l.setBorderColor(Some(&color(wish.ink).CGColor()));
                        l.setBorderWidth(if wish.edges { 1.0 } else { 0.0 });
                    }
                }
                b.into_super().into_super()
            }
            Kind::Check => {
                let (row, l, s) = (NSView::initWithFrame(NSView::alloc(mtm), frame(i.at, 0)), words(i.kind, &i.text, mtm), NSSwitch::new(mtm));
                let size = s.intrinsicContentSize();
                let (w, h) = (i.at[2] as f64, i.at[3] as f64);
                s.setFrame(rect(w - size.width, (h - size.height) / 2.0, size.width, size.height));
                l.setAccessibilityElement(false); // the switch has the same words
                let tall = l.intrinsicContentSize().height;
                l.setFrame(rect(-2.0, (h - tall) / 2.0, w - size.width - 6.0, tall));
                s.setAccessibilityLabel(Some(&label));
                s.setTag(tag);
                unsafe {
                    s.setTarget(Some(self));
                    s.setAction(Some(sel!(pressed:)));
                }
                row.addSubview(&s);
                row.addSubview(&l);
                return row;
            }
            Kind::Choice(row) => {
                let labels = NSArray::from_retained_slice(&ROWS[row].options.iter().map(|o| NSString::from_str(o)).collect::<Vec<_>>());
                let s = unsafe { NSSegmentedControl::segmentedControlWithLabels_trackingMode_target_action(&labels, NSSegmentSwitchTracking::SelectOne, Some(self), Some(sel!(pressed:)), mtm) };
                s.setSegmentDistribution(NSSegmentDistribution::FillEqually);
                s.into_super().into_super()
            }
            Kind::Card(_) => {
                let (tile, b, l) = (NSView::initWithFrame(NSView::alloc(mtm), frame(i.at, PAD)), NSButton::new(mtm), words(i.kind, &i.text, mtm));
                let cards = self.ivars().cards.get_or_init(|| CARDS.iter().map(|c| decode_picture(c)).collect());
                let k = 2.0;
                let picture = |value: usize| {
                    let p = face(&Item { value, ..i.clone() }, Look::default(), &Mute, cards, k, wish, false)?;
                    Some(NSImage::initWithCGImage_size(NSImage::alloc(), &*image(&p)?, CGSize::new(p.w as f64 / k, p.h as f64 / k)))
                };
                b.setButtonType(NSButtonType::Toggle);
                b.setBordered(false);
                b.setImagePosition(NSCellImagePosition::ImageOnly);
                b.setImage(picture(0).as_deref());
                b.setAlternateImage(picture(1).as_deref());
                b.setFrame(tile.bounds());
                b.setAccessibilityLabel(Some(&label));
                b.setTag(tag);
                unsafe {
                    b.setTarget(Some(self));
                    b.setAction(Some(sel!(pressed:)));
                }
                l.setAlignment(NSTextAlignment::Center);
                l.setAccessibilityElement(false);
                let tall = l.intrinsicContentSize().height;
                l.setFrame(rect(PAD as f64, PAD as f64 + (22.0 - tall) / 2.0, i.at[2] as f64, tall));
                tile.addSubview(&b);
                tile.addSubview(&l);
                return tile;
            }
            Kind::Image(key) => {
                let (tile, b) = (NSView::initWithFrame(NSView::alloc(mtm), frame(i.at, PAD)), NSButton::new(mtm));
                let picture = |value: usize| {
                    let p = face(&Item { value, ..i.clone() }, Look::default(), &Mute, &[], 2.0, wish, false)?;
                    Some(NSImage::initWithCGImage_size(NSImage::alloc(), &*image(&p)?, CGSize::new(p.w as f64 / 2.0, p.h as f64 / 2.0)))
                };
                b.setButtonType(NSButtonType::Toggle);
                b.setBordered(false);
                b.setImagePosition(NSCellImagePosition::ImageOnly);
                b.setImage(picture(if i.value == PLAIN { PLAIN } else { 0 }).as_deref());
                b.setAlternateImage(picture(if i.value == PLAIN { PLAIN } else { 1 }).as_deref());
                b.setFrame(tile.bounds());
                b.setTag(tag);
                unsafe {
                    b.setTarget(Some(self));
                    b.setAction(Some(sel!(pressed:)));
                }
                tile.addSubview(&b);
                if tonearm::shelf::picture(key).is_none() {
                    // the name on a sleeve without a cover
                    let l = NSTextField::wrappingLabelWithString(&NSString::from_str(&i.text), mtm);
                    l.setFont(Some(&NSFont::systemFontOfSize(11.0)));
                    l.setTextColor(Some(&color(wish.ink)));
                    l.setAlignment(NSTextAlignment::Center);
                    l.setAccessibilityElement(false);
                    l.setFrame(rect(PAD as f64 + 6.0, PAD as f64 + 8.0, i.at[2] as f64 - 12.0, i.at[3] as f64 - 16.0));
                    tile.addSubview(&l);
                }
                return tile;
            }
            Kind::Slider => {
                let s = unsafe { NSSlider::sliderWithValue_minValue_maxValue_target_action(0.0, 0.0, NOTCHES as f64, Some(self), Some(sel!(pressed:)), mtm) };
                s.setContinuous(false); // moves the needle when it is let go
                s.setTrackFillColor(Some(&color(wish.ink)));
                s.into_super().into_super()
            }
            Kind::Edit => {
                let t: Retained<Field> = unsafe { msg_send![<Field as objc2::ClassType>::class(), textFieldWithString: &*NSString::from_str(&i.text)] };
                t.setBezeled(false);
                t.setDrawsBackground(false);
                t.setFont(Some(&NSFont::systemFontOfSize(13.0)));
                t.setTextColor(Some(&color(wish.ink)));
                t.setPlaceholderString(Some(&label));
                t.setTag(tag);
                t.setAccessibilityLabel(Some(&label));
                if i.id != CLIENT {
                    unsafe { t.setDelegate(Some(ProtocolObject::from_ref(self))) };
                }
                let (w, h, tall) = (i.at[2] as f64, i.at[3] as f64, t.intrinsicContentSize().height);
                t.setFrame(rect(10.0, ((h - tall) / 2.0).round(), w - 20.0, tall));
                let sheet = hollow(&t, h / 2.0);
                // the field is only as tall as its words; a click next to them counts too
                let around = NSButton::initWithFrame(NSButton::alloc(mtm), sheet.bounds());
                around.setTransparent(true);
                around.setRefusesFirstResponder(true);
                around.setAccessibilityElement(false);
                unsafe {
                    around.setTarget(Some(&t));
                    around.setAction(Some(sel!(selectText:)));
                }
                sheet.addSubview_positioned_relativeTo(&around, NSWindowOrderingMode::Below, Some(&t));
                sheet
            }
            Kind::Note => {
                let s = NSTextView::scrollableTextView(mtm);
                s.setBorderType(NSBorderType::NoBorder);
                s.setDrawsBackground(false);
                s.setAutohidesScrollers(true);
                s.setAccessibilityLabel(Some(&label));
                s.setFrame(rect(0.0, 0.0, i.at[2] as f64, i.at[3] as f64));
                if let Some(t) = s.documentView().and_then(|d| d.downcast::<NSTextView>().ok()) {
                    t.setRichText(false);
                    t.setDrawsBackground(false);
                    t.setTextContainerInset(CGSize::new(6.0, 9.0));
                    t.setTextColor(Some(&color(wish.ink)));
                    t.setFont(Some(&NSFont::systemFontOfSize(13.0)));
                    t.setAllowsUndo(true);
                    t.setAccessibilityLabel(Some(&label));
                    t.setDelegate(Some(ProtocolObject::from_ref(self)));
                }
                hollow(&s, 12.0)
            }
        };
        if let Some(c) = v.downcast_ref::<NSControl>() {
            c.setTag(tag);
            c.setAccessibilityLabel(Some(&label));
            unsafe {
                c.setTarget(Some(self));
                c.setAction(Some(sel!(pressed:)));
            }
        }
        v.setFrame(frame(i.at, 0));
        v
    }

    /// Shows the window, new or already open.
    fn open(&self) {
        let mtm = self.mtm();
        let open = self.ivars().app.try_borrow().ok().and_then(|a| a.as_ref()?.window.clone());
        let window = open.unwrap_or_else(|| {
            let style = NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Miniaturizable | NSWindowStyleMask::FullSizeContentView;
            let w = unsafe { NSWindow::initWithContentRect_styleMask_backing_defer(NSWindow::alloc(mtm), rect(0.0, 0.0, SIZE.0 as f64, SIZE.1 as f64), style, NSBackingStoreType::Buffered, false) };
            unsafe { w.setReleasedWhenClosed(false) };
            w.setRestorable(false);
            w.setTitle(ns_string!("Tonearm"));
            // the room goes up to the window's edge; an empty toolbar gives its buttons the place they have in Apple's apps
            w.setTitlebarAppearsTransparent(true);
            w.setTitleVisibility(NSWindowTitleVisibility::Hidden);
            w.setTitlebarSeparatorStyle(NSTitlebarSeparatorStyle::None);
            w.setToolbar(Some(&NSToolbar::new(mtm)));
            w.setToolbarStyle(NSWindowToolbarStyle::Unified);
            w.setContentSize(CGSize::new(SIZE.0 as f64, SIZE.1 as f64));
            w.setAppearance(NSAppearance::appearanceNamed(unsafe { NSAppearanceNameDarkAqua }).as_deref());
            w.setBackgroundColor(Some(&color(PAPER)));
            w.setAutorecalculatesKeyViewLoop(true);
            w.center();
            self.with(|a| {
                a.window = Some(w.clone());
                a.rebuild(mtm);
            });
            w
        });
        #[allow(deprecated)] // the replacement needs macOS 14
        NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
        window.makeKeyAndOrderFront(None); // also brings it back from the Dock
        self.with(App::look_again);
    }

    fn turn_to(&self, p: Page) {
        *AT_LOGIN.lock().unwrap() = None;
        self.with(|a| {
            a.mine.turned(p);
            a.page = p;
            a.look_again();
        });
        if let Some(w) = self.ivars().app.try_borrow().ok().and_then(|a| a.as_ref()?.window.clone()) {
            if w.firstResponder().is_some_and(|r| r.downcast_ref::<NSText>().is_some()) {
                w.makeFirstResponder(None); // a blinking caret costs more than the whole room
            }
        }
    }

    fn begin_tour(&self) {
        let mtm = self.mtm();
        self.ivars().wanted.set(0); // a cover still on its way is no longer for this deck
        self.with(|a| {
            a.mine.put_down(clock());
            a.deck = Deck::new(a.deck.set);
            a.tour = Some(Tour::begin(&mut a.deck, clock(), &mut a.screen));
            if a.deck.set[DESKTOP] == 1 {
                a.rebuild(mtm); // the desktop is only for real music
            }
        });
        self.turn_to(Page::Tour(0));
    }

    fn end_tour(&self) {
        let mtm = self.mtm();
        NSUserDefaults::standardUserDefaults().setBool_forKey(true, &NSString::from_str(TOURED));
        self.with(|a| {
            a.tour = None;
            a.deck = Deck::new(a.deck.set);
            a.page = Page::Now;
            a.rebuild(mtm);
        });
        self.turn_to(Page::Now);
        self.listen();
    }

    fn touring(&self) -> bool {
        self.ivars().app.try_borrow().is_ok_and(|a| a.as_ref().is_some_and(|a| a.tour.is_some()))
    }

    /// Turns to the players that are open, which makes macOS ask about each one once.
    fn listen(&self) {
        for p in [Player::Spotify, Player::Music] {
            self.may_ask(p);
        }
        self.look();
    }

    fn choose(&self, row: usize, value: u8) {
        let mtm = self.mtm();
        let mut asks = false;
        self.with(|a| {
            let before = a.deck.set;
            a.deck.set[row] = value;
            a.save();
            match &mut a.tour {
                Some(t) => t.changed(row, &mut a.deck, clock(), &mut a.screen),
                None => a.deck.refresh(clock(), &mut a.screen),
            }
            if row == DESKTOP || a.deck.set[DESKTOP] == 1 && (row == OWN || moves(&before, &a.deck.set)) {
                a.rebuild(mtm);
            }
            if row == FILM {
                film::forgive();
            }
            if row == DIARY && a.tour.is_none() {
                a.hear();
                asks = a.page == Page::Diary || value == 0 && a.mine.kept();
            }
        });
        if asks {
            self.run(DIARY_PAGE); // about what to do with what is there
        }
    }

    /// The introduction's button for a player: opens it if need be, since macOS only asks about apps that run.
    fn allow(&self, p: Player) {
        match p.trust().load(Relaxed) {
            ASKING | ALLOWED => return,
            REFUSED => return Native.browse(PRIVACY),
            MISSING if p == Player::Spotify => Native.browse("https://www.spotify.com/download/mac/"),
            _ => {}
        }
        p.trust().store(ASKING, Relaxed);
        self.refresh();
        self.on_the_side(sel!(allowed:), move || {
            let open = std::process::Command::new("/usr/bin/open").args(["-g", "-b", p.id()]).status();
            if !open.is_ok_and(|s| s.success()) {
                return p.trust().store(MISSING, Relaxed);
            }
            let mut answer = NOT_RUNNING;
            for _ in 0..40 {
                answer = p.permission();
                if answer != NOT_RUNNING {
                    break;
                }
                std::thread::sleep(Duration::from_millis(500));
            }
            p.answered(answer);
        });
    }

    /// The button next to the notice.
    fn help(&self) {
        let news = self.ivars().app.try_borrow().is_ok_and(|a| a.as_ref().is_some_and(|a| a.update.is_some()));
        let broke = self.ivars().app.try_borrow().is_ok_and(|a| a.as_ref().is_some_and(|a| a.broke));
        let stuck = self.ivars().app.try_borrow().is_ok_and(|a| a.as_ref().is_some_and(|a| a.stuck));
        if stuck {
            self.with(|a| a.stuck = false);
        } else if refused() {
            Native.browse(PRIVACY);
        } else if news {
            Native.browse(PAGE);
        } else if broke {
            self.run(LOGS);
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
            p.answered(p.permission());
        });
    }

    /// Finds out what is playing from the players that are open.
    fn look(&self) {
        if self.touring() {
            return; // the deck is taken, `listen` follows afterwards
        }
        for p in [Player::Spotify, Player::Music, Player::Tab] {
            if let Some((t, c)) = query(p) {
                let playing = t.playing;
                self.ivars().player.set(Some(p));
                self.show(t, c);
                if playing {
                    return;
                }
            }
        }
        self.with(App::hear); // a silent player says nothing, and the diary has something to show then
    }

    /// The menus every Mac app has, and everything the window's symbols do. Without Edit, not even Command-V works.
    fn menus(&self) {
        let mtm = self.mtm();
        let bar = NSMenu::new(mtm);
        let own = |text, id: usize, key| (text, sel!(command:), key, id);
        let system = |text, does, key| (text, does, key, 0);
        let line = ("", sel!(command:), "", 0);
        let rows = [
            ("Tonearm", vec![system("About Tonearm", sel!(orderFrontStandardAboutPanel:), ""), line, own("Settings…", SETTINGS, ","), line, system("Hide Tonearm", sel!(hide:), "h"), system("Quit Tonearm", sel!(terminate:), "q")]),
            ("Edit", vec![system("Undo", sel!(undo:), "z"), line, system("Cut", sel!(cut:), "x"), system("Copy", sel!(copy:), "c"), system("Paste", sel!(paste:), "v"), system("Select All", sel!(selectAll:), "a")]),
            ("View", vec![own("The Room", NOW, "1"), own("Rooms", ROOMS, "2"), own("Record Players", RECORD_PLAYERS, "3"), own("Take Your Time", LISTEN, "4"), own("Sleeve Notes", tonearm::mine::SLEEVE, "5"), own("Listening Diary", DIARY_PAGE, "6"), own("Your Things", THINGS_PAGE, "7"), own("Mixtape", TAPE_PAGE, "8"), line, own("Turntable on the Desktop", ON_DESKTOP, "d")]),
            ("Controls", vec![own("Play or Pause", PLAY, "p"), own("Next", NEXT, "\u{f703}"), own("Previous", PREVIOUS, "\u{f702}"), line, own("Mark This Moment", MARK, "k"), own("Lamp", LAMP_SWITCH, "l")]),
            ("Window", vec![system("Minimize", sel!(performMiniaturize:), "m"), system("Close", sel!(performClose:), "w")]),
            ("Help", vec![own("Show Introduction", TOUR, "")]),
        ];
        for (name, rows) in rows {
            let m = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str(name));
            for (text, does, key, id) in rows {
                if text.is_empty() {
                    m.addItem(&NSMenuItem::separatorItem(mtm));
                    continue;
                }
                let i = unsafe { m.addItemWithTitle_action_keyEquivalent(&NSString::from_str(text), Some(does), &NSString::from_str(key)) };
                if id != 0 {
                    unsafe { i.setTarget(Some(self)) };
                    i.setTag(id as isize);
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

    fn run(&self, id: usize) {
        let mtm = self.mtm();
        let set = |row: usize| self.ivars().app.try_borrow().ok().and_then(|a| a.as_ref().map(|a| a.deck.set[row])).unwrap_or(0);
        match id {
            PLAY => self.act(Touch::PlayPause),
            NEXT => self.act(Touch::Next),
            PREVIOUS if self.meant(Touch::Next).is_none() => {}
            PREVIOUS => self.control(Command::Previous),
            LAMP_SWITCH => self.act(Touch::Lamp),
            OPEN => self.open(),
            ON_DESKTOP => self.choose(DESKTOP, set(DESKTOP) ^ 1),
            LOGIN => set_at_login(!at_login()),
            QUIT => NSApplication::sharedApplication(mtm).terminate(None),
            LOGS => Native.browse(&tonearm::log::path().with_file_name("").to_string_lossy()),
            CONNECT => self.connect(),
            DISCONNECT => self.on_the_side(sel!(signedIn:), || SPOTIFY.disconnect()),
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
                set_at_login(false);
                self.with(|a| {
                    a.deck.set = load(|_| None);
                    a.off.clear();
                    a.save();
                    a.rebuild(mtm);
                });
            }
            PHOTO => self.ask_for_photo(),
            SAVE_TAPE => self.save_tape(),
            HELP => self.help(),
            _ if (LINE..LINE + LINES).contains(&id) => {
                let line = self.ivars().app.try_borrow().ok().and_then(|a| a.as_ref()?.deck.chalk.get(id - LINE).copied());
                if let Some(m) = line {
                    self.act(Touch::Seek(m));
                }
            }
            FIND_SPOTIFY | FIND_APPLE => {
                let to = self.ivars().app.try_borrow().ok().and_then(|a| a.as_ref()?.mine.find(id));
                if let Some((app, web)) = to
                    && !std::process::Command::new("/usr/bin/open").arg(app).status().is_ok_and(|s| s.success())
                {
                    Native.browse(&web);
                }
            }
            SETTINGS | NOW | ROOMS | RECORD_PLAYERS => {
                if !self.touring() {
                    self.turn_to(match id { NOW => Page::Now, ROOMS => Page::Rooms, RECORD_PLAYERS => Page::Players, _ => Page::Settings });
                }
                self.open();
            }
            TOUR => self.begin_tour(),
            FORWARD | BACK | SKIP => {
                let step = self.ivars().app.try_borrow().ok().and_then(|a| a.as_ref()?.tour.as_ref().map(|t| t.step));
                let to = match step {
                    Some(n) if id == BACK => n.saturating_sub(1),
                    Some(n) if id == FORWARD && n + 1 < STEPS => n + 1,
                    Some(_) => return self.end_tour(),
                    None => return,
                };
                self.with(|a| if let Some(t) = &mut a.tour { t.go(to, &mut a.deck, clock(), &mut a.screen) });
                self.turn_to(Page::Tour(to));
            }
            ALLOW => self.allow(Player::Spotify),
            id if id == ALLOW + 1 => self.allow(Player::Music),
            _ if let Some((row, value)) = chosen(id) => self.choose(row, value),
            _ if ROWS.get(id.wrapping_sub(FLIP)).is_some_and(|r| r.options == ON_OFF) => self.choose(id - FLIP, set(id - FLIP) ^ 1),
            DISPLAY..FLIP => {
                let Some(s) = NSScreen::screens(mtm).iter().nth(id - DISPLAY) else { return };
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
            _ if !self.touring() => {
                let mut to = None;
                self.with(|a| to = a.mine.command(id, &mut a.deck, clock(), &mut a.screen));
                if let Some(p) = to {
                    self.turn_to(p);
                    self.open();
                }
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

    fn start(&self) {
        let mtm = self.mtm();
        let d = NSUserDefaults::standardUserDefaults();
        let set = load(|k| {
            let k = NSString::from_str(k);
            d.objectForKey(&k).map(|_| d.integerForKey(&k).clamp(0, 255) as u8)
        });
        let off = d.stringForKey(ns_string!("DisplaysOff")).map(|s| s.to_string()).unwrap_or_default();
        let off = off.split('|').filter(|s| !s.is_empty()).map(Into::into).collect();
        let screen = Screen { displays: vec![], player: 0, behind: None, lit: 0, target: self.retain(), timer: None };
        *self.ivars().app.borrow_mut() = Some(App { deck: Deck::new(set), mine: Mine::open(Mine::folder()), screen, off, window: None, page: Page::Now, tour: None, signing: false, broke: BROKE.load(Relaxed) == 1, stuck: false, update: None });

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
            NSWorkspace::sharedWorkspace().notificationCenter().addObserver_selector_name_object(self, sel!(wishes:), Some(NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification), None);
            c.addObserver_selector_name_object(self, sel!(screens:), Some(NSApplicationDidChangeScreenParametersNotification), None);
        }
        // Sees clicks other apps receive, so nothing of ours ever sits on top of the desktop icons.
        let me = self.retain();
        let block = RcBlock::new(move |e: NonNull<NSEvent>| me.clicked(unsafe { e.as_ref() }));
        if let Some(m) = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(NSEventMask::LeftMouseDown, &block) {
            _ = self.ivars().monitor.set(m);
        }
        // and clicks in the app's own window
        let me = self.retain();
        let block = RcBlock::new(move |e: NonNull<NSEvent>| {
            me.clicked(unsafe { e.as_ref() });
            e.as_ptr()
        });
        if let Some(m) = unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::LeftMouseDown, &block) } {
            std::mem::forget(m); // for as long as the app runs
        }

        self.menus();
        let toured = d.boolForKey(&NSString::from_str(TOURED));
        if !toured {
            self.begin_tour(); // before there is a window, so that it is the first thing in it
        }
        self.open(); // however Tonearm was started, at login too
        if toured {
            self.listen(); // otherwise macOS asks about the players in the introduction, with the reason next to it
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
        if self.touring() {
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
            (t.art_id, t.art, t.wear) = (a.deck.track.art_id, a.deck.track.art.clone(), a.deck.track.wear);
            a.put_on(t);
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
        self.ask(link, Rc::new(got), 0);
    }

    /// `failed`: how often this has been tried in vain.
    fn ask(&self, link: &str, got: Rc<dyn Fn(&NSData)>, failed: usize) {
        let Some(url) = NSURL::URLWithString(&NSString::from_str(link)) else { return };
        let session = unsafe {
            NSURLSession::sessionWithConfiguration_delegate_delegateQueue(&NSURLSessionConfiguration::ephemeralSessionConfiguration(), None, Some(&NSOperationQueue::mainQueue()))
        };
        let (me, link) = (self.retain(), link.to_string());
        let done = RcBlock::new(move |data: *mut NSData, answer: *mut NSURLResponse, _: *mut NSError| {
            // a failed request counts as an empty answer, until a later one does better
            if answer.is_null() && let Some(wait) = AGAIN.get(failed) {
                let (me, link, got) = (me.clone(), link.clone(), got.clone());
                let again = RcBlock::new(move |_: NonNull<NSTimer>| me.ask(&link, got.clone(), failed + 1));
                unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(*wait as f64, false, &again) };
            }
            if failed == 0 || !answer.is_null() {
                got(unsafe { data.as_ref() }.unwrap_or(&NSData::new()));
            }
        });
        unsafe { session.dataTaskWithURL_completionHandler(&url, &done) }.resume();
        session.finishTasksAndInvalidate();
    }

    /// Seen on a slow Mac: the system gives up on starting its dialog, and starts it the next time. Its alert would hang
    /// for minutes then, since that waits for the same service for its icon.
    fn no_dialog(&self) {
        log("macOS didn't open its dialog for files");
        self.with(|a| a.stuck = true);
    }

    /// Asks for a picture and hangs it on the wall.
    fn ask_for_photo(&self) {
        let mtm = self.mtm();
        // its own openPanel ends the app where macOS can't start the dialog
        let ask: Option<Retained<NSOpenPanel>> = unsafe { msg_send![NSOpenPanel::class(), openPanel] };
        let Some(ask) = ask else { return self.no_dialog() };
        self.with(|a| a.stuck = false);
        ask.setMessage(Some(ns_string!("Choose a photo for the wall")));
        let kinds = NSImage::imageTypes();
        // its successor needs one more framework for the same list
        let _: () = unsafe { msg_send![&*ask, setAllowedFileTypes: &*kinds] };
        if ask.runModal() != NSModalResponseOK {
            return;
        }
        let file = ask.URL().and_then(|u| NSData::dataWithContentsOfURL(&u));
        match file.and_then(|f| photo(&f)) {
            Some(p) => {
                self.with(|a| a.mine.hang(Some(p)));
                self.turn_to(Page::Now); // it hangs behind the page
            }
            None => {
                log("the photo can't be opened");
                sorry("Tonearm can't open this picture.", "Try another one, or save it as a JPEG first.", mtm);
            }
        }
    }

    /// Asks where the picture of the mixtape should go, and paints it there.
    fn save_tape(&self) {
        let mtm = self.mtm();
        let Some((tape, design)) = self.ivars().app.try_borrow().ok().and_then(|a| a.as_ref().map(|a| (a.mine.tape.clone(), a.deck.set[DESIGN]))) else { return };
        let ask: Option<Retained<NSSavePanel>> = unsafe { msg_send![NSSavePanel::class(), savePanel] };
        let Some(ask) = ask else { return self.no_dialog() };
        self.with(|a| a.stuck = false);
        ask.setMessage(Some(ns_string!("Save the mixtape as a picture")));
        ask.setNameFieldStringValue(&NSString::from_str(&tape.file()));
        if ask.runModal() != NSModalResponseOK {
            return;
        }
        let rgb = tape.sheet(design, &mut |t, size, style| letters(t, "", size, style).unwrap_or_else(|| vec![0; LYRIC_SIZE.0 * LYRIC_SIZE.1]));
        let saved = ask.URL().zip(jpeg(&rgb, SHEET)).is_some_and(|(to, file)| file.writeToURL_atomically(&to, true));
        if !saved {
            log("the mixtape can't be saved as a picture");
            sorry("Tonearm can't save the picture there.", "Try another folder.", mtm);
        }
    }

    /// Asks the player on this Mac first. Spotify's own service is for when that is not possible.
    fn control(&self, c: Command) {
        if self.ivars().player.get() == Some(Player::Tab) {
            return LINK.order(match c {
                Command::PlayPause => "toggle".into(),
                Command::Play => "play".into(),
                Command::Pause => "pause".into(),
                Command::Next => "next".into(),
                Command::Previous => "previous".into(),
                Command::Seek(t) => format!("seek {}", t.as_secs_f64()),
            }); // it tells how it went
        }
        let p = self.ivars().player.get().filter(|p| p.running());
        let what = match c {
            Command::PlayPause => "playpause".into(),
            Command::Play => "play".into(),
            Command::Pause => "pause".into(),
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
            self.open(); // it says what to do about it
        } else if p != Some(Player::Music) {
            // the keychain and the network can both take a while
            std::thread::spawn(move || SPOTIFY.connected() && SPOTIFY.send(c));
        }
    }

    fn connect(&self) {
        let field = self.ivars().shown.borrow().iter().find(|s| s.0.id == CLIENT).map(|s| s.1.clone());
        let client = field.and_then(|v| v.subviews().lastObject()?.downcast::<NSTextField>().ok()).map(|t| t.stringValue().to_string()).unwrap_or_default();
        self.with(|a| a.signing = true);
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

    /// What a touch does now, if anything.
    fn meant(&self, t: Touch) -> Option<Touch> {
        self.ivars().app.try_borrow().ok()?.as_ref()?.deck.meant(t)
    }

    fn act(&self, t: Touch) {
        let Some(t) = self.meant(t) else { return };
        match t {
            Touch::PlayPause => self.control(Command::PlayPause),
            Touch::Next => self.control(Command::Next),
            Touch::Seek(done) => {
                let to = self.ivars().app.try_borrow().ok().and_then(|a| a.as_ref()?.deck.moment(done));
                self.control(to.map_or(Command::PlayPause, Command::Seek));
            }
            Touch::Lamp => {
                let on = self.ivars().app.try_borrow().is_ok_and(|a| a.as_ref().is_some_and(|a| a.deck.set[LAMP_ON] == 1));
                self.choose(LAMP_ON, !on as u8);
            }
        }
    }

    fn clicked(&self, _: &NSEvent) {
        let mtm = self.mtm();
        let p = NSEvent::mouseLocation();
        let under = NSWindow::windowNumberAtPoint_belowWindowWithWindowNumber(p, 0, mtm);
        let desk = on_desktop(under);
        let hit = self.ivars().app.try_borrow().ok().and_then(|a| {
            let a = a.as_ref()?;
            a.screen.displays.iter().filter(|d| if d.stage { d.window.windowNumber() == under } else { desk }).find_map(|d| {
                let f = d.place();
                let (px, py) = (p.x - f.origin.x, f.origin.y + f.size.height - p.y);
                let within = (0.0..f.size.width).contains(&px) && (0.0..f.size.height).contains(&py);
                let (k, x, y) = fit(f.size.width, f.size.height, if d.stage { &WHOLE } else { &a.deck.set });
                let covered = d.stage && self.ivars().glass.borrow().panes.iter().any(|(p, _)| holds(p.0, [px as i32, py as i32, 1, 1]));
                let (x, y) = ((px - x) / k, (py - y) / k);
                (within && !covered).then(|| if film::is_on(&d.view) && inside(&tonearm::scene::SLEEVE, x, y) { LINK.order("show"); None } else if a.tour.is_some() { touch(a.deck.player(), x, y) } else { a.deck.aim(x, y) }).flatten()
            })
        });
        let Some(t) = hit else { return };
        if self.touring() {
            self.with(|a| if let Some(tour) = &mut a.tour { tour.touch(t, &mut a.deck, clock(), &mut a.screen) });
        } else {
            self.act(t);
        }
    }

    fn fill(&self, menu: &NSMenu) {
        let mtm = self.mtm();
        menu.removeAllItems();
        let Some((name, look, set, own)) = self.ivars().app.try_borrow().ok().and_then(|a| a.as_ref().map(|a| (if a.tour.is_some() { String::new() } else { a.deck.track.name() }, a.deck.look(), a.deck.set, a.tour.is_none().then(|| a.deck.running().is_some())))) else { return };
        let item = |text: &str, id: usize, on: bool| {
            let i = unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(mtm), &NSString::from_str(text), Some(sel!(command:)), ns_string!("")) };
            unsafe { i.setTarget(Some(self)) };
            i.setTag(id as isize);
            i.setState(if on { NSControlStateValueOn } else { NSControlStateValueOff });
            i.setEnabled(id != 0);
            let sym = match id {
                PLAY => if look.playing { Sym::Pause } else { Sym::Play },
                NEXT => Sym::Next,
                PREVIOUS => Sym::Previous,
                LAMP_SWITCH => Sym::Lamp,
                ON_DESKTOP => Sym::Desktop,
                SETTINGS => Sym::Settings,
                _ => return i,
            };
            i.setImage(symbol(sym, text, 13.0).as_deref());
            i
        };
        let line = || menu.addItem(&NSMenuItem::separatorItem(mtm));
        menu.addItem(&item(if name.is_empty() { "Nothing playing" } else { &name }, 0, false));
        line();
        menu.addItem(&item(if look.playing { "Pause" } else { "Play" }, PLAY, false));
        menu.addItem(&item("Next", NEXT, false));
        menu.addItem(&item("Previous", PREVIOUS, false));
        line();
        menu.addItem(&item("Lamp", LAMP_SWITCH, look.lamp));
        for (row, id, sym, title) in [(SCENE, ROOMS, Sym::Rooms, "Room"), (PLAYER, RECORD_PLAYERS, Sym::Record, "Record Player")] {
            let (options, top) = (NSMenu::new(mtm), item(title, id, false));
            top.setImage(symbol(sym, title, 13.0).as_deref());
            options.setAutoenablesItems(false);
            ROWS[row].options.iter().enumerate().for_each(|(i, name)| options.addItem(&item(name, choice(row, i), set[row] as usize == i)));
            top.setSubmenu(Some(&options));
            menu.addItem(&top);
        }
        menu.addItem(&item("Turntable on the Desktop", ON_DESKTOP, set[DESKTOP] == 1));
        line();
        if let Some(running) = own {
            own_menu(running).iter().for_each(|(id, text)| menu.addItem(&item(text, *id, false)));
            line();
        }
        menu.addItem(&item("Open Tonearm", OPEN, false));
        menu.addItem(&item("Settings…", SETTINGS, false));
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

fn color(c: u32) -> Retained<NSColor> {
    let v = |s: u32| (c >> s & 255) as f64 / 255.0;
    NSColor::colorWithSRGBRed_green_blue_alpha(v(16), v(8), v(0), 1.0)
}

/// macOS 26 has Liquid Glass of its own.
fn real_glass() -> bool {
    static HAS: LazyLock<bool> = LazyLock::new(|| AnyClass::get(c"NSGlassEffectView").is_some());
    *HAS
}

fn wish() -> Wish {
    let w = NSWorkspace::sharedWorkspace();
    Wish::new(w.accessibilityDisplayShouldReduceTransparency(), w.accessibilityDisplayShouldIncreaseContrast())
}

/// A place in the window, which AppKit counts from the bottom, and some more on every side.
fn frame([x, y, w, h]: [i32; 4], more: i32) -> CGRect {
    rect((x - more) as f64, (SIZE.1 - y - h - more) as f64, (w + 2 * more) as f64, (h + 2 * more) as f64)
}

fn holds(a: [i32; 4], b: [i32; 4]) -> bool {
    a[0] <= b[0] && a[1] <= b[1] && a[0] + a[2] >= b[0] + b[2] && a[1] + a[3] >= b[1] + b[3]
}

/// Commands whose symbol stays pressed.
fn keeps(id: usize) -> bool {
    matches!(id, LAMP_SWITCH | ON_DESKTOP)
}

/// A view that only shows a picture.
fn plate(at: CGRect, mtm: MainThreadMarker) -> Retained<NSView> {
    let v = NSView::initWithFrame(NSView::alloc(mtm), at);
    v.setLayer(Some(&CALayer::new()));
    v.setWantsLayer(true);
    v
}

/// New things come in softly instead of all at once.
fn appear(v: &NSView) {
    v.setAlphaValue(0.0);
    v.animator().setAlphaValue(1.0); // a quarter of a second
}

fn symbol(s: Sym, label: &str, size: f64) -> Option<Retained<NSImage>> {
    let how = NSImageSymbolConfiguration::configurationWithPointSize_weight(size, unsafe { NSFontWeightMedium });
    NSImage::imageWithSystemSymbolName_accessibilityDescription(&NSString::from_str(s.sf()), Some(&NSString::from_str(label)))?.imageWithSymbolConfiguration(&how)
}

fn words(kind: Kind, text: &str, mtm: MainThreadMarker) -> Retained<NSTextField> {
    let (wish, (size, _, bold)) = (wish(), kind.type_of());
    let text = NSString::from_str(text);
    let wraps = matches!(kind, Kind::Title | Kind::Heading | Kind::Body | Kind::Small);
    let l = if wraps { NSTextField::wrappingLabelWithString(&text, mtm) } else { NSTextField::labelWithString(&text, mtm) };
    l.setSelectable(false);
    let weight = unsafe { if bold { NSFontWeightSemibold } else { NSFontWeightRegular } };
    let font = if kind == Kind::Time { NSFont::monospacedDigitSystemFontOfSize_weight(size, weight) } else { NSFont::systemFontOfSize_weight(size, weight) };
    l.setFont(Some(&font));
    l.setTextColor(Some(&color(if matches!(kind, Kind::Small | Kind::Line | Kind::Time) { wish.faint } else { wish.ink })));
    if kind == Kind::Time {
        l.setAlignment(NSTextAlignment::Center);
    } else if !wraps {
        l.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    }
    l
}

/// Where a label goes, so that its letters begin where the item does: AppKit keeps two points on both sides.
fn line([x, y, w, h]: [i32; 4], l: &NSTextField, middle: bool) -> CGRect {
    let r = frame([x - 2, y, w + 4, h], 0);
    let tall = l.intrinsicContentSize().height;
    if middle { rect(r.origin.x, r.origin.y + (r.size.height - tall) / 2.0, r.size.width, tall) } else { r }
}

/// For pictures that have no words in them.
struct Mute;

impl Letters for Mute {
    fn draw(&self, _: &Words, w: usize, h: usize) -> Vec<u8> {
        vec![0; w * h]
    }
}

/// Puts an item's words and value on its control, where they differ.
fn fill(v: &NSView, i: &Item) {
    let on = if i.value == 1 { NSControlStateValueOn } else { NSControlStateValueOff };
    // a switch and a card have their words next to them
    let parts = v.subviews();
    let (v, words) = match i.kind {
        Kind::Image(_) => (parts.objectAtIndex(0), None),
        Kind::Check | Kind::Card(_) => (parts.objectAtIndex(0), parts.objectAtIndex(1).downcast::<NSTextField>().ok()),
        Kind::Note => (parts.objectAtIndex(0), None),
        Kind::Edit => (parts.objectAtIndex(1), None),
        _ => (v.retain(), None),
    };
    if let Some(l) = words {
        if l.stringValue().to_string() != i.text {
            l.setStringValue(&NSString::from_str(&i.text));
            v.setAccessibilityLabel(Some(&NSString::from_str(&i.text)));
        }
        l.setAlphaValue(if i.live { 1.0 } else { 0.4 });
    }
    if let Kind::Group | Kind::Dots = i.kind {
        if let (Some(l), Some(s)) = (v.layer(), face(i, Look::default(), &Mute, &[], 2.0, wish(), false).and_then(|p| shared(&p))) {
            plainly(|| put(&l, &s, 0.0));
        }
        v.setAccessibilityLabel(Some(&NSString::from_str(&i.text)));
    } else if let Some(s) = v.downcast_ref::<NSSwitch>() {
        if s.state() != on {
            s.setState(on);
        }
    } else if let Some(b) = v.downcast_ref::<NSButton>() {
        match i.kind {
            Kind::Card(_) => b.setState(on),
            Kind::Image(_) => {
                b.setState(on);
                b.setToolTip(Some(&NSString::from_str(&i.text)));
                b.setAccessibilityLabel(Some(&NSString::from_str(&i.text)));
            }
            Kind::Symbol => {
                let label = NSString::from_str(i.label());
                if let Some(sym) = i.sym.filter(|_| b.image().is_none() || b.toolTip().is_none_or(|t| t != label)) {
                    let size = if i.id == PLAY { 22.0 } else if sym == Sym::Close { 12.0 } else { 15.0 };
                    // a colour of its own, since AppKit greys a toggle that is off as if it couldn't be pressed
                    let white = NSImageSymbolConfiguration::configurationWithPaletteColors(&NSArray::from_retained_slice(&[color(wish().ink)]));
                    b.setImage(symbol(sym, i.label(), size).and_then(|s| s.imageWithSymbolConfiguration(&s.symbolConfiguration().configurationByApplyingConfiguration(&white))).as_deref());
                    b.setToolTip(Some(&label));
                    b.setAccessibilityLabel(Some(&label));
                }
                b.setState(if keeps(i.id) { on } else { NSControlStateValueOff });
                if let Some(l) = b.layer() {
                    l.setCornerRadius(i.at[2].min(i.at[3]) as f64 / 2.0);
                    l.setBackgroundColor(Some(&color(INK).colorWithAlphaComponent(if i.value == 1 { 0.22 } else { 0.0 }).CGColor()));
                }
            }
            _ if b.title().to_string() != i.text => {
                let look = wish();
                let centred = NSMutableParagraphStyle::new();
                centred.setAlignment(NSTextAlignment::Center);
                let (size, _, bold) = i.kind.type_of();
                let font = NSFont::systemFontOfSize_weight(size, unsafe { if bold { NSFontWeightSemibold } else { NSFontWeightRegular } });
                let ink = color(if i.kind == Kind::Primary { look.on_gold } else { look.ink });
                let keys = unsafe { [NSFontAttributeName, NSForegroundColorAttributeName, NSParagraphStyleAttributeName] };
                let looks = NSDictionary::<NSString, AnyObject>::from_slices(&keys, &[font.as_ref(), ink.as_ref(), centred.as_ref()]);
                let title = unsafe { NSAttributedString::new_with_attributes(&NSString::from_str(&i.text), &looks) };
                b.setAttributedTitle(&title);
                b.setAccessibilityLabel(Some(&NSString::from_str(i.label())));
            }
            _ => {}
        }
    } else if let Some(s) = v.downcast_ref::<NSSegmentedControl>() {
        s.setSelectedSegment(i.value as isize);
    } else if let Some(s) = v.downcast_ref::<NSSlider>() {
        s.setDoubleValue(i.value as f64);
    } else if let Some(t) = v.downcast_ref::<NSScrollView>().and_then(|s| s.documentView()?.downcast::<NSTextView>().ok()) {
        if t.string().to_string() != i.text {
            t.setString(&NSString::from_str(&i.text));
        }
    } else if let Some(t) = v.downcast_ref::<NSTextField>().filter(|_| i.id != CLIENT)
        && t.stringValue().to_string() != i.text
    {
        t.setStringValue(&NSString::from_str(&i.text));
    }
    if let Some(c) = v.downcast_ref::<NSControl>().filter(|c| i.id != 0 && c.isEnabled() != i.live) {
        c.setEnabled(i.live);
    }
}

fn refused() -> bool {
    [Player::Spotify, Player::Music].iter().any(|p| p.trust().load(Relaxed) == REFUSED)
}

static BROKE: AtomicU8 = AtomicU8::new(0);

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

/// Forgotten on a change of page and when the app comes to the front. Asking can take a quarter of a second.
static AT_LOGIN: Mutex<Option<bool>> = Mutex::new(None);

fn at_login() -> bool {
    *AT_LOGIN.lock().unwrap().get_or_insert_with(|| {
        let status: isize = unsafe { msg_send![&login_item(), status] };
        status == 1
    })
}

fn set_at_login(on: bool) {
    *AT_LOGIN.lock().unwrap() = None;
    let (s, none) = (login_item(), std::ptr::null_mut::<*mut NSError>());
    let _: bool = unsafe { if on { msg_send![&s, registerAndReturnError: none] } else { msg_send![&s, unregisterAndReturnError: none] } };
    let status: isize = unsafe { msg_send![&s, status] };
    if on && status == 2 {
        // the user once switched it off in System Settings, and only there can it be allowed again
        let _: () = unsafe { msg_send![class!(SMAppService), openSystemSettingsLoginItems] };
    }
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
    use tonearm::pages::*;

    #[test]
    fn the_system_has_every_symbol() {
        use Sym::*;
        for s in [Play, Pause, Previous, Next, Lamp, Rooms, Desktop, Settings, Close, Minimize, Back, Forward, Check, Record, Write, Bookmark, Timer, Horizon, Moon, Quote, Book, Calendar, Clock, Reset, Music, Microphone, Speaker, Trash, Plus, Chair, Text, Shuffle, Repeat] {
            assert!(super::symbol(s, "", 15.0).is_some(), "{}", s.sf());
        }
    }

    #[test]
    fn the_system_draws_the_words_in_the_middle() {
        tonearm::lyrics::check_letters(super::letters);
    }

    #[test]
    fn a_photo_stands_upright() {
        let p = super::photo(&objc2_foundation::NSData::with_bytes(include_bytes!("../tests/photo.jpg"))).expect("read");
        assert_eq!((p.w, p.h), (800, 533));
        let (sky, ground) = (&p.rgb[..3], &p.rgb[p.rgb.len() - 3..]);
        assert!(sky[0] > 120 && sky[2] > 140 && ground.iter().all(|v| *v < 60), "{sky:?} above {ground:?}");
    }

    #[test]
    fn the_system_hashes_and_draws_lots() {
        tonearm::spotify::check_system(&super::Native);
    }
}
