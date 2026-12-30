use anyrender::{
    AntiAliasing, BoxShadowGeometry, BoxShadowKind, Filter, GlyphPixelSnap, MaskMode,
    NonUniformRoundedRect, NormalizedCoord, Paint, PaintRef, PaintScene, RenderContext,
};
use kurbo::{Affine, Shape, Stroke, Vec2};
use std::sync::Arc;
use vello::peniko::{BlendMode, BrushRef, Color, Compose, Fill, FontData, Mix, StyleRef};

// Match AnyRender Vello CPU 0.20's Linux glyph-origin grid. Vello's
// hinting flag alone doesn't apply the inline subpixel policy. Round in
// device space so an integer scratch-tile translation preserves the phase.
fn glyph_origin(transform: Affine, snap: GlyphPixelSnap, x: f32, y: f32) -> (f32, f32) {
    let [a, b, c, d, e, f] = transform.as_coeffs();
    if b != 0. || c != 0. || a <= 0. || !transform.is_finite() {
        return (x, y);
    }
    let quarter = ((a * f64::from(x) + e) * 4. + 0.5).floor() / 4.;
    let baseline = if snap.snaps_baseline() && d != 0. {
        (((d * f64::from(y) + f + 0.5).floor() - f) / d) as f32
    } else {
        y
    };
    (((quarter - e) / a) as f32, baseline)
}

#[test]
fn glyph_origins_use_device_phase_without_rounding_transformed_runs() {
    let snap = GlyphPixelSnap::Baseline;
    let full = Affine::translate((1606.125, 995.25));
    let tile = Affine::translate((-1536., -896.)) * full;
    let point = |transform| glyph_origin(transform, snap, 11.65, 17.3);
    assert_eq!(point(full), (11.625, 17.75));
    assert_eq!(point(full), point(tile));
    assert_eq!(point(Affine::rotate(0.2)), (11.65, 17.3));
    assert_eq!(
        glyph_origin(full, GlyphPixelSnap::None, 11.65, 17.3),
        (11.625, 17.3)
    );
}

/// Replays the renderer-neutral AnyRender recording into Vello without
/// exposing Vello objects to document or scene state.
pub(super) struct VelloScenePainter<'a> {
    scene: &'a mut vello::Scene,
    unsupported_brush_or_filter: bool,
}

impl<'a> VelloScenePainter<'a> {
    pub(super) fn new(scene: &'a mut vello::Scene) -> Self {
        Self {
            scene,
            unsupported_brush_or_filter: false,
        }
    }

    pub(super) fn unsupported(&self) -> bool {
        self.unsupported_brush_or_filter
    }

    fn brush<'b>(&mut self, paint: PaintRef<'b>) -> BrushRef<'b> {
        match paint {
            Paint::Solid(color) => BrushRef::Solid(color),
            Paint::Gradient(gradient) => BrushRef::Gradient(gradient),
            Paint::Image(image) => BrushRef::Image(image),
            Paint::Resource(_) | Paint::Custom(_) | Paint::Pattern(_) => {
                self.unsupported_brush_or_filter = true;
                BrushRef::Solid(Color::TRANSPARENT)
            }
        }
    }
}

impl RenderContext for VelloScenePainter<'_> {}

impl PaintScene for VelloScenePainter<'_> {
    fn reset(&mut self) {
        self.scene.reset();
    }

    fn push_layer(
        &mut self,
        fill: Fill,
        blend: impl Into<BlendMode>,
        alpha: f32,
        transform: Affine,
        clip: &impl Shape,
        filter: Option<Arc<Filter>>,
        backdrop_filter: Option<Arc<Filter>>,
    ) {
        if filter.is_some() || backdrop_filter.is_some() {
            self.unsupported_brush_or_filter = true;
        }
        self.scene.push_layer(fill, blend, alpha, transform, clip);
    }

    fn push_clip_layer(&mut self, fill: Fill, transform: Affine, clip: &impl Shape) {
        self.scene.push_clip_layer(fill, transform, clip);
    }

    fn push_mask_layer(
        &mut self,
        fill: Fill,
        mode: MaskMode,
        transform: Affine,
        clip: &impl Shape,
    ) {
        match mode {
            MaskMode::Alpha => self.scene.push_layer(
                fill,
                BlendMode::new(Mix::Normal, Compose::DestIn),
                1.0,
                transform,
                clip,
            ),
            MaskMode::Luminance => self
                .scene
                .push_luminance_mask_layer(fill, 1.0, transform, clip),
        }
    }

    fn pop_layer(&mut self) {
        self.scene.pop_layer();
    }

    fn stroke<'a>(
        &mut self,
        style: &Stroke,
        transform: Affine,
        paint: impl Into<PaintRef<'a>>,
        brush_transform: Option<Affine>,
        shape: &impl Shape,
        _anti_aliasing: AntiAliasing,
    ) {
        let brush = self.brush(paint.into());
        self.scene
            .stroke(style, transform, brush, brush_transform, shape);
    }

    fn fill<'a>(
        &mut self,
        style: Fill,
        transform: Affine,
        paint: impl Into<PaintRef<'a>>,
        brush_transform: Option<Affine>,
        shape: &impl Shape,
        _anti_aliasing: AntiAliasing,
    ) {
        let brush = self.brush(paint.into());
        self.scene
            .fill(style, transform, brush, brush_transform, shape);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_glyphs<'a, 's: 'a>(
        &'s mut self,
        font: &'a FontData,
        font_size: f32,
        pixel_snap: GlyphPixelSnap,
        normalized_coords: &'a [NormalizedCoord],
        embolden: kurbo::Vec2,
        style: impl Into<StyleRef<'a>>,
        paint: impl Into<PaintRef<'a>>,
        brush_alpha: f32,
        transform: Affine,
        glyph_transform: Option<Affine>,
        glyphs: impl Iterator<Item = anyrender::Glyph> + Clone,
        _anti_aliasing: AntiAliasing,
    ) {
        let brush = self.brush(paint.into());
        self.scene
            .draw_glyphs(font)
            .font_size(font_size)
            .hint(pixel_snap.hints())
            .normalized_coords(normalized_coords)
            .font_embolden(vello::FontEmbolden::new(kurbo::Diagonal2::new(
                embolden.x, embolden.y,
            )))
            .brush(brush)
            .brush_alpha(brush_alpha)
            .transform(transform)
            .glyph_transform(glyph_transform)
            .draw(
                style,
                glyphs.map(|glyph| {
                    let (x, y) = glyph_origin(transform, pixel_snap, glyph.x, glyph.y);
                    vello::Glyph { id: glyph.id, x, y }
                }),
            );
    }

    fn draw_box_shadow(
        &mut self,
        transform: Affine,
        box_shape: &NonUniformRoundedRect,
        offset: Vec2,
        spread: f64,
        std_dev: f64,
        color: Color,
        kind: BoxShadowKind,
    ) {
        let geometry = BoxShadowGeometry::new(box_shape, offset, spread, std_dev, kind);
        if geometry.std_dev == 0.0 {
            geometry.draw_unblurred(self, transform, color);
            return;
        }
        self.scene.draw_blurred_rounded_rect_in(
            &geometry.area,
            transform,
            geometry.shadow.rect,
            color,
            geometry.shadow.average_radius(),
            geometry.std_dev,
            geometry.is_inset(),
        );
    }
}
