use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{AnyThread, ClassType, Message, msg_send, sel};
use objc2_app_kit::{
    NSColor, NSFont, NSFontAttributeName, NSFontWeight, NSFontWeightMedium, NSFontWeightRegular,
    NSFontWeightSemibold, NSImage, NSImageSymbolConfiguration, NSStringDrawing,
};
use objc2_core_foundation::{CFRetained, CGFloat, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGColor, CGPath};
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSString, NSValue, ns_string};
use objc2_quartz_core::{
    CABasicAnimation, CACurrentMediaTime, CAFrameRateRange, CAKeyframeAnimation, CALayer,
    CAMediaTiming, CAMediaTimingFunction, CAShapeLayer, CASpringAnimation, CATextLayer,
    CATransaction, kCAAlignmentCenter, kCAAlignmentLeft, kCAAlignmentRight, kCAAnimationDiscrete,
    kCACornerCurveContinuous, kCAFillModeBackwards, kCAGravityResizeAspect,
    kCAGravityResizeAspectFill, kCAMediaTimingFunctionLinear, kCATruncationEnd,
};

pub type Rgb = (f64, f64, f64);

pub const BLACK: Rgb = (0.0, 0.0, 0.0);
pub const WHITE: Rgb = (1.0, 1.0, 1.0);
pub const GRAY: Rgb = (0.62, 0.62, 0.65);
pub const GREEN: Rgb = (0.19, 0.82, 0.35);
pub const YELLOW: Rgb = (1.0, 0.84, 0.04);
pub const ORANGE: Rgb = (1.0, 0.58, 0.0);
pub const RED: Rgb = (1.0, 0.27, 0.23);
pub const PURPLE: Rgb = (0.55, 0.52, 1.0);
pub const BLUE: Rgb = (0.04, 0.52, 1.0);

const DETAIL: f64 = 2.6;

#[derive(Clone, Copy)]
pub struct Spring {
    pub mass: f64,
    pub stiffness: f64,
    pub damping: f64,
}

pub const OPEN: Spring = Spring {
    mass: 1.0,
    stiffness: 260.0,
    damping: 22.0,
};
pub const CLOSE: Spring = Spring {
    mass: 1.0,
    stiffness: 320.0,
    damping: 32.0,
};
pub const SOFT: Spring = Spring {
    mass: 1.0,
    stiffness: 180.0,
    damping: 27.0,
};

pub fn rect(x: f64, y: f64, width: f64, height: f64) -> CGRect {
    CGRect::new(CGPoint::new(x, -(y + height)), CGSize::new(width, height))
}

pub fn color((r, g, b): Rgb, alpha: f64) -> CFRetained<CGColor> {
    CGColor::new_srgb(r, g, b, alpha)
}

pub fn still(work: impl FnOnce()) {
    CATransaction::begin();
    CATransaction::setDisableActions(true);
    work();
    CATransaction::commit();
}

pub fn fill(frame: CGRect, tint: Rgb, alpha: f64, radius: f64) -> Retained<CALayer> {
    let layer = CALayer::new();
    layer.setFrame(frame);
    layer.setBackgroundColor(Some(&color(tint, alpha)));
    layer.setCornerRadius(radius);
    layer.setCornerCurve(unsafe { kCACornerCurveContinuous });
    layer
}

pub fn image(picture: &NSImage, frame: CGRect, radius: f64) -> Retained<CALayer> {
    let layer = CALayer::new();
    layer.setFrame(frame);
    layer.setContentsScale(DETAIL);
    unsafe {
        layer.setContents(Some(picture));
        layer.setContentsGravity(if radius > 0.0 {
            kCAGravityResizeAspectFill
        } else {
            kCAGravityResizeAspect
        });
        layer.setCornerCurve(kCACornerCurveContinuous);
    }
    layer.setCornerRadius(radius);
    layer.setMasksToBounds(radius > 0.0);
    layer
}

