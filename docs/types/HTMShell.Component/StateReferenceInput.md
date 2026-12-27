# `HTMShell.Component.StateReferenceInput`

**Kind:** Required live read-only component value | **Status:** Experimental

A state-reference input lets a surface pass one finite state projection into a reusable component. The source is an authorized scalar or an explicitly assigned field in a [component device row](../HTMShell.Elements/repeat.md#component-device-rows) or [component channel row](../HTMShell.Elements/repeat.md#component-channel-rows). The candidate fixes the source route before publication. Its value can then change without rebinding the input.

The component receives no state registry, service registry, provider object, mutable setter, query interface, or authority to discover another source.

## Declaration

Using standalone HTML? See [live reading inputs](../HTMShell/HtmlWidget.md#live-reading-inputs)
for inline widgets and using a library without a shell manifest.

A schema version 2 component declares one exact value projection:

```json
{
  "name": "time",
  "type": "state-reference",
  "valueType": "string",
  "required": true
}
```

`valueType` is required and accepts exactly `string`, `number`, `boolean`, or `token`. The declaration must contain `required: true`. Optional values, `required: false`, defaults, null, accepted-type arrays, lists, records, resources, and arbitrary JSON are not supported.

State-reference declarations count toward the existing limit of 64 inputs per component.

## Surface authorization

A schema version 2 panel or overlay may authorize up to 64 aliases in an ordered `stateReferences` array:

```json
{
  "id": "panel",
  "kind": "panel",
  "document": "panel.html",
  "outputs": "all",
  "edge": "top",
  "thickness": 52,
  "reserveSpace": true,
  "stateReferences": [
    {
      "name": "current-time",
      "source": "clock.time",
      "valueType": "string"
    }
  ]
}
```

Each entry contains exactly `name`, `source`, and `valueType`. Alias names use the component input identifier grammar. Duplicate aliases, unknown sources, contextual sources, and source/type mismatches reject the complete candidate.

An alias is visible only to typed state-reference assignments made by that surface root. Another surface cannot use it. Components cannot name or enumerate surface aliases. Existing root state consumers continue using their existing finite source keys and do not gain this alias namespace. An unused alias creates no consumer binding or provider demand.

## Assignment and forwarding

A surface root establishes scalar authority:

```html
<htm-use
  component="controls.clock-label"
  input-time="state:current-time">
</htm-use>
```

The lowercase `state:` form contains one surface-local alias. It permits no slash, query, fragment, percent encoding, authority, or source path. State syntax is interpreted only when the target input is a state-reference. A literal string input may still receive the text `state:current-time`.

A component cannot directly resolve `state:`. It may forward a received value:

```html
<htm-use
  component="nested-clock-label"
  input-time="input:time">
</htm-use>
```

Both declarations must be state-reference inputs with exactly the same `valueType`. Each hop creates distinct bounded provenance, retains the original authorization and source, performs no registry lookup, and adds no provider demand by itself. Forwarding depth is bounded by the component nesting limit of 32.

The documented repeat row profiles use direct `item:` assignments instead of
surface aliases. Each field belongs to the row's current item. These profiles
do not support forwarding, traversal to the parent item, or access to the
collection from inside the component.

## Consumers

The existing finite state consumers accept `input.<name>` only in these combinations:

| Allowed tag | Consumer attributes | Required `valueType` |
| --- | --- | --- |
| `span`, `p`, `output` | `data-htm-element="state-text" data-htm-bind="input.name"` | `string` |
| `div`, `span`, `section` | `data-htm-element="state-token" data-htm-bind="input.name"` | `token` |
| `data` | `data-htm-element="state-value" data-htm-bind="input.name"` | `number` |
| `button` | `data-htm-enabled-bind="input.name"` | `boolean` |

Numeric consumers default to `raw`. See [percentage format](#percentage-format) for the other supported display option. The Boolean consumer applies the existing enabled/disabled projection to an ordinary component-owned button and does not add action authority. `clock-text` keeps its authored format and time-zone contract and does not consume a state-reference input.

The binding is valid only in component-owned or fallback markup. Projected caller nodes retain caller scope. Siblings cannot inspect one another's inputs, and nested components require explicit forwarding. One state input may feed several compatible consumers.

The `input.<name>` form is not a general expression, string interpolation, ordinary attribute binding, CSS value, range value, or peak-monitor binding. It reads the passed projection, without granting access to a repeat's context.

## Percentage format

A numeric `state-value` can set `data-htm-format="percent"` for these sources:

| Units | Surface alias sources | Repeat row assignment |
| --- | --- | --- |
| Percentage points, `75` displays as `75%` | `battery.percentage`, `battery.health_percentage` | `item:percentage` |
| Volume ratio, `0.75` displays as `75%` | `pipewire.default_sink.volume`, `pipewire.default_source.volume`, `pipewire.configured_sink.volume`, `pipewire.configured_source.volume` | `item:volume` |

The display rounds to a whole percent without clamping amplified volume.
The `data` element's `value` stays in the source's original units. Unknown
readings show a dash and have no `value`. Each consumer uses its own format.

Preparation checks each resolved source, including forwarded scalar references.
One incompatible assignment rejects the candidate. A numeric type alone is
not enough. See the [reusable percentage widget](../../guide/components.md#reusable-percentage-widget).

## Eligible scalar sources

The public source table is the existing finite non-contextual `StateBindingKey` set. A source may be authorized only with one of the projections listed here:

| Source | Scope | Accepted `valueType` |
| --- | --- | --- |
| `clock.time` | process | string |
| `upower.availability` | process | string, token |
| `upower.on_battery` | process | string, token |
| `upower.device_count` | process | number |
| `battery.percentage` | process | string, number |
| `battery.status` | process | string, token |
| `battery.warning` | process | token |
| `battery.ready` | process | string, token |
| `battery.type` | process | string, token |
| `battery.energy` | process | number |
| `battery.energy_capacity` | process | number |
| `battery.change_rate` | process | number |
| `battery.time_to_empty` | process | number |
| `battery.time_to_full` | process | number |
| `battery.is_present` | process | string, token |
| `battery.health_percentage` | process | number |
| `battery.health_supported` | process | string, token |
| `battery.icon_name` | process | string |
| `battery.is_laptop_battery` | process | string, token |
| `battery.power_supply` | process | string, token |
| `battery.native_path` | process | string |
| `battery.model` | process | string |
| `power_profile.availability` | process | string, boolean, token |
| `power_profile.current` | process | string, token |
| `power_profile.performance_available` | process | string, boolean, token |
| `power_profile.degradation` | process | string, token |
| `power_profile.hold_count` | process | number |
| `pipewire.availability` | process | string, token |
| `pipewire.ready` | process | string, boolean, token |
| `pipewire.node_count` | process | number |
| `pipewire.link_count` | process | number |
| `pipewire.link_group_count` | process | number |
| `pipewire.default_sink.status` | process | string, token |
| `pipewire.default_sink.name` | process | string |
| `pipewire.default_sink.nickname` | process | string |
| `pipewire.default_sink.description` | process | string |
| `pipewire.default_sink.media_class` | process | string |
| `pipewire.default_sink.raw_id` | process | number |
| `pipewire.default_source.status` | process | string, token |
| `pipewire.default_source.name` | process | string |
| `pipewire.default_source.nickname` | process | string |
| `pipewire.default_source.description` | process | string |
| `pipewire.default_source.media_class` | process | string |
| `pipewire.default_source.raw_id` | process | number |
| `pipewire.configured_sink.status` | process | string, token |
| `pipewire.configured_sink.name` | process | string |
| `pipewire.configured_sink.nickname` | process | string |
| `pipewire.configured_sink.description` | process | string |
| `pipewire.configured_sink.media_class` | process | string |
| `pipewire.configured_sink.raw_id` | process | number |
| `pipewire.configured_source.status` | process | string, token |
| `pipewire.configured_source.name` | process | string |
| `pipewire.configured_source.nickname` | process | string |
| `pipewire.configured_source.description` | process | string |
| `pipewire.configured_source.media_class` | process | string |
| `pipewire.configured_source.raw_id` | process | number |
| `pipewire.default_sink.audio_status` | process | string, token |
| `pipewire.default_sink.volume` | process | number |
| `pipewire.default_sink.mute_state` | process | string, token |
| `pipewire.default_sink.can_set_volume` | process | string, boolean, token |
| `pipewire.default_sink.can_set_mute` | process | string, boolean, token |
| `pipewire.default_sink.can_monitor_peaks` | process | string, boolean, token |
| `pipewire.default_source.audio_status` | process | string, token |
| `pipewire.default_source.volume` | process | number |
| `pipewire.default_source.mute_state` | process | string, token |
| `pipewire.default_source.can_set_volume` | process | string, boolean, token |
| `pipewire.default_source.can_set_mute` | process | string, boolean, token |
| `pipewire.default_source.can_monitor_peaks` | process | string, boolean, token |
| `pipewire.configured_sink.audio_status` | process | string, token |
| `pipewire.configured_sink.volume` | process | number |
| `pipewire.configured_sink.mute_state` | process | string, token |
| `pipewire.configured_sink.can_set_volume` | process | string, boolean, token |
| `pipewire.configured_sink.can_set_mute` | process | string, boolean, token |
| `pipewire.configured_sink.can_clear` | process | string, boolean, token |
| `pipewire.configured_source.audio_status` | process | string, token |
| `pipewire.configured_source.volume` | process | number |
| `pipewire.configured_source.mute_state` | process | string, token |
| `pipewire.configured_source.can_set_volume` | process | string, boolean, token |
| `pipewire.configured_source.can_set_mute` | process | string, boolean, token |
| `pipewire.configured_source.can_clear` | process | string, boolean, token |
| `output.label` | output | string |
| `output.scale` | surface | string |
| `surface.template_id` | surface | string |
| `surface.scale_profile` | surface | token |
| `overlay.status` | output | string, token |
| `overlay.activation_count` | output | string |
| `shell.last_action` | output | string |

Repeat collections, repeat-item projections, PipeWire channel and link item state, range-control context, peak-monitor context, lists, records, and runtime image state are outside this profile.

## Values, ownership, and identity

The immutable reference value retains one finite source key, its projection type and scope rule, the originating surface authorization, a provider-route identity, direct assignment identity, and bounded forwarding provenance. The route does not contain a package generation, document serial, or provider connection epoch. It is not a live provider incarnation. It does not copy provider state into a second mutable store.

The provider or surface owns the source. The final component instance owns each consumer binding. Passing the same source at two call sites creates two assignments, while several consumers may share the provider source and existing provider state. Component instance identity does not depend on a current state value.

During live activation, the host attaches the actual numeric output generation and logical surface-instance generation. Live source identity combines the finite route, that resolved scope, and the provider connection epoch and source generation. Panel and overlay consumers on one output share output-scoped source identity; another output does not. Process-scoped identities contain no output name or document identity. A headless prepared value has no invented output scope or provider epoch.

Despite its existing name, `output.scale` is surface-scoped: it is the consuming
surface's effective compositor-preferred scale. A panel and overlay on the same
output can have different values and do not share that source identity. A retained
surface keeps its identity across close/reopen; runtime removal and re-creation
produce a fresh surface identity.

Provider-backed value versions contain the connection epoch, source generation, and semantic sequence from the existing Clock, UPower, Power Profiles, or PipeWire snapshot. Stale versions cannot replace newer live metadata or values. Shell-owned scalar routes use the host scope generation rather than an external transport epoch; they do not currently expose a provider semantic sequence, so that version is omitted rather than fabricated.

Source identity, surface authorization identity, direct assignment identity, forwarding identity, consumer-binding identity, and live value version are separate. Provider updates change the provider incarnation or semantic sequence, not component or assignment identity. Package replacement creates fresh prepared values and output-local bindings. Live metadata is diagnostic information, not a stable public interchange format.

## Availability and updates

A valid binding remains published while its provider initializes, disconnects, reconnects, or lacks a current value. A reference preserves the existing source projection; availability is not a blanket replacement of every value:

- `string` uses the source's existing explicit unavailable text;
- an unknown numeric measurement uses the unknown numeric projection and is never coerced to zero;
- an unknown Boolean value uses `None`;
- `token` uses the source's existing finite unavailable or unknown token.

Readiness and capability predicates can have a known `false` value while a service is unavailable. For example, `pipewire.ready` and unavailable `can_set_volume` capabilities are false, not unknown. Current collection counts, including `pipewire.node_count`, `upower.device_count`, and `power_profile.hold_count`, are zero when the source exposes an empty collection. These are source-defined values, not conversions of unknown measurements. Consult the source's service reference for its precise availability behavior.

No hidden literal fallback or null value is synthesized. Scalar source reconnection updates the provider generation or semantic value version without recreating the component instance. Replacing the generation of a repeat source creates fresh item rows.

Live consumer bindings activate only after successful snapshot publication and live document instantiation. They reuse the existing provider snapshots, demand accounting, update batching, equal-value suppression, dirty-work coalescing, and output-local frame scheduling. No registry lookup occurs per frame. No polling, worker thread, executor, or second reactive runtime is added.

Alias declarations, unused definitions, assignments with no final consumer, and forwarding with no final consumer create no additional demand. Several consumers share existing provider state rather than creating provider objects per component.

A closed retained overlay may retain its current ordinary provider demand and update retained DOM state under the existing lifecycle policy. It requests no presentation, CPU rendering, GPU preparation, SHM frame, or frame callback while closed. Reopening uses the current retained value without adding a duplicate binding.

Process-scoped providers may serve several outputs. Output- and surface-scoped keys resolve in the calling surface's actual scope. Values, consumer bindings, dirty state, callbacks, and presentation remain output-local. Removing one output does not remove demand still required elsewhere.

## Validation and limits

Declarations, surface aliases, direct assignments, forwarding compatibility, consumers, concrete values, and binding totals validate before publication. A failed candidate publishes no partial authorization or binding graph, creates no live subscription or service demand, and leaves the last published snapshot current. Provider unavailability after publication is a live availability condition, not package corruption.

| Unit | Limit |
| --- | ---: |
| State-reference inputs per component | Included in 64 total inputs |
| State-reference aliases per surface | 64 |
| Supplied inputs per invocation | 64 |
| Forwarding depth and diagnostic provenance | 32 |
| Concrete state-reference values per prepared root | 16,384 |
| State consumer bindings per prepared root | 50,000 |

Counters use checked arithmetic. Exact supported boundaries pass and one over rejects without truncation.

State-reference inputs are read-only. [Action-reference inputs](ActionReferenceInput.md) are a separate capability: observing a Boolean enabled value does not grant invocation authority. Mutable setters, component-local state, optional or default references, generic expressions, conditionals, item input forwarding, item assignments outside the documented row profiles, dynamic source selection, runtime rebinding, resource-valued state, and runtime image state are not supported.

See [component inputs](Input.md), [components](README.md), [local packages](../../guide/packages.md), [live state](../../guide/state-and-actions.md), and [`ShellManifest`](../HTMShell/ShellManifest.md).
