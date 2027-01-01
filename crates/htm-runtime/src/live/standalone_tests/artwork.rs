//! Fixed-box changes: viewport invalidation or a focus outline could hide
//! missing image damage, so neither changes in the placement-only fixtures.
use super::{images::Files, *};

fn card(entry: &ValidatedManifest) -> LiveDocument {
    LiveDocument::load_surface_snapshot(
        Arc::clone(entry.snapshot()),
        entry.surface("card").unwrap(),
        LiveDocumentKind::TransientOverlay,
        512,
        256,
    )
    .unwrap()
}

fn entry(name: &str, contents: &str, rule: &str) -> ValidatedManifest {
    let html = format!(
        r##"<!doctype html><html><head><style>
    body {{margin:0}} header {{height:40px}}
    #card {{position:relative;width:512px;height:256px;background:#14132a}}
    button {{position:absolute;top:184px;left:376px;width:96px;height:48px;
             border:0;padding:0;outline:none;background:white;color:black}}
    #head {{position:absolute;top:32px;left:24px;width:304px;height:120px;background:#224466}}
    #body {{position:absolute;top:152px;left:48px;width:240px;height:104px;background:#663344}}
    img {{position:absolute;display:block;top:80px;left:48px;width:96px;height:64px;
         object-fit:none;object-position:0% 50%}}
    #right {{left:208px}}
    {rule}
    </style></head><body>
    <header id="panel" data-htm-surface="panel"><button type="button" id="open"
    data-htm-element="action-button" data-htm-action="overlay.toggle" data-htm-target="card">Open</button></header>
    <aside id="card" data-htm-surface="overlay" data-htm-keyboard-interactivity="on-demand">
    <button type="button" id="close" data-htm-element="action-button" data-htm-action="overlay.close">Close</button>
    {contents}</aside></body></html>"##
    );
    let files = Files::new(name, &html);
    std::fs::write(
        files.0.join("symbol.svg"),
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32">
        <rect width="32" height="32" fill="#203060"/>
        <rect y="12" width="32" height="8" fill="#ffa040"/></svg>"##,
    )
    .unwrap();
    image::RgbaImage::from_fn(32, 32, |x, y| {
        image::Rgba(match (x, y) {
            (8..16, 8..16) => [255, 255, 255, 255],
            (4..28, 4..28) => [0, 0, 0, 255],
            _ => [0; 4],
        })
    })
    .save(files.0.join("eye.png"))
    .unwrap();
    files.load()
}

pub(crate) fn eyes(name: &str) -> LiveDocument {
    card(&entry(
        name,
        r#"<div id="body"></div><div id="head"></div>
        <img id="left" src="eye.png" alt=""><img id="right" src="eye.png" alt="">"#,
        "#close:focus-visible ~ #left {object-position:calc(100% - 8px) 50%}",
    ))
}

pub(crate) fn verify_eyes(req: LiveRenderRequest, before: &[u8], after: &[u8], shifted: bool) {
    let px = |v: u32| v * req.scale_numerator / req.scale_denominator;
    let at = |x, y| {
        let offset = 4 * (px(y) * req.buffer_width + px(x)) as usize;
        &after[offset..offset + 4]
    };
    let (left, old) = if shifted { (104, 48) } else { (48, 104) };
    for x in [left, 208] {
        assert_eq!(at(x + 12, 108), [255; 4]); // highlight
        assert_eq!(at(x + 20, 116), [0, 0, 0, 255]); // pupil
    }
    for (x, y) in [(old + 12, 108), (old + 20, 116), (32, 40)] {
        assert_eq!(at(x, y), [34, 68, 102, 255]);
    }
    assert_eq!(at(60, 180), [102, 51, 68, 255]);
    for (i, (a, b)) in before
        .as_chunks::<4>()
        .0
        .iter()
        .zip(after.as_chunks::<4>().0)
        .enumerate()
    {
        if a != b {
            let (x, y) = (i as u32 % req.buffer_width, i as u32 / req.buffer_width);
            assert!(
                (px(48)..px(144)).contains(&x) && (px(80)..px(144)).contains(&y),
                "changed outside first eye at ({x},{y})"
            );
        }
    }
}

fn decoded(doc: &LiveDocument, selector: &str) -> *const [u8] {
    let id = doc.document.query_selector(selector).unwrap().unwrap();
    doc.document
        .get_node(id)
        .unwrap()
        .element_data()
        .unwrap()
        .raster_image_data()
        .unwrap()
        .data
        .as_ref()
}

#[test]
fn shared_decode_has_independent_reversible_placement() {
    for scale in [120, 150, 180, 240] {
        let req = LiveRenderRequest::new(512, 256, scale).unwrap();
        let mut live = eyes("cpu-eyes");
        let source = decoded(&live, "#left");
        let start = images::cpu(&mut live, req, 1, 1);
        let mut previous = start.clone();
        for shifted in [true, false, true, false] {
            let mut reference = eyes("fresh-eyes");
            if shifted {
                assert!(live.keyboard_traverse(false).unwrap());
                assert!(reference.keyboard_traverse(false).unwrap());
            } else {
                assert!(live.keyboard_blur());
            }
            let update = live.render_pending_for(req, 1, 1).unwrap().unwrap();
            let damage = update.damage_estimate;
            assert!(
                damage.x <= 48.
                    && damage.x + damage.width >= 136.
                    && damage.x + damage.width < 208.,
                "{damage:?}"
            );
            let pixels = update.premultiplied_rgba;
            verify_eyes(req, &previous, &pixels, shifted);
            assert!(pixels == reference.render_for(req).unwrap().premultiplied_rgba);
            assert_eq!(pixels == start, !shifted);
            assert!(live.render_pending_for(req, 1, 1).unwrap().is_none());
            for id in ["#left", "#right"] {
                assert!(std::ptr::eq(source, decoded(&live, id)));
            }
            previous = pixels;
        }
    }
}

