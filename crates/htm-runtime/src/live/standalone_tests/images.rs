//! Pixel probes shared by the CPU tests and the serial Vello tests. A whole-frame
//! error budget alone can miss the disappearance of a small icon.
use super::*;
use std::fs;

type Pixel = [u8; 4];
pub(super) const RED: Pixel = [224, 32, 64, 255];
pub(super) const BLUE: Pixel = [32, 80, 224, 255];
pub(super) const GREEN: Pixel = [32, 192, 96, 255];

pub(super) struct Files(pub(super) PathBuf);

impl Files {
    pub(super) fn new(name: &str, html: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("htmshell-images-{}-{name}", std::process::id()));
        fs::create_dir(&path).unwrap();
        fs::write(path.join("desktop.html"), html).unwrap();
        fs::write(
            path.join("symbol.svg"),
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16">
               <rect width="16" height="16" fill="#20c060"/></svg>"##,
        )
        .unwrap();
        let files = Self(path);
        files.raster(24, RED);
        files
    }

    fn raster(&self, width: u32, color: Pixel) {
        image::RgbaImage::from_fn(width, 12, |x, _| {
            image::Rgba(if x < 4 { [0; 4] } else { color })
        })
        .save(self.0.join("icon.png"))
        .unwrap();
    }

    pub(super) fn load(&self) -> ValidatedManifest {
        ValidatedManifest::load_html(self.0.join("desktop.html")).unwrap()
    }
}

impl Drop for Files {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

pub(super) fn sample(request: LiveRenderRequest, pixels: &[u8], x: u32, y: u32, expected: Pixel) {
    let physical = |v: u32| v * request.scale_numerator / request.scale_denominator;
    let offset = ((physical(y) * request.buffer_width + physical(x)) * 4) as usize;
    let pixel = &pixels[offset..offset + 4];
    assert!(
        pixel.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 1),
        "({x}, {y}) at {}x: {pixel:?} != {expected:?}",
        request.scale_factor()
    );
}

pub(super) fn cpu(
    live: &mut LiveDocument,
    request: LiveRenderRequest,
    owner: u64,
    generation: u64,
) -> Vec<u8> {
    let render =
        |doc: &mut LiveDocument| doc.render_pending_for(request, owner, generation).unwrap();
    let frame = render(live).unwrap();
    assert!(
        render(live).is_none(),
        "idle surface scheduled another frame"
    );
    frame.premultiplied_rgba
}

#[test]
fn standalone_image_boxes_paint_at_integer_and_fractional_scale() {
    image_boxes("cpu-boxes", cpu);
}

pub(crate) fn image_boxes(
    name: &str,
    mut paint: impl FnMut(&mut LiveDocument, LiveRenderRequest, u64, u64) -> Vec<u8>,
) {
    let files = Files::new(
        name,
        r#"<!doctype html><head><style>
        html,body { margin:0 }
        header { display:grid; grid-template-columns:repeat(7,64px); place-items:start }
        img { display:block }
        #css { width:56px; height:auto }
        #fit { width:40px; height:40px; object-fit:contain; object-position:bottom }
        #round { width:40px; height:40px; border-radius:50% }
        #crop { width:40px; height:40px; clip-path:inset(0 12px 0 0) }
        </style></head><body>
        <header id="bar" data-htm-surface="panel">
          <img id="natural" src="icon.png" alt="">
          <img id="html" src="icon.png" width="48" height="24" alt="">
          <img id="css" src="icon.png" width="12" height="12" alt="">
          <img id="fit" src="icon.png" alt="">
          <img id="round" src="icon.png" alt="">
          <img id="crop" src="icon.png" alt="">
          <img id="vector" src="symbol.svg" alt="">
        </header></body>"#,
    );
    let entry = files.load();
    drop(files); // Neither instantiation nor resizing can fall back to disk.
    let mut live = instantiate(&entry, LiveDocumentKind::Panel).unwrap();
    for (column, id, expected) in [
        (0, "#natural", (24., 12.)),
        (1, "#html", (48., 24.)),
        (2, "#css", (56., 28.)),
        (3, "#fit", (40., 40.)),
        (4, "#round", (40., 40.)),
        (5, "#crop", (40., 40.)),
        // A viewBox supplies a ratio, not intrinsic CSS pixels. The replaced
        // element now uses the available 64px track (Blitz #2094).
        (6, "#vector", (64., 64.)),
    ] {
        let slot = live.document.query_selector(id).unwrap().unwrap();
        let bounds = node_bounds(live.document.get_node(slot).unwrap());
        assert_eq!((bounds.x, bounds.y), ((column * 64) as f32, 0.), "{id}");
        assert_eq!((bounds.width, bounds.height), expected, "{id}");
    }
    for scale in [120, 150] {
        let request = LiveRenderRequest::new(480, 40, scale).unwrap();
        let pixels = paint(&mut live, request, 71, 1);
        let check = |column: u32, x, y, color| sample(request, &pixels, 64 * column + x, y, color);
        check(0, 1, 6, [0; 4]); // Transparent strip in the decoded source.
        check(0, 12, 6, RED);
        check(1, 42, 20, RED);
        check(2, 50, 24, RED);
        check(3, 20, 14, [0; 4]); // 2:1 raster, contained at the bottom.
        check(3, 20, 36, RED);
        check(4, 20, 20, RED);
        check(4, 38, 2, [0; 4]);
        check(5, 20, 20, RED);
        check(5, 36, 20, [0; 4]);
        check(6, 8, 8, GREEN);
        check(6, 50, 30, GREEN);
    }
}

