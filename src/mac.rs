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
use crate::mac_window::Window;
use tonearm::pages::{self, ABSENT, ALLOWED, ASKING, NEEDED, Page, REFUSED, UNKNOWN, View};
use tonearm::{apple, deck::*, light::Art, log::log, room::*, scene::*, settings::*, spotify::*};
use std::alloc::{GlobalAlloc, Layout, System as Heap};
use std::cell::{Cell, OnceCell, RefCell};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ptr::NonNull;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};
use std::time::Duration;

#[link(name = "ServiceManagement", kind = "framework")]
unsafe extern "C" {}

// ---------------------------------------------------------------- drawing

struct Display {
    /// Its own on the desktop, else Tonearm's.
    window: Retained<NSWindow>,
    view: Retained<NSView>,
    /// Part of Tonearm's window, not of the desktop.
    inside: bool,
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

pub fn image(p: &Picture) -> Option<CFRetained<CGImage>> {
    let data = CFData::from_bytes(&p.bgra);
    let provider = CGDataProvider::with_cf_data(Some(&data))?;
    let space = unsafe { CGColorSpace::with_name(Some(kCGColorSpaceSRGB)) }?;
    let info = CGBitmapInfo(CGImageAlphaInfo::PremultipliedFirst.0 | CGImageByteOrderInfo::Order32Little.0);
    unsafe { CGImage::new(p.w, p.h, 8, 32, p.w * 4, Some(&space), info, Some(&provider), std::ptr::null(), true, CGColorRenderingIntent::RenderingIntentDefault) }
}

/// Drawing a room takes some big buffers for a moment. macOS 26 keeps such memory after it is freed, 56 MB of it, so
/// these come straight from the system and go straight back.
struct Memory;

const BIG: usize = 8 << 20;

unsafe extern "C" {
    fn mmap(at: *mut u8, size: usize, access: i32, flags: i32, file: i32, from: i64) -> *mut u8;
    fn munmap(at: *mut u8, size: usize) -> i32;
}

unsafe impl GlobalAlloc for Memory {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        if l.size() < BIG {
            return unsafe { Heap.alloc(l) };
        }
        // readable and writable, private and anonymous; comes zeroed and aligned to a page
        let p = unsafe { mmap(std::ptr::null_mut(), l.size(), 3, 0x1002, -1, 0) };
        if p as isize == -1 { std::ptr::null_mut() } else { p }
    }

    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        unsafe { if l.size() < BIG { Heap.alloc_zeroed(l) } else { self.alloc(l) } }
    }

    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { if l.size() < BIG { Heap.dealloc(p, l) } else { _ = munmap(p, l.size()) } }
    }

    unsafe fn realloc(&self, p: *mut u8, l: Layout, size: usize) -> *mut u8 {
        unsafe {
            if l.size() < BIG && size < BIG {
                return Heap.realloc(p, l, size);
            }
            let new = self.alloc(Layout::from_size_align_unchecked(size, l.align()));
            if !new.is_null() {
                std::ptr::copy_nonoverlapping(p, new, l.size().min(size));
                self.dealloc(p, l);
            }
            new
        }
    }
}

#[global_allocator]
static MEMORY: Memory = Memory;

#[link(name = "IOSurface", kind = "framework")]
unsafe extern "C" {}
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGColorSpaceCopyPropertyList(space: *const CGColorSpace) -> *mut AnyObject;
}

