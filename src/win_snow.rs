//! The snow on Windows: per display one window above all others that lets every click through. The compositor drops
//! the flakes; this process looks where the pointer is, and draws the drift again when it has changed.
use super::*;
use tonearm::snow::*;

struct Sky {
    window: HWND,
    area: RECT,
    scale: f64,
    target: IDCompositionTarget,
    air: IDCompositionVisual,
    heap: IDCompositionVisual,
    drift: Drift,
}

#[derive(Default)]
pub struct Snow {
    skies: Vec<Sky>,
    falling: bool,
    /// When the drift grew last, and when it stopped snowing.
    grown: Option<Instant>,
    ended: Option<Instant>,
}

/// Where the snow of each display falls: down to the taskbar, and one pixel short of the whole display,
/// or Windows takes this for a full-screen app and hides the taskbar.
fn grounds() -> Vec<RECT> {
    let work = |r: &RECT| unsafe {
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        _ = GetMonitorInfoW(MonitorFromRect(r, MONITOR_DEFAULTTONEAREST), &mut i);
        RECT { top: i.rcWork.top + 1, ..i.rcWork }
    };
    monitors().iter().map(|m| work(&m.0)).filter(|r| r.right > r.left && r.bottom - r.top > 200).collect()
}

impl Snow {
    /// Brings it in line with the setting, the music and the displays.
    pub fn follow(&mut self, screen: &Screen, on: bool, falling: bool) {
        let places = if on { grounds() } else { vec![] };
        if self.skies.iter().map(|s| s.area).ne(places.iter().copied()) || self.skies.iter().any(|s| unsafe { !IsWindow(Some(s.window)).as_bool() }) {
            self.close();
            for (n, area) in places.into_iter().enumerate() {
                match unsafe { sky(screen, area, n as u64) } {
                    Ok(s) => self.skies.push(s),
                    Err(e) => log(&format!("no snow on a display: {:#x}", e.code().0)),
                }
            }
        }
        if self.skies.is_empty() {
            return;
        }
        // nothing falls through a film or a game
        let busy = unsafe { SHQueryUserNotificationState() }.is_ok_and(|s| matches!(s, QUNS_BUSY | QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE));
        for s in &self.skies {
            unsafe { _ = ShowWindow(s.window, if busy { SW_HIDE } else { SW_SHOWNOACTIVATE }) };
        }
        let falling = falling && !busy;
        if falling != self.falling {
            self.falling = falling;
            self.grown = falling.then(Instant::now);
            self.ended = (!falling).then(Instant::now);
            if let Err(e) = unsafe { self.fall(screen) } {
                log(&format!("the snow stopped: {:#x}", e.code().0));
            }
        }
        unsafe {
            if busy { _ = KillTimer(Some(main_window()), TIMER_SNOW) } else { _ = SetTimer(Some(main_window()), TIMER_SNOW, LOOK.0, None) }
        }
    }

    pub fn close(&mut self) {
        for s in self.skies.drain(..) {
            unsafe {
                _ = s.target.SetRoot(None::<&IDCompositionVisual>);
                _ = DestroyWindow(s.window);
            }
        }
        *self = Self::default();
        unsafe { _ = KillTimer(Some(main_window()), TIMER_SNOW) };
    }

