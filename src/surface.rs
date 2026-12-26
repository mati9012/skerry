use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSBackingStoreType, NSColor, NSEvent, NSMainMenuWindowLevel, NSPanel, NSScreen,
    NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_quartz_core::{CACornerMask, CALayer, kCACornerCurveContinuous};

use crate::layers::{self, BLACK, CLOSE, OPEN, Spring, WHITE, rect, still};
use crate::lock;
use crate::scenes::{Act, Hit, Kind, Scene};
use crate::view::{Backdrop, Sensor};

const CANVAS: CGSize = CGSize {
    width: 900.0,
    height: 340.0,
};
const EAR: f64 = 6.0;
const SLIDE: f64 = 28.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub notch: CGSize,
    pub top: CGPoint,
    pub real: bool,
}

pub struct Surface {
    pub place: Place,
    pub scene: Scene,
    display: Retained<NSPanel>,
    sensor: Retained<NSPanel>,
    view: Retained<Sensor>,
    shell: Retained<CALayer>,
    clip: Retained<CALayer>,
    ears: [Retained<CALayer>; 2],
    bubble: Retained<CALayer>,
    glow: Retained<CALayer>,
}

pub fn places(mtm: MainThreadMarker, all: bool) -> Vec<Place> {
    let mut places: Vec<_> = NSScreen::screens(mtm)
        .iter()
        .map(|screen| place(&screen))
        .collect();
    if !all {
        let keep = places.iter().position(|place| place.real).unwrap_or(0);
        places = places.into_iter().skip(keep).take(1).collect();
    }
    places
}

fn place(screen: &NSScreen) -> Place {
    let frame = screen.frame();
    let top = frame.origin.y + frame.size.height;
    let (left, right) = (
        screen.auxiliaryTopLeftArea(),
        screen.auxiliaryTopRightArea(),
    );
    let height = screen.safeAreaInsets().top;
    if height > 0.0 && right.origin.x > left.origin.x {
        let start = left.origin.x + left.size.width;
        let notch = CGSize::new(right.origin.x - start, height);
        return Place {
            notch,
            top: CGPoint::new(start + notch.width / 2.0, top),
            real: true,
        };
    }
    Place {
        notch: CGSize::new(150.0, 28.0),
        top: CGPoint::new(frame.origin.x + frame.size.width / 2.0, top),
        real: false,
    }
}

fn panel(mtm: MainThreadMarker) -> Retained<NSPanel> {
    let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
        NSPanel::alloc(mtm),
        CGRect::new(CGPoint::ZERO, CGSize::new(10.0, 10.0)),
        NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
        NSBackingStoreType::Buffered,
        false,
    );
    unsafe { panel.setReleasedWhenClosed(false) };
    panel.setOpaque(false);
    panel.setBackgroundColor(Some(&NSColor::clearColor()));
    panel.setHasShadow(false);
    panel.setHidesOnDeactivate(false);
    panel.setCanHide(false);
    panel.setLevel(NSMainMenuWindowLevel + 3);
    panel.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::Stationary
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::IgnoresCycle,
    );
    panel
}

fn hanging(size: CGSize) -> CGRect {
    rect(-size.width / 2.0, 0.0, size.width, size.height)
}

fn body(size: CGSize) -> Retained<CALayer> {
    let layer = CALayer::new();
    layer.setAnchorPoint(CGPoint::new(0.5, 1.0));
    layer.setBounds(hanging(size));
    layer.setPosition(CGPoint::new(CANVAS.width / 2.0, CANVAS.height));
    layer.setBackgroundColor(Some(&layers::color(BLACK, 1.0)));
    layer.setCornerCurve(unsafe { kCACornerCurveContinuous });
    layer.setMaskedCorners(CACornerMask::LayerMinXMinYCorner | CACornerMask::LayerMaxXMinYCorner);
    layer
}

pub fn contains(area: CGRect, point: CGPoint) -> bool {
    (area.origin.x..=area.origin.x + area.size.width).contains(&point.x)
        && (area.origin.y..=area.origin.y + area.size.height).contains(&point.y)
}

