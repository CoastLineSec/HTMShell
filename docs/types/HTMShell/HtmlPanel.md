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
pass through even opaque backgrounds except over eligible [overlay buttons](HtmlOverlay.md#input),
[mute buttons](../../guide/audio-actions.md) and [power profile buttons](../../guide/power-actions.md).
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
Use [local images](#local-images) in HTML, not CSS URLs.

Static content needs no built-ins. For live battery, power profile or
audio readings use [`state-text`, `state-value` or `state-token`](HtmlReading.md).
For a custom clock use
[`clock-text`](../HTMShell.Elements/clock-text.md) on a child `time`
with its own `id` and `data-htm-format`. Zone and enabled settings apply
as usual. To open an overlay use an [explicit toggle button](HtmlOverlay.md#routing).
To mute a default audio device, use an [audio button](../HTMShell.Actions/PipeWireAudio.md#mute-actions).
To request a power profile, use a [profile button](../HTMShell.Actions/PowerProfile.md).
Neither service needs an overlay or a separate availability binding.
The file can contain up to 64 clocks and 64 action buttons in total,
counting expanded widgets and disabled controls before display replication.
[Inline](HtmlWidget.md) and [imported](HtmlLibrary.md) widgets can display
literal inputs, [images](HtmlWidget.md#image-inputs) and
[live readings](HtmlWidget.md#live-reading-inputs) chosen by the panel.
Declare the latter with `htm-state` before the panel's visible content.
Slots also accept panel-owned clocks and readings. Give a widget a
[toggle, mute or profile action](HtmlWidget.md#action-inputs) with `htm-action` before
the panel's visible content. Other built-ins at the root, scripts, event handlers,
hyperlinks, ordinary buttons and
form controls are not supported. Use a [manifest](ShellManifest.md) for
other actions.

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
- Use at most **16 stylesheet links** per HTML file. Each path can be up to **512 bytes**
  including any leading `./`. Each sheet must be a regular UTF-8 file of
  at most **1 MiB**. Every linked file is required.
- Rules from links and `style` blocks follow document order. When other
  cascade priorities tie, the later rule wins. Repeating a link counts
  twice and applies the rules in both places, but the file is read once
  per candidate. The [shared CSS rules](#shared-css) apply to both forms.

See [link a local stylesheet](../../guide/single-file.md#link-a-local-stylesheet)
for a working example and recovery exercise.

## Local images

Use `img` inside a panel or [overlay](HtmlOverlay.md):

```html
<img src="logo.png" alt="Logo">
<img src="assets/icon.svg" width="24" height="24" alt="">
<img class="avatar" src="images/profile.webp" alt="Profile">
```

Use one required `src`. Include `alt` for meaningful content and `alt=""`
for decoration. Missing images reject the configuration rather than showing
alternative text. Do not use `srcset`, `sizes`, `usemap`, `ismap`, `loading`,
`decoding`, `fetchpriority`, `referrerpolicy`, `crossorigin` or `longdesc`.
Inline SVG, embedded data, remote images and icon theme names are not image
sources.

- Use a regular file relative to the HTML file's directory, following the
  [same path rules](#linked-stylesheets) as a stylesheet except for the
  extension. Image paths allow up to 512 bytes and 32 path components.
- Use `.png`, `.jpg`, `.jpeg`, `.webp` or `.svg`, ignoring case. Only
  static PNG, JPEG, static WebP and [simple SVG geometry](../HTMShell.Component/Resource.md#simple-svg-profile)
  are supported. Use SVG presentation attributes and a positive `viewBox`,
  not CSS, text, gradients or external references.
- Each HTML entry allows up to 256 distinct image paths and 16,384 `img`
  elements. A raster file can be at most 8 MiB and an SVG at most 2 MiB.
  Both have a maximum natural width and height of 4,096 pixels. Allow
  up to 256 MiB in total for decoded rasters and, separately, up to
  256 MiB for all files read together, including HTML and CSS.
  The [raster decoding and SVG complexity limits](../HTMShell.Component/Resource.md#limits)
  apply without requiring a resource catalog.

These limits also cover files named by `htm-resource`, which does not
itself create an `img`. Each distinct path is read once per configuration.
Displays share the decoded image, and a reload can reuse it when its
bytes haven't changed.
Each use has its own layout, and each surface receives only the images
it references. Use
[ordinary root paths](../../guide/packages.md#ordinary-root-files) in a manifest
document and [declared resources](../HTMShell.Component/Resource.md) inside
a packaged component instead.

### Image layout

Give an icon CSS dimensions in logical pixels, for example
`width: 40px; height: 40px`. HTML size attributes take nonnegative whole
numbers without `px`. CSS takes precedence. In ordinary block flow a
block-level image can stretch to the container width even with HTML size
attributes. Set both axes in CSS for a fixed box.

For a 400 × 200 image with `width: 160px; height: auto`:

| CSS aspect-ratio | Resulting content size |
| --- | --- |
| `auto` | 160 × 80 |
| `1 / 1` | 160 × 160 |
| `auto 1 / 1` | 160 × 80: the square is a fallback when there is no natural ratio |

Raster pixels supply natural dimensions. A simple SVG with just a
`viewBox` supplies proportions, not a fixed pair of CSS lengths. Give the
SVG root a positive width and height as well as its viewBox for a
predictable natural size. Automatic dimensions remain subject to the
container's sizing rules and min/max constraints.

**Place artwork inside the content box.** Use `object-fit: contain` to see
everything or `cover` to fill and crop. `none` uses the natural size when
available; `scale-down` avoids enlarging small art. With a ratio but no
natural lengths, SVG uses contain sizing for those last two modes.
`fill` sizes the object to the box. Inside the SVG viewport, the default
`preserveAspectRatio="xMidYMid meet"` can still leave margins; choose
`preserveAspectRatio="none"` on the SVG only for intentional stretching.

`object-position: 75% 50%` offsets the artwork by 75% of the unused
horizontal space (negative when cropped) and centers vertically. Keywords
and lengths also work. Each placement is independent, even for a shared
file. Don't multiply CSS distances by the output scale. At fractional
scales a boundary can fall between physical pixels. Try
`image-rendering: pixelated` for pixel art; noninteger enlargement does
not guarantee an exact source palette.

Transparent pixels show the surface behind them. Use `border-radius: 50%`
on a square raster or external SVG image for a circle, or
`clip-path: inset(4px)` to trim the painted edges.

See the
[working examples and replacement exercise](../../guide/single-file.md#show-a-local-image).

## Shared CSS

Each native surface gets the same `html` and `body` attributes and head styles
in source order, but only its own subtree inside `body`. CSS is computed
independently in each instance:

- Custom properties on `:root` and inherited properties on `body` reach
  every surface. An override inside one surface stays there.
- A shared class can match in every surface, but document selectors
  do not reach into [widget internals](HtmlWidget.md#styling-and-images).
  Within each, `body > :only-child`
  matches its root element. Sibling selectors between surfaces cannot match.
  No surface contributes to another's grid, flex or normal flow.
- `100vw` and `100vh` refer to the configured surface's logical width and
  height. For instance, on a 36-pixel panel `50vh` is 18 logical pixels.
  Use CSS dimensions directly; do not multiply by display scale.

The surfaces share a Clock timer and [service connections](../../guide/native-state.md),
not a frame schedule. A clock or volume change doesn't repaint a different
panel whose contents didn't change.

## Validation and editing

Use `--validate-live` alone after the filename to check it without Wayland.
Missing or invalid images, invalid stylesheet or library links and prohibited CSS
resources fail validation. Each distinct standalone image appears as `image=path`.
Each [direct library import](HtmlLibrary.md) appears as `library=alias package=id`.
Ordinary CSS errors can still be ignored by the CSS parser.

Use `--watch` instead for changes to widgets, library files, linked or embedded CSS,
images, content, reading keys, formats and clock declarations.
The host prepares all replacements before switching. An invalid edit in
any surface leaves the last working configuration active on every output.
If you add a valid path to a missing stylesheet or image during a watch
run, creating the file triggers a retry. Replacing a damaged image at its
original path also triggers a retry. Fix an invalid path in the HTML itself.
Each surface presents on its own schedule. Restart to add, remove or rename
a panel or change its output selection, edge, thickness or reservation.
Changing a button's operation or authorized device role also requires a
restart. A system default device change doesn't.
See [the walkthrough](../../guide/single-file.md#add-a-bottom-panel)
and [overlay reload rules](HtmlOverlay.md#lifecycle).
