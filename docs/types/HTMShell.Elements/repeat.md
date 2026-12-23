# `repeat`

**Module:** `HTMShell.Elements` | **Kind:** Built-in element

`repeat` expands one keyed service collection from an inert HTML template.

## Usage

```html
<template id="device-row"
          data-htm-element="repeat"
          data-htm-source="upower.devices">
  <div class="device">
    <span data-htm-element="state-text"
          data-htm-local-id="model"
          data-htm-bind="item.model"></span>
  </div>
</template>
```

## Members

| Item | Requirement |
| --- | --- |
| Allowed tag | `template` |
| `id` | Required and document-unique on a top-level repeat; forbidden on a contextual repeat |
| `data-htm-source` | A documented top-level or contextual source |
| Template content | Exactly one root element |
| Registered descendants | Source-specific read-only bindings; `pipewire.nodes` and `item.channels` also permit narrow audio controls |
| `data-htm-local-id` | Required and template-unique on ordinary registered repeat descendants; component consumers use internal identities |

Normal `id` attributes and clocks are rejected in the template subtree. Item
bindings must match the selected source.

`upower.devices` and `power_profile.holds` are read-only.

## PipeWire node controls

In an ordinary `pipewire.nodes` row, the current node is the target.
Use a unique `data-htm-local-id` for each control and omit `data-htm-target`.
For example, offer each device as the preferred output or input:

```html
<template id="nodes" data-htm-element="repeat" data-htm-source="pipewire.nodes">
  <article>
    <button data-htm-local-id="output" data-htm-element="action-button"
            data-htm-action="pipewire.defaults.set_preferred_sink"
            data-htm-enabled-bind="item.can_set_preferred_sink">Prefer output</button>
    <button data-htm-local-id="input" data-htm-element="action-button"
            data-htm-action="pipewire.defaults.set_preferred_source"
            data-htm-enabled-bind="item.can_set_preferred_source">Prefer input</button>
  </article>
</template>
```

