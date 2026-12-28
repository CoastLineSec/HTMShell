# `AudioControls`

**Module:** `HTMShell.Services.PipeWire`

Audio controls use typed actions and generation-safe node targets.

## Actions

- `pipewire.audio.mute`
- `pipewire.audio.unmute`
- `pipewire.audio.toggle_mute`
- `pipewire.audio.set_volume`
- `pipewire.audio.set_channel_volume`

The mute actions use [`action-button`](../HTMShell.Elements/action-button.md). Set-volume uses only [`range-control`](../HTMShell.Elements/range-control.md).

[Standalone HTML](../../guide/audio-actions.md) supports only the first
three actions. Name `pipewire.default_sink` or `pipewire.default_source`
on a direct button or a widget's `htm-action`. The runtime checks
`can_set_mute` on the actual default. No manifest or overlay is required.

In manifests, inside `pipewire.nodes`, controls target the current keyed
item. Outside a repeat, only `pipewire.default_sink` and
`pipewire.default_source` are writable targets. Direct buttons require
an explicit matching enabled binding.

Inside `pipewire.nodes` then `item.channels`,
`pipewire.audio.set_channel_volume` targets the current channel and its implicit
parent node. It forbids `data-htm-target`.

Configured defaults, raw IDs, names, selectors, arbitrary DOM IDs, and dynamic target values are rejected.

## State

Each exact control owns runtime `data-htm-state`:

| Token | Meaning |
| --- | --- |
| `idle` | Controllable with no request pending |
| `pending` | Waiting for authoritative confirmation |
| `failed` | The latest request failed or timed out |
| `unavailable` | Missing, stale, unsupported, or not writable |

The identity includes the document generation, control element, target generation, target node, and operation. Several controls may share one node write coordinator without sharing DOM identity.

## Request behavior

Mute, unmute, and toggle are bounded to one active mute operation per node.
Toggle inverts the authoritative reading, not the queued intent. If a
write is pending, only the latest differing intent can follow confirmation,
and only while its originating control and target are still valid.
Standalone presses also track the observed lifetime of the default role,
so moving away from a device and back cancels a held press.

Average and channel motion retain only the latest complete desired vector and
permit one active volume operation per node. Duplicate vectors are suppressed.
Queued volume writes are spaced by at least 16 milliseconds.

The confirmation timeout is two seconds. Denial or timeout never sets a
reading. On removal or reconnect a reading can become unavailable. A
later report can update an actual device reading without confirming a
retired control.

## Limits

The standalone file limit of [64 expanded buttons](../HTMShell/HtmlPanel.md#content)
includes audio buttons and disabled controls. The general audio limits are:

- 128 PipeWire audio controls per document
- 16 PipeWire audio controls per repeated item
- 256 channel range controls per document
- 8 channel range controls per channel item
- 4,096 node coordinators, bounded by the graph limit
- one pending mute intent and one pending volume intent per node

## See also

- [PipeWire audio actions](../HTMShell.Actions/PipeWireAudio.md)
- [`AudioNode`](AudioNode.md)
- [`ChannelControls`](ChannelControls.md)
- [`Volume`](Volume.md)