pub fn symbol(name: &str, points: f64, tint: Rgb, center: (f64, f64)) -> Retained<CALayer> {
    let layer = CALayer::new();
    let Some(base) = NSImage::imageWithSystemSymbolName_accessibilityDescription(
        &NSString::from_str(name),
        None,
    ) else {
        return layer;
    };
    let shape = NSImageSymbolConfiguration::configurationWithPointSize_weight(points, unsafe {
        NSFontWeightSemibold
    });
    let tint = NSImageSymbolConfiguration::configurationWithPaletteColors(&NSArray::from_slice(&[
        &*NSColor::colorWithSRGBRed_green_blue_alpha(tint.0, tint.1, tint.2, 1.0),
    ]));
    let picture = base
        .imageWithSymbolConfiguration(&shape.configurationByApplyingConfiguration(&tint))
        .unwrap_or(base);
    let size = picture.size();
    layer.setBounds(CGRect::new(CGPoint::ZERO, size));
    layer.setPosition(CGPoint::new(center.0, -center.1));
    layer.setContentsScale(DETAIL);
    unsafe { layer.setContents(Some(&picture.layerContentsForContentsScale(DETAIL))) };
    layer
}

#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy)]
pub struct Type {
    pub size: f64,
    pub weight: Weight,
    pub tint: Rgb,
}

#[derive(Clone, Copy)]
pub enum Weight {
    Regular,
    Medium,
    Semibold,
    Code,
}

fn font(style: Type) -> Retained<NSFont> {
    if matches!(style.weight, Weight::Code) {
        return NSFont::monospacedSystemFontOfSize_weight(style.size, unsafe {
            NSFontWeightRegular
        });
    }
    let weight: NSFontWeight = unsafe {
        match style.weight {
            Weight::Regular | Weight::Code => NSFontWeightRegular,
            Weight::Medium => NSFontWeightMedium,
            Weight::Semibold => NSFontWeightSemibold,
        }
    };
    NSFont::monospacedDigitSystemFontOfSize_weight(style.size, weight)
}

pub fn measure(text: &str, style: Type) -> f64 {
    let font = font(style);
    let attributes = NSDictionary::<NSString, AnyObject>::from_slices(
        &[unsafe { NSFontAttributeName }],
        &[&*font as &AnyObject],
    );
    let size = unsafe { NSString::from_str(text).sizeWithAttributes(Some(&attributes)) };
    size.width.ceil() + 2.0
}

pub fn text(value: &str, style: Type, frame: CGRect, align: Align) -> Retained<CATextLayer> {
    let layer = CATextLayer::new();
    let font = font(style);
    unsafe {
        let _: () = msg_send![&layer, setFont: &*font];
        layer.setString(Some(&NSString::from_str(value)));
        layer.setTruncationMode(kCATruncationEnd);
        layer.setAlignmentMode(match align {
            Align::Left => kCAAlignmentLeft,
            Align::Center => kCAAlignmentCenter,
            Align::Right => kCAAlignmentRight,
        });
    }
    layer.setFontSize(style.size);
    layer.setForegroundColor(Some(&color(style.tint, 1.0)));
    layer.setContentsScale(DETAIL);
    layer.setFrame(frame);
    layer
}

pub fn set_text(layer: &CATextLayer, value: &str) {
    still(|| unsafe { layer.setString(Some(&NSString::from_str(value))) });
}

fn spring(
    key: &str,
    from: &AnyObject,
    to: &AnyObject,
    spring: Spring,
) -> Retained<CASpringAnimation> {
    let animation: Retained<CASpringAnimation> = unsafe {
        msg_send![CASpringAnimation::class(), animationWithKeyPath: &*NSString::from_str(key)]
    };
    animation.setMass(spring.mass);
    animation.setStiffness(spring.stiffness);
    animation.setDamping(spring.damping);
    animation.setDuration(animation.settlingDuration());
    animation.setAdditive(true);
    unsafe {
        animation.setFromValue(Some(from));
        animation.setToValue(Some(to));
    }
    animation.setPreferredFrameRateRange(CAFrameRateRange {
        minimum: 60.0,
        maximum: 120.0,
        preferred: 120.0,
    });
    animation
}

