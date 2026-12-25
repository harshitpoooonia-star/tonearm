//! Tonearm's window on macOS: the list from `pages` as AppKit's own controls.
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{AnyThread, MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::*;
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::*;
use tonearm::pages::{self, Item, Kind, SIZE};

pub struct Window {
    pub window: Retained<NSWindow>,
    /// Gets `pressed:` from every control.
    target: Retained<AnyObject>,
    items: Vec<Item>,
    controls: Vec<Option<Retained<NSView>>>,
    mtm: MainThreadMarker,
}

fn rgb(c: u32) -> Retained<NSColor> {
    let part = |n: u32| (c >> n & 255) as f64 / 255.0;
    NSColor::colorWithSRGBRed_green_blue_alpha(part(16), part(8), part(0), 1.0)
}

/// AppKit counts from the bottom.
fn place([x, y, w, h]: [i32; 4]) -> CGRect {
    CGRect::new(CGPoint::new(x as f64, (SIZE.1 - y - h) as f64), CGSize::new(w as f64, h as f64))
}

pub fn front(w: &NSWindow, mtm: MainThreadMarker) {
    #[allow(deprecated)] // the replacement needs macOS 14
    NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
    w.makeKeyAndOrderFront(None);
}

impl Window {
    pub fn new(target: Retained<AnyObject>, mtm: MainThreadMarker) -> Self {
        let style = NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Miniaturizable;
        let window = unsafe { NSWindow::initWithContentRect_styleMask_backing_defer(NSWindow::alloc(mtm), place([0, 0, SIZE.0, SIZE.1]), style, NSBackingStoreType::Buffered, false) };
        unsafe { window.setReleasedWhenClosed(false) };
        window.setRestorable(false);
        window.setTitle(ns_string!("Tonearm"));
        window.setAppearance(NSAppearance::appearanceNamed(unsafe { NSAppearanceNameDarkAqua }).as_deref());
        window.setBackgroundColor(Some(&rgb(0x17161A)));
        window.center();
        Window { window, target, items: vec![], controls: vec![], mtm }
    }

    /// The view and the place in it where the live room goes.
    pub fn room(&self) -> Option<(Retained<NSView>, CGRect)> {
        let i = self.items.iter().find(|i| i.kind == Kind::Room)?;
        Some((self.window.contentView()?, place(i.at)))
    }

    pub fn field(&self) -> String {
        let n = self.items.iter().position(|i| i.kind == Kind::Field);
        let v = n.and_then(|n| self.controls[n].clone()).and_then(|v| v.downcast::<NSTextField>().ok());
        v.map(|t| t.stringValue().to_string()).unwrap_or_default()
    }

    /// Changes only what differs, so nothing flickers and the keyboard stays where it is.
    pub fn show(&mut self, items: Vec<Item>) {
        let same = items.len() == self.items.len() && items.iter().zip(&self.items).all(|(a, b)| a.same(b));
        if !same {
            self.controls.drain(..).flatten().for_each(|c| c.removeFromSuperview());
            self.controls = items.iter().map(|i| self.control(i)).collect();
            if let Some(v) = self.window.contentView() {
                self.controls.iter().flatten().for_each(|c| v.addSubview(c));
            }
            self.window.recalculateKeyViewLoop();
            self.window.makeFirstResponder(None); // not the Client ID box: a blinking caret costs more than the whole room
        }
        for (n, (i, c)) in items.iter().zip(&self.controls).enumerate() {
            let Some(c) = c else { continue };
            let new = !same || i.text != self.items[n].text;
            if let Some(b) = c.downcast_ref::<NSButton>() {
                if new {
                    b.setTitle(&NSString::from_str(&i.text));
                }
                // a click changes the state by itself, so always say what it is
                b.setState(if i.on { NSControlStateValueOn } else { NSControlStateValueOff });
                match i.kind {
                    Kind::Choice => b.setBezelColor(i.on.then(|| rgb(0xB8742A)).as_deref()),
                    Kind::Scene(_) => {
                        if let Some(l) = b.layer() {
                            l.setBorderWidth(if i.on { 2.0 } else { 0.0 });
                        }
                    }
                    _ => {}
                }
            } else if let Some(t) = c.downcast_ref::<NSTextField>().filter(|_| new && i.kind != Kind::Field) {
                t.setStringValue(&NSString::from_str(&i.text));
            }
        }
        self.items = items;
    }

    fn control(&self, i: &Item) -> Option<Retained<NSView>> {
        let (mtm, text) = (self.mtm, NSString::from_str(&i.text));
        let (to, does) = (Some(&*self.target), Some(sel!(pressed:)));
        let label = |size: f64, bold: bool, grey: bool| {
            let t = if bold { NSTextField::labelWithString(&text, mtm) } else { NSTextField::wrappingLabelWithString(&text, mtm) };
            let font = if bold { NSFont::boldSystemFontOfSize(size) } else { NSFont::systemFontOfSize(size) };
            t.setFont(Some(&font));
            let ink = if grey { NSColor::secondaryLabelColor() } else { NSColor::labelColor() };
            t.setTextColor(Some(&ink));
            if bold {
                t.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
            }
            t.into_super().into_super()
        };
        let button = || unsafe { NSButton::buttonWithTitle_target_action(&text, to, does, mtm) };
        let view: Retained<NSView> = match i.kind {
            Kind::Room => return None, // the screen puts it there
            Kind::Heading => label(22.0, true, false),
            Kind::Text => label(13.0, false, false),
            Kind::Small => label(11.0, false, true),
            Kind::Field => {
                let t = NSTextField::textFieldWithString(ns_string!(""), mtm);
                t.setPlaceholderString(Some(ns_string!("Client ID")));
                t.into_super().into_super()
            }
            _ => {
                let b = if i.kind == Kind::Check { unsafe { NSButton::checkboxWithTitle_target_action(&text, to, does, mtm) } } else { button() };
                b.setTag(i.id as isize);
                match i.kind {
                    Kind::Primary => {
                        b.setKeyEquivalent(ns_string!("\r"));
                        b.setBezelColor(Some(&rgb(0xB8742A)));
                    }
                    Kind::Choice => b.setButtonType(NSButtonType::PushOnPushOff),
                    Kind::Scene(n) => {
                        b.setButtonType(NSButtonType::MomentaryChange);
                        b.setBordered(false);
                        let picture = crate::mac::image(&pages::scene(n)).map(|p| NSImage::initWithCGImage_size(NSImage::alloc(), &p, CGSize::new(90.0, 52.5)));
                        b.setImage(picture.as_deref());
                        b.setImagePosition(NSCellImagePosition::ImageAbove);
                        b.setFont(Some(&NSFont::systemFontOfSize(11.0)));
                        b.setWantsLayer(true);
                        if let Some(l) = b.layer() {
                            l.setCornerRadius(6.0);
                            l.setBorderColor(Some(&rgb(0xE8A04B).CGColor()));
                        }
                    }
                    _ => {}
                }
                b.into_super().into_super()
            }
        };
        view.setFrame(place(i.at));
        Some(view)
    }
}
