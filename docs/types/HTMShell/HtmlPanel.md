# `HtmlPanel`

**Module:** `HTMShell` | **Kind:** Standalone document | **Declaration:** `data-htm-surface="panel"`

Pass a self-contained `.html` file directly to `htmshell-live`. It declares
one full-width, read-only panel on each eligible output. It does not create
an overlay. For a panel declared by JSON, see [`PanelSurface`](PanelSurface.md).

## Usage

Place one panel element directly inside `body`. Use `header`, `footer`,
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
| `data-htm-edge` | `top` or `bottom` | `top` |
| `data-htm-thickness` | 1 to 512 logical pixels, digits only (no `px`) | `40` |
| `data-htm-reserve-space` | `true` or `false` | `true` |

Reservation asks the compositor to leave the panel's height free. With
`false` windows may extend behind the bar. Both settings are click-through,
even on opaque backgrounds. The panel has no
pointer targets or keyboard focus. CSS dimensions do not resize the native
surface. The same [output and scaling rules](../../guide/surfaces.md#outputs-and-scaling)
apply as for a manifest panel.

## Content

Use a regular UTF-8 file of at most 2 MiB. Avoid symlinks in the path.
Keep all visible content in the panel. Don't nest surfaces or add siblings
other than whitespace and comments. IDs must be nonempty and unique.
Duplicate attributes are invalid.

Use `style` blocks in the head or inline styles. No linked stylesheets,
`@import`, `url()`, `image-set()` or `@font-face`. System font families
and CSS gradients work without external assets. Use a manifest for images,
including SVG.

Static content needs no built-ins. For live text, use
[`clock-text`](../HTMShell.Elements/clock-text.md) on a child `time`
with its own `id` and `data-htm-format`. Zone and enabled settings apply
as usual. Do not use other built-ins, components, scripts, event handlers,
links, buttons, form controls or focusable content. For interactive shells
use [a manifest](ShellManifest.md).

## Validation and editing

Use `--validate-live` alone after the filename to check it without Wayland.
Use `--watch` instead to try live edits. A rejected replacement leaves the
last working generation active across outputs. Restart to change a native
setting or rename the panel. See [the walkthrough](../../guide/single-file.md).