pub fn spring_number(layer: &CALayer, key: &str, delta: f64, tuning: Spring) {
    if delta.abs() < 1e-4 {
        return;
    }
    let animation = spring(
        key,
        &NSNumber::new_f64(delta),
        &NSNumber::new_f64(0.0),
        tuning,
    );
    layer.addAnimation_forKey(&animation, None);
}

pub fn spring_bounds(layer: &CALayer, to: CGRect, tuning: Spring) {
    let old = layer.bounds();
    if old == to {
        return;
    }
    still(|| layer.setBounds(to));
    let origin = CGPoint::new(old.origin.x - to.origin.x, old.origin.y - to.origin.y);
    let size = CGSize::new(
        old.size.width - to.size.width,
        old.size.height - to.size.height,
    );
    let zero = NSValue::new(CGPoint::ZERO);
    layer.addAnimation_forKey(
        &spring("bounds.origin", &NSValue::new(origin), &zero, tuning),
        None,
    );
    let zero = NSValue::new(CGSize::ZERO);
    layer.addAnimation_forKey(
        &spring("bounds.size", &NSValue::new(size), &zero, tuning),
        None,
    );
}

pub fn spring_position(layer: &CALayer, to: CGPoint, tuning: Spring) {
    let old = layer.position();
    if old == to {
        return;
    }
    still(|| layer.setPosition(to));
    let delta = NSValue::new(CGPoint::new(old.x - to.x, old.y - to.y));
    layer.addAnimation_forKey(
        &spring("position", &delta, &NSValue::new(CGPoint::ZERO), tuning),
        None,
    );
}

pub fn spring_radius(layer: &CALayer, to: f64, tuning: Spring) {
    let old = layer.cornerRadius();
    still(|| layer.setCornerRadius(to));
    spring_number(layer, "cornerRadius", old - to, tuning);
}

fn basic(key: &str, from: f64, to: f64, duration: f64) -> Retained<CABasicAnimation> {
    let animation: Retained<CABasicAnimation> = unsafe {
        msg_send![CABasicAnimation::class(), animationWithKeyPath: &*NSString::from_str(key)]
    };
    unsafe {
        animation.setFromValue(Some(&NSNumber::new_f64(from)));
        animation.setToValue(Some(&NSNumber::new_f64(to)));
    }
    animation.setDuration(duration);
    animation
}

pub fn fade(layer: &CALayer, to: f32, duration: f64) {
    let old = unsafe { layer.presentationLayer() }.map_or(layer.opacity(), |shown| shown.opacity());
    still(|| layer.setOpacity(to));
    layer.addAnimation_forKey(
        &basic("opacity", old.into(), to.into(), duration),
        Some(ns_string!("fade")),
    );
}

fn add_blur(layer: &CALayer) -> bool {
    let Some(class) = AnyClass::get(c"CAFilter") else {
        return false;
    };
    unsafe {
        if !msg_send![class, respondsToSelector: sel!(filterWithType:)] {
            return false;
        }
        let filter: Option<Retained<AnyObject>> =
            msg_send![class, filterWithType: ns_string!("gaussianBlur")];
        let Some(filter) = filter else {
            return false;
        };
        let _: () = msg_send![&filter, setName: ns_string!("blur")];
        let _: () = msg_send![&filter, setValue: &*NSNumber::new_f64(0.0), forKey: ns_string!("inputRadius")];
        let _: () = msg_send![layer, setFilters: &*NSArray::from_retained_slice(&[filter])];
    }
    true
}

pub fn appear(layer: &CALayer) {
    fade(layer, 1.0, 0.22);
    spring_number(layer, "transform.scale", -0.25, OPEN);
    if add_blur(layer) {
        layer.addAnimation_forKey(&basic("filters.blur.inputRadius", 14.0, 0.0, 0.28), None);
        let layer = SendLayer(layer.retain());
        crate::after(0.4, move || {
            let layer = layer;
            unsafe {
                let _: () = msg_send![&layer.0, setFilters: Option::<&NSArray>::None];
            }
        });
    }
}

