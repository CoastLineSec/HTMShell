# `action-button`

**Module:** `HTMShell.Elements` | **Kind:** Built-in element | **Declaration:** `data-htm-element="action-button"`

`action-button` dispatches one approved action from an ordinary HTML button.

In a [keyboard-enabled overlay](../../guide/surfaces.md#keyboard-navigation),
use `button:focus-visible` for the keyboard cue and `:focus-within` on
its group. Existing `:focus` rules still work. These selectors grant
neither keyboard focus to a panel nor permission to invoke an action.

## Usage

The example below uses a manifest panel. In standalone HTML, use an
[overlay button](../HTMShell/HtmlOverlay.md#routing), a
[mute button](../../guide/audio-actions.md) or a
[profile button](../../guide/power-actions.md). Give direct buttons a
unique ID and `type="button"`. Set `data-htm-target` to the overlay ID
for `overlay.toggle`, or to the exact default device role for mute actions.
For a [widget button](../HTMShell/HtmlWidget.md#action-inputs), put the
target on the action declaration instead. Close and profile actions never
take a target. Availability checks for mute and profile controls in a
standalone file are automatic. See [profile feedback and confirmation](../HTMShell.Actions/PowerProfile.md).

```html
<button id="overlay-toggle"
        type="button"
        data-htm-element="action-button"
        data-htm-action="overlay.toggle">
  <img src="assets/overlay.svg" alt="">
  <span>Overlay</span>
</button>
```

## Members

| Item | Requirement |
| --- | --- |
| Allowed tag | `button` |
| `id` | Required, nonempty and unique on root declarations. Inside a repeat use `data-htm-local-id` instead. Neither is used on component buttons. |
| `data-htm-element` | Must be `action-button` |
| `data-htm-action` | Required approved action |
| `data-htm-target` | Required for direct standalone overlay toggles, clock and external PipeWire audio actions, forbidden on component buttons or where the action defines no target |
| `data-htm-enabled-bind` | Boolean availability binding. Required for direct mute and preferred-default actions in manifests; forbidden in standalone HTML and for peak actions. |
| `disabled` | Optional HTML boolean attribute |

The action must be permitted from the document's surface kind. Other HTMShell behavior attributes are rejected.

## Component consumption

A component-owned or fallback button can invoke only a required
[action-reference input](../HTMShell.Component/ActionReferenceInput.md):

```html
<button type="button"
        data-htm-element="action-button"
        data-htm-action="input:activate">Details</button>
```

It has no public ID or `data-htm-target`. The surface has already authorized and
resolved the action and exact target. Components cannot use direct action names
or discover surface aliases. Static forwarding does not change that authority.
In manifest shells, a passed Boolean state reference may use `data-htm-enabled-bind="input.ready"`.
PipeWire's required availability guard is derived internally, and an explicit
enabled reference must resolve to that same required finite source.

## Interaction

A left-button press captures the deepest eligible action button under the logical pointer position. A release dispatches exactly once only when it resolves to the same live button.

In an [opted-in overlay](../../guide/surfaces.md#keyboard-navigation),
Tab or Shift+Tab selects a button. Enter or Space dispatches the same
resolved action once per fresh press, with the same enabled checks.
Secondary clicks, scrolling and pointer movement do not dispatch actions.

Images, labels, and token elements nested inside the button resolve to their owning button. Releasing elsewhere does not dispatch.

Pointer leave, surface unmap, output removal, pointer capability loss, or stale document identity cancels the pending action. The presence of `disabled` prevents activation, including `disabled="false"` under HTML boolean-attribute rules.

Actions cannot execute arbitrary methods, shell commands, files, or network requests.

Clock actions resolve `data-htm-target` as an exact `id` in the same document. The target must be a live [`clock-text`](clock-text.md) declaration. Target identity is checked again at dispatch.

In manifests, `data-htm-enabled-bind` controls the runtime portion of the effective disabled state. Unknown, unavailable, or false values disable the button. An author-provided `disabled` attribute is never removed by a binding.

## PipeWire buttons

### Mute a default device

In standalone HTML, `data-htm-target` supplies the actual default role.
HTMShell derives `can_set_mute` automatically. Use `:disabled` for
availability styling and [request feedback](../HTMShell.Actions/PipeWireAudio.md#confirmation)
for pending operations.

In a manifest, a root button using `pipewire.audio.mute`, `pipewire.audio.unmute` or
`pipewire.audio.toggle_mute` outside a repeat must name both the actual
default device and its matching enabled binding:

```html
<button id="output-mute" data-htm-element="action-button"
        data-htm-action="pipewire.audio.toggle_mute"
        data-htm-target="pipewire.default_sink"
        data-htm-enabled-bind="pipewire.default_sink.can_set_mute">
  Toggle default output
</button>
```

For input, use `pipewire.default_source` and
`pipewire.default_source.can_set_mute` together. Missing or mismatched
bindings, raw IDs and configured defaults are rejected. A component using
an [action reference](#component-consumption) gets this guard automatically.

### Current node and preferences

These controls and peak monitoring require a manifest.

Inside [`pipewire.nodes`](repeat.md#pipewire-node-controls), mute actions
target the current item and require `item.can_set_mute`. Omit `data-htm-target`.

The same node repeat permits
`pipewire.defaults.set_preferred_sink` with
`item.can_set_preferred_sink` and
`pipewire.defaults.set_preferred_source` with
`item.can_set_preferred_source`. These actions also use the implicit current
item and reject `data-htm-target`.

Top-level buttons may use `pipewire.defaults.clear_preferred_sink` with
`pipewire.configured_sink.can_clear` or
`pipewire.defaults.clear_preferred_source` with
`pipewire.configured_source.can_clear`. Clear actions also reject a target.

`pipewire.audio.set_volume` is valid only on [`range-control`](range-control.md).

### Peak monitoring

Inside `peak-monitor`, `pipewire.peaks.enable`, `pipewire.peaks.disable`, and
`pipewire.peaks.toggle` target the nearest exact monitor declaration. They
forbid `data-htm-target` and `data-htm-enabled-bind`, and they are invalid
inside `peak.channels`.

## See also

- [Overlay actions](../HTMShell.Actions/Overlay.md)
- [Clock actions](../HTMShell.Actions/Clock.md)
- [Power profile actions](../HTMShell.Actions/PowerProfile.md)
- [PipeWire audio actions](../HTMShell.Actions/PipeWireAudio.md)
- [PipeWire default actions](../HTMShell.Actions/PipeWireDefaults.md)
- [PipeWire peak actions](../HTMShell.Actions/PipeWirePeaks.md)
- [State and actions guide](../../guide/state-and-actions.md)
