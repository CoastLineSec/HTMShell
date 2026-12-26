# Create a panel and overlay package

For a clock and a simple [Details card](single-file.md#open-a-details-card),
one HTML file is enough. This walkthrough adds local images, a counter
and a separate overlay document.

The tracked [`examples/static-panel`](../../examples/static-panel/shell.json) package provides a panel, an overlay, CSS, and local PNG and SVG assets.

To build a smaller version from scratch, place the four snippets below in
`shell.json`, `panel.html`, `overlay.html` and `style.css` in the same folder.
Copy [the PNG](../../examples/static-panel/assets/htmshell-icon.png) to
`assets/htmshell-icon.png`. The two SVGs in the full example are optional
for this walkthrough. Keep the [required element IDs](surfaces.md#required-live-markup):
the live host uses them when opening the panel and overlay.

## Project files

```text
examples/static-panel/
├── shell.json
├── panel.html
├── overlay.html
├── style.css
└── assets/
    ├── overlay.svg
    ├── htmshell-icon.png
    └── shell.svg
```

## Manifest

This example puts the panel at the top and starts with the overlay closed.
To [place the panel at the bottom](surfaces.md#panels), change only
`"edge": "top"` to `"edge": "bottom"` before starting the shell.

```json
{
  "version": 1,
  "id": "static-panel-demo",
  "surfaces": [
    {
      "id": "panel",
      "kind": "panel",
      "document": "panel.html",
      "outputs": "all",
      "edge": "top",
      "thickness": 62,
      "reserveSpace": true
    },
    {
      "id": "overlay",
      "kind": "overlay",
      "document": "overlay.html",
      "outputs": "all",
      "initiallyOpen": false
    }
  ]
}
```

## Panel HTML

The panel binds its output label and opens its output-local overlay:

```html
<!doctype html>
<html lang="en">
  <head>
    <link rel="stylesheet" href="style.css">
  </head>
  <body>
    <main id="panel-root" class="panel">
      <img src="assets/htmshell-icon.png" alt="" width="18" height="18">
      <span id="output-label"
            data-htm-element="state-text"
            data-htm-bind="output.label"></span>
      <button id="overlay-toggle"
              data-htm-element="action-button"
              data-htm-action="overlay.toggle">
        Open overlay
      </button>
    </main>
  </body>
</html>
```

## Overlay HTML

Root SVG images and inline SVG must be self-contained. Geometry and local
fragment references are supported; SVG `image`, `feImage`, scripts, foreign
objects, external references, DTDs, and compressed SVG are rejected. This rule
also applies when SVG is stored under a non-SVG filename. It prevents the SVG
decoder from opening files outside the root resource provider. Use ordinary
HTML image nodes for separate raster resources.

The overlay shows its state and a counter. Each click on Update increments
the counter on this output only. Close hides the overlay.

```html
<!doctype html>
<html lang="en">
  <head>
    <link rel="stylesheet" href="style.css">
  </head>
  <body>
    <main id="overlay-root">
      <section id="overlay-card" class="overlay-card">
        <span id="overlay-status"
              data-htm-element="state-text"
              data-htm-bind="overlay.status"></span>
        <span id="overlay-count"
              data-htm-element="state-text"
              data-htm-bind="overlay.activation_count"></span>
        <button id="overlay-action"
                data-htm-element="action-button"
                data-htm-action="overlay.activate">
          Update
        </button>
        <button id="overlay-close"
                data-htm-element="action-button"
                data-htm-action="overlay.close">
          Close
        </button>
      </section>
    </main>
  </body>
</html>
```

## CSS

CSS owns the internal layout and appearance:

```css
html, body {
  width: 100%;
  height: 100%;
  margin: 0;
  background: transparent;
}

.panel {
  display: flex;
  height: 100%;
  align-items: center;
  gap: 12px;
  background: #111827;
  color: white;
}

#overlay-root {
  display: flex;
  width: 100%;
  height: 100%;
  align-items: center;
  justify-content: center;
}

.overlay-card {
  padding: 24px;
  border-radius: 20px;
  background: rgba(17, 24, 39, 0.94);
  color: white;
}
```

## Run

To check your files without opening windows, append
[`--validate-live`](running-from-source.md#validate-a-manifest) to the command
below. Remove the flag to launch the shell.

From the repository root, run the full example or substitute the path to
your own `shell.json`:

```sh
cargo run -p htmshell-live --release --locked -- \
  manifest examples/static-panel/shell.json
```

Each eligible output receives an independent panel and overlay document. The panel reserves its configured height. Clicking its button opens only the overlay on that output.

Next, [center a clock and position your overlay card](layout.md) or
[edit a running shell and recover from a rejected edit](reload-a-shell.md).

See [local packages](packages.md), [`ShellManifest`](../types/HTMShell/ShellManifest.md), [`PanelSurface`](../types/HTMShell/PanelSurface.md), [`OverlaySurface`](../types/HTMShell/OverlaySurface.md), [`state-text`](../types/HTMShell.Elements/state-text.md), and [`action-button`](../types/HTMShell.Elements/action-button.md).
