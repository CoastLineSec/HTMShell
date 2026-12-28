# `HtmlWidget`

**Module:** `HTMShell` | **Kind:** Standalone document | **Declaration:** `template data-htm-component`

An inline widget is a reusable component in one HTML file.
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

## Image inputs

If the caller supplies the entire `img`, use a [slot](#slots-and-ownership).
To let the widget create its own `img` with artwork chosen by the caller,
declare a **required** image input:

```html
<template data-htm-component="panel-icon">
  <htm-input name="icon" type="resource-reference" resource-types="raster svg" required></htm-input>
  <img src="input:icon" width="24" height="24" alt="">
</template>
```

In the panel or card:

```html
<htm-resource name="star" src="assets/star.svg"></htm-resource>
<htm-use component="panel-icon" input-icon="resource:star"></htm-use>
```

- Put empty `htm-resource` declarations directly inside the surface, before
  its content. Use explicit closing tags. Whitespace and comments between
  declarations are fine. They create no boxes or elements for selectors.
- Only `name` and `src` are allowed. Both are required. Use a unique
  [resource name](../HTMShell.Component/Resource.md#declaration) per surface
  and a [local image path](HtmlPanel.md#local-images) relative to the HTML file.
  The file extension determines the expected kind. The file must be valid
  even when unused. No input, rendered image or frame is created just by
  declaring it.
- On a `resource-reference` input, list `raster`, `svg` or both in
  `resource-types`, separated by spaces. Do not repeat a kind. The order
  doesn't matter. Write `required` and supply the input on every use.
  There are no defaults. Omit `resource-types` on literal inputs.
- A surface passes `resource:name` only to an image input. A widget cannot
  look up a surface name or read the path. An image inside the receiving
  definition or its slot fallback uses `src="input:icon"`. No CSS URLs,
  ordinary attribute substitution or direct root `img` references to
  `resource:` or `input:` are available.
- An inline or imported widget can pass a received image on to a child:
  `<htm-use component="panel-icon" input-icon="input:badge"></htm-use>`.
  Every kind the parent's `badge` accepts must also be accepted by the
  child's `icon`. A parent accepting raster and SVG cannot forward to a
  raster-only child, even if every caller currently passes a PNG.

The original owner keeps the source. Each final widget owns its own
image element, layout and styling. See the [walkthrough](../../guide/widget-images.md)
and [resource reference](../HTMShell.Component/ResourceReferenceInput.md).

## Live reading inputs

To let a widget format a reading, pass a `state-reference`. The surface
chooses the source. The widget declares the type it needs, not a service
or device name. See the [percentage walkthrough](../../guide/widget-readings.md)
for a complete document.

In `head`:

```html
<template data-htm-component="level-label">
  <htm-input name="level" type="state-reference" value-type="number" required></htm-input>
  <data data-htm-element="state-value" data-htm-bind="input.level" data-htm-format="percent"></data>
</template>
```

Inside a panel or card:

```html
<htm-state name="charge" source="battery.percentage" value-type="number"></htm-state>
<htm-use component="level-label" input-level="state:charge"></htm-use>
```

### Surface declaration

Put empty, explicitly closed `htm-state` elements directly inside the
surface before its content. You can mix them with `htm-resource` and
`htm-action` declarations, comments and whitespace. None affect layout or CSS
child order. Each `htm-state` accepts only these attributes:

| Attribute | Rule |
| --- | --- |
| `name` | Required [input-style name](../HTMShell.Component/Input.md#name), unique among state declarations on this surface. |
| `source` | Required exact [standalone reading key](HtmlReading.md). |
| `value-type` | `string`, `number` or `token`. Optional only if the key supports just one of those types. |

In the [reading tables](HtmlReading.md), each element listed for a key
corresponds to a choice of type:

| Type | Element | Tag |
| --- | --- | --- |
| `string` | `state-text` | `span`, `p` or `output` |
| `number` | `state-value` | `data` |
| `token` | `state-token` | `div`, `span` or `section` |

For instance, `pipewire.default_sink.volume` only supports `number`.
For `battery.percentage` choose `string` for the source's own text or
`number` to format the value. For `pipewire.default_sink.mute_state`
choose `string` for a label or `token` for CSS. To use both, declare two
different names. HTMShell never infers the type from a widget or from
the current hardware.

### Assignment and forwarding

- Write `required` **and** `value-type` on every `state-reference` input.
  No default or optional form exists. Imported widgets use `valueType`
  and `required: true` in the [library manifest](HtmlLibrary.md).
- Only a surface can assign `state:name`. A panel and a card may reuse
  a name, but cannot see each other's declarations. Image names are
  independent. Direct [readers](HtmlReading.md) still need the full source
  key. A string literal such as `state:sound` remains text on a literal input.
- Forward a received reference to another widget with
  `<htm-use component="level-label" input-level="input:volume"></htm-use>`.
  Both inputs must be state references of the same type. Each hop keeps
  the original source, units and access to that one reading only.
- Use `data-htm-bind="input.name"` in the final widget, replacing `name`
  with its own input name. As for literal inputs, use a separate element
  with no child elements or ID. A `token` sets `data-htm-state` for CSS.
  There is no automatic type conversion or string interpolation.
- Widget number formats are `raw` (the default) and `percent`. Use a direct
  reader for other source-specific formats. Use `data-htm-format="percent"`
  only for a [compatible reading](HtmlReading.md). A device count
  passed to a percentage widget rejects the file, even through another
  widget. A missing measurement instead displays a dash with no `value`
  attribute. A known zero is still a number.

Names are checked even when unused. Only instantiated readers subscribe.
Copies share the underlying service, not their content or styling.
An unavailable service can recover without reloading the file. Changing
an assignment with `--watch` replaces the bindings on a successful save,
even if two readings happen to display the same number. An invalid edit
leaves all previous assignments active. See [layout and input safety](HtmlOverlay.md#layout-with-changing-readings).

## Action inputs

Use a required `action-reference` to give a widget a button. The surface
chooses the operation. The final widget owns the button, including its
pointer and keyboard behavior. See the [one-file walkthrough](../../guide/widget-actions.md).

```html
<template data-htm-component="action-pill">
  <htm-input name="press" type="action-reference" required></htm-input>
  <button type="button" data-htm-element="action-button" data-htm-action="input:press">
    Details
  </button>
</template>
```

Inside a panel, given an overlay whose ID is `details`:

```html
<htm-action name="show-details" source="overlay.toggle" target="details"></htm-action>
<htm-use component="action-pill" input-press="action:show-details"></htm-use>
```

### Action declarations

Put an empty, explicitly closed `htm-action` directly in a panel or
overlay, before content. You can mix these declarations with comments,
whitespace, `htm-state` and `htm-resource`. Each kind has its own names.
No declaration creates a layout box, changes CSS child order or by itself
binds a button, starts a service or performs an action.

| Attribute | Rule |
| --- | --- |
| `name` | Required [input-style name](../HTMShell.Component/Input.md#name), unique among this surface's actions. |
| `source` | `overlay.toggle` on a panel, `overlay.close` on an overlay. On either surface: `pipewire.audio.mute`, `pipewire.audio.unmute`, `pipewire.audio.toggle_mute`, `power_profile.set_power_saver`, `power_profile.set_balanced` or `power_profile.set_performance`. |
| `target` | For `overlay.toggle`, the exact overlay ID without `#`. Forbidden for `overlay.close` and profile actions, even if empty. For every audio action, exactly `pipewire.default_sink` or `pipewire.default_source`. |

For `overlay.toggle`, the panel and overlay must have the same [output selection](HtmlPanel.md#output-selection).
This applies even to unused declarations and disconnected displays.
Toggle affects only the card on the button's display. Close dismisses
its own card.

For a [speaker or microphone button](../../guide/audio-actions.md#reuse-one-button),
the final button automatically checks the actual default's `can_set_mute`.
For example, `<htm-action name="silence" source="pipewire.audio.mute" target="pipewire.default_source"></htm-action>`
authorizes only a mute request, never unmute or toggle. A later system
default change can affect the next click, not redirect a held press.

For a [profile button](../../guide/power-actions.md#reuse-one-button),
use e.g. `<htm-action name="normal" source="power_profile.set_balanced"></htm-action>`.
Only that profile is authorized. Support depends on the current service
and its advertised choices, not on the presence of a battery.
There is no general action lookup, command, event handler or parameter support.

### Pass an action

- Use exactly `name`, `type="action-reference"` and bare `required`.
  No defaults, optional inputs, `value-type` or parameters. An imported
  widget declares the [equivalent input](../HTMShell.Component/ActionReferenceInput.md#declaration)
  in its library manifest.
- Only the declaring surface can pass `action:name` to a widget. Do not
  use that spelling on a button. Neither a state input nor an image
  authorizes an action, even if the names match.
- A widget can forward a received action unchanged to another action
  input, e.g. `<htm-use component="action-pill" input-press="input:open"></htm-use>`.
  Each step preserves the exact target. String inputs never forward:
  `input-label="input:label"` passes that text verbatim.
- On a widget's own button, use `type="button"`,
  `data-htm-element="action-button"` and `data-htm-action="input:press"`
  for an input named `press`. No public ID, target override, native
  action name or Boolean binding. A visible button in selected fallback
  content can use its definition's input. A suppressed fallback does not
  supply a working button.
- Each button is independent even if two copies share the same action.
  It takes a matching press and release or a supported keyboard
  activation. See [input, dismissal and live edits](HtmlOverlay.md#input).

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
  [clock](../HTMShell.Elements/clock-text.md) or [reading](HtmlReading.md)
  with its own unique ID. Do not declare clocks, source names, IDs or
  surface grants inside a definition. Use `input.name` for a passed reading.
  Put a widget's button in its definition, not in assigned content.
  Do not nest buttons or put a widget in a button label. A button can
  contain ordinary text, child images and a slot for a passive label.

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

### Adapt a widget to the surface

Put a media query in the template when the widget itself should decide
what to hide. For example, put this definition in the document head
and use `<htm-use component="status-chip">Local</htm-use>` in a panel:

```html
<template data-htm-component="status-chip">
  <style>
    .chip { padding: 6px 14px; border-radius: 12px; background: #224455; color: white; }
    @media (max-width: 480px) {
      .chip { padding: 4px 8px; }
      .detail { display: none; }
    }
  </style>
  <span class="chip"><slot></slot><span class="detail"> time</span></span>
</template>
```

Above 480 logical pixels the chip shows "Local time". At 480 or below
it shows "Local". The rule hides the widget's own suffix, not the
content supplied to the slot. The same approach works in an imported
widget's stylesheet.

Width and height queries use the **native surface's logical viewport**,
not the widget's box, the visible card inside an overlay or the physical
buffer size. Instances on different displays can use different rules.
The rules update when the surface is configured or resized, without
reloading the document. A scale change alone at the same logical size
does not cross a width breakpoint. Container queries are not supported.

### Image ownership

Use `<img src="assets/icon.svg" width="24" height="24" alt="">` in
markup or fallback. The [local image rules](HtmlPanel.md#local-images)
apply even to unused definitions. Paths start at the HTML directory.
Matching uses share the image source, not the image box. For a widget's
own artwork use the relative path, not a package's `resource:` name.
For a caller's artwork use a slot or an [image input](#image-inputs).
Do not use inline SVG or CSS URLs.

## Limits and editing

Each `htm-use` accepts up to 64 inputs. The supplied values together
must fit in 16 KiB of UTF-8 text after HTML decoding.

The file may define up to 256 widgets. Each definition allows 64 inputs,
32 slots, 16 scoped stylesheets, 32 distinct local images and 10,000
source nodes. Nest widgets up to 32 levels deep with up to 4,096 instances
per prepared document. The file can contain 64 scoped stylesheets of up
to 1 MiB each. Each surface can declare up to 32 named images. Surface
declarations and widget-owned images share the limit of 4,096 image
associations. Using one file in two declarations counts as two associations,
even though the file is read only once. Each assignment and forwarding
step counts toward the limit of 16,384 resource references per prepared
surface. Each surface can declare 64 state names. Each direct state
assignment and forwarding step counts toward 16,384 state references
per prepared surface, with up to 50,000 reader bindings. Each surface
can declare 64 action names. Each assignment or forwarding step counts
toward 16,384 action references per prepared surface. The general
50,000 action binding limit does not raise the standalone limit of
64 buttons across all expanded surfaces, including disabled controls,
before making copies for displays. All input kinds share the 64-input limit.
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
standalone declaration syntax in packaged templates. Boolean state
references and actions beyond the [eight standalone operations](#action-declarations) require a
manifest on the consuming side too.
