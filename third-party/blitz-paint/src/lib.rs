//! Paint a [`blitz_dom::BaseDocument`] by pushing [`anyrender`] drawing commands into
//! an impl [`anyrender::PaintScene`].

#![allow(clippy::collapsible_if)]

mod color;
mod debug_overlay;
mod filters;
mod gradient;
mod kurbo_css;
mod layers;
mod render;
mod sizing;
mod text;

use std::collections::HashMap;

use anyrender::{PaintScene, Scene};
use blitz_dom::{BaseDocument, util::Color};
use render::BlitzDomPainter;

const FONT_EMBOLDEN_ENABLED: bool = cfg!(any(
    feature = "font-embolden",
    all(feature = "apple-font-embolden", target_os = "macos"),
    all(feature = "apple-font-embolden", target_os = "ios"),
));

/// The default color for text selection highlights
const SELECTION_COLOR: Color = Color::from_rgb8(180, 213, 255);

type CustomWidgetSceneMap = HashMap<(usize, usize), Scene>;

/// Recording options. Ordinary painting preserves the upstream culling policy.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PaintOptions {
    /// Retain geometrically offscreen and externally clipped commands when a
    /// caller must isolate complete filter inputs before final composition.
    ///
    /// Explicit clip, filter, opacity, and transform commands are unaffected.
    /// Hidden/display-none/zero-opacity content keeps its no-paint semantics.
    /// The caller must bound the resulting recording and intermediate images.
    pub disable_culling: bool,
}

/// Paint a [`blitz_dom::BaseDocument`] by pushing drawing commands into
/// an impl [`anyrender::PaintScene`].
///
/// This function assumes that the styles and layout in the [`BaseDocument`] are already
/// resolved. Please ensure that this is the case before trying to paint.
///
/// The implementation of [`PaintScene`] is responsible for handling the commands that are pushed into it.
/// Generally this will involve executing them to draw a rasterized image/texture. But in some cases it may choose to
/// transform them to a vector format (e.g. SVG/PDF) or serialize them in raw form for later use.
pub fn paint_scene(
    scene: &mut impl PaintScene,
    doc: &mut BaseDocument,
    scale: f64,
    width: u32,
    height: u32,
    x_offset: u32,
    y_offset: u32,
) {
    paint_scene_with_options(
        scene,
        doc,
        scale,
        width,
        height,
        x_offset,
        y_offset,
        PaintOptions::default(),
    );
}

/// Paint with an explicit geometric culling policy.
///
/// Like [`paint_scene`], this requires already resolved styles and layout.
/// Disabling culling preserves complete recorded SourceGraphic dependencies;
/// it does not remove any authored clipping or expand the final render target.
#[allow(clippy::too_many_arguments)]
pub fn paint_scene_with_options(
    scene: &mut impl PaintScene,
    doc: &mut BaseDocument,
    scale: f64,
    width: u32,
    height: u32,
    x_offset: u32,
    y_offset: u32,
    options: PaintOptions,
) {
    // Run `.paint()` on every custom widget in the document (and all subdocuments) ahead of time.
    // This helps us avoid borrow-checker issues as we recurse down the tree (`.paint()` require `&mut self`).
    //
    // TODO: Take widget and sub-document visibility into account
    #[allow(unused_mut)]
    let mut custom_widget_scenes: CustomWidgetSceneMap = HashMap::new();
    #[cfg(feature = "custom-widget")]
    build_custom_widget_scenes(&mut custom_widget_scenes, doc, scene, scale);

    let generator = BlitzDomPainter::new(
        doc,
        scale,
        width,
        height,
        x_offset as f64,
        y_offset as f64,
        &custom_widget_scenes,
        options,
    );
    generator.paint_scene(scene);

    // println!(
    //     "Rendered using {} clips (depth: {}) (wanted: {})",
    //     CLIPS_USED.load(atomic::Ordering::SeqCst),
    //     CLIP_DEPTH_USED.load(atomic::Ordering::SeqCst),
    //     CLIPS_WANTED.load(atomic::Ordering::SeqCst)
    // );
}