The matching enabled binding is required. [Clear a preference](../HTMShell.Actions/PipeWireDefaults.md)
outside the repeat. Node rows also accept `pipewire.audio.mute`,
`pipewire.audio.unmute` and `pipewire.audio.toggle_mute` with
`item.can_set_mute`, and [`range-control`](range-control.md) for
`pipewire.audio.set_volume` with `item.can_set_volume`. See the
[audio guide](../../guide/audio.md#volume-and-mute) for examples.

## Component device rows

A schema version 2 root document can use a reusable component as the sole
root of an `upower.devices` repeat:

```html
<template id="devices" data-htm-element="repeat" data-htm-source="upower.devices">
  <htm-use component="device-row"
           input-label="item:model"
           input-charge="item:percentage"
           input-status="item:state"></htm-use>
</template>
```

Each assignment names one exact read-only projection of the current item. The
matching component input must be a required `state-reference`:

| Assignment | Required `valueType` | Component consumer |
| --- | --- | --- |
| `item:model` | `string` | `state-text` |
| `item:percentage` | `number` | `state-value`, `raw` or `percent` |
| `item:state` | `token` | `state-token` |

The component consumes the assigned input through `data-htm-bind="input.<name>"`.
The repeat declaration supplies item scope; no surface alias is needed.
Components cannot look up `item.*` directly or select another item or source.
A literal string input still treats `item:model` as ordinary text.

The component must expand to one component-owned tree with an HTML element
root. It may use static literal inputs and its own scoped stylesheet. A wrapper
around the invocation, routed children, component slots, nested component uses,
declared resources, and resource, scalar state, or action reference inputs are
outside this row profile. These three UPower assignments are available only in
`upower.devices`. An invalid field, projection type, or row shape rejects the
package candidate. Ordinary repeat markup remains supported as before.

An empty collection produces no rows. Field changes and reordering preserve
each surviving row's identity. Removing an item retires its row. Re-adding the
item or replacing the source generation produces a fresh instance. Rows on
different outputs are separate instances of the shared component definition.
The internal device key is not exposed as markup or an input. The row uses the
existing repeat's provider subscription and does not subscribe separately.
This profile uses the existing UPower limit of 128 devices, the repeat clone
and binding limits below, and the component instance limit of 4,096 per document.

The [UPower device rows example](../../../examples/upower-device-rows/shell.json)
contains the full component declaration, scoped stylesheet, and overlay.

## Sources

Top-level sources are:

- `upower.devices`
- `power_profile.holds`
- `pipewire.nodes`
- `pipewire.links`
- `pipewire.link_groups`

PipeWire links and link groups are read-only. They permit `state-text`,
`state-token`, `state-value`, and only the contextual graph source valid for
that parent.

## Contextual collections

Exactly one contextual repeat level is supported:

| Contextual source | Required top-level parent |
| --- | --- |
| `item.channels` | `pipewire.nodes` |
| `item.link_groups` | `pipewire.nodes` |
| `item.links` | `pipewire.link_groups` |
| `peak.channels` | nearest `peak-monitor` |

For example, `item.channels` is valid only inside the single root of a
`pipewire.nodes` template:

```html
<template data-htm-element="repeat"
          data-htm-source="item.channels">
  <div data-htm-local-id="channel">
    <span data-htm-element="state-text"
          data-htm-local-id="name"
          data-htm-bind="item.position_name"></span>
  </div>
</template>
```

The inner `item.*` scope is the channel and shadows the node item. The parent
node is implicit only for `pipewire.audio.set_channel_volume`; no parent
traversal syntax exists.

Channel clones allow ordinary HTML, `state-text`, `state-token`, `state-value`,
and channel `range-control`. They also support the read-only component row
profile below. Graph contextual clones allow only ordinary HTML,
`state-text`, `state-token`, and `state-value`. Action buttons, clocks, normal
`id`, another repeat, and explicit control targets are rejected.

The inner `item.*` shadows the outer item in all contextual collections. No
parent traversal exists. `item.channels` and `item.link_groups` may be sibling
repeats in one node template, but no contextual repeat may contain another.

`peak.channels` uses a monitor-local scope rather than an outer `item.*`
scope. Its inner `item.*` is one negotiated peak channel. It permits only
ordinary HTML, `state-text`, `state-token`, and `state-value`; actions,
controls, clocks, monitors, and another repeat are rejected.

Volume-only updates retain channel clone identity; a layout-generation change
replaces it. Link-state and relation-label updates retain graph clone identity.

Instances are inserted before the retained template marker. Source keys and document generations provide identity. A property update preserves the item subtree. Insertions, removals, and deterministic moves are incremental.

The runtime checks row keys, contextual generations, numeric projections,
clone limits and enabled monitor counts before applying a provider batch.
For example, duplicate channel keys under one node reject the update before
new scalar labels can appear beside stale rows. Two different nodes may each
have a channel with the same key.

The current limits are 32 top-level repeats per document, 16,384 source items
per repeat, 64 registered descendants per template, depth 32, 4,096 cloned
nodes per repeat, and 16,384 cloned nodes per document. A document may contain at
most 16 `pipewire.nodes` repeats, 16 PipeWire audio controls per node item, and
8 range controls per node item.

The clone limits include rows from `peak.channels`, even when the peak
monitor is not inside a node repeat. A monitor inside a repeated node also
counts toward its parent's 4,096-node limit. For example, 64 channels with
64 nodes each fill that limit before the surrounding node row is counted.
Keep channel templates small. Disabling or suspending a monitor removes
its channel rows from the live total.

Each outer node template permits 8 `item.channels` declarations. A document
permits 32 contextual repeats. A channel item permits 64 bindings and 8 range
controls, with 256 channel range controls per document and 64 public channels
per node.

A document may contain 16 `pipewire.links` repeats, 16
`pipewire.link_groups` repeats, and 32 contextual graph repeats. One group
template may contain 8 `item.links` declarations and one node template may
contain 8 `item.link_groups` declarations. A link or group item permits 64
graph bindings, including at most 64 relation bindings. Process projection is
bounded at `16384` links and `4096` link groups. Existing clone limits still
apply.

## Component channel rows

In a schema version 2 root document, an `item.channels` repeat can use one
reusable component as its sole row. Keep the `pipewire.nodes` repeat's single
root an ordinary HTML element. Put the channel repeat inside that element:

```html
<template id="audio-nodes" data-htm-element="repeat" data-htm-source="pipewire.nodes">
  <article>
    <template data-htm-element="repeat" data-htm-source="item.channels">
      <htm-use component="channel-row"
               input-label="item:position_name"
               input-level="item:volume"
               input-status="item:status"></htm-use>
    </template>
  </article>
</template>
```

Each passed field needs a matching required `state-reference` input. Inside
the component, bind the input with `data-htm-bind="input.<name>"`:

| Assignment | Required `valueType` | Component consumer |
| --- | --- | --- |
| `item:position_name` | `string` | `state-text` |
| `item:volume` | `number` | `state-value`, `raw` or `percent` |
| `item:status` | `token` | `state-token` (`ready` or `unavailable`) |

Volume uses PipeWire's existing ratio: `1.0` displays as `100%` with
`data-htm-format="percent"`. Missing volume remains unavailable. The passed
fields belong only to the current channel. Keep outer node bindings outside the
channel repeat. A component cannot read `item.*` directly, reach the parent
node, or write volume. Literal string inputs keep treating `item:` text as
literal text.

The row must expand to one component-owned HTML element tree. Literal inputs
and scoped styles are supported. Wrapping the invocation, projecting children,
declaring slots or resources, invoking another component, and passing scalar
state, resource, or action references are outside this profile. The row grants
no `range-control` or other write authority. If a node mixes component and
ordinary contextual repeats, give each an ordinary wrapper. A component
repeat marker cannot share an immediate parent with a plain contextual marker
or immediately follow a sibling whose first element child is a plain marker.
An invalid shape, source, field, or projection rejects the candidate. No other
contextual repeat source accepts component rows.

A parent with no channels has no channel rows. Value updates and keyed moves
preserve surviving instances; removing the parent or replacing the channel
layout retires its rows. Each parent and output has independent instances of
the shared definition. No provider key is exposed, and the rows use the existing
channel subscription rather than creating a separate one. Existing repeat,
component, and per-node channel limits apply.

The [PipeWire channel rows example](../../../examples/pipewire-channel-rows/shell.json)
contains the complete manifest, component, and scoped stylesheet.

## See also

- [Device collection](../HTMShell.Services.UPower/DeviceCollection.md)
- [Power profile holds](../HTMShell.Services.UPower/PowerProfileHold.md)
- [PipeWire nodes](../HTMShell.Services.PipeWire/Node.md)
- [PipeWire audio controls](../HTMShell.Services.PipeWire/AudioControls.md)
- [PipeWire channels](../HTMShell.Services.PipeWire/Channels.md)
- [PipeWire links](../HTMShell.Services.PipeWire/Link.md)
- [PipeWire link groups](../HTMShell.Services.PipeWire/LinkGroup.md)
- [PipeWire node connections](../HTMShell.Services.PipeWire/NodeLinks.md)
- [PipeWire peak channels](../HTMShell.Services.PipeWire/PeakChannel.md)
