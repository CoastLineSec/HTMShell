# Surfaces

In [standalone HTML](../types/HTMShell/HtmlPanel.md), put the surface ID
and placement on each panel directly inside `body`. You can use
[both edges in one file](single-file.md#add-a-bottom-panel) with independent
heights and space reservations. Clicks pass through a panel unless they
land on an enabled [overlay button](../types/HTMShell/HtmlOverlay.md#input),
[audio mute button](audio-actions.md) or [power profile button](power-actions.md).

An optional [Details card](single-file.md#open-a-details-card) starts
closed. Its opener must name the card and match its output selection.
Give the card its own Close button. There are no required status elements.
The paired templates and required IDs below apply only to manifests.

Manifest versions 1 and 2 define one panel template and one overlay template. HTMShell expands both templates for every eligible output. In schema version 2, each surface can authorize component inputs independently:

| Surface field | Maximum entries | Assignment in the surface document |
| --- | ---: | --- |
| [`resources`](../types/HTMShell.Component/ResourceReferenceInput.md) | 32 | `input-icon="resource:status-symbol"` |
| [`stateReferences`](../types/HTMShell.Component/StateReferenceInput.md) | 64 | `input-time="state:current-time"` |
| [`actionReferences`](../types/HTMShell.Component/ActionReferenceInput.md) | 64 | `input-open="action:show-details"` |

These are assignment examples, not built-in names. Declare the corresponding
input in the component and the named entry on that surface. The action
alias selects one action and its exact target when required. An unused alias
does not create demand, register a button or invoke an action.

## Required live markup

When you start a manifest, HTMShell checks the expanded panel and overlay
together before connecting to Wayland. This includes an initially closed
overlay. Run [`--validate-live`](running-from-source.md#validate-a-manifest)
to check the same markup without starting the shell. The package-only
`--validate-only` command does not require these IDs. See the
[first shell](first-shell.md) for the matching button attributes.

| Document | Required elements | Action buttons |
| --- | --- | --- |
| Panel | `#panel-root` | `#overlay-toggle` (`overlay.toggle`) |
| Overlay | `#overlay-card`, `#overlay-status` | `#overlay-close` (`overlay.close`), `#overlay-action` (`overlay.activate`) |

Use each required ID once, outside inert templates. In a document with
built-in elements, a button ID alone is not enough: register an
[`action-button`](../types/HTMShell.Elements/action-button.md) for the exact
action in the table. A disabled button is still a valid declaration.

To omit a button ID, provide a component button consuming the corresponding
[action reference](../types/HTMShell.Component/ActionReferenceInput.md).
An unused alias or a fallback button replaced by projected content does not
count. Components cannot replace the root, card or status ID.

Older documents with **no built-in elements** use plain buttons with the
listed IDs. The host writes directly to a text child of `#panel-status` in
such a panel or `#overlay-status` in such an overlay. Include initial text
inside these elements, not just nested tags. The same applies to optional
`#surface-id-label` and `#output-label` if present.

On these older documents the host keeps `panel` on `#panel-root` and
toggles `open` with the overlay. It keeps `overlay-card` on `#overlay-card`
and sets `activated` when the activation count is positive. Other class
tokens, such as `compact` in `class="panel compact"`, stay in place.
Use class selectors rather than relying on exact class order or spacing.
Documents with registered built-ins use their bindings instead.

## Panels

Set the panel's `edge` to `"top"` or `"bottom"` in `shell.json`. Both manifest
versions require this field. Each eligible output gets one full-width
horizontal panel at the same edge. Set `thickness` to a height from 1 through
512 logical pixels. With `"reserveSpace": true`, the panel requests that much
space at the chosen edge. With `false`, the panel keeps its height but
reserves no space.

Validate the [bottom panel](../../examples/bottom-panel/shell.json) without
opening any windows:

```sh
cargo run -p htmshell-live --release --locked -- \
  manifest examples/bottom-panel/shell.json --validate-live
```

In a [Wayland session](running-from-source.md#requirements), omit
`--validate-live` to launch it. Check that maximized windows leave 48 logical
pixels for the bar at the bottom of each eligible output. Click **Details**
to open the overlay on that output. Changing the panel edge does not move
the card. Use [CSS for card placement](layout.md#position-an-overlay-card).

Restart to switch edges. During [development reload](packages.md#development-reload),
`--watch` rejects the change and keeps the previous shell running.

Panels remain mapped while their overlays open and close. Each output receives an independent document, buffer pool, input state, and frame schedule.

Panel resources are visible only to `resource-reference` assignments made by the panel root. They do not change ordinary root image, CSS, font, or external SVG loading.

Panel state aliases are visible only to `state-reference` assignments made by the panel root. They do not change ordinary root state consumers. Alias-only declarations create no live binding or provider demand.

## Overlays

An overlay uses the overlay layer and covers the configured output. The input
region follows the rectangle enclosing the card's transformed border box,
clipped to the surface. The card is `#overlay-card` in a manifest, or the
`aside` in standalone HTML. Space outside that rectangle is click-through.
Transparent pixels inside it are not holes in the input region. See
[OverlaySurface](../types/HTMShell/OverlaySurface.md#notes) for details.

For long content, [scroll a list inside the card](layout.md#scroll-a-long-list)
and keep Close in a visible header. Only the focused, mapped surface
receives wheel and touchpad movement.

Overlay state is output-local. A panel action on one output does not open an overlay on another output. Closing an overlay unmaps its Wayland role while retaining the parsed document for a later reopen.

An overlay resource catalog is isolated from the panel and every other surface. Passed sources remain surface-owned, while the receiving component image owns its usage.

An overlay state alias table has the same isolation. A live final consumer may retain provider demand and update retained DOM state while the overlay is closed, but a closed overlay requests and presents no frames.

## Keyboard navigation

An overlay can accept focus when the compositor offers it. In standalone HTML,
set `data-htm-keyboard-interactivity="on-demand"` on the `aside`. In either
manifest version, add `"keyboardInteractivity": "on-demand"` to the **overlay** template.
Omit it or use `"none"` for the default pointer-only behavior. Panels never
take keyboard focus. Restart to change the setting.

Try the [bottom panel example](../../examples/bottom-panel/shell.json).
Click Details and, if necessary, click an empty part of the card to give it
focus. No action button is selected at first.

| Key | Result in the focused overlay |
| --- | --- |
| Tab | Select Close, then Update, then wrap to Close. |
| Shift+Tab | Traverse in reverse, starting with Update. |
| Enter, keypad Enter or Space | Invoke the selected enabled button once per press. Hold the key to check the count does not repeat. |
| Escape | Close this output's overlay. The compositor decides where focus goes next. |

Use meaningful labels and show which button will respond to a key.
Style a component's own buttons in its own sheet. For example, put the
buttons in a section and give the selected button a contrasting outline:

```css
section:focus-within { background: #30394a; }
button:focus-visible { outline: 3px solid #ffdc80; outline-offset: 3px; }
```

Try [Axis](../../examples/text-fitting/axis.html). Open Details, give the card
keyboard focus and press Tab. Close gets a ring. If an audio button is
available, move the pointer over it without pressing: the ring stays on
Close. Tab moves the ring to the next eligible button. Shift+Tab goes back.
Pressing a control clears keyboard selection; Tab starts traversal again.

- `:focus` still matches the selected button. `:focus-visible` indicates
  keyboard focus. The default sheet gives indicated buttons a blue
  two-pixel outline. Author CSS can override it. Leave room for the offset
  inside any clip; the outline doesn't enlarge the hit target.
- `:focus-within` matches the focused element and its actual ancestors.
  A shared wrapper stays highlighted between its children. This does not
  let a component selector style a sibling or caller-owned slot content.
- A label can shorten without changing the selection. Disabling, hiding
  or entirely suppressing the button retires it. Restoring it does not
  restore selection. Keep Close reachable in every style: losing the only
  dismissal control can close that card or reject a replacement.

Traversal follows expanded document order, not CSS position or positive
`tabindex` numbers. It uses registered [action buttons](../types/HTMShell.Elements/action-button.md)
or the two plain buttons in a legacy overlay. Disabled, hidden, inert,
negative-tabindex and fully scrolled-out buttons are skipped. Empty or
disjoint clip-path bounds also exclude a control; a partially visible
button can still receive focus. There is no automatic scrolling. Keep
controls in view: navigation checks bounds, not arbitrary shape interiors
or occlusion by other content.
Sliders and scrolling still require the pointer.

Pointer control presses, focus loss, unmapping and document replacement
clear the keyboard selection. A held key does not activate a new selection.
Keyboard input needs layer shell version 4 or later, a seat with a keyboard,
libxkbcommon and a usable compositor keymap. Without them, use the pointer.
The host neither grabs exclusive focus nor registers shortcuts. This is
button navigation only, not text entry, IME handling or an accessibility
tree.

## Outputs and scaling

Standalone surfaces use all eligible outputs by default.
Use [`data-htm-output="DP-4"`](single-file.md#choose-one-display) on a
surface to restrict it to a single output. Match this setting on an
overlay and each panel with a button for it. Manifests support only
`"outputs": "all"`.

For a named selection, HTMShell uses the Wayland output name supplied by the
compositor (`wl_output` version 4). If the requested name is missing or
ambiguous, HTMShell reports the problem and leaves that surface inactive.
It never substitutes a generated label or moves the
surface to another display. Check the name and capitalization in your
compositor. If it does not provide names, omit the attribute and restart.

Removing an output destroys its instances, not those on other displays.
If nothing matches, the shell waits for output events without polling.
A late name or the removal of a duplicate can activate a panel without
a restart. A newly connected output receives a fresh instance of each
matching surface. Connector names are not persistent hardware identities.

The host admits the matching surfaces for a new output together. If document
preparation or initial role creation fails, or the set would exceed a provider
limit, none of those instances is kept and existing outputs continue running. An
eligible output can be tried again on a later output event, such as disconnecting
and reconnecting it. If the host rejects a layer-shell configure or a preferred
fractional scale, it also retires the instances on that output and leaves
other outputs running. HTMShell needs concrete dimensions and does not use
the layer-shell hint that asks the client to choose a dimension. Recovery
does not reconnect after losing the Wayland connection or retry on a timer.

Surface dimensions are logical pixels. When fractional-scale and viewporter are available, the compositor supplies a preferred scale and HTMShell renders a scaled physical buffer. Layout, input coordinates, and input regions remain logical. Without both protocols, only outputs advertising scale 1 are eligible. Other outputs are skipped, not forced to scale 1.

See [`ShellManifest`](../types/HTMShell/ShellManifest.md), [`PanelSurface`](../types/HTMShell/PanelSurface.md), [`OverlaySurface`](../types/HTMShell/OverlaySurface.md), [resource-reference inputs](../types/HTMShell.Component/ResourceReferenceInput.md), and [state-reference inputs](../types/HTMShell.Component/StateReferenceInput.md).