    /// Starts the flakes, or lets them fade.
    unsafe fn fall(&self, screen: &Screen) -> Result<()> {
        unsafe {
            for s in &self.skies {
                s.air.SetEffect(&if self.falling { screen.fade(0.0, 1.0, 2.0)? } else { screen.fade(1.0, 0.0, 1.5)? })?;
                if !self.falling || screen.still {
                    continue;
                }
                s.air.RemoveAllVisuals()?;
                let looks = [0, 1, 2].map(|k| screen.upload(&flake(k, s.scale)));
                let (w, h) = ((s.area.right - s.area.left) as f64, (s.area.bottom - s.area.top) as f64);
                for f in flakes(w / s.scale, h / s.scale) {
                    let v = screen.comp.CreateVisual()?;
                    v.SetContent(looks[f.kind].as_ref().map_err(Clone::clone)?)?;
                    let size = FLAKES[f.kind].0 * s.scale;
                    let (falls, along) = (f.falls, f.along.min(0.98));
                    let (top, speed) = (-size as f32, ((h + size) / falls) as f32);
                    let y = screen.comp.CreateAnimation()?;
                    y.AddCubic(0.0, top + speed * (along * falls) as f32, speed, 0.0, 0.0)?;
                    y.AddCubic((1.0 - along) * falls, top, speed, 0.0, 0.0)?;
                    y.AddRepeat((2.0 - along) * falls, falls)?;
                    v.SetOffsetY(&y)?;
                    let x = screen.comp.CreateAnimation()?;
                    x.AddSinusoidal(0.0, (f.x * s.scale) as f32, (f.sway * s.scale) as f32, (1.0 / f.sways) as f32, (f.along * 360.0) as f32)?;
                    v.SetOffsetX(&x)?;
                    s.air.AddVisual(&v, false, None)?;
                }
            }
            screen.comp.Commit()
        }
    }

    /// Now and then: is the pointer in the snow, and is there more of it?
    pub fn look(&mut self, screen: &Screen) {
        let mut p = POINT::default();
        let seen = unsafe { GetCursorPos(&mut p) }.is_ok();
        let more = self.falling && self.grown.is_some_and(|t| t.elapsed().as_secs_f32() >= GROWS);
        if more {
            self.grown = Some(Instant::now());
        }
        let faded = self.ended.is_some_and(|t| t.elapsed().as_secs() >= 2);
        if faded {
            self.ended = None;
        }
        let (mut next, mut news) = (LOOK.0, faded);
        for s in &mut self.skies {
            if faded {
                unsafe { _ = s.air.RemoveAllVisuals() };
            }
            if more {
                s.drift.grow(GROWS);
            }
            let above = (s.area.bottom - p.y) as f64 / s.scale;
            let (moved, wait) = if seen && above > -4.0 { s.drift.pointer(((p.x - s.area.left) as f64 / s.scale) as f32, above as f32) } else { (false, LOOK.0) };
            next = next.min(wait);
            if moved || more {
                news = true;
                _ = screen.upload(&s.drift.draw(s.scale)).and_then(|p| unsafe { s.heap.SetContent(&p) });
            }
        }
        unsafe {
            if news {
                _ = screen.comp.Commit();
            }
            SetTimer(Some(main_window()), TIMER_SNOW, next, None);
        }
    }
}

unsafe fn sky(screen: &Screen, area: RECT, n: u64) -> Result<Sky> {
    unsafe {
        let ex = WS_EX_TOPMOST | WS_EX_NOREDIRECTIONBITMAP | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_TOOLWINDOW;
        let window = CreateWindowExW(ex, w!("TonearmSnow"), None, WS_POPUP, area.left, area.top, area.right - area.left, area.bottom - area.top, None, None, None, None)?;
        let make = || {
            SetLayeredWindowAttributes(window, COLORREF(0), 255, LWA_ALPHA)?;
            let c = &screen.comp;
            let target = c.CreateTargetForHwnd(window, true)?;
            let (root, air, heap) = (c.CreateVisual()?, c.CreateVisual()?, c.CreateVisual()?);
            let scale = GetDpiForWindow(window).max(96) as f64 / 96.0;
            let drift = Drift::new((area.right - area.left) as f64 / scale, n + 1);
            let p = drift.draw(scale);
            heap.SetOffsetY2((area.bottom - area.top - p.h as i32) as f32)?;
            heap.SetContent(&screen.upload(&p)?)?;
            root.AddVisual(&air, false, None)?;
            root.AddVisual(&heap, false, None)?;
            target.SetRoot(&root)?;
            c.Commit()?;
            Ok(Sky { window, area, scale, target, air, heap, drift })
        };
        make().inspect_err(|_: &Error| _ = DestroyWindow(window))
    }
}