impl Surface {
    pub fn new(mtm: MainThreadMarker, index: usize, place: Place) -> Surface {
        let display = panel(mtm);
        display.setIgnoresMouseEvents(true);
        let backdrop = Backdrop::new(mtm);
        let root = CALayer::new();
        backdrop.setLayer(Some(&root));
        backdrop.setWantsLayer(true);
        display.setContentView(Some(&backdrop));

        let sensor = panel(mtm);
        sensor.setIgnoresMouseEvents(false);
        sensor.setAcceptsMouseMovedEvents(true);
        let view = Sensor::new(mtm, index);
        sensor.setContentView(Some(&view));

        let size = if place.real {
            place.notch
        } else {
            CGSize::new(place.notch.width, 0.0)
        };
        let (shell, clip) = (body(size), body(size));
        clip.setMasksToBounds(true);
        shell.setShadowColor(Some(&layers::color(BLACK, 1.0)));
        shell.setShadowRadius(14.0);
        shell.setShadowOffset(CGSize::new(0.0, -5.0));
        let ears = [layers::ear(EAR, true), layers::ear(EAR, false)];
        for (ear, side) in ears.iter().zip([-0.5, 0.5]) {
            ear.setPosition(CGPoint::new(
                CANVAS.width / 2.0 + side * size.width,
                CANVAS.height,
            ));
        }
        let bubble = CALayer::new();
        bubble.setBackgroundColor(Some(&layers::color(BLACK, 1.0)));
        bubble.setOpacity(0.0);
        let glow = layers::fill(rect(0.0, 0.0, 10.0, 10.0), WHITE, 0.14, 10.0);
        glow.setOpacity(0.0);
        still(|| {
            root.addSublayer(&bubble);
            root.addSublayer(&shell);
            for ear in &ears {
                root.addSublayer(ear);
            }
            root.addSublayer(&clip);
            clip.addSublayer(&glow);
        });

        let origin = CGPoint::new(
            place.top.x - CANVAS.width / 2.0,
            place.top.y - CANVAS.height,
        );
        display.setFrame_display(CGRect::new(origin, CANVAS), true);
        display.orderFrontRegardless();
        sensor.orderFrontRegardless();
        lock::raise(&[&display, &sensor]);
        let scene = Scene::new(Kind::Idle, size, 9.0);
        Surface {
            place,
            scene,
            display,
            sensor,
            view,
            shell,
            clip,
            ears,
            bubble,
            glow,
        }
    }

    pub fn show(&mut self, mut scene: Scene, lifted: bool) {
        let changed = scene.kind != self.scene.kind;
        let open = matches!(scene.kind, Kind::Open(_));
        let (old, new) = (self.scene.size, scene.size);
        let tuning = if new.height > old.height || new.width > old.width {
            OPEN
        } else {
            CLOSE
        };
        if lifted {
            scene.size.width += 10.0;
            scene.size.height += 4.0;
        }
        let old = std::mem::replace(&mut self.scene, scene);
        let switched = changed && open && matches!(old.kind, Kind::Open(_));
        let had_bubble = old.bubble.is_some();
        still(|| self.clip.addSublayer(&self.scene.content));
        if switched {
            self.switch(old);
            self.dim();
        } else if changed {
            layers::vanish(old.content);
            layers::appear(&self.scene.content);
            self.dim();
        } else {
            still(|| old.content.removeFromSuperlayer());
        }
        self.shape(tuning, open);
        self.show_bubble(had_bubble);
        self.place_sensor();
        self.view.set_hits(&self.scene.hits, self.place.top);
    }

    fn switch(&self, old: Scene) {
        let mut shift = SLIDE;
        if let (Some(from), Some(to)) = (&old.marker, &self.scene.marker) {
            let (start, end) = (from.position(), to.position());
            if end.x < start.x {
                shift = -SLIDE;
            }
            still(|| {
                from.setHidden(true);
                to.setPosition(start);
            });
            layers::spring_position(to, end, CLOSE);
        }
        layers::spring_number(&self.scene.body, "transform.translation.x", shift, CLOSE);
        layers::fade_in(&self.scene.body, 0.07);
        layers::slide_out(&old.body, -shift / 2.0);
        layers::fade_away(old.content, 0.08);
    }

    fn shape(&self, tuning: Spring, open: bool) {
        let Scene { size, radius, .. } = self.scene;
        for layer in [&self.shell, &self.clip] {
            layers::spring_bounds(layer, hanging(size), tuning);
            layers::spring_radius(layer, radius, tuning);
        }
        for (ear, side) in self.ears.iter().zip([-0.5, 0.5]) {
            let corner = CGPoint::new(CANVAS.width / 2.0 + side * size.width, CANVAS.height);
            layers::spring_position(ear, corner, tuning);
        }
        still(|| {
            self.shell.setShadowOpacity(if open { 0.55 } else { 0.0 });
            for ear in &self.ears {
                ear.setHidden(size.height < EAR);
            }
        });
    }

