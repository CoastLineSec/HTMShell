use super::*;
use crate::ValidatedManifest;

pub(crate) mod artwork;
mod fitting;
pub(crate) mod focus;
pub(crate) mod images;
mod independent;
mod overlay;
mod power_actions;
pub(crate) mod text_overflow;
mod transformed_scroll;
pub(crate) mod widgets;

// Drop the source before instantiation. The prepared template, not another
// read from disk or a sibling package, must supply the document and its style.
fn prepare_html(name: &str, html: &str) -> ValidatedManifest {
    let root = std::env::temp_dir().join(format!(
        "htmshell-standalone-live-{}-{name}",
        std::process::id()
    ));
    std::fs::create_dir(&root).unwrap();
    let path = root.join("desktop.html");
    std::fs::write(&path, html).unwrap();
    let entry = ValidatedManifest::load_html(&path);
    std::fs::remove_file(&path).unwrap();
    std::fs::remove_dir(root).unwrap();
    entry.unwrap()
}

fn prepare(name: &str, content: &str) -> ValidatedManifest {
    prepare_html(
        name,
        &format!(
            r#"<!doctype html><html><head><style>
            html,body {{ margin: 0 }}
            header {{ height: 40px; background: #112233; color: white }}
            header:hover {{ background: red }}
            </style></head><body>
            <header data-htm-surface="panel" id="bar">{content}</header>
            </body></html>"#
        ),
    )
}

fn instantiate(
    entry: &ValidatedManifest,
    kind: LiveDocumentKind,
) -> Result<LiveDocument, RuntimeError> {
    LiveDocument::load_surface_snapshot(
        Arc::clone(entry.snapshot()),
        entry.surface("bar").unwrap(),
        kind,
        480,
        40,
    )
}

#[test]
fn standalone_static_panel_is_passive_even_with_legacy_ids() {
    let entry = prepare(
        "passive",
        r#"<span id="overlay-toggle">Label</span>
        <span id="output-label">Author</span><span id="panel-status">Static</span>"#,
    );
    assert!(instantiate(&entry, LiveDocumentKind::TransientOverlay).is_err());
    let mut live = instantiate(&entry, LiveDocumentKind::Panel).unwrap();
    assert!(!live.has_built_in_elements());
    assert!(live.clock_declarations().is_empty());
    let snapshot = live.snapshot().unwrap();
    assert_eq!(snapshot.card_bounds.width, 480.0);
    assert!(snapshot.action_identity.is_none());
    assert!(snapshot.action_bounds.is_none());
    let frame = live.render().unwrap();
    assert!(frame.input_regions.is_empty());
    assert!(frame.interactive_region.is_none());
    let end = frame.premultiplied_rgba.len();
    assert_eq!(&frame.premultiplied_rgba[end - 4..], &[17, 34, 51, 255]);
    assert!(!live.set_instance_context("bar", "output").unwrap());
    assert!(!live.update_panel_state(true, "other").unwrap());
    assert!(!live.pointer_move(8.0, 8.0).unwrap());
    assert_eq!(live.pointer_position(), None);
    assert!(!live.pointer_primary(true).unwrap());
    assert!(!live.pointer_primary(false).unwrap());
    assert!(!live.pointer_scroll_vertical(32.0).unwrap());
    assert!(!live.keyboard_traverse(false).unwrap());
    assert!(!live.keyboard_activate().unwrap());
    assert_eq!(live.take_action(), None);
    assert_eq!(live.snapshot().unwrap(), snapshot);
    assert_eq!(
        live.render().unwrap().premultiplied_rgba,
        frame.premultiplied_rgba
    );
}

const CLOCK: &str =
    r#"<time id="local-time" data-htm-element="clock-text" data-htm-format="%H:%M"></time>"#;

#[test]
fn standalone_clock_uses_the_shared_batch_and_sleeps_between_visible_changes() {
    let entry = prepare("clock", CLOCK);
    let mut live = instantiate(&entry, LiveDocumentKind::Panel).unwrap();
    let mut other = instantiate(&entry, LiveDocumentKind::Panel).unwrap();
    let [clock] = &live.clock_declarations()[..] else {
        panic!("expected one clock")
    };
    assert_eq!(live.measurements().action_count, 0);
    assert_ne!(live.document_identity(), other.document_identity());
    let update = |text, datetime| ClockOutputUpdate {
        identity: &clock.id,
        text,
        datetime,
        enabled: true,
    };
    let first = [update("10:01", "2026-12-24T10:01:00+00:00")];
    let next = [update("10:02", "2026-12-24T10:02:00+00:00")];
    let batch = |clocks| ProviderUpdateBatch {
        clocks,
        ..Default::default()
    };
    assert!(other.apply_provider_batch(batch(&first)).is_err());
    let request = LiveRenderRequest::new(480, 40, 150).unwrap();
    let render = |live: &mut LiveDocument| live.render_pending_for(request, 1, 1).unwrap();
    // Text, datetime and the initial enabled-state attribute share one resolve.
    assert_eq!(
        live.apply_provider_batch(batch(&first))
            .unwrap()
            .changed_elements,
        3
    );
    let frame = render(&mut live).unwrap();
    assert!(frame.input_regions.is_empty());
    assert!(frame.interactive_region.is_none());
    let resolves = live.measurements().resolve_count;
    assert_eq!(
        live.apply_provider_batch(batch(&first))
            .unwrap()
            .changed_elements,
        0
    );
    assert_eq!(live.measurements().resolve_count, resolves);
    assert!(render(&mut live).is_none());
    assert_eq!(
        live.apply_provider_batch(batch(&next))
            .unwrap()
            .changed_elements,
        2
    );
    assert_eq!(live.element_text("local-time").unwrap(), "10:02");
    assert_eq!(live.measurements().resolve_count, resolves + 1);
    let second = render(&mut live).unwrap();
    assert_ne!(frame.premultiplied_rgba, second.premultiplied_rgba);
    assert!(second.input_regions.is_empty());
    assert!(render(&mut live).is_none());
    assert_eq!(live.snapshot().unwrap().document_parse_count, 1);
    assert_eq!(live.element_identity("local-time").unwrap(), clock.id);
}

#[cfg(feature = "gpu-renderer")]
#[test]
fn standalone_gpu_plans_are_passive_before_and_after_clock_updates() {
    let entry = prepare("gpu", CLOCK);
    let mut live = instantiate(&entry, LiveDocumentKind::Panel).unwrap();
    let id = live.element_identity("local-time").unwrap();
    let request = LiveRenderRequest::new(480, 40, 120).unwrap();
    for text in ["10:01", "10:02"] {
        let datetime = format!("2026-12-24T{text}:00+00:00");
        live.apply_clock_output(&id, text, &datetime, true).unwrap();
        let plan = live
            .prepare_gpu_pending_for(request, 8, 1)
            .unwrap()
            .unwrap();
        assert!(plan.input_regions.is_empty());
        assert!(plan.interactive_region.is_none());
        live.accept_gpu_frame(plan);
        assert!(
            live.prepare_gpu_pending_for(request, 8, 1)
                .unwrap()
                .is_none()
        );
    }
}
