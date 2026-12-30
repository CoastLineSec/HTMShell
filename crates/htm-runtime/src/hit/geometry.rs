//! Read-only clip geometry matching the pinned Blitz painter.
//!
//! The upstream helpers in blitz-paint/render/clip_path.rs and CssBox are
//! private. Keep these conversions aligned with the locked painter, including
//! its current polygon-fill limitations. No CSS is reparsed.
// Geometry conversion adapted from the MIT OR Apache-2.0 licensed Blitz
// `blitz-paint/src/render/clip_path.rs`, revision b439e7440eabbc74e69a6ec311c3311ba12943ee.
// The adapted portions use the MIT license; see LICENSE-Blitz-MIT in this directory.

use anyrender::{NonUniformRoundedRect, NonUniformRoundedRectRadii};
use blitz_dom::Node;
use kurbo::{BezPath, Circle, Ellipse, Point, Rect, Shape, SvgArc, Vec2};
use stylo::values::computed::basic_shape::{BasicShape, ClipPath};
use stylo::values::computed::{
    Angle, BorderCornerRadius, BorderRadius, CSSPixelLength, LengthPercentage,
};
use stylo::values::generics::basic_shape::{
    ArcSize, ArcSweep, AxisEndPoint, CommandEndPoint, ControlPoint, ControlReference,
    GenericBasicShape, GenericPathOrShapeFunction, GenericShapeCommand, GenericShapeRadius,
    ShapeBox, ShapeGeometryBox,
};
use stylo::values::generics::position::{GenericPosition, GenericPositionOrAuto};

pub(super) fn clip_path(node: &Node) -> Option<BezPath> {
    let style = node.primary_styles()?;
    match style.slow_clone_clip_path() {
        ClipPath::None | ClipPath::Url(_) => None,
        ClipPath::Shape(shape, geometry_box) => {
            basic_shape_to_path(&shape, reference_box(node, &geometry_box))
        }
        ClipPath::Box(geometry_box) => {
            Some(Rect::from(reference_box(node, &geometry_box)).into_path(0.1))
        }
    }
}

fn reference_box(node: &Node, geometry_box: &ShapeGeometryBox) -> ReferenceBox {
    let layout = node.final_layout();
    let (left, top, right, bottom) = match geometry_box {
        ShapeGeometryBox::ShapeBox(ShapeBox::PaddingBox) => (
            layout.border.left,
            layout.border.top,
            layout.border.right,
            layout.border.bottom,
        ),
        ShapeGeometryBox::FillBox | ShapeGeometryBox::ShapeBox(ShapeBox::ContentBox) => (
            layout.border.left + layout.padding.left,
            layout.border.top + layout.padding.top,
            layout.border.right + layout.padding.right,
            layout.border.bottom + layout.padding.bottom,
        ),
        _ => (0.0, 0.0, 0.0, 0.0),
    };
    ReferenceBox {
        x: f64::from(left),
        y: f64::from(top),
        width: f64::from(layout.size.width) - f64::from(left) - f64::from(right),
        height: f64::from(layout.size.height) - f64::from(top) - f64::from(bottom),
    }
}