    fn bubble_area(&self) -> CGRect {
        let size = self.place.notch.height - 2.0;
        rect(self.scene.size.width / 2.0 + 12.0, 1.0, size, size)
    }

    fn show_bubble(&mut self, was_visible: bool) {
        let area = self.bubble_area();
        let size = area.size.width;
        let y = CANVAS.height + area.origin.y + size / 2.0;
        let shown = CGPoint::new(CANVAS.width / 2.0 + area.origin.x + size / 2.0, y);
        let hidden = CGPoint::new(CANVAS.width / 2.0 + self.place.notch.width / 2.0 - size, y);
        let visible = self.scene.bubble.is_some();
        still(|| {
            self.bubble.setBounds(CGRect::new(CGPoint::ZERO, area.size));
            self.bubble.setCornerRadius(size / 2.0);
            if !was_visible {
                self.bubble.setPosition(hidden);
            }
            if let Some((content, _)) = &self.scene.bubble {
                unsafe { self.bubble.setSublayers(None) };
                content.setPosition(CGPoint::new(size / 2.0, size / 2.0));
                self.bubble.addSublayer(content);
            }
        });
        if let Some((_, act)) = self.scene.bubble {
            self.scene.hits.push(Hit {
                area,
                act,
                label: act.label(),
            });
        }
        if visible != was_visible {
            layers::fade(&self.bubble, if visible { 1.0 } else { 0.0 }, 0.2);
        }
        layers::spring_position(&self.bubble, if visible { shown } else { hidden }, OPEN);
    }

    fn place_sensor(&self) {
        let CGSize { width, height } = self.scene.size;
        let extra = if self.scene.bubble.is_some() {
            self.bubble_area().size.width + 14.0
        } else {
            0.0
        };
        let top = self.place.top;
        let frame = CGRect::new(
            CGPoint::new(top.x - width / 2.0, top.y - height),
            CGSize::new(width + extra, height + 1.0),
        );
        if self.sensor.frame() != frame {
            self.sensor.setFrame_display(frame, false);
        }
    }

    pub fn point(&self) -> CGPoint {
        let mouse = NSEvent::mouseLocation();
        CGPoint::new(mouse.x - self.place.top.x, mouse.y - self.place.top.y)
    }

    pub fn hit(&self) -> Option<&Hit> {
        let point = self.point();
        self.scene
            .hits
            .iter()
            .rev()
            .find(|hit| contains(hit.area, point))
    }

    pub fn inside(&self) -> bool {
        contains(self.sensor.frame(), NSEvent::mouseLocation())
    }

    pub fn dim(&self) {
        if self.glow.opacity() > 0.0 {
            layers::fade(&self.glow, 0.0, 0.12);
        }
    }

    pub fn light(&self) {
        let Some(hit) = self
            .hit()
            .filter(|hit| !matches!(hit.act, Act::Seek | Act::Player))
        else {
            return self.dim();
        };
        let size = hit.area.size;
        let radius =
            (size.width.min(size.height) / 2.0).min(if size.height > 60.0 { 16.0 } else { 30.0 });
        still(|| {
            self.glow.setFrame(hit.area);
            self.glow.setCornerRadius(radius);
        });
        if self.glow.opacity() == 0.0 {
            layers::fade(&self.glow, 1.0, 0.12);
        }
    }

    pub fn squeeze(&self) {
        layers::spring_number(&self.glow, "transform.scale", -0.18, OPEN);
    }

    pub fn nudge(&self, distance: f64) {
        layers::spring_number(
            &self.scene.content,
            "transform.translation.x",
            distance,
            OPEN,
        );
    }

    #[cfg(feature = "e2e")]
    pub fn window(&self) -> (Retained<Sensor>, isize) {
        (self.view.clone(), self.sensor.windowNumber())
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        self.display.close();
        self.sensor.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hit_areas_hang_from_the_top_edge() {
        let area = rect(-10.0, 0.0, 20.0, 5.0);
        assert!(contains(area, CGPoint::new(0.0, 0.0)));
        assert!(contains(area, CGPoint::new(10.0, -5.0)));
        assert!(!contains(area, CGPoint::new(0.0, 1.0)));
    }
}