pub fn vanish(layer: Retained<CALayer>) {
    if add_blur(&layer) {
        let blur = basic("filters.blur.inputRadius", 0.0, 12.0, 0.14);
        layer.addAnimation_forKey(&blur, None);
    }
    fade_away(layer, 0.14);
}

pub fn fade_away(layer: Retained<CALayer>, seconds: f64) {
    fade(&layer, 0.0, seconds);
    let layer = SendLayer(layer);
    crate::after(seconds + 0.02, move || {
        let layer = layer;
        layer.0.removeFromSuperlayer();
    });
}

pub fn slide_out(layer: &CALayer, distance: f64) {
    let slide = basic("transform.translation.x", 0.0, distance, 0.1);
    layer.addAnimation_forKey(&slide, None);
}

struct SendLayer(Retained<CALayer>);
unsafe impl Send for SendLayer {}

pub fn fade_in(layer: &CALayer, delay: f64) {
    let animation = basic("opacity", 0.0, 1.0, 0.2);
    animation.setBeginTime(CACurrentMediaTime() + delay);
    animation.setFillMode(unsafe { kCAFillModeBackwards });
    layer.addAnimation_forKey(&animation, None);
}

pub fn bar(frame: CGRect, share: f64, tint: Rgb) -> Retained<CALayer> {
    let radius = frame.size.height / 2.0;
    let track = fill(frame, WHITE, 0.2, radius);
    track.setMasksToBounds(true);
    let width = frame.size.width * share.clamp(0.0, 1.0);
    let level = fill(
        CGRect::new(CGPoint::ZERO, CGSize::new(width, frame.size.height)),
        tint,
        0.95,
        radius,
    );
    level.setAnchorPoint(CGPoint::ZERO);
    level.setPosition(CGPoint::ZERO);
    track.addSublayer(&level);
    track
}

pub fn fill_up(bar: &CALayer, seconds: f64) {
    let Some(level) = (unsafe { bar.sublayers() }).and_then(|layers| layers.firstObject()) else {
        return;
    };
    let (from, to) = (level.bounds(), bar.bounds().size.width);
    let animation = basic("bounds.size.width", from.size.width, to, seconds);
    animation.setTimingFunction(Some(&CAMediaTimingFunction::functionWithName(unsafe {
        kCAMediaTimingFunctionLinear
    })));
    animation.setPreferredFrameRateRange(CAFrameRateRange {
        minimum: 1.0,
        maximum: 10.0,
        preferred: 5.0,
    });
    still(|| level.setBounds(CGRect::new(from.origin, CGSize::new(to, from.size.height))));
    level.addAnimation_forKey(&animation, None);
}

const EQUALIZER_FPS: usize = 12;

fn bar_heights(index: usize, height: f64) -> Vec<Retained<NSNumber>> {
    const SPEEDS: [(f64, f64); 5] = [(2.0, 5.0), (3.0, 4.0), (2.0, 7.0), (4.0, 5.0), (3.0, 7.0)];
    const PEAKS: [f64; 5] = [0.65, 0.95, 0.8, 1.0, 0.6];
    let frames = EQUALIZER_FPS * 4;
    let (slow, fast) = SPEEDS[index];
    (0..frames)
        .map(|frame| {
            let turn = std::f64::consts::TAU * frame as f64 / frames as f64;
            let phase = index as f64 * 1.3;
            let wave =
                0.5 + 0.25 * (turn * slow + phase).sin() + 0.25 * (turn * fast + phase * 2.0).sin();
            NSNumber::new_f64(3.0 + (height * PEAKS[index] - 3.0) * wave)
        })
        .collect()
}