/// A picture in memory shared with the window server. Of a plain image Core Animation would draw itself a second copy,
/// which costs more time than everything else a playing record does, and 20 MB for the room.
fn surface(p: &Picture) -> Option<Retained<AnyObject>> {
    let keys = [ns_string!("IOSurfaceWidth"), ns_string!("IOSurfaceHeight"), ns_string!("IOSurfaceBytesPerElement"), ns_string!("IOSurfacePixelFormat")];
    let values = [p.w, p.h, 4, u32::from_be_bytes(*b"BGRA") as usize].map(NSNumber::new_usize);
    let is = NSDictionary::from_retained_objects(&keys, &values);
    let space = unsafe { CGColorSpace::with_name(Some(kCGColorSpaceSRGB)) }?;
    unsafe {
        let s: Option<Retained<AnyObject>> = msg_send![msg_send![objc2::class!(IOSurface), alloc], initWithProperties: &*is];
        let s = s?;
        if let Some(srgb) = Retained::from_raw(CGColorSpaceCopyPropertyList(&*space)) {
            let _: () = msg_send![&s, setAttachment: &*srgb, forKey: ns_string!("IOSurfaceColorSpace")];
        }
        let locked: i32 = msg_send![&s, lockWithOptions: 0u32, seed: std::ptr::null_mut::<u32>()];
        if locked != 0 {
            return None;
        }
        let to: *mut std::ffi::c_void = msg_send![&s, baseAddress];
        let row: isize = msg_send![&s, bytesPerRow];
        for (y, line) in p.bgra.chunks_exact(p.w * 4).enumerate() {
            std::ptr::copy_nonoverlapping(line.as_ptr(), to.cast::<u8>().add(y * row as usize), line.len());
        }
        let _: i32 = msg_send![&s, unlockWithOptions: 0u32, seed: std::ptr::null_mut::<u32>()];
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
    /// Behind the icons of a display.
    fn on_desktop(screen: &NSScreen, mtm: MainThreadMarker) -> Self {
        let frame = screen.frame();
        let window = unsafe { NSWindow::initWithContentRect_styleMask_backing_defer(NSWindow::alloc(mtm), frame, NSWindowStyleMask::Borderless, NSBackingStoreType::Buffered, false) };
        unsafe { window.setReleasedWhenClosed(false) };
        window.setLevel(CGWindowLevelForKey(CGWindowLevelKey::DesktopWindowLevelKey) as isize);
        window.setCollectionBehavior(NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::Stationary | NSWindowCollectionBehavior::IgnoresCycle);
        window.setIgnoresMouseEvents(true);
        window.setHasShadow(false);
        window.setCanHide(false); // hiding the app is about its window, not the desktop
        window.setRestorable(false);
        window.setOpaque(false);
        window.setBackgroundColor(Some(&NSColor::clearColor()));
        let d = Self::new(window, rect(0.0, 0.0, frame.size.width, frame.size.height), false, mtm);
        d.window.setContentView(Some(&d.view));
        d.window.orderFrontRegardless();
        d
    }

    /// In Tonearm's own window.
    fn within(parent: &NSView, frame: CGRect, mtm: MainThreadMarker) -> Option<Self> {
        let d = Self::new(parent.window()?, frame, true, mtm);
        d.view.setAccessibilityLabel(Some(ns_string!("The room")));
        parent.addSubview(&d.view);
        Some(d)
    }

    fn new(window: Retained<NSWindow>, frame: CGRect, inside: bool, mtm: MainThreadMarker) -> Self {
        let (k, x, y) = fit(frame.size.width, frame.size.height);
        let root = CALayer::new();
        root.setFrame(rect(0.0, 0.0, frame.size.width, frame.size.height));
        // The room counts pixels from the top. Not set on the root, where AppKit manages it.
        let flip = CALayer::new();
        flip.setFrame(root.bounds());
        flip.setGeometryFlipped(true);
        flip.setMasksToBounds(true); // nor this: AppKit would switch it off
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

        let view = NSView::initWithFrame(NSView::alloc(mtm), frame);
        view.setLayer(Some(&root));
        view.setWantsLayer(true);
        Display { window, view, inside, back, arm, label, spindle, lyric }
    }
}

const TURN: &str = "transform.rotation.z";

impl Stage for Screen {
    fn room(&mut self, r: &Room) {
        let (Some(back), Some(label), Some(spindle)) = (surface(&r.back), surface(&r.label), surface(&r.spindle)) else { return };
        plainly(|| {
            for d in &self.displays {
                put(&d.back, &back, 0.8);
                put(&d.label, &label, 0.8);
                put(&d.spindle, &spindle, 0.8);
            }
        });
    }

    fn arm(&mut self, p: &Picture, quick: bool) {
        let Some(arm) = surface(p) else { return };
        plainly(|| self.displays.iter().for_each(|d| put(&d.arm, &arm, if quick { 0.06 } else { 0.5 })));
    }

    fn letters(&mut self, line: &str, next: &str, size: f64) -> Vec<u8> {
        letters(line, next, size).unwrap_or_else(|| vec![0; LYRIC_SIZE.0 * LYRIC_SIZE.1])
    }

    fn lyric(&mut self, p: Option<&Picture>) {
        let words = p.and_then(surface);
        plainly(|| {
            for d in &self.displays {
                let t = CATransition::new();
                t.setType(unsafe { kCATransitionFade });
                t.setDuration(0.25);
                d.lyric.addAnimation_forKey(&t, Some(ns_string!("fade")));
                unsafe { d.lyric.setContents(words.as_deref()) };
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

    fn installed(self) -> bool {
        NSWorkspace::sharedWorkspace().URLForApplicationWithBundleIdentifier(&NSString::from_str(self.id())).is_some()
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
        answer(&source)
    }
}

/// Nothing when the script fails, as when a player is open without a track. The library's own version of this call
/// says there is always an answer, and ends the app when there isn't.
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
    /// The user's settings. The deck's can differ for a moment, when the tour shows something.
    set: Values,
    page: Page,
    window: Option<Window>,
    /// What the screen was built for: the desktop, and the place in the window.
    placed: (bool, Option<CGRect>),
    /// Someone is signing in to Spotify in their browser.
    waiting: bool,
    deck: Deck,
    screen: Screen,
    off: Vec<String>,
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
        for (r, v) in ROWS.iter().zip(self.set) {
            d.setInteger_forKey(v as isize, &NSString::from_str(r.key));
        }
        unsafe { d.setObject_forKey(Some(&NSString::from_str(&self.off.join("|"))), ns_string!("DisplaysOff")) };
    }

    fn view(&self, mtm: MainThreadMarker) -> View {
        let settings = self.page == Page::Settings;
        let displays = NSScreen::screens(mtm).iter().filter(|_| settings).map(|s| s.localizedName().to_string()).map(|n| (n.clone(), !self.off.contains(&n))).collect();
        let status = if self.waiting { "Waiting for you to sign in, in your browser.".into() } else { SPOTIFY.status() };
        let players = [("Spotify", Player::Spotify), ("Apple Music", Player::Music)];
        View {
            page: self.page,
            set: self.set,
            track: self.deck.said(),
            notice: notice(blocked().map_or(UNKNOWN, |p| p.trust().load(Relaxed)), self.broke, self.update.as_deref(), self.deck.track.title.is_empty()),
            login: matches!(self.page, Page::Settings | Page::Tour(_)) && at_login(),
            displays,
            players: players.into_iter().map(|(n, p)| (n, if p.installed() { p.trust().load(Relaxed) } else { ABSENT })).collect(),
            spotify: (settings && SPOTIFY.connected(), status),
        }
    }

    /// Brings the window in line with everything, and the room along if its place changed.
    fn paint(&mut self, mtm: MainThreadMarker) {
        let room = if self.window.is_some() {
            let items = pages::page(&self.view(mtm));
            self.window.as_mut().and_then(|w| {
                w.show(items);
                w.room().map(|r| r.1)
            })
        } else {
            None
        };
        let want = (self.set[DESKTOP] == 1 && !self.page.touring(), room);
        if want != self.placed {
            self.placed = want;
            self.rebuild(mtm);
        }
    }

    fn go(&mut self, page: Page, mtm: MainThreadMarker) {
        let was = std::mem::replace(&mut self.page, page);
        if page.touring() && !was.touring() {
            self.deck = pages::start(&self.set);
        } else if was.touring() && !page.touring() {
            NSUserDefaults::standardUserDefaults().setBool_forKey(true, ns_string!("Welcomed"));
            self.deck = Deck::new(self.set);
        }
        self.deck.set = pages::shown(&self.set, page);
        self.paint(mtm);
        if page.touring() && self.deck.track.title.is_empty() {
            self.deck.play(pages::record(0), clock(), &mut self.screen);
        } else {
            self.deck.refresh(clock(), &mut self.screen);
        }
    }

    fn changed(&mut self, mtm: MainThreadMarker) {
        self.save();
        self.deck.set = pages::shown(&self.set, self.page);
        self.paint(mtm);
        self.deck.refresh(clock(), &mut self.screen);
    }

    fn rebuild(&mut self, mtm: MainThreadMarker) {
        let old = std::mem::take(&mut self.screen.displays);
        let (desk, _) = self.placed;
        let inside = self.window.as_ref().and_then(Window::room).and_then(|(v, r)| Display::within(&v, r, mtm));
        self.screen.displays.extend(inside);
        for s in NSScreen::screens(mtm).iter().filter(|s| desk && !self.off.contains(&s.localizedName().to_string())) {
            self.screen.displays.push(Display::on_desktop(&s, mtm));
        }
        if !self.screen.displays.is_empty() {
            self.deck.redraw(clock(), &mut self.screen);
        }
        // only now, so the desktop is never bare
        for d in old {
            if d.inside {
                d.view.removeFromSuperview();
            } else {
                d.window.close();
            }
        }
        self.deck.cover(self.screen.displays.is_empty(), clock(), &mut self.screen);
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
    /// What a player last announced, for when it can't be asked.
    said: RefCell<Option<Track>>,
    /// When the player was last asked where it is in the track.
    asked: Cell<Duration>,
}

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
            self.run(pages::OPEN);
            true
        }

        /// Permission may have been given or taken in System Settings meanwhile.
        #[unsafe(method(applicationDidBecomeActive:))]
        fn active(&self, _: &NSNotification) {
            for p in [Player::Spotify, Player::Music] {
                self.may_ask(p, false);
            }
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
            self.quietly(|a| a.deck.tick(clock(), &mut a.screen));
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
            self.quietly(App::look_again);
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
            self.with(|_| ()); // says how it went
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

        /// Closing the window leaves Tonearm in the menu bar and the Dock.
        #[unsafe(method(closing:))]
        fn closing(&self, n: &NSNotification) {
            let w = n.object().and_then(|o| o.downcast::<NSWindow>().ok());
            let mtm = self.mtm();
            self.quietly(|a| {
                if a.window.as_ref().is_some_and(|o| Some(&o.window) == w.as_ref()) {
                    a.window = None;
                    a.paint(mtm);
                }
            });
        }

        /// A sign-in has ended one way or the other: show how it went.
        #[unsafe(method(signedIn:))]
        fn signed_in(&self, _: Option<&AnyObject>) {
            self.with(|a| a.waiting = false);
        }

        #[unsafe(method(pressed:))]
        fn pressed(&self, c: &NSControl) {
            self.run(c.tag() as usize);
        }
    }
);

impl Controller {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(State::default());
        unsafe { msg_send![super(this), init] }
    }

    /// Changes something and brings the window in line.
    fn with(&self, f: impl FnOnce(&mut App)) {
        let mtm = self.mtm();
        self.quietly(|a| {
            f(a);
            a.paint(mtm);
        });
    }

    fn quietly(&self, f: impl FnOnce(&mut App)) {
        let mut words = None;
        if let Ok(mut a) = self.ivars().app.try_borrow_mut()
            && let Some(a) = a.as_mut()
        {
            f(a);
            words = if a.page.touring() { None } else { a.deck.lookup() };
        }
        if let Some(url) = words {
            self.look_up(url);
        }
    }

    fn page(&self) -> Page {
        self.ivars().app.try_borrow().ok().and_then(|a| Some(a.as_ref()?.page)).unwrap_or(Page::Main)
    }

    /// Opens the window on this page, or brings it to the front. A tour goes on where it was.
    fn open(&self, page: Page) {
        let mtm = self.mtm();
        let now = self.page();
        let page = if now.touring() && !page.touring() { now } else { page };
        self.quietly(|a| {
            if a.window.is_none() {
                a.window = Some(Window::new(self.retain().into_super().into(), mtm));
            }
        });
        self.go(page);
        let w = self.ivars().app.try_borrow().ok().and_then(|a| Some(a.as_ref()?.window.as_ref()?.window.clone()));
        if let Some(w) = w {
            crate::mac_window::front(&w, mtm);
        }
    }

    fn go(&self, page: Page) {
        let mtm = self.mtm();
        let ended = self.page().touring() && !page.touring();
        self.quietly(|a| a.go(page, mtm));
        if ended {
            // back to the real music
            self.look();
            let silent = self.ivars().app.try_borrow().is_ok_and(|a| a.as_ref().is_some_and(|a| a.deck.track.title.is_empty()));
            if let Some(t) = self.ivars().said.borrow().clone().filter(|_| silent) {
                self.show(t, Cover::None);
            }
        }
    }

    /// The button next to the notice.
    fn help(&self) {
        let news = self.ivars().app.try_borrow().is_ok_and(|a| a.as_ref().is_some_and(|a| a.update.is_some()));
        let broke = self.ivars().app.try_borrow().is_ok_and(|a| a.as_ref().is_some_and(|a| a.broke));
        let blocked = blocked();
        if let Some(p) = blocked.filter(|p| p.trust().load(Relaxed) == NEEDED) {
            self.may_ask(p, true);
        } else if blocked.is_some() {
            Native.browse("x-apple.systempreferences:com.apple.preference.security?Privacy_Automation");
        } else if news {
            Native.browse(PAGE);
        } else if broke {
            self.run(pages::LOGS);
            self.with(|a| a.broke = false);
        } else {
            // Music is on every Mac
            _ = std::process::Command::new("/bin/sh").args(["-c", "open -b com.spotify.client || open -b com.apple.Music"]).spawn();
        }
    }

    /// Finds out whether we may talk to a player. Only with `prompt`, which follows a click on a button that says why,
    /// does macOS ask the user. That can take as long as the user likes, so not on the main thread.
    fn may_ask(&self, p: Player, prompt: bool) {
        let was = p.trust().load(Relaxed);
        if was == ASKING || (!prompt && (was == ALLOWED || !p.running())) {
            return;
        }
        if prompt {
            p.trust().store(ASKING, Relaxed);
        }
        self.on_the_side(sel!(allowed:), move || {
            let target = NSAppleEventDescriptor::descriptorWithBundleIdentifier(&NSString::from_str(p.id()));
            let desc: *const std::ffi::c_void = unsafe { msg_send![&target, aeDesc] };
            const ANY: u32 = u32::from_be_bytes(*b"****");
            const CLOSED: i32 = -600;
            let ask = || unsafe { AEDeterminePermissionToAutomateTarget(desc, ANY, ANY, prompt as u8) };
            let mut answer = ask();
            if prompt && answer == CLOSED {
                // macOS only asks about an app that is open
                _ = std::process::Command::new("/usr/bin/open").args(["-g", "-b", p.id()]).status();
                for _ in 0..40 {
                    std::thread::sleep(Duration::from_millis(500));
                    answer = ask();
                    if answer != CLOSED {
                        break;
                    }
                }
            }
            log(&format!("permission to ask {}: {answer}", p.id()));
            p.trust().store(match answer { 0 => ALLOWED, -1743 => REFUSED, -1744 => NEEDED, _ => UNKNOWN }, Relaxed);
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
                    i.setTag(pages::SETTINGS as isize);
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
        match (id, self.page()) {
            (pages::PLAY, _) => self.act(Touch::PlayPause),
            (pages::NEXT, _) => self.act(Touch::Next),
            (pages::PREVIOUS, _) => self.control(Command::Previous),
            (pages::LAMP, _) => self.act(Touch::Lamp),
            (pages::SETTINGS, _) => self.open(Page::Settings),
            (pages::OPEN, _) => self.open(Page::Main),
            (pages::TOUR, _) => self.open(Page::Tour(0)),
            (pages::ONWARD, Page::Tour(n)) if n + 1 < pages::PAGES => self.go(Page::Tour(n + 1)),
            (pages::BACK, Page::Tour(n)) if n > 0 => self.go(Page::Tour(n - 1)),
            (pages::ONWARD | pages::SKIP, Page::Tour(_)) => self.go(Page::Main),
            (pages::RECORD, Page::Tour(_)) => self.act(Touch::Next),
            (pages::ALLOW, _) => self.allow(Player::Spotify),
            (n, _) if n == pages::ALLOW + 1 => self.allow(Player::Music),
            (pages::PRIVACY, _) => Native.browse("x-apple.systempreferences:com.apple.preference.security?Privacy_Automation"),
            (pages::RESET, _) => {
                set_at_login(false);
                self.with(|a| {
                    a.set = load(|_| None);
                    a.off.clear();
                    a.changed(mtm);
                });
            }
            (pages::HELP, _) => self.help(),
            (pages::QUIT, _) => NSApplication::sharedApplication(mtm).terminate(None),
            (pages::LOGS, _) => Native.browse(&tonearm::log::path().with_file_name("").to_string_lossy()),
            (pages::CONNECT, _) => self.connect(),
            (pages::DISCONNECT, _) => self.on_the_side(sel!(signedIn:), || SPOTIFY.disconnect()),
            (pages::DASHBOARD, _) => Native.browse(DASHBOARD),
            (pages::LOGIN, _) => {
                set_at_login(!at_login());
                self.with(|_| ());
            }
            (pages::DISPLAY..pages::SET, _) => {
                let Some(s) = NSScreen::screens(mtm).iter().nth(id - pages::DISPLAY) else { return };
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
            _ => self.with(|a| {
                if pages::choose(&mut a.set, id) {
                    a.changed(mtm);
                }
            }),
        }
    }

    fn allow(&self, p: Player) {
        self.may_ask(p, true);
        self.with(|_| ());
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
        let screen = Screen { displays: vec![], target: self.retain(), timer: None };
        let welcomed = d.boolForKey(ns_string!("Welcomed"));
        *self.ivars().app.borrow_mut() = Some(App { set, page: Page::Main, window: None, placed: (false, None), waiting: false, deck: Deck::new(set), screen, off, broke: BROKE.load(Relaxed) == 1, update: None });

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
        // and clicks in Tonearm's own window
        let me = self.retain();
        let block = RcBlock::new(move |e: NonNull<NSEvent>| {
            me.clicked(unsafe { e.as_ref() });
            e.as_ptr()
        });
        if let Some(m) = unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::LeftMouseDown, &block) } {
            std::mem::forget(m); // for as long as the app runs
        }

        self.menus();
        if !welcomed {
            self.open(Page::Tour(0));
        } else if opened_at_login() {
            self.with(|_| ()); // the desktop, if that is on
        } else {
            self.open(Page::Main);
        }
        for p in [Player::Spotify, Player::Music] {
            self.may_ask(p, false);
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
        self.ivars().said.replace(Some(said.clone()));
        self.may_ask(p, false);
        let (t, c) = query(p).unwrap_or((said, Cover::None));
        self.show(t, c);
    }

    fn show(&self, mut t: Track, c: Cover) {
        if self.page().touring() {
            return; // the tour plays its own records
        }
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
            self.open(Page::Main); // it says what to do about it
        } else if let Some(p) = p.filter(|p| p.trust().load(Relaxed) != ALLOWED) {
            self.may_ask(p, true);
        } else if p != Some(Player::Music) {
            // the keychain and the network can both take a while
            std::thread::spawn(move || SPOTIFY.connected() && SPOTIFY.send(c));
        }
    }

    fn connect(&self) {
        let mut client = None;
        self.with(|a| {
            client = a.window.as_ref().filter(|_| !a.waiting).map(Window::field);
            a.waiting |= client.is_some();
        });
        let Some(client) = client else { return };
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
        if self.page().touring() && t != Touch::Lamp {
            return self.with(|a| pages::pretend(&mut a.deck, t, clock(), &mut a.screen));
        }
        match t {
            Touch::PlayPause => self.control(Command::PlayPause),
            Touch::Next => self.control(Command::Next),
            Touch::Seek(done) => {
                let to = self.ivars().app.try_borrow().ok().and_then(|a| a.as_ref()?.deck.moment(done));
                self.control(to.map_or(Command::PlayPause, Command::Seek));
            }
            Touch::Lamp => self.run(pages::SET + LAMP_ON * 10),
        }
    }

    fn clicked(&self, _: &NSEvent) {
        let mtm = self.mtm();
        let p = NSEvent::mouseLocation();
        let under = NSWindow::windowNumberAtPoint_belowWindowWithWindowNumber(p, 0, mtm);
        let desktop = on_desktop(under);
        let hit = self.ivars().app.try_borrow().ok().and_then(|a| {
            a.as_ref()?.screen.displays.iter().find_map(|d| {
                if d.inside && d.window.windowNumber() != under || !d.inside && !desktop {
                    return None;
                }
                let size = d.view.bounds().size;
                let at = d.view.convertPoint_fromView(d.window.convertPointFromScreen(p), None);
                let (px, py) = (at.x, size.height - at.y);
                let within = (0.0..size.width).contains(&px) && (0.0..size.height).contains(&py);
                let (k, x, y) = fit(size.width, size.height);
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
        let Some((name, look, set)) = self.ivars().app.try_borrow().ok().and_then(|a| a.as_ref().map(|a| (a.deck.track.name(), a.deck.look(), a.set))) else { return };
        let item = |text: &str, tag: usize, on: bool| {
            let i = unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(mtm), &NSString::from_str(text), Some(sel!(command:)), ns_string!("")) };
            unsafe { i.setTarget(Some(self)) };
            i.setTag(tag as isize);
            i.setState(if on { NSControlStateValueOn } else { NSControlStateValueOff });
            i.setEnabled(tag != 0);
            i
        };
        let line = || menu.addItem(&NSMenuItem::separatorItem(mtm));
        menu.addItem(&item(if name.is_empty() { "Nothing playing" } else { &name }, 0, false));
        line();
        menu.addItem(&item(if look.playing { "Pause" } else { "Play" }, pages::PLAY, false));
        menu.addItem(&item("Next", pages::NEXT, false));
        menu.addItem(&item("Previous", pages::PREVIOUS, false));
        line();
        menu.addItem(&item("Open Tonearm", pages::OPEN, false));
        menu.addItem(&item(ROWS[DESKTOP].label, pages::SET + DESKTOP * 10, set[DESKTOP] == 1));
        menu.addItem(&item("Lamp", pages::LAMP, look.lamp));
        menu.addItem(&item("Settings…", pages::SETTINGS, false));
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

/// A player that is there but closed to us: refused, or waiting for the user's OK.
fn blocked() -> Option<Player> {
    let is = |s: u8| [Player::Spotify, Player::Music].into_iter().find(|p| p.trust().load(Relaxed) == s);
    is(REFUSED).or(is(NEEDED))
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