#[cfg(feature = "custom-widget")]
fn build_custom_widget_scenes(
    custom_widget_scenes: &mut CustomWidgetSceneMap,
    doc: &mut BaseDocument,
    render_ctx: &mut impl anyrender::RenderContext,
    scale: f64,
) {
    let doc_id = doc.id();

    // Process scenes for every custom widget in the document
    let custom_widget_node_ids = doc.custom_widget_node_ids();
    for node_id in custom_widget_node_ids.into_iter() {
        if let Some(scene) = process_custom_widget_node(doc, render_ctx, node_id, scale) {
            custom_widget_scenes.insert((doc_id, node_id), scene);
        }
    }

    // Recurse into sub documents
    let sub_document_node_ids = doc.sub_document_node_ids();
    for node_id in sub_document_node_ids.into_iter() {
        if let Some(sub_doc) = doc.get_node_mut(node_id).and_then(|node| node.subdoc_mut()) {
            let mut inner = sub_doc.inner_mut();
            build_custom_widget_scenes(custom_widget_scenes, &mut inner, render_ctx, scale);
        }
    }
}

#[cfg(feature = "custom-widget")]
fn process_custom_widget_node(
    doc: &mut BaseDocument,
    render_ctx: &mut impl anyrender::RenderContext,
    node_id: usize,
    scale: f64,
) -> Option<Scene> {
    use blitz_dom::node::{CustomWidgetStatus, ProxyRenderContext};

    let node = doc.get_node_mut(node_id)?;
    let width = (node.final_layout.size.width as f64 * scale) as u32;
    let height = (node.final_layout.size.height as f64 * scale) as u32;

    if width == 0 || height == 0 {
        return None;
    }

    let style = node.stylo_element_data.primary_styles()?;
    let element = node.data.downcast_element_mut()?;
    let widget_data = element.custom_widget_data_mut()?;

    let mut render_ctx = ProxyRenderContext {
        inner: render_ctx,
        resource_ids: &mut widget_data.active_resource_ids,
    };

    if widget_data.status == CustomWidgetStatus::Suspended {
        widget_data.widget.can_create_surfaces(&mut render_ctx);
        widget_data.status = CustomWidgetStatus::Active;
    }

    let widget_scene = widget_data
        .widget
        .paint(&mut render_ctx, &style, width, height, scale);

    Some(widget_scene)
}

#[cfg(test)]
mod recording_options_tests {
    use super::{PaintOptions, paint_scene, paint_scene_with_options};
    use anyrender::{Scene, recording::RenderCommand};
    use blitz_dom::{Attribute, BaseDocument, DocumentConfig, qual_name};
    use blitz_traits::shell::{ColorScheme, Viewport};

    fn document(ancestor_style: &str, subject_style: &str) -> BaseDocument {
        let mut doc = BaseDocument::new(DocumentConfig {
            viewport: Some(Viewport::new(100, 100, 1.0, ColorScheme::Light)),
            ..DocumentConfig::default()
        });
        let root = doc.root_node().id;
        {
            let mut dom = doc.mutate();
            let html = dom.create_element(qual_name!("html", html), Vec::new());
            let body = dom.create_element(
                qual_name!("body", html),
                vec![Attribute {
                    name: qual_name!("style"),
                    value: "margin:0;width:100px;height:100px".into(),
                }],
            );
            let ancestor = dom.create_element(
                qual_name!("div", html),
                vec![Attribute {
                    name: qual_name!("style"),
                    value: ancestor_style.into(),
                }],
            );
            let subject = dom.create_element(
                qual_name!("div", html),
                vec![Attribute {
                    name: qual_name!("style"),
                    value: subject_style.into(),
                }],
            );
            dom.append_children(root, &[html]);
            dom.append_children(html, &[body]);
            dom.append_children(body, &[ancestor]);
            dom.append_children(ancestor, &[subject]);
        }
        doc.resolve(0.0);
        doc
    }

