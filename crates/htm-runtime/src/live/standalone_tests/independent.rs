use super::*;
use crate::ClockCadence;

fn panel(entry: &ValidatedManifest, id: &str, width: u32) -> LiveDocument {
    let template = entry.surface(id).unwrap();
    LiveDocument::load_surface_snapshot(
        Arc::clone(entry.snapshot()),
        template,
        LiveDocumentKind::Panel,
        width,
        template.panel().unwrap().thickness,
    )
    .unwrap()
}

#[test]
fn repeated_links_keep_cascade_order_and_frozen_bytes_in_each_viewport() {
    use std::fs;

    let root = std::env::temp_dir().join(format!("htmshell-linked-theme-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let path = root.join("desktop.html");
    let theme = root.join("theme.css");
    fs::write(
        &theme,
        "html,body {margin:0} :root {--accent:#214365}
         .band {height:50vh; width:50vw; background:var(--accent)}
         footer {--accent:red}",
    )
    .unwrap();
    fs::write(
        &path,
        r#"<!doctype html><html><head>
        <link rel="stylesheet" href="theme.css">
        <style>:root {--accent:red}</style>
        <link rel="stylesheet" href="./theme.css">
        <style>footer {--accent:#546576}</style>
        </head><body>
          <header class="band" id="bar" data-htm-surface="panel"></header>
          <footer class="band" id="status" data-htm-surface="panel"
                  data-htm-edge="bottom" data-htm-thickness="32"></footer>
        </body></html>"#,
    )
    .unwrap();
    let entry = ValidatedManifest::load_html(&path);
    // Neither rendering nor instantiating on another output may consult disk.
    fs::remove_file(theme).unwrap();
    fs::remove_file(path).unwrap();
    fs::remove_dir(root).unwrap();
    let entry = entry.unwrap();
    // Keeping only the first occurrence turns the header red. Appending
    // linked styles after inline blocks turns the footer red instead.
    for (id, width, height, scale, expected) in [
        ("bar", 480, 40, 120, [33, 67, 101, 255]),
        ("status", 640, 32, 150, [84, 101, 118, 255]),
    ] {
        let mut live = panel(&entry, id, width);
        let bounds = live.snapshot().unwrap().card_bounds;
        assert_eq!(bounds.width, width as f32 / 2.0);
        assert_eq!(bounds.height, height as f32 / 2.0);
        let frame = live
            .render_for(LiveRenderRequest::new(width, height, scale).unwrap())
            .unwrap();
        let pixels = frame.premultiplied_rgba.as_chunks::<4>().0;
        assert_eq!(pixels[0], expected, "{id}");
        assert_eq!(pixels[frame.buffer_width as usize / 2][3], 0);
        assert!(frame.input_regions.is_empty());
    }
}

#[test]
fn shared_styles_inherit_but_selectors_and_viewports_are_per_panel() {
    let entry = prepare_html(
        "shared-theme",
        r#"<!doctype html><html class="theme"><head>
        <style>
          :root { --accent: red; }
          html, body { margin: 0; }
          html.theme body.shell { color: var(--accent); }
          body > .band:only-child { width: 100vw; height: 100vh; }
          .band > div { width: 50vw; height: 50vh; background: currentColor; }
          #bar + #status > div { background: red; }
        </style>
        <style>:root { --accent: #214365; }</style>
        </head><body class="shell">
          <header id="bar" class="band" data-htm-surface="panel"><div></div></header>
          <footer id="status" class="band" data-htm-surface="panel"
                  data-htm-edge="bottom" data-htm-thickness="32"><div></div></footer>
        </body></html>"#,
    );
    let mut top = panel(&entry, "bar", 480);
    let mut bottom = panel(&entry, "status", 480);
    assert!(top.bounds_for("#status").is_err());
    assert!(bottom.bounds_for("#bar").is_err());
    let check = |doc: &mut LiveDocument, width, height, scale| {
        let root = doc.snapshot().unwrap().card_bounds;
        assert_eq!((root.width, root.height), (width as f32, height as f32));
        let request = LiveRenderRequest::new(width, height, scale).unwrap();
        let frame = doc.render_for(request).unwrap();
        let pixel = |x, y| {
            let i = (y * frame.buffer_width + x) as usize * 4;
            &frame.premultiplied_rgba[i..i + 4]
        };
        let (x, y) = (frame.buffer_width / 2, frame.buffer_height / 2);
        assert_eq!(pixel(x - 1, y - 1), [33, 67, 101, 255]);
        assert_eq!(pixel(x, y - 1)[3], 0);
        assert_eq!(pixel(x - 1, y)[3], 0);
        assert!(frame.input_regions.is_empty());
    };
    check(&mut top, 480, 40, 120);
    check(&mut bottom, 480, 32, 150);
    let untouched = bottom.snapshot().unwrap();
    let before = top.document_identity();
    assert!(top.set_viewport(640, 40).unwrap());
    check(&mut top, 640, 40, 150);
    assert_eq!(before, top.document_identity());
    assert_eq!(untouched, bottom.snapshot().unwrap());
}

fn update(live: &mut LiveDocument, id: &ElementInstanceId, text: &str, time: &str) -> usize {
    live.apply_provider_batch(ProviderUpdateBatch {
        clocks: &[ClockOutputUpdate {
            identity: id,
            text,
            datetime: &format!("2026-12-25T{time}+00:00"),
            enabled: true,
        }],
        ..Default::default()
    })
    .unwrap()
    .changed_elements
}

#[test]
fn two_panel_examples_repaint_only_the_clock_whose_value_changed() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/single-file");
    for (file, top_height, bottom_height, utc) in [
        ("two-panels.html", 40, 32, false),
        ("meridian-duo.html", 52, 36, true),
    ] {
        let entry = ValidatedManifest::load_html(examples.join(file)).unwrap();
        let mut top = panel(&entry, "bar", 1280);
        let mut bottom = panel(&entry, "status", 1280);
        assert_ne!(top.document_identity(), bottom.document_identity());
        let [fast] = &top.clock_declarations()[..] else {
            panic!("expected the seconds clock in {file}")
        };
        assert_eq!(fast.format.cadence(), ClockCadence::Second);
        assert!(bottom.validate_element_identity(&fast.id).is_err());
        let clocks = bottom.clock_declarations();
        assert_eq!(clocks.len(), usize::from(utc));
        let minute = clocks.first();
        if let Some(slow) = minute {
            assert_eq!(slow.format.cadence(), ClockCadence::Minute);
            assert!(top.validate_element_identity(&slow.id).is_err());
            update(&mut bottom, &slow.id, "10:01", "10:01:00");
        }
        update(&mut top, &fast.id, "10:01:58", "10:01:58");
        let top_request = LiveRenderRequest::new(1280, top_height, 150).unwrap();
        let bottom_request = LiveRenderRequest::new(1280, bottom_height, 150).unwrap();
        let paint_top = |doc: &mut LiveDocument| doc.render_pending_for(top_request, 1, 1).unwrap();
        let paint_bottom =
            |doc: &mut LiveDocument| doc.render_pending_for(bottom_request, 2, 1).unwrap();
        let first = paint_top(&mut top).unwrap();
        let footer = paint_bottom(&mut bottom).unwrap();
        for frame in [&first, &footer] {
            assert!(frame.input_regions.is_empty());
            assert!(frame.interactive_region.is_none());
            let (pixels, _) = frame.premultiplied_rgba.as_chunks::<4>();
            assert!(pixels.iter().any(|p| p[0] > 190));
        }
        let footer_resolves = bottom.measurements().resolve_count;
        assert_eq!(update(&mut top, &fast.id, "10:01:59", "10:01:59"), 2);
        if let Some(slow) = minute {
            assert_eq!(update(&mut bottom, &slow.id, "10:01", "10:01:00"), 0);
        }
        let second = paint_top(&mut top).unwrap();
        assert_ne!(first.premultiplied_rgba, second.premultiplied_rgba);
        assert!(paint_top(&mut top).is_none());
        assert!(paint_bottom(&mut bottom).is_none());
        assert_eq!(bottom.measurements().resolve_count, footer_resolves);

        if let Some(slow) = minute {
            assert_eq!(update(&mut bottom, &slow.id, "10:02", "10:02:00"), 2);
            let next = paint_bottom(&mut bottom).unwrap();
            assert_ne!(footer.premultiplied_rgba, next.premultiplied_rgba);
            assert!(paint_bottom(&mut bottom).is_none());
            assert!(paint_top(&mut top).is_none());
        }
    }
}
