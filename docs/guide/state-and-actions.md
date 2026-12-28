# State and actions

Manifest shells attach typed behavior to ordinary HTML through 8 built-in declarations. Root declarations outside repeats require a unique, nonempty HTML `id`; component-local consumers instead use internal generation-safe identities.

In [standalone HTML](single-file.md), use `clock-text` for formatted
clocks and `state-text`, `state-token` or `state-value` for
[native readings](native-readings.md). For an
[optional card](single-file.md#open-a-details-card), use `action-button`.
The panel's `overlay.toggle` needs the card ID: use `data-htm-target` on
a direct button, or `target` on an [`htm-action` passed to a widget](widget-actions.md).
The card's `overlay.close` takes no target. Either surface can also
[mute or unmute a default audio device](audio-actions.md) using
`pipewire.default_sink` or `pipewire.default_source`, or
[choose a power profile](power-actions.md) without a target. The rest of
this guide describes manifest shells, where the overlay is implicit.

## Text state

[`state-text`](../types/HTMShell.Elements/state-text.md) replaces an element's text with a host-provided value:

```html
<span id="status"
      data-htm-element="state-text"
      data-htm-bind="overlay.status"></span>
```

## Visual state

[`state-token`](../types/HTMShell.Elements/state-token.md) writes one finite token to the runtime-owned `data-htm-state` attribute:

```html
<span id="indicator"
      data-htm-element="state-token"
      data-htm-bind="overlay.status"></span>
```

Style the token with ordinary CSS:

```css
#indicator[data-htm-state="open"] { opacity: 1; }
#indicator[data-htm-state="closed"] { opacity: 0.5; }
```

Authors cannot set `data-htm-state` on a registered element.

## Numeric state

[`state-value`](../types/HTMShell.Elements/state-value.md) writes formatted text and a machine-readable `value` attribute to a semantic `data` element:

```html
<data id="energy"
      data-htm-element="state-value"
      data-htm-bind="battery.energy"
      data-htm-format="energy"></data>
```

## Component state-reference inputs

In standalone HTML, [name the reading with `htm-state`](widget-readings.md).

A schema version 2 surface may authorize one eligible finite scalar source under a surface-local name:

```json
"stateReferences": [
  {
    "name": "current-time",
    "source": "clock.time",
    "valueType": "string"
  }
]
```

The root passes that alias to a required state-reference component input:

```html
<htm-use component="clock-label" input-time="state:current-time"></htm-use>
```

Components cannot discover providers or name a surface alias directly. A component may statically forward a received reference through `input:name`. A component-owned or fallback `state-text`, `state-token`, or `state-value` declaration may consume the matching reference with `data-htm-bind="input.name"`. A component-owned button may consume a Boolean enabled projection with `data-htm-enabled-bind="input.name"`. Projected caller content keeps caller scope.

A numeric consumer defaults to `raw`. For battery percentages and PipeWire volume,
see the [reusable percentage widget](components.md#reusable-percentage-widget).
Formatting changes the displayed text without changing the source or adding a subscription.

Authorization, type matching, assignment, forwarding, and consumer plans validate before publication. Live consumer bindings activate only after publication and reuse the existing event-driven provider snapshots, demand accounting, equal-value suppression, batching, and output-local scheduling. Temporary provider unavailability preserves the binding and uses the source's existing typed unavailable projection. Closed retained overlays may retain demand and update retained DOM state, but they do not request or present frames while closed.

See [state-reference inputs](../types/HTMShell.Component/StateReferenceInput.md) for the exact declaration, eligible sources, consumer compatibility, lifecycle, and limits.

## Collections

[`repeat`](../types/HTMShell.Elements/repeat.md) expands one inert `template` for each keyed source item. Ordinary registered descendants use `data-htm-local-id`. [Component device rows](../types/HTMShell.Elements/repeat.md#component-device-rows) and [component channel rows](../types/HTMShell.Elements/repeat.md#component-channel-rows) use internal consumer identities and receive only explicitly passed read-only item fields. General repeat nesting is unavailable; the documented contextual sources are the only exception. Ordinary `pipewire.nodes` markup can still declare its narrow mute buttons and volume range controls.

## Component action-reference inputs

A schema version 2 surface authorizes a finite action under a local alias:

```json
"actionReferences": [
  { "name": "show-details", "source": "overlay.toggle" }
]
```

The root assigns it to a required `action-reference` component input with
`input-activate="action:show-details"`. A component can forward only a received
action with `input-activate="input:activate"`. Its final component-owned button
uses `data-htm-element="action-button"` and `data-htm-action="input:activate"`,
without a public ID or target attribute.

Primary pointer activation or [keyboard activation](surfaces.md#keyboard-navigation)
in an opted-in overlay invokes that one resolved action. The component
cannot construct action names, enumerate services, choose a different target,
write state, or execute a command. Optional Boolean state-reference enabled
bindings remain separate read-only capabilities. Required PipeWire availability
guards are derived from the authorized action, not trusted to caller text.

The source and exact target, assignment, forwarding, and final event binding
validate before publication. No action is invoked during candidate construction
or provider updates. Live activation reuses existing generation-safe dispatch,
demand, confirmation, cancellation, and teardown. Temporary provider failure is
a contained live invocation condition, not package invalidity. Closed overlays
cannot receive pointer or keyboard actions and do not present frames.

See [action-reference inputs](../types/HTMShell.Component/ActionReferenceInput.md)
for the 14 eligible actions, exact targets, limits, availability, and ownership.

## Actions

[`action-button`](../types/HTMShell.Elements/action-button.md) dispatches one approved action:

```html
<button id="toggle"
        data-htm-element="action-button"
        data-htm-action="overlay.toggle">
  Toggle overlay
</button>
```

A press must start on the enabled button. Its release must resolve to the same live button. Descendant labels and images resolve to the owning button. Pointer leave, surface unmap, output removal, or pointer loss cancels the pending action. The HTML `disabled` attribute prevents dispatch.

Clock control actions use an exact document-local target:

```html
<button id="pause"
        data-htm-element="action-button"
        data-htm-action="clock.disable"
        data-htm-target="panel-clock">
  Pause
</button>
```

The target must be a [`clock-text`](../types/HTMShell.Elements/clock-text.md) element in the same document. Overlay actions do not accept `data-htm-target`.

Power profile buttons may use `data-htm-enabled-bind` to follow a typed Boolean availability key. An author-provided `disabled` attribute always remains effective.

[`range-control`](../types/HTMShell.Elements/range-control.md) uses a semantic `input type="range"` for one approved PipeWire volume target. It is not a general numeric assignment control.

State has process, output, or surface scope. Process state is shared across outputs. Output state affects one output group. Surface state describes one document surface.

Bindings and actions are fixed names. HTMShell does not evaluate expressions, call arbitrary commands, or run JavaScript. See the [`State`](../types/HTMShell.State/README.md), [`Actions`](../types/HTMShell.Actions/README.md), and [`clock-text`](../types/HTMShell.Elements/clock-text.md) references.
