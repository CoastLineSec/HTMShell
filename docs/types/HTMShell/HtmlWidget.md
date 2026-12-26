# `HtmlWidget`

**Module:** `HTMShell` | **Kind:** Standalone document | **Declaration:** `template data-htm-component`

An inline widget is a reusable, passive component in one HTML file.
It has no native surface or input region of its own. Place its definition
directly inside `head` and its uses inside [panels](HtmlPanel.md),
[cards](HtmlOverlay.md) or other widget definitions. See
[the walkthrough](../../guide/widgets.md) for runnable examples.

## Definition

```html
<template data-htm-component="status-chip">
  <htm-input name="label" default="Ready"></htm-input>
  <style>
    .chip { display: flex; gap: 8px; color: var(--accent, white); }
  </style>
  <div class="chip">
    <slot name="icon"></slot>
    <span data-htm-element="state-text" data-htm-bind="input.label"></span>
    <slot>Offline</slot>
  </div>
</template>
```

Use a unique [component name](../HTMShell.Component/README.md#component-name)
such as `status-chip`. Names require a hyphen. Do not nest definitions.
Inside the template, put input declarations first, then scoped `style`
blocks, then the markup. Inputs and styles are optional. Use explicit
closing tags on `template`, `htm-input`, `htm-use` and `slot`.

## Use

```html
<div style="--accent: #92efda">
  <htm-use component="status-chip" input-label="Clock">
    <span slot="icon">+</span>
    <time id="now" data-htm-element="clock-text" data-htm-format="%H:%M"></time>
  </htm-use>
</div>
```

Use the local name for an inline template or `alias.name` for a widget
from an [imported library](HtmlLibrary.md). A use accepts
`component`, declared `input-*` attributes and, as a direct child of
another use, `slot`. It is not a style target. Neither a use nor a slot
adds a layout box. A definition can use another widget, but cycles are
invalid. Inline widgets need no imports. Registration scripts are not supported.

Each use has separate inputs, content and layout. The immutable definition
is shared. An unused definition is validated but does not create a live
instance, provider demand or frames.

## Literal inputs

An empty `htm-input` takes a [name](../HTMShell.Component/Input.md#name),
an optional `type`, and exactly one of bare `required` or a `default`
attribute. For example:

```html
<htm-input name="count" type="number" required></htm-input>
<htm-input name="online" type="boolean" default="false"></htm-input>
```

Use `input-count="2"` to pass a number. Omit `input-online` to use its
default. Defaults and assignments use the same HTML literal spelling:

| Type | Example | Rule |
| --- | --- | --- |
| `string` (default type) | `"Local"` | HTML-decoded text, at most 4,096 UTF-8 bytes |
| `number` | `"3.5"` | Finite decimal, no units |
| `boolean` | `"true"` | Exactly `true` or `false` |
| `token` | `"ready"` | One existing state token |
| `color` | `"#c7f9ff"` | A context-free CSS color |
| `length` | `"18px"` | Finite pixels or unitless zero |

Read `input.name` with [literal consumers](../HTMShell.Component/Input.md#local-visibility).
Use `state-text` for any literal, `state-token` for a token or Boolean, and
`state-value` for a raw number. Give each consumer its own element, with
no slots or child elements inside it. There is no placeholder substitution,
literal forwarding, CSS binding or implicit access to another instance.

## Slots and ownership

- Each `slot` declares its insertion point. Use one unnamed slot for
  unqualified content and a unique `name` for each named slot.
- For the default slot, write `<slot></slot>` and omit `slot` on its
  content. Both `name="default"` and `slot="default"` are invalid.
- A direct child with `slot="icon"` goes to `<slot name="icon">`.
  Unknown names and content with no matching slot are errors.
- With no assigned content, an optional slot renders its children as
  fallback, or nothing if empty. Comments and whitespace-only text at
  the use site do not replace fallback or satisfy a required slot.
- Use `<slot name="title" data-htm-required></slot>` to require
  caller content. Do not put fallback inside a required slot, or nest
  slots inside fallback.
- Assigned content keeps the caller's styling, resources and input
  scope. Fallback belongs to the definition. A surface can supply a
  [clock](../HTMShell.Elements/clock-text.md) with its own unique ID.
  Do not declare clocks, IDs or native controls inside a definition.
  Keep buttons outside widgets, including their assigned content.
  Do not put a widget in a button label.

## Styling and images

Document rules match document-owned nodes, including content the
document supplies to slots. A template stylesheet matches its own markup
and fallback, not assigned content or the internals of another widget.
These boundaries apply even without a template stylesheet. Adding or
removing the first one does not change which nodes a document rule owns.

Inherited typography, colors and CSS custom properties follow the
rendered tree. Set variables on an ordinary ancestor such as a `div`.
`:root` identifies the document root. There is no `:host` or `::slotted()`.
Put shared stylesheet links in the document head, not in a template.

Use `<img src="assets/icon.svg" width="24" height="24" alt="">` in
markup or fallback. The [local image rules](HtmlPanel.md#local-images)
apply even to unused definitions. Paths start at the HTML directory.
Matching uses share the image source, not the image box. Do not use
inline SVG, CSS URLs or a package's `resource:` references here.

## Limits and editing

Each `htm-use` accepts up to 64 inputs. The supplied values together
must fit in 16 KiB of UTF-8 text after HTML decoding.

The file may define up to 256 widgets. Each definition allows 64 inputs,
32 slots, 16 scoped stylesheets, 32 distinct local images and 10,000
source nodes. Nest widgets up to 32 levels deep with up to 4,096 instances
per prepared document. The file can contain 64 scoped stylesheets of up
to 1 MiB each and 4,096 widget-image pairs. Using one image in two
definitions counts as two pairs, even though the file is read only once.
The [shared entry limits](HtmlPanel.md#content) still apply, including
50,000 expanded nodes across all surfaces.

Use `--validate-live` before launching and `--watch` to edit a running
copy. A valid edit replaces affected widgets as part of the whole
configuration. A missing required value, invalid declaration, cycle or
missing image rejects the edit on every screen. Fix the problem and
save again. [Native configuration changes](HtmlPanel.md#validation-and-editing)
can still require a restart.

To share a widget, export it as a [manifest component](../HTMShell.Component/README.md)
and [import its library](HtmlLibrary.md) in each desktop. The library manifest
owns input, slot, stylesheet and image declarations; do not put this
standalone declaration syntax in packaged templates. Reference inputs
and interactive components require a manifest on the consuming side too.