pub fn equalizer(center: (f64, f64), height: f64, tint: Rgb, playing: bool) -> Retained<CALayer> {
    let holder = CALayer::new();
    holder.setPosition(CGPoint::new(center.0, -center.1));
    for index in 0..5 {
        let bar = CALayer::new();
        bar.setBackgroundColor(Some(&color(tint, if playing { 1.0 } else { 0.5 })));
        bar.setCornerRadius(1.25);
        bar.setBounds(CGRect::new(CGPoint::ZERO, CGSize::new(2.5, 3.0)));
        bar.setPosition(CGPoint::new((index as f64 - 2.0) * 4.0, 0.0));
        if playing {
            let animation: Retained<CAKeyframeAnimation> = unsafe {
                msg_send![CAKeyframeAnimation::class(), animationWithKeyPath: ns_string!("bounds.size.height")]
            };
            let heights = NSArray::from_retained_slice(&bar_heights(index, height));
            unsafe {
                animation.setValues(Some(heights.cast_unchecked()));
                animation.setCalculationMode(kCAAnimationDiscrete);
            }
            animation.setDuration(4.0);
            animation.setRepeatCount(f32::INFINITY);
            animation.setTimeOffset(crate::island::now() % 4.0);
            bar.addAnimation_forKey(&animation, None);
        }
        holder.addSublayer(&bar);
    }
    holder
}

pub fn battery(center: (f64, f64), percent: f64, tint: Rgb, animated: bool) -> Retained<CALayer> {
    let holder = CALayer::new();
    holder.setPosition(CGPoint::new(center.0, -center.1));
    let shell = fill(rect(-13.0, -6.5, 24.0, 13.0), WHITE, 0.25, 4.0);
    let tip = fill(rect(12.0, -2.0, 1.8, 4.0), WHITE, 0.4, 0.9);
    let width = (24.0 * percent / 100.0).clamp(3.0, 24.0);
    let level = CALayer::new();
    level.setAnchorPoint(CGPoint::new(0.0, 0.5));
    level.setPosition(CGPoint::new(0.0, 6.5));
    level.setBounds(CGRect::new(CGPoint::ZERO, CGSize::new(width, 13.0)));
    level.setBackgroundColor(Some(&color(tint, 1.0)));
    shell.setMasksToBounds(true);
    if animated {
        spring_number(&level, "bounds.size.width", 3.0 - width, SOFT);
    }
    shell.addSublayer(&level);
    holder.addSublayer(&shell);
    holder.addSublayer(&tip);
    holder
}

pub fn dashed(frame: CGRect, radius: f64, tint: Rgb, alpha: f64) -> Retained<CALayer> {
    let layer = CAShapeLayer::new();
    layer.setFrame(frame);
    let inner = CGRect::new(CGPoint::ZERO, frame.size);
    let path = unsafe { CGPath::with_rounded_rect(inner, radius, radius, std::ptr::null()) };
    layer.setPath(Some(&path));
    layer.setFillColor(Some(&color(tint, alpha * 0.15)));
    layer.setStrokeColor(Some(&color(tint, alpha)));
    layer.setLineWidth(1.5);
    layer.setLineDashPattern(Some(&NSArray::from_retained_slice(&[
        NSNumber::new_f64(5.0),
        NSNumber::new_f64(4.0),
    ])));
    layer.into_super()
}

pub fn ear(radius: CGFloat, left: bool) -> Retained<CALayer> {
    let layer = CAShapeLayer::new();
    let path = objc2_core_graphics::CGMutablePath::new();
    let (corner, far) = if left { (radius, 0.0) } else { (0.0, radius) };
    unsafe {
        let m = std::ptr::null();
        objc2_core_graphics::CGMutablePath::move_to_point(Some(&path), m, corner, radius);
        objc2_core_graphics::CGMutablePath::add_line_to_point(Some(&path), m, far, radius);
        objc2_core_graphics::CGMutablePath::add_quad_curve_to_point(
            Some(&path),
            m,
            corner,
            radius,
            corner,
            0.0,
        );
        objc2_core_graphics::CGMutablePath::close_subpath(Some(&path));
    }
    layer.setBounds(CGRect::new(CGPoint::ZERO, CGSize::new(radius, radius)));
    layer.setAnchorPoint(CGPoint::new(if left { 1.0 } else { 0.0 }, 1.0));
    layer.setPath(Some(&path));
    layer.setFillColor(Some(&color((0.0, 0.0, 0.0), 1.0)));
    layer.into_super()
}

pub fn picture(data: &objc2_foundation::NSData) -> Option<Retained<NSImage>> {
    NSImage::initWithData(NSImage::alloc(), data)
}
