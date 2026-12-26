# `HtmlPanel`

**Module:** `HTMShell` | **Kind:** Standalone document | **Declaration:** `data-htm-surface="panel"`

Pass a self-contained `.html` file directly to `htmshell-live`. It declares
one or two full-width, read-only panels without an overlay. Each panel
can appear on all eligible outputs or just one named output.
For a panel declared by JSON, see [`PanelSurface`](PanelSurface.md).

## Usage

Place each panel element directly inside `body`. Use `header`, `footer`,
`div`, `section`, `main`, `aside`, `nav` or `article`. This example
requests a bottom bar that lets other windows extend behind it:

```html
<header id="bar" data-htm-surface="panel"
        data-htm-edge="bottom" data-htm-thickness="48"
        data-htm-reserve-space="false">
  <time id="local-time" data-htm-element="clock-text" data-htm-format="%H:%M"></time>
</header>
```

## Members

| Attribute | Values | Default |
| --- | --- | --- |
| `id` | 1 to 64 lowercase ASCII letters, digits or hyphens; no leading or trailing hyphen | Required |
| `data-htm-surface` | `panel` | Required |
| `data-htm-output` | One exact Wayland output name, for example `DP-4` | All eligible outputs |
| `data-htm-edge` | `top` or `bottom` | `top` |
| `data-htm-thickness` | 1 to 512 logical pixels, digits only (no `px`) | `40` |
| `data-htm-reserve-space` | `true` or `false` | `true` |

Native placement follows the attributes, not the declaration order. Reordering
the roots does not exchange their settings. See [Two panels](../../../examples/single-file/two-panels.html).

Reservation asks the compositor to leave the panel's height free. With
`false` windows may extend behind the bar. Both settings are click-through,
even on opaque backgrounds. The panel has no
pointer targets or keyboard focus. CSS dimensions do not resize the native
surface. The same [scaling rules](../../guide/surfaces.md#outputs-and-scaling)
apply as for a manifest panel.

## Output selection

Omit `data-htm-output` to use all eligible outputs. When present, its value
is a case-sensitive name of 1 to 255 UTF-8 bytes, without control characters
or leading or trailing whitespace. A name is not a monitor model, a display
index or a generated diagnostic label. Even `all` and `*` are literal names,
not shortcuts. A connector name can change when you move a cable or dock.

The file may place at most one panel on each edge of a given output, even
with space reservation disabled. Validation checks this without a monitor:

| Two panels on the same edge | Result |
| --- | --- |
| Neither specifies an output | Conflict |
| Only one specifies an output | Conflict |
| Both specify `DP-4` | Conflict, even with `DP-4` disconnected |
| One specifies `DP-4`, the other `HDMI-A-1` | Valid |

An inactive panel still has to pass validation. It has no native surface,
space reservation or live Clock demand. See [how displays are matched](../../guide/surfaces.md#outputs-and-scaling)
and [choose one display](../../guide/single-file.md#choose-one-display).

## Content

Use a regular UTF-8 file of at most 2 MiB. Avoid symlinks in the path.
Keep all visible content inside the declared panels. Outside them, `body`
can contain only whitespace and comments. Don't nest surfaces. IDs must
be nonempty and unique across the whole file, including clocks in different
panels. Duplicate attributes are invalid. The combined limit is 50,000
prepared nodes. Shared document and head nodes count once per panel.

Use `style` blocks in the head or inline styles. No linked stylesheets,
`@import`, `url()`, `image-set()` or `@font-face`. System font families
and CSS gradients work without external assets. Use a manifest for images,
including SVG.

Static content needs no built-ins. For live text, use
[`clock-text`](../HTMShell.Elements/clock-text.md) on a child `time`
with its own `id` and `data-htm-format`. Zone and enabled settings apply
as usual. The 64-clock limit applies to the file, not separately to each
panel. Do not use other built-ins, components, scripts, event handlers,
links, buttons, form controls or focusable content. For interactive shells
use [a manifest](ShellManifest.md).

## Shared CSS

Each native panel gets the same `html` and `body` attributes and head styles
in source order, but only its own subtree inside `body`. CSS is computed
independently in each instance:

- Custom properties on `:root` and inherited properties on `body` reach
  both panels. An override inside one panel stays there.
- A shared class matches in both panels. Within each panel, `body > :only-child`
  matches its root element. Sibling selectors between panels cannot match.
  Neither panel contributes to the other's grid, flex or normal flow.
- `100vw` and `100vh` refer to the configured panel's logical width and
  height. For instance, on a 36-pixel panel `50vh` is 18 logical pixels.
  Use CSS dimensions directly; do not multiply by display scale.

The panels share a Clock timer, not a frame schedule. A clock change
doesn't repaint a different panel whose contents didn't change.

## Validation and editing

Use `--validate-live` alone after the filename to check it without Wayland.
Use `--watch` instead for changes to CSS, content and clock declarations.
The host prepares all replacements before switching. An invalid edit in
either panel leaves the last working configuration active on every output.
Each surface presents on its own schedule. Restart to add, remove or rename
a panel or change its output selection, edge, thickness or reservation.
See [the walkthrough](../../guide/single-file.md#add-a-bottom-panel).