    fn record(doc: &mut BaseDocument, disable_culling: bool) -> Scene {
        let mut scene = Scene::new();
        paint_scene_with_options(
            &mut scene,
            doc,
            1.0,
            100,
            100,
            0,
            0,
            PaintOptions { disable_culling },
        );
        scene
    }

    fn filter_count(scene: &Scene) -> usize {
        scene
            .commands
            .iter()
            .filter(|command| {
                matches!(command, RenderCommand::PushLayer(layer) if layer.filter.is_some())
            })
            .count()
    }

    #[test]
    fn ordinary_entry_point_matches_default_options() {
        let mut doc = document(
            "position:relative;width:70px;height:70px;overflow:hidden;border-radius:8px",
            "width:30px;height:30px;filter:blur(2px);opacity:0.5;transform:translate(4px,5px);background:red;clip-path:circle(40%)",
        );
        let mut ordinary = Scene::new();
        paint_scene(&mut ordinary, &mut doc, 1.0, 100, 100, 0, 0);
        assert_eq!(ordinary, record(&mut doc, false));
        // In-view layer, opacity, transform, and authored clipping commands do
        // not change just because geometric traversal culling is disabled.
        assert_eq!(ordinary, record(&mut doc, true));
        assert_eq!(filter_count(&ordinary), 1);
    }

    #[test]
    fn opt_in_records_filter_source_outside_viewport() {
        let mut doc = document(
            "position:relative;width:100px;height:100px",
            "position:absolute;left:150px;top:10px;width:10px;height:10px;filter:blur(20px);background:red",
        );
        assert_eq!(filter_count(&record(&mut doc, false)), 0);
        assert_eq!(filter_count(&record(&mut doc, true)), 1);
    }

    #[test]
    fn opt_in_records_filter_source_outside_ancestor_scrollport() {
        let mut doc = document(
            "position:relative;width:20px;height:20px;overflow:hidden",
            "position:absolute;left:40px;top:0;width:10px;height:10px;filter:blur(20px);background:red",
        );
        let ordinary = record(&mut doc, false);
        let complete = record(&mut doc, true);
        assert_eq!(filter_count(&ordinary), 0);
        assert_eq!(filter_count(&complete), 1);
        assert!(
            complete
                .commands
                .iter()
                .any(|command| { matches!(command, RenderCommand::PushClipLayer(_)) })
        );
    }

    #[test]
    fn opt_in_retains_offscreen_child_in_ancestor_filter_source() {
        let mut doc = document(
            "position:relative;width:100px;height:100px;filter:blur(20px)",
            "position:absolute;left:150px;top:10px;width:10px;height:10px;background:red",
        );
        let ordinary = record(&mut doc, false);
        let complete = record(&mut doc, true);
        assert_eq!(filter_count(&ordinary), 1);
        assert_eq!(filter_count(&complete), 1);
        let fills = |scene: &Scene| {
            scene
                .commands
                .iter()
                .filter(|command| matches!(command, RenderCommand::Fill(_)))
                .count()
        };
        assert_eq!(fills(&complete), fills(&ordinary) + 1);
    }

    #[test]
    fn opt_in_preserves_semantic_no_paint_ancestry() {
        for hidden in ["display:none", "visibility:hidden", "opacity:0"] {
            let mut doc = document(
                &format!("width:100px;height:100px;{hidden}"),
                "width:10px;height:10px;visibility:visible;filter:blur(2px);background:red",
            );
            assert_eq!(filter_count(&record(&mut doc, false)), 0, "{hidden}");
            assert_eq!(filter_count(&record(&mut doc, true)), 0, "{hidden}");
        }
    }
}
