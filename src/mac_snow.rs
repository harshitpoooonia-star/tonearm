//! The snow on the Mac: per display one window that lets every click through, right below the Dock, which stands in the
//! drift. The window server drops the flakes; this process looks where the pointer is, and draws the drift when it changed.
use super::*;
use std::time::Instant;
use tonearm::snow::*;

struct Sky {
    window: Retained<NSWindow>,
    area: CGRect,
    scale: f64,
    air: Retained<CALayer>,
    heap: Retained<CALayer>,
    drift: Drift,
}

#[derive(Default)]
struct Snow {
    skies: Vec<Sky>,
    falling: bool,
    grown: Option<Instant>,
    ended: Option<Instant>,
    timer: Option<Retained<NSTimer>>,
    /// Milliseconds between two looks.
    pace: u32,
}

thread_local!(static SNOW: RefCell<Snow> = RefCell::default());

/// Brings it in line with the setting, the music and the displays.
pub fn follow(on: bool, falling: bool, mtm: MainThreadMarker) {
    SNOW.with_borrow_mut(|s| {
        let screens = NSScreen::screens(mtm);
        let places: Vec<_> = screens.iter().filter(|_| on).map(|s| (s.frame(), s.backingScaleFactor())).collect();
        if s.skies.iter().map(|s| (s.area, s.scale)).ne(places.iter().copied()) {
            if let Some(t) = s.timer.take() {
                t.invalidate();
            }
            s.skies.drain(..).for_each(|s| s.window.close());
            *s = Snow { skies: places.into_iter().enumerate().map(|(n, (area, scale))| Sky::new(area, scale, n as u64, mtm)).collect(), ..Default::default() };
        }
        if s.skies.is_empty() {
            return;
        }
        if falling != s.falling {
            s.falling = falling;
            s.grown = falling.then(Instant::now);
            s.ended = (!falling).then(Instant::now);
            s.skies.iter().for_each(|sky| sky.fall(falling));
        }
        s.look_every(LOOK.0);
    })
}

impl Snow {
    fn look_every(&mut self, pace: u32) {
        if pace == self.pace && self.timer.is_some() {
            return;
        }
        if let Some(t) = self.timer.take() {
            t.invalidate();
        }
        self.pace = pace;
        // not borrowed while a cell is redrawn, and it never opens a window, so this can't be entered twice
        let block = RcBlock::new(|_: NonNull<NSTimer>| SNOW.with_borrow_mut(Snow::look));
        let every = pace as f64 / 1000.0;
        let t = unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(every, true, &block) };
        t.setTolerance(every * 0.2);
        self.timer = Some(t);
    }

    /// Now and then: is the pointer in the snow, and is there more of it?
    fn look(&mut self) {
        let p = NSEvent::mouseLocation();
        let more = self.falling && self.grown.is_some_and(|t| t.elapsed().as_secs_f32() >= GROWS);
        if more {
            self.grown = Some(Instant::now());
        }
        let faded = self.ended.is_some_and(|t| t.elapsed().as_secs() >= 2);
        if faded {
            self.ended = None;
        }
        let mut next = LOOK.0;
        plainly(|| {
            for s in &mut self.skies {
                if faded {
                    unsafe { s.air.setSublayers(None) };
                }
                if more {
                    s.drift.grow(GROWS);
                }
                let above = p.y - s.area.origin.y;
                let (moved, wait) = if above > -4.0 { s.drift.pointer((p.x - s.area.origin.x) as f32, above as f32) } else { (false, LOOK.0) };
                next = next.min(wait);
                if moved || more {
                    s.draw();
                }
            }
        });
        self.look_every(next);
    }
}