/// Convert a CSS basic-shape to a kurbo BezPath
fn basic_shape_to_path(shape: &BasicShape, reference_box: ReferenceBox) -> Option<BezPath> {
    let w = reference_box.width;
    let h = reference_box.height;
    let ox = reference_box.x;
    let oy = reference_box.y;

    match shape {
        GenericBasicShape::Circle(circle) => {
            let (cx, cy) = resolve_position(&circle.position, w, h, ox, oy);
            let r = resolve_shape_radius(&circle.radius, w, h, cx - ox, cy - oy)?;
            Some(Circle::new(Point::new(cx, cy), r).into_path(0.1))
        }
        GenericBasicShape::Ellipse(ellipse) => {
            let (cx, cy) = resolve_position(&ellipse.position, w, h, ox, oy);
            let rx = resolve_shape_radius(&ellipse.semiaxis_x, w, h, cx - ox, cy - oy)?;
            let ry = resolve_shape_radius(&ellipse.semiaxis_y, h, w, cy - oy, cx - ox)?;
            Some(Ellipse::new(Point::new(cx, cy), (rx, ry), 0.0).into_path(0.1))
        }
        GenericBasicShape::Polygon(polygon) => {
            let mut path = BezPath::new();
            let _fill = &polygon.fill;
            let coords = &polygon.coordinates;

            if coords.is_empty() {
                return None;
            }

            for (i, coord) in coords.iter().enumerate() {
                let x = ox + resolve_lp(&coord.0, w);
                let y = oy + resolve_lp(&coord.1, h);
                if i == 0 {
                    path.move_to(Point::new(x, y));
                } else {
                    path.line_to(Point::new(x, y));
                }
            }
            path.close_path();

            Some(path)
        }
        GenericBasicShape::Rect(inset_rect) => {
            // inset() function: inset(top right bottom left round border-radius)
            let top = resolve_lp(&inset_rect.rect.0, h);
            let right = resolve_lp(&inset_rect.rect.1, w);
            let bottom = resolve_lp(&inset_rect.rect.2, h);
            let left = resolve_lp(&inset_rect.rect.3, w);

            let x0 = ox + left;
            let y0 = oy + top;
            let x1 = ox + w - right;
            let y1 = oy + h - bottom;

            if x1 <= x0 || y1 <= y0 {
                // Match the painter: an empty inset rejects every hit, unlike no clip.
                return Some(BezPath::new());
            }

            let r = resolve_border_radius(&inset_rect.round, w, h);
            Some(
                NonUniformRoundedRect::new(Rect::new(x0, y0, x1, y1), r)
                    .scale_overlapping_radii()
                    .into_path(0.1),
            )
        }
        GenericBasicShape::PathOrShape(path_or_shape) => match path_or_shape {
            GenericPathOrShapeFunction::Path(path) => {
                svg_path_to_bezpath(path.commands(), |v| *v as f64, |v| *v as f64, |v| *v as f64)
                    .map(|mut p| {
                        p.apply_affine(kurbo::Affine::translate((ox, oy)));
                        p
                    })
            }
            GenericPathOrShapeFunction::Shape(shape) => svg_path_to_bezpath(
                &shape.commands,
                move |v: &LengthPercentage| v.resolve(CSSPixelLength::new(w as f32)).px() as f64,
                move |v: &LengthPercentage| v.resolve(CSSPixelLength::new(h as f32)).px() as f64,
                move |v: &Angle| v.degrees() as f64,
            )
            .map(|mut p| {
                p.apply_affine(kurbo::Affine::translate((ox, oy)));
                p
            }),
        },
    }
}

