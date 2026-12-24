# `range-control`

**Module:** `HTMShell.Elements` | **Kind:** Built-in element

`range-control` sets the average volume of one approved PipeWire node or one
ordered channel.

## Usage

```html
<input id="output-volume"
       type="range"
       data-htm-element="range-control"
       data-htm-bind="pipewire.default_sink.volume"
       data-htm-action="pipewire.audio.set_volume"
       data-htm-target="pipewire.default_sink"
       data-htm-enabled-bind="pipewire.default_sink.can_set_volume"
       min="0"
       max="1"
       step="0.01">
```

## Members

| Item | Requirement |
| --- | --- |
| Allowed tag | `input` |
| `type` | Must be `range` |
| `id` | Required outside a repeat |
| `data-htm-local-id` | Required inside `pipewire.nodes` |
| `data-htm-bind` | Matching item or actual-default volume key |
| `data-htm-action` | Matching `pipewire.audio.set_volume` or `pipewire.audio.set_channel_volume` |
| `data-htm-target` | Required outside a repeat, forbidden inside |
| `data-htm-enabled-bind` | Matching `can_set_volume` key |
| `min` | Finite, nonnegative, defaults to `0` |
| `max` | Finite, greater than `min`, defaults to `1` |
| `step` | Finite and positive, defaults to `0.01` |
| `disabled` | Optional permanent author disable |
| `value` | Runtime-owned |
| `data-htm-state` | Runtime-owned |

The runtime hard maximum is `2.0`. Setting `max` above `1.0` deliberately enables amplification and can cause clipping or distortion.

## Targets

Inside `pipewire.nodes`, the control must bind `item.volume`; its current keyed item is the target.

Outside a repeat, the allowed pairs are:

- `pipewire.default_sink.volume` with `pipewire.default_sink`
- `pipewire.default_source.volume` with `pipewire.default_source`

Configured defaults, raw IDs, DOM IDs, names, selectors, and dynamic targets are rejected.

Inside `pipewire.nodes` then `item.channels`, the required binding/action pair
is `item.volume` with `pipewire.audio.set_channel_volume`. The current channel
and parent node are implicit. `data-htm-target` is forbidden. Channel indexes
and raw node IDs cannot target the control.

## Interaction

Press, drag and release use the local horizontal position on the track, even
when the control or its parent is translated, scaled or rotated. If the
transform cannot be inverted during a drag (for example, at zero scale),
the pointer cannot issue a new volume request at that position.

Pointer press, drag, release, cancellation, dynamic disable, target removal, document replacement, and surface destruction are contained. The thumb may follow the pointer while `data-htm-state` is `pending`. Public volume remains authoritative PipeWire state.

Control state is `idle`, `pending`, `failed`, or `unavailable`. A failed control
returns to the latest confirmed value. Author `disabled` is never removed. A
channel-layout replacement cancels the old interaction and makes its control
identity stale.

If the actual default input or output changes during a drag on that control,
the drag ends even if the new device is also writable. The thumb follows the
new device's reported volume. Press again to adjust it.

## Appearance

The default size is 128 by 20 CSS pixels. Set `width` and `height` to size the
control and `color` to style its fill and thumb. The thumb fits inside the
border and shrinks for compact controls. The position is relative to
`min` and `max`. A missing reading leaves only the track. A known reading
on a disabled control still shows its position in muted colors.

Both CPU and Vello use the same slider geometry. Use `:disabled` and
`[data-htm-state]` for additional styling. The control has no descendants
and does not expose browser-specific slider pseudo-elements or `accent-color`
styling. It is not a general numeric assignment element.

## Limits

- 64 range controls per document
- 8 range controls per repeated item
- 256 channel range controls per document
- 8 channel range controls per channel item
- 32 bytes for each authored numeric bound
- one active volume write per target node

## See also

- [Audio controls](../HTMShell.Services.PipeWire/AudioControls.md)
- [Volume](../HTMShell.Services.PipeWire/Volume.md)
- [Channel controls](../HTMShell.Services.PipeWire/ChannelControls.md)