impl Sky {
    fn new(area: CGRect, scale: f64, n: u64, mtm: MainThreadMarker) -> Self {
        let window = unsafe { NSWindow::initWithContentRect_styleMask_backing_defer(NSWindow::alloc(mtm), area, NSWindowStyleMask::Borderless, NSBackingStoreType::Buffered, false) };
        unsafe { window.setReleasedWhenClosed(false) };
        window.setLevel(CGWindowLevelForKey(CGWindowLevelKey::DockWindowLevelKey) as isize - 1);
        // not over apps that fill the screen
        window.setCollectionBehavior(NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::Stationary | NSWindowCollectionBehavior::IgnoresCycle | NSWindowCollectionBehavior::FullScreenNone);
        window.setIgnoresMouseEvents(true);
        window.setHasShadow(false);
        window.setCanHide(false);
        window.setRestorable(false);
        window.setOpaque(false);
        window.setBackgroundColor(Some(&NSColor::clearColor()));
        window.setTitle(ns_string!("Snow"));
        let (w, h) = (area.size.width, area.size.height);
        let layer = |r: CGRect| {
            let l = CALayer::new();
            l.setFrame(r);
            l
        };
        let (root, air, heap) = (layer(rect(0.0, 0.0, w, h)), layer(rect(0.0, 0.0, w, h)), layer(rect(0.0, 0.0, w, STRIP as f64)));
        root.setMasksToBounds(true);
        root.addSublayer(&air);
        root.addSublayer(&heap);
        let view = NSView::initWithFrame(NSView::alloc(mtm), rect(0.0, 0.0, w, h));
        view.setLayer(Some(&root));
        view.setWantsLayer(true);
        view.setAccessibilityElement(false);
        window.setContentView(Some(&view));
        let s = Sky { window, area, scale, air, heap, drift: Drift::new(w, n + 1) };
        plainly(|| s.draw());
        s.window.orderFrontRegardless();
        s
    }

    fn draw(&self) {
        if let Some(i) = image(&self.drift.draw(self.scale)) {
            unsafe { self.heap.setContents(Some(i.as_ref())) };
        }
    }

    /// Starts the flakes, or lets them fade.
    fn fall(&self, on: bool) {
        let still = NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion();
        let (w, h) = (self.area.size.width, self.area.size.height);
        let number = |v: f64| NSNumber::new_f64(v);
        let turn = |path: &NSString, from: f64, to: f64, seconds: f64, along: f64| {
            let a = CABasicAnimation::animationWithKeyPath(Some(path));
            unsafe {
                a.setFromValue(Some(&number(from)));
                a.setToValue(Some(&number(to)));
            }
            a.setDuration(seconds);
            a.setTimeOffset(along * seconds);
            a.setRepeatCount(f32::INFINITY);
            a.setPreferredFrameRateRange(CAFrameRateRange { minimum: 24.0, maximum: 30.0, preferred: 30.0 });
            a
        };
        plainly(|| {
            if on && !still {
                unsafe { self.air.setSublayers(None) };
                let looks = [0, 1, 2].map(|k| image(&flake(k, self.scale)));
                for f in flakes(w, h) {
                    let (l, size) = (CALayer::new(), FLAKES[f.kind].0);
                    l.setFrame(rect(f.x, -size * 2.0, size, size)); // out of sight, should the window server ever stop
                    unsafe { l.setContents(looks[f.kind].as_ref().map(|i| i.as_ref())) };
                    l.addAnimation_forKey(&turn(ns_string!("position.y"), h + size, -size, f.falls, f.along), Some(ns_string!("fall")));
                    let x = turn(ns_string!("position.x"), f.x - f.sway, f.x + f.sway, f.sways / 2.0, f.along);
                    x.setAutoreverses(true);
                    x.setTimingFunction(Some(&CAMediaTimingFunction::functionWithName(unsafe { kCAMediaTimingFunctionEaseInEaseOut })));
                    l.addAnimation_forKey(&x, Some(ns_string!("sway")));
                    self.air.addSublayer(&l);
                }
            }
            let a = CABasicAnimation::animationWithKeyPath(Some(ns_string!("opacity")));
            unsafe {
                a.setFromValue(Some(&number(if on { 0.0 } else { 1.0 })));
                a.setToValue(Some(&number(if on { 1.0 } else { 0.0 })));
            }
            a.setDuration(if on { 2.0 } else { 1.5 });
            self.air.addAnimation_forKey(&a, Some(ns_string!("fade")));
            self.air.setOpacity(if on { 1.0 } else { 0.0 });
        });
    }
}
