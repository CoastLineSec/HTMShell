# `PipeWireAudio`

**Module:** `HTMShell.Actions` | **Scope:** Process

Typed PipeWire audio actions control one current-generation audio node.

## Mute actions

| Action | Effect |
| --- | --- |
| `pipewire.audio.mute` | Request muted state |
| `pipewire.audio.unmute` | Request unmuted state |
| `pipewire.audio.toggle_mute` | Invert the latest authoritative state |

In [standalone HTML](../../guide/audio-actions.md), all three work in
a panel or card. Direct `action-button` elements need a unique `id`,
`type="button"`, the action in `data-htm-action` and the role in
`data-htm-target`. For a widget use `source` and `target` on an
[`htm-action`](../HTMShell/HtmlWidget.md#action-declarations). The
target is always one of:

| Role | Device | Required check applied automatically in standalone HTML |
| --- | --- | --- |
| `pipewire.default_sink` | Current default output | `pipewire.default_sink.can_set_mute` |
| `pipewire.default_source` | Current default input | `pipewire.default_source.can_set_mute` |

Don't add `data-htm-enabled-bind` in standalone HTML. The check is
independent of the HTML `disabled` attribute. Missing, unsupported and
read-only devices or unknown mute state disable control. Reading an
input's mute state is not proof of hardware privacy or recording status.

In a manifest, inside `pipewire.nodes`, a direct action button targets
its current item and requires `data-htm-enabled-bind="item.can_set_mute"`.

Outside a repeat a direct manifest button needs both the default
`data-htm-target` and its matching `can_set_mute` enabled binding.
An [action-reference input](../HTMShell.Component/ActionReferenceInput.md)
carries the mandatory check with it.

## Volume action

Volume controls require a manifest.

`pipewire.audio.set_volume` is accepted only by [`range-control`](../HTMShell.Elements/range-control.md). It cannot be dispatched by `action-button`.

`pipewire.audio.set_channel_volume` is accepted only by `range-control` inside
`pipewire.nodes` then `item.channels`. The current channel and parent node are
implicit. An explicit target, raw index, or action button is rejected.

## Confirmation

PipeWire state is authoritative. Controls use `idle`, `pending`, `failed`, and `unavailable` in runtime-owned `data-htm-state`.

For mute, read `.mute_state` on the device, not `data-htm-state` on
the button. Each observed default change or loss of permission cancels
a held standalone press, even if it recovers before release. See
[availability, rapid requests and cancellation](../../guide/audio-actions.md#availability-and-confirmation).
Changes not yet observed by the shell cannot cancel a write already sent.

Requests are generation-safe, coalesced per node, and confirmed by reported
PipeWire parameters. Average and channel writes share one full-vector
coordinator. Permission denial, timeout, target or layout removal, or reconnect
cannot update a stale control.

Raw PipeWire IDs, node names, DOM IDs, selectors, configured defaults, and non-PipeWire repeat items are invalid targets.