#[test]
fn standalone_images_survive_interleaved_clock_hover_and_replacement() {
    clock_and_card("cpu-card", cpu);
}

const DETAILS: &str = r#"<!doctype html><head>
<link rel="stylesheet" href="theme.css">
<style>
  html,body { margin:0 }
  header,aside { display:flex; align-items:center; gap:16px; height:40px; width:480px }
  img { width:32px; height:32px }
  .filtered { filter:brightness(50%) }
  button { width:80px; height:32px; border:0; padding:0 }
  button:hover { background:#ffcc00 }
  time { font:16px sans-serif }
</style></head><body>
<header id="bar" data-htm-surface="panel">
  <img src="icon.png" alt=""><img class="filtered" src="icon.png" alt="">
  <img src="symbol.svg" alt="">
  <button id="open" type="button" data-htm-element="action-button"
          data-htm-action="overlay.toggle" data-htm-target="details">Open</button>
  <time id="local" data-htm-element="clock-text" data-htm-format="%H:%M:%S"></time>
</header>
<aside id="details" data-htm-surface="overlay">
  <img src="icon.png" alt=""><img class="filtered" src="icon.png" alt="">
  <img src="symbol.svg" alt="">
  <button id="close" type="button" data-htm-element="action-button"
          data-htm-action="overlay.close">Close</button>
  <time id="utc" data-htm-element="clock-text" data-htm-format="%H:%M:%S" data-htm-time-zone="UTC"></time>
</aside></body>"#;

/// Feed the two retained documents through the same renderer. The native
/// host tests own mapping; here we model reopening with a fresh target generation.
pub(crate) fn clock_and_card(
    name: &str,
    mut paint: impl FnMut(&mut LiveDocument, LiveRenderRequest, u64, u64) -> Vec<u8>,
) {
    let files = Files::new(name, DETAILS);
    let sheet = files.0.join("theme.css");
    fs::write(&sheet, "button { background:#304050 }").unwrap();
    let original = files.load();
    fs::write(&sheet, "button { background:#405060 }").unwrap();
    let styled = original.prepare_replacement().unwrap();
    files.raster(36, BLUE);
    let replaced = styled.prepare_replacement().unwrap();
    drop(files);

    for (entry, raster, button) in [
        (original, RED, [48, 64, 80, 255]),
        (styled, RED, [64, 80, 96, 255]),
        (replaced, BLUE, [64, 80, 96, 255]),
    ] {
        let mut docs = [
            (72, "bar", LiveDocumentKind::Panel, 40),
            (73, "details", LiveDocumentKind::TransientOverlay, 128),
        ]
        .map(|(owner, id, kind, height)| {
            let doc = LiveDocument::load_surface_snapshot(
                entry.snapshot().clone(),
                entry.surface(id).unwrap(),
                kind,
                480,
                height,
            )
            .unwrap();
            doc.validate_standalone_input().unwrap();
            let clock = doc.clock_declarations().remove(0);
            (owner, height, doc, clock, None::<Vec<u8>>)
        });
        for second in 0..6 {
            let time = format!("10:22:{second:02}");
            let scale = if second >= 4 { 150 } else { 120 };
            for (owner, height, doc, clock, previous) in &mut docs {
                doc.apply_clock_output(&clock.id, &time, &format!("2026-12-25T{time}Z"), true)
                    .unwrap();
                if second == 2 {
                    doc.pointer_move(155., 20.).unwrap();
                } else if second == 3 {
                    assert!(doc.pointer_leave());
                }
                let generation = entry.snapshot().generation().get() * 2
                    + u64::from(*owner == 73 && second >= 3);
                let request = LiveRenderRequest::new(480, *height, scale).unwrap();
                let pixels = paint(doc, request, *owner, generation);
                sample(request, &pixels, 16, 20, raster);
                sample(
                    request,
                    &pixels,
                    64,
                    20,
                    [raster[0] / 2, raster[1] / 2, raster[2] / 2, 255],
                );
                sample(request, &pixels, 112, 20, GREEN);
                sample(
                    request,
                    &pixels,
                    150,
                    20,
                    if second == 2 {
                        [255, 204, 0, 255]
                    } else {
                        button
                    },
                );
                if second == 1 {
                    // The trailing text is the only changing content at this tick.
                    assert!(
                        previous
                            .as_ref()
                            .unwrap()
                            .iter()
                            .zip(&pixels)
                            .enumerate()
                            .any(|(i, (a, b))| (i / 4) % 480 >= 240 && a.abs_diff(*b) > 50)
                    );
                }
                *previous = Some(pixels);
            }
        }
    }
}