/// A resolved reference box in scaled pixel coordinates
#[derive(Clone, Copy)]
struct ReferenceBox {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl From<ReferenceBox> for kurbo::Rect {
    fn from(reference_box: ReferenceBox) -> Self {
        kurbo::Rect::new(
            reference_box.x,
            reference_box.y,
            reference_box.x + reference_box.width,
            reference_box.y + reference_box.height,
        )
    }
}

/// Resolve a LengthPercentage value against a basis length (already scaled)
/// Resolve the radii of an `inset()`'s `round` against the reference box (not the inset rect)
fn resolve_border_radius(radius: &BorderRadius, w: f64, h: f64) -> NonUniformRoundedRectRadii {
    let resolve_corner = |corner: &BorderCornerRadius| Vec2 {
        x: resolve_lp(&corner.0.width.0, w),
        y: resolve_lp(&corner.0.height.0, h),
    };
    NonUniformRoundedRectRadii {
        top_left: resolve_corner(&radius.top_left),
        top_right: resolve_corner(&radius.top_right),
        bottom_right: resolve_corner(&radius.bottom_right),
        bottom_left: resolve_corner(&radius.bottom_left),
    }
}

fn resolve_lp(lp: &LengthPercentage, basis: f64) -> f64 {
    let basis_css = CSSPixelLength::new(basis as f32);
    lp.resolve(basis_css).px() as f64
}

/// Resolve a position (or auto => center) to absolute coordinates
fn resolve_position(
    position: &GenericPositionOrAuto<stylo::values::computed::Position>,
    w: f64,
    h: f64,
    ox: f64,
    oy: f64,
) -> (f64, f64) {
    match position {
        GenericPositionOrAuto::Auto => (ox + w / 2.0, oy + h / 2.0),
        GenericPositionOrAuto::Position(pos) => {
            let x = ox + resolve_lp(&pos.horizontal, w);
            let y = oy + resolve_lp(&pos.vertical, h);
            (x, y)
        }
    }
}

/// Resolve a shape radius keyword or length value
fn resolve_shape_radius(
    radius: &GenericShapeRadius<LengthPercentage>,
    primary_size: f64,
    secondary_size: f64,
    center_offset_primary: f64,
    center_offset_secondary: f64,
) -> Option<f64> {
    Some(match radius {
        GenericShapeRadius::Length(lp) => resolve_lp(&lp.0, primary_size),
        GenericShapeRadius::ClosestSide => center_offset_primary
            .min(primary_size - center_offset_primary)
            .min(center_offset_secondary)
            .min(secondary_size - center_offset_secondary)
            .max(0.0),
        GenericShapeRadius::FarthestSide => center_offset_primary
            .max(primary_size - center_offset_primary)
            .max(center_offset_secondary)
            .max(secondary_size - center_offset_secondary),

        // These variants are not implemented by the pinned painter either.
        GenericShapeRadius::FarthestCorner | GenericShapeRadius::ClosestCorner => return None,
    })
}

type GenericPathCommand<Angle, N> = GenericShapeCommand<Angle, N, GenericPosition<N, N>, N>;

/// Convert an SVG path() to a kurbo BezPath.
/// The returned path is in the path's own coordinate system (origin at 0,0).
/// The caller is responsible for translating it to the reference box origin.
fn svg_path_to_bezpath<Angle: Copy, N>(
    commands: &[GenericPathCommand<Angle, N>],
    resolve_x: impl Fn(&N) -> f64,
    resolve_y: impl Fn(&N) -> f64,
    resolve_angle: impl Fn(&Angle) -> f64,
) -> Option<BezPath> {
    if commands.is_empty() {
        return None;
    }

    let mut bez = BezPath::new();
    let mut cur = Point::ZERO;
    let mut subpath_start = cur;
    // Tracks the last control point for smooth continuation.
    let mut last_control: Option<Point> = None;

    for cmd in commands {
        match &cmd {
            GenericShapeCommand::Close => {
                bez.close_path();
                cur = subpath_start;
                last_control = None;
            }
            GenericShapeCommand::Move { point } => {
                let p = resolve_endpoint(point, cur, &resolve_x, &resolve_y);
                bez.move_to(p);
                cur = p;
                subpath_start = p;
                last_control = None;
            }
            GenericShapeCommand::Line { point } => {
                let p = resolve_endpoint(point, cur, &resolve_x, &resolve_y);
                bez.line_to(p);
                cur = p;
                last_control = None;
            }
            GenericShapeCommand::HLine { x } => {
                cur.x = resolve_axis_endpoint(x, cur.x, &resolve_x);
                bez.line_to(cur);
                last_control = None;
            }
            GenericShapeCommand::VLine { y } => {
                cur.y = resolve_axis_endpoint(y, cur.y, &resolve_y);
                bez.line_to(cur);
                last_control = None;
            }
            GenericShapeCommand::CubicCurve {
                point,
                control1,
                control2,
            } => {
                let p = resolve_endpoint(point, cur, &resolve_x, &resolve_y);
                let c1 = resolve_control_point(control1, cur, p, &resolve_x, &resolve_y);
                let c2 = resolve_control_point(control2, cur, p, &resolve_x, &resolve_y);
                bez.curve_to(c1, c2, p);
                last_control = Some(c2);
                cur = p;
            }
            GenericShapeCommand::QuadCurve { point, control1 } => {
                let p = resolve_endpoint(point, cur, &resolve_x, &resolve_y);
                let c1 = resolve_control_point(control1, cur, p, &resolve_x, &resolve_y);
                bez.quad_to(c1, p);
                last_control = Some(c1);
                cur = p;
            }
            GenericShapeCommand::SmoothCubic { point, control2 } => {
                let p = resolve_endpoint(point, cur, &resolve_x, &resolve_y);
                let c2 = resolve_control_point(control2, cur, p, &resolve_x, &resolve_y);
                let c1 = reflect_point(last_control, cur);
                bez.curve_to(c1, c2, p);
                last_control = Some(c2);
                cur = p;
            }
            GenericShapeCommand::SmoothQuad { point } => {
                let p = resolve_endpoint(point, cur, &resolve_x, &resolve_y);
                let c1 = reflect_point(last_control, cur);
                bez.quad_to(c1, p);
                last_control = Some(c1);
                cur = p;
            }
            GenericShapeCommand::Arc {
                point,
                radii,
                arc_sweep,
                arc_size,
                rotate,
            } => {
                let p = resolve_endpoint(point, cur, &resolve_x, &resolve_y);
                let svg_arc = SvgArc {
                    from: cur,
                    to: p,
                    radii: Vec2 {
                        x: resolve_x(&radii.rx),
                        y: resolve_y(radii.ry.as_ref().unwrap_or(&radii.rx)),
                    },
                    x_rotation: resolve_angle(rotate),
                    large_arc: match arc_size {
                        ArcSize::Large => true,
                        ArcSize::Small => false,
                    },
                    sweep: match arc_sweep {
                        ArcSweep::Ccw => true,
                        ArcSweep::Cw => false,
                    },
                };
                let arc = kurbo::Arc::from_svg_arc(&svg_arc)?;
                for el in arc.append_iter(0.1) {
                    bez.push(el);
                }
                last_control = None;
                cur = p;
            }
        }
    }

    Some(bez)
}

/// Resolve a CommandEndPoint to an absolute Point.
/// `ToPosition` is absolute; `ByCoordinate` is relative to `cur`.
fn resolve_endpoint<N>(
    endpoint: &CommandEndPoint<GenericPosition<N, N>, N>,
    cur: Point,
    resolve_x: impl Fn(&N) -> f64,
    resolve_y: impl Fn(&N) -> f64,
) -> Point {
    match endpoint {
        CommandEndPoint::ToPosition(pos) => {
            Point::new(resolve_x(&pos.horizontal), resolve_y(&pos.vertical))
        }
        CommandEndPoint::ByCoordinate(coord) => {
            Point::new(cur.x + resolve_x(&coord.x), cur.y + resolve_y(&coord.y))
        }
    }
}

/// Resolve a ControlPoint to an absolute Point.
/// - `Absolute`: uses the position directly.
/// - `Relative`: the coordinate pair is offset from a base point determined by `ControlReference`:
///   - `Start` (default): relative to the command's starting point (`cur`).
///   - `End`: relative to the command's end point (`end`).
///   - `Origin`: relative to the reference box origin (0,0 in path coordinates).
fn resolve_control_point<N>(
    control_point: &ControlPoint<GenericPosition<N, N>, N>,
    cur: Point,
    end: Point,
    resolve_x: impl Fn(&N) -> f64,
    resolve_y: impl Fn(&N) -> f64,
) -> Point {
    match control_point {
        ControlPoint::Absolute(pos) => {
            Point::new(resolve_x(&pos.horizontal), resolve_y(&pos.vertical))
        }
        ControlPoint::Relative(rel) => {
            let base = match rel.reference {
                ControlReference::Start => cur,
                ControlReference::End => end,
                ControlReference::Origin => Point::ZERO,
            };
            Point::new(
                base.x + resolve_x(&rel.coord.x),
                base.y + resolve_y(&rel.coord.y),
            )
        }
    }
}

/// Reflect a previous control point around the current point.
/// If there is no previous control point (previous command wasn't the matching curve type),
/// returns the current point itself.
fn reflect_point(last_control: Option<Point>, cur: Point) -> Point {
    match last_control {
        Some(ctrl) => Point::new(2.0 * cur.x - ctrl.x, 2.0 * cur.y - ctrl.y),
        None => cur,
    }
}

/// Resolve an AxisEndPoint to an absolute value.
/// `ToPosition` is absolute; `ByCoordinate` is relative to `cur_val`.
fn resolve_axis_endpoint<N>(
    endpoint: &AxisEndPoint<N, N>,
    cur_val: f64,
    resolve: impl Fn(&N) -> f64,
) -> f64 {
    match endpoint {
        AxisEndPoint::ToPosition(pos) => resolve(pos),
        AxisEndPoint::ByCoordinate(val) => cur_val + resolve(val),
    }
}

/// CSS overlap reduction uses one common factor for all four radii; an isolated
/// large corner is not independently clamped to half the box.
pub(super) fn inside_rounded_box(node: &Node, point: Point, content_clip: bool) -> bool {
    let Some(style) = node.primary_styles() else {
        return true;
    };
    let layout = node.final_layout();
    let width = f64::from(layout.size.width);
    let height = f64::from(layout.size.height);
    let border = style.get_border();
    let resolve = |radius: &stylo::values::computed::BorderCornerRadius| {
        Vec2::new(
            f64::from(
                radius
                    .0
                    .width
                    .0
                    .resolve(CSSPixelLength::new(width as f32))
                    .px(),
            ),
            f64::from(
                radius
                    .0
                    .height
                    .0
                    .resolve(CSSPixelLength::new(height as f32))
                    .px(),
            ),
        )
    };
    let mut radii = [
        resolve(&border.border_top_left_radius),
        resolve(&border.border_top_right_radius),
        resolve(&border.border_bottom_right_radius),
        resolve(&border.border_bottom_left_radius),
    ];
    let factor = (width / (radii[0].x + radii[1].x))
        .min(width / (radii[3].x + radii[2].x))
        .min(height / (radii[0].y + radii[3].y))
        .min(height / (radii[1].y + radii[2].y))
        .min(1.0);
    for radius in &mut radii {
        *radius *= factor;
    }
    let (left, top, right, bottom) = if content_clip {
        (
            f64::from(layout.border.left),
            f64::from(layout.border.top),
            f64::from(layout.border.right),
            f64::from(layout.border.bottom),
        )
    } else {
        (0.0, 0.0, 0.0, 0.0)
    };
    if point.x < left || point.y < top || point.x > width - right || point.y > height - bottom {
        return false;
    }
    for (radius, x, y, inset_x, inset_y) in [
        (radii[0], point.x - left, point.y - top, left, top),
        (radii[1], width - right - point.x, point.y - top, right, top),
        (
            radii[2],
            width - right - point.x,
            height - bottom - point.y,
            right,
            bottom,
        ),
        (
            radii[3],
            point.x - left,
            height - bottom - point.y,
            left,
            bottom,
        ),
    ] {
        let rx = (radius.x - inset_x).max(0.0);
        let ry = (radius.y - inset_y).max(0.0);
        if rx > 0.0
            && ry > 0.0
            && x < rx
            && y < ry
            && ((x - rx) / rx).powi(2) + ((y - ry) / ry).powi(2) > 1.0
        {
            return false;
        }
    }
    true
}
