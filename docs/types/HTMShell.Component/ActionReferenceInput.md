# `HTMShell.Component.ActionReferenceInput`

**Kind:** Required parameterless component action | **Status:** Experimental

An action-reference input passes one surface-authorized action into a reusable
component. The surface chooses a finite action and any exact target during
candidate preparation. The component receives invocation authority for that
action, not a registry, command string, callback, service object, state setter,
or permission to choose another target.

For standalone HTML see [widget action inputs](../HTMShell/HtmlWidget.md#action-inputs).
Standalone surfaces can pass a panel toggle with an explicit card ID,
a card's own close action, one of the three [mute actions](../../guide/audio-actions.md)
with an exact default role, or a [power profile choice](../../guide/power-actions.md)
without a target. Library widgets accept these same grants. The surface
permissions and implicit overlay pairing below apply to manifest shells.

## Declaration

A schema version 2 component declares:

```json
{
  "name": "activate",
  "type": "action-reference",
  "required": true
}
```

The declaration contains exactly `name`, `type`, and `required: true`. A missing
or false `required`, default, null, `valueType`, parameter list, or other field
is invalid. Action-reference declarations count toward the 64 total inputs per
component. Schema version 1 and manifestless packages cannot declare them.

## Surface authorization

A schema version 2 panel or overlay may declare an ordered `actionReferences`
array with at most 64 aliases:

```json
"actionReferences": [
  {
    "name": "show-details",
    "source": "overlay.toggle"
  }
]
```

Each entry contains exactly `name`, `source`, and an action-dependent `target`.
Alias names use the component input identifier grammar. Duplicate names,
unknown fields, unknown sources, the wrong source surface, forbidden targets,
and missing required targets reject the candidate. Declaration order is retained
for diagnostics but does not affect lookup.

An alias is visible only to typed assignments originating in that surface root.
Identically named aliases on different surfaces are distinct. Aliases create no
new root action namespace, provider demand, event binding, or invocation by
themselves. Components cannot discover or enumerate aliases or actions.

### Eligible actions and exact targets

| `source` | Calling surface | `target` |
| --- | --- | --- |
| `overlay.toggle` | panel | Forbidden |
| `overlay.close` | overlay | Forbidden |
| `overlay.activate` | overlay | Forbidden |
| `clock.enable` | panel or overlay | Exact root-owned `clock-text` ID in the same document |
| `clock.disable` | panel or overlay | Exact root-owned `clock-text` ID in the same document |
| `clock.toggle` | panel or overlay | Exact root-owned `clock-text` ID in the same document |
| `power_profile.set_power_saver` | panel or overlay | Forbidden |
| `power_profile.set_balanced` | panel or overlay | Forbidden |
| `power_profile.set_performance` | panel or overlay | Forbidden |
| `pipewire.audio.mute` | panel or overlay | Exactly `pipewire.default_sink` or `pipewire.default_source` |
| `pipewire.audio.unmute` | panel or overlay | Exactly `pipewire.default_sink` or `pipewire.default_source` |
| `pipewire.audio.toggle_mute` | panel or overlay | Exactly `pipewire.default_sink` or `pipewire.default_source` |
| `pipewire.defaults.clear_preferred_sink` | panel or overlay | Forbidden |
| `pipewire.defaults.clear_preferred_source` | panel or overlay | Forbidden |

These 14 source names preserve their existing root action semantics. An exact
Clock target selects an existing declaration, not a component-local ID or CSS
selector. A PipeWire default target retains the existing default-role semantics;
it is not a raw node ID, node name, or arbitrary service lookup.

The input carries no arguments. A target fixed by the surface is not a
callee-supplied action parameter. Set-volume, channel, repeat-item, preferred
device selection, peak-monitor, and other contextual actions are excluded.

## Assignment and forwarding

Only a surface root establishes the initial authority:

```html
<htm-use
  component="controls.details-control"
  input-activate="action:show-details">
</htm-use>
```

The lowercase `action:` value contains exactly one valid local alias name. Empty
names, paths, queries, fragments, percent encoding, authority syntax, and other
schemes are invalid. It is interpreted only for an action-reference target;
`action:show-details` remains text when assigned to a literal string input.

A component can only forward an action-reference input it already received:

```html
<htm-use component="nested-control" input-activate="input:activate"></htm-use>
```

Both declarations must be action-reference inputs. Literal, resource-reference,
and state-reference inputs cannot be cast into actions. Forwarding retains the
original authorization, finite action, and exact target, adds bounded provenance,
and performs no action-name lookup or invocation. It cannot broaden authority.

## Consumer and interaction

A component-owned or fallback button consumes the received value:

```html
<template data-htm-component="details-control">
  <button type="button"
          data-htm-element="action-button"
          data-htm-action="input:activate">Details</button>
</template>
```

This is the existing `action-button` behavior, not a new built-in element.
Component buttons have no public `id` and do not accept `data-htm-target`, direct
action names, or surface aliases. Their internal generation-safe event binding
already contains the resolved action. `input:activate` is not an expression,
ordinary DOM binding, CSS value, state mutation, or arbitrary callback.

For primary pointer activation a left-button press captures
the deepest enabled action button, and release dispatches once only when it
resolves to the same live button. Child labels and images belong to that button's
hit target. Release elsewhere, pointer leave or loss, unmapping, output removal,
document replacement, and a stale binding cancel activation.
In an [opted-in overlay](../../guide/surfaces.md#keyboard-navigation),
Enter or Space can invoke the same focused button once per press.
This grants no raw key binding or additional target. Secondary click, scroll,
drag, hover and automatic invocation are unsupported.

The HTML `disabled` attribute remains permanent. A component button may also use
a passed Boolean state reference through `data-htm-enabled-bind="input.ready"`.
False, unknown, or unavailable enabled values disable activation. This state
reference grants no action authority by itself.

PipeWire mute actions automatically use the selected default's `can_set_mute`
guard. Clear-preferred actions automatically use the corresponding configured
default's `can_clear` guard. If a component supplies an explicit Boolean enabled
reference for one of these actions, its resolved finite source must match that
required guard. A different or absent provider value cannot bypass a guard.

No action runs during parsing, expansion, initial state application, provider
updates, CSS matching, or rendering. Activation requests the existing finite
dispatcher; service confirmation remains authoritative. No optimistic local
state mutation or automatic retry is introduced.

## Ownership, identity, and lifetime

The originating surface owns the authorization. The existing host or provider
owns the action and target. The final component instance owns its event binding.
Fallback remains callee-owned while using the caller-authorized action.
Caller-projected nodes keep caller scope and cannot capture callee inputs.
Nested components require explicit forwarding, and siblings cannot inspect or
invoke one another's inputs.

Action identity, surface authorization identity, direct assignment identity,
forwarding identity, and event-binding identity are distinct. Different calls,
nodes, prepared roots, and outputs receive distinct concrete values or bindings
while sharing immutable definition plans and eligible provider data. Current
state values and action invocations do not define `ComponentInstanceId`.
Identity contains no pointer, closure address, renderer handle, or GPU handle.

Live dispatch checks the actual document, surface, output, and target generation.
Removing one output retires only its bindings. Re-adding it creates fresh live
bindings. Closed overlays cannot dispatch pointer or keyboard actions and perform no
presentation. They may retain ordinary provider demand and retained DOM updates
under the existing lifecycle policy. Process-scoped services can remain shared
by other live outputs.

## Validation, availability, and failures

Declarations, alias visibility, source/target rules, direct assignments,
forwarding, consumers, exact guards, identities, and limits validate before
publication. An invalid unused definition or authorization still rejects the
candidate. No partial binding graph, service request, live demand, or surface
publishes. The last successfully published snapshot remains current.

Live event bindings activate only after successful publication and live document
instantiation. Unused aliases, assignments without final consumers, and forwarding
without final consumers create no extra provider demand. Reachable buttons reuse
existing service-demand accounting and do not create provider objects per node.

A temporarily unavailable service does not invalidate a valid package. The
existing action guard and dispatcher contain unavailable, denied, stale, pending,
or failed requests. Power Profiles and PipeWire keep their existing confirmation,
coalescing, reentrancy, and failure rules. A failed invocation does not change
assignment identity or grant authority to a different action. There is no new
return-value language or asynchronous callback API.

Headless and live candidates use the same immutable binding plans and typed
candidate errors. Live availability and invocation outcomes are runtime facts,
not invented headless provider state. Deterministic diagnostics expose bounded
authorization, assignment, forwarding, event-binding, target-role, and demand
metadata without provider objects or secret state. They are not a stable public
interchange format.

| Unit | Limit |
| --- | ---: |
| Action-reference declarations | Included in 64 total inputs per component |
| Action-reference aliases per surface | 64 |
| Supplied inputs per invocation | 64 |
| Forwarding and diagnostic provenance depth | 32 |
| Concrete action-reference values per prepared root | 16,384 |
| Action event bindings per prepared root | 50,000 |

Direct assignments and every forwarding hop count as concrete values. Each
consumer counts as an event binding. Limits use checked arithmetic and reject
overflow without truncation.

Optional references, defaults, nullable values, parameters, component-local
actions or state, writable state, generic expressions, dynamic source selection,
runtime rebinding, repeat/contextual actions, and a new callback or reactive
runtime remain unsupported.

See [component inputs](Input.md), [`action-button`](../HTMShell.Elements/action-button.md),
[action groups](../HTMShell.Actions/README.md), [components](../../guide/components.md),
[state and actions](../../guide/state-and-actions.md), and
[`ShellManifest`](../HTMShell/ShellManifest.md).
