# `HtmlPanel`

**Module:** `HTMShell` | **Kind:** Standalone document | **Declaration:** `data-htm-surface="panel"`

Pass an `.html` file directly to `htmshell-live`. It declares
one or two full-width panels and an optional [overlay card](HtmlOverlay.md). Each panel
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
`false` windows may extend behind the bar. With either setting, clicks
pass through even opaque backgrounds except over [overlay buttons](HtmlOverlay.md#input).
A panel never takes keyboard focus. CSS dimensions do not resize the native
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
Keep all visible content inside the declared surfaces. Outside them, `body`
can contain only whitespace and comments. Don't nest surfaces. IDs must
be nonempty and unique across the whole file, including clocks in different
surfaces. Duplicate attributes are invalid. The combined limit is 50,000
prepared nodes. Shared document and head nodes count once per surface.

Use inline styles, `style` blocks in the head or [linked stylesheets](#linked-stylesheets).
All three exclude `@import`, `url()`, `image-set()` and `@font-face`.
System font families and CSS gradients work without external assets.
Use a manifest for images, including SVG.

Static content needs no built-ins. For live text, use
[`clock-text`](../HTMShell.Elements/clock-text.md) on a child `time`
with its own `id` and `data-htm-format`. Zone and enabled settings apply
as usual. To open an overlay use an [explicit toggle button](HtmlOverlay.md#routing).
The file can contain up to 64 clocks and 64 action buttons in total.
Do not use other built-ins, components, scripts, event handlers, hyperlinks,
ordinary buttons or form controls. Use a [manifest](ShellManifest.md)
for other actions.

## Linked stylesheets

Put each `link` directly inside `head`, in the order you want the rules
to apply. For example:

```html
<link rel="stylesheet" href="styles/theme.css">
<style>button { border-radius: 12px; }</style>
```

- Use only `rel` and `href`. The single relation must be `stylesheet`
  (ASCII case-insensitive). No other attributes, including `media`,
  `type` or `disabled`, are supported on these links.
- Resolve `href` from the HTML file's directory. Use ASCII letters, digits,
  `.`, `_`, `-` and `~` in names, with `/` between directories. A single
  leading `./` is optional. End the path in `.css` (ASCII case-insensitive).
  No absolute paths, empty segments, internal `.` or `..` segments, spaces,
  percent escapes, URLs, queries, fragments or symlinks.
- Use at most **16 links** per HTML file. Each path can be up to **512 bytes**
  including any leading `./`. Each sheet must be a regular UTF-8 file of
  at most **1 MiB**. Every linked file is required.
- Rules from links and `style` blocks follow document order. When other
  cascade priorities tie, the later rule wins. Repeating a link counts
  twice and applies the rules in both places, but the file is read once
  per candidate. The [shared CSS rules](#shared-css) apply to both forms.

See [link a local stylesheet](../../guide/single-file.md#link-a-local-stylesheet)
for a working example and recovery exercise.

## Shared CSS

Each native surface gets the same `html` and `body` attributes and head styles
in source order, but only its own subtree inside `body`. CSS is computed
independently in each instance:

- Custom properties on `:root` and inherited properties on `body` reach
  every surface. An override inside one surface stays there.
- A shared class can match in every surface. Within each, `body > :only-child`
  matches its root element. Sibling selectors between surfaces cannot match.
  No surface contributes to another's grid, flex or normal flow.
- `100vw` and `100vh` refer to the configured surface's logical width and
  height. For instance, on a 36-pixel panel `50vh` is 18 logical pixels.
  Use CSS dimensions directly; do not multiply by display scale.

The surfaces share a Clock timer, not a frame schedule. A clock change
doesn't repaint a different panel whose contents didn't change.

## Validation and editing

Use `--validate-live` alone after the filename to check it without Wayland.
Missing or invalid links and prohibited CSS resources fail validation.
Ordinary CSS errors can still be ignored by the CSS parser.

Use `--watch` instead for changes to linked or embedded CSS, content and clock declarations.
The host prepares all replacements before switching. An invalid edit in
any surface leaves the last working configuration active on every output.
If you add a valid path to a missing stylesheet during a watch run,
creating the file triggers a retry. Fix an invalid path in the HTML itself.
Each surface presents on its own schedule. Restart to add, remove or rename
a panel or change its output selection, edge, thickness or reservation.
See [the walkthrough](../../guide/single-file.md#add-a-bottom-panel)
and [overlay reload rules](HtmlOverlay.md#lifecycle).