#[test]
fn fixed_image_changes_cover_all_updated_pixels() {
    for file in ["icon.png", "symbol.svg"] {
        for (initial, change) in [
            ("object-fit:contain", "object-fit:cover"),
            ("object-fit:cover", "object-position:75% 75%"),
            ("object-fit:cover", "object-position:calc(50% - 8px) 4px"),
            ("object-fit:cover", "border-radius:50%"),
            (
                "box-sizing:border-box;object-fit:contain",
                "padding-left:16px",
            ),
        ] {
            let manifest = entry(
                "fixed-fit",
                &format!(r#"<img src="{file}" alt="">"#),
                &format!("img {{{initial}}} #close:focus-visible + img {{{change}}}"),
            );
            for scale in [120, 150] {
                let mut live = card(&manifest);
                let req = LiveRenderRequest::new(512, 256, scale).unwrap();
                let start = images::cpu(&mut live, req, 1, 1);
                let mut prev = start.clone();
                for focused in [true, false] {
                    let mut fresh = card(&manifest);
                    if focused {
                        assert!(live.keyboard_traverse(false).unwrap());
                        assert!(fresh.keyboard_traverse(false).unwrap());
                    } else {
                        assert!(live.keyboard_blur());
                    }
                    let frame = live.render_pending_for(req, 1, 1).unwrap().unwrap();
                    let d = frame.damage_estimate;
                    let now = frame.premultiplied_rgba;
                    assert!(now != prev, "{file}: {change}");
                    assert!(now == fresh.render_for(req).unwrap().premultiplied_rgba);
                    assert_eq!(now == start, !focused);
                    assert!(d.width < 200. && d.height < 128., "{d:?}");
                    for (i, (a, b)) in prev
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .zip(now.as_chunks::<4>().0)
                        .enumerate()
                    {
                        if a == b {
                            continue;
                        }
                        let x = (i as u32 % req.buffer_width) as f32 / req.scale_factor() as f32;
                        let y = (i as u32 / req.buffer_width) as f32 / req.scale_factor() as f32;
                        assert!(
                            x >= d.x.floor()
                                && x < (d.x + d.width).ceil()
                                && y >= d.y.floor()
                                && y < (d.y + d.height).ceil(),
                            "{file} {change}: ({x},{y}) outside {d:?}"
                        );
                    }
                    assert!(live.render_pending_for(req, 1, 1).unwrap().is_none());
                    prev = now;
                }
            }
        }
    }
}

#[test]
fn natural_ratio_and_rounded_crop_survive_replacement() {
    let files = Files::new(
        "loaded-ratio",
        r##"<!doctype html><style>
        body {margin:0}
        header {display:flex; align-items:start}
        img {width:120px;height:auto}
        #fallback {aspect-ratio:auto 1/1}
        #square {aspect-ratio:1/1;object-fit:cover;border-radius:50%}
        </style><header id="bar" data-htm-surface="panel">
        <img src="symbol.svg" alt="">
        <img id="fallback" src="symbol.svg" alt="">
        <img id="square" src="symbol.svg" alt=""></header>"##,
    );
    let save = |height: u32| {
        std::fs::write(files.0.join("symbol.svg"),format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="400" height="{height}" viewBox="0 0 400 {height}"><rect width="400" height="{height}" fill="#20c060"/></svg>"##
    )).unwrap()
    };
    save(200);
    let wide = files.load();
    save(400);
    let square = wide.prepare_replacement().unwrap();
    drop(files);
    for (document, height) in [(&wide, 60.), (&square, 120.), (&wide, 60.)] {
        let mut live = LiveDocument::load_surface_snapshot(
            Arc::clone(document.snapshot()),
            document.surface("bar").unwrap(),
            LiveDocumentKind::Panel,
            400,
            140,
        )
        .unwrap();
        let bounds = |selector: &str| {
            let slot = live.document.query_selector(selector).unwrap().unwrap();
            let b = node_bounds(live.document.get_node(slot).unwrap());
            (b.width, b.height)
        };
        assert_eq!(bounds("img"), (120., height));
        assert_eq!(bounds("#fallback"), (120., height));
        assert_eq!(bounds("#square"), (120., 120.));
        for scale in [120, 150] {
            let req = LiveRenderRequest::new(400, 140, scale).unwrap();
            let rgba = images::cpu(&mut live, req, 1, 1);
            for (x, y, expected) in [
                (244, 4, [0; 4]),
                (300, 60, images::GREEN),
                (236, 4, images::GREEN),
            ] {
                let i = 4 * ((y * scale / 120) * req.buffer_width + x * scale / 120) as usize;
                assert_eq!(rgba[i..i + 4], expected);
            }
        }
    }
}

#[test]
fn sampling_updates_but_equal_placement_stays_idle() {
    for sampling in [false, true] {
        let change = if sampling {
            "image-rendering:pixelated"
        } else {
            "object-position:left center"
        };
        let mut live = card(&entry(
            "sampling",
            r#"<img src="icon.png" alt="">"#,
            &format!("img {{object-fit:fill}} #close:focus-visible + img {{{change}}}"),
        ));
        let req = LiveRenderRequest::new(512, 256, 150).unwrap();
        let initial = images::cpu(&mut live, req, 1, 1);
        assert!(live.keyboard_traverse(false).unwrap());
        if sampling {
            assert!(images::cpu(&mut live, req, 1, 1) != initial);
        } else {
            assert!(live.render_pending_for(req, 1, 1).unwrap().is_none());
        }
    }
}
