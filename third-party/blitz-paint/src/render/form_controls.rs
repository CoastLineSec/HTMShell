use super::ElementCx;
use crate::color::{Color, ToColorColor as _};
use anyrender::PaintScene;
use blitz_dom::local_name;
use kurbo::{Affine, BezPath, Cap, Circle, Join, Point, Rect, RoundedRect, Stroke, Vec2};
use peniko::Fill;
use style::dom::TElement as _;

impl ElementCx<'_, '_> {
    pub(super) fn draw_input(&self, scene: &mut impl PaintScene) {
        if self.node.local_name() != "input" {
            return;
        }
        let type_attr = self.node.attr(local_name!("type"));
        let disabled = self.node.attr(local_name!("disabled")).is_some();
        if type_attr == Some("range")
            && self.node.attr("data-htm-element".into()) == Some("range-control")
        {
            self.draw_range(scene, disabled);
            return;
        }
        let Some(checked) = self.element.checkbox_input_checked() else {
            return;
        };

        // TODO this should be coming from css accent-color, but I couldn't find how to retrieve it
        let accent_color = if disabled {
            Color::from_rgba8(209, 209, 209, 255)
        } else {
            self.style.clone_color().as_srgb_color()
        };

        let width = self.frame.border_box.width();
        let height = self.frame.border_box.height();
        let min_dimension = width.min(height);
        let scale = (min_dimension - 4.0).max(0.0) / 16.0;

        let frame = self.frame.border_box.to_rounded_rect(scale * 2.0);

        match type_attr {
            Some("checkbox") => {
                draw_checkbox(scene, checked, frame, self.transform, accent_color, scale);
            }
            Some("radio") => {
                let center = frame.center();
                draw_radio_button(scene, checked, center, self.transform, accent_color, scale);
            }
            _ => {}
        }
    }

    fn draw_range(&self, scene: &mut impl PaintScene, disabled: bool) {
        // Keep the thumb inside the border even when padding consumes all
        // of the content height. All geometry here is already in paint pixels.
        let bounds = self.frame.padding_box;
        let radius = (8.0 * self.scale)
            .min(bounds.width() * 0.5)
            .min(bounds.height() * 0.5);
        if radius <= 0.0 {
            return;
        }
        let y = bounds.center().y;
        let half_track = radius * 0.3;
        let track = Rect::new(bounds.x0, y - half_track, bounds.x1, y + half_track);
        scene.fill(
            Fill::NonZero,
            self.transform,
            Color::from_rgb8(128, 141, 162),
            None,
            &track.to_rounded_rect(half_track),
        );

        // A missing reading is not a zero volume. The runtime supplies the
        // current value, including any pending drag or confirmed rollback.
        let Some(value) = self.element.attr_parsed::<f64>(local_name!("value")) else {
            return;
        };
        let min = self
            .element
            .attr_parsed::<f64>(local_name!("min"))
            .unwrap_or(0.0);
        let max = self
            .element
            .attr_parsed::<f64>(local_name!("max"))
            .unwrap_or(1.0);
        if !value.is_finite() || !min.is_finite() || !max.is_finite() || min >= max {
            return;
        }
        // Match hit testing's full local width. Only inset the center at
        // the endpoints, where the circle would otherwise overflow the box.
        let fraction = ((value - min) / (max - min)).clamp(0.0, 1.0);
        let x = (fraction * self.frame.border_box.width())
            .max(bounds.x0 + radius)
            .min(bounds.x1 - radius);
        let accent = if disabled {
            Color::from_rgb8(174, 181, 193)
        } else {
            self.style.clone_color().as_srgb_color()
        };
        let filled = Rect { x1: x, ..track };
        scene.fill(
            Fill::NonZero,
            self.transform,
            accent,
            None,
            &filled.to_rounded_rect(half_track),
        );
        let center = Point::new(x, y);
        scene.fill(
            Fill::NonZero,
            self.transform,
            Color::WHITE,
            None,
            &Circle::new(center, radius),
        );
        let rim = (1.5 * self.scale).min(radius * 0.25);
        scene.fill(
            Fill::NonZero,
            self.transform,
            accent,
            None,
            &Circle::new(center, radius - rim),
        );
    }
}

fn draw_checkbox(
    scene: &mut impl PaintScene,
    checked: bool,
    frame: RoundedRect,
    transform: Affine,
    accent_color: Color,
    scale: f64,
) {
    if checked {
        scene.fill(Fill::NonZero, transform, accent_color, None, &frame);
        //Tick code derived from masonry
        let mut path = BezPath::new();
        path.move_to((2.0, 9.0));
        path.line_to((6.0, 13.0));
        path.line_to((14.0, 2.0));

        path.apply_affine(Affine::translate(Vec2 { x: 2.0, y: 1.0 }).then_scale(scale));

        let style = Stroke {
            width: 2.0 * scale,
            join: Join::Round,
            miter_limit: 10.0,
            start_cap: Cap::Round,
            end_cap: Cap::Round,
            dash_pattern: Default::default(),
            dash_offset: 0.0,
        };

        scene.stroke(&style, transform, Color::WHITE, None, &path);
    } else {
        scene.fill(Fill::NonZero, transform, Color::WHITE, None, &frame);
        scene.stroke(&Stroke::default(), transform, accent_color, None, &frame);
    }
}

fn draw_radio_button(
    scene: &mut impl PaintScene,
    checked: bool,
    center: Point,
    transform: Affine,
    accent_color: Color,
    scale: f64,
) {
    let outer_ring = Circle::new(center, 8.0 * scale);
    let gap = Circle::new(center, 6.0 * scale);
    let inner_circle = Circle::new(center, 4.0 * scale);
    if checked {
        scene.fill(Fill::NonZero, transform, accent_color, None, &outer_ring);
        scene.fill(Fill::NonZero, transform, Color::WHITE, None, &gap);
        scene.fill(Fill::NonZero, transform, accent_color, None, &inner_circle);
    } else {
        const GRAY: Color = color::palette::css::GRAY;
        scene.fill(Fill::NonZero, transform, GRAY, None, &outer_ring);
        scene.fill(Fill::NonZero, transform, Color::WHITE, None, &gap);
    }
}
