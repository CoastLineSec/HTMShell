# `HtmlReading`

**Module:** `HTMShell` | **Kind:** Read-only binding | **Scope:** Process

A [panel](HtmlPanel.md) or [card](HtmlOverlay.md) can display the 80
readings below. Use the exact key for `data-htm-bind`. The keys are
fixed names, not expressions. For a complete file see
[show native readings](../../guide/native-readings.md).

## Usage

```html
<data id="speaker" data-htm-element="state-value"
      data-htm-bind="pipewire.default_sink.volume" data-htm-format="percent"></data>
```

Give each reader a unique, nonempty `id` across the file. A key can
have several readers, even in the same panel. Pick one element per reader:

- [`state-text`](../HTMShell.Elements/state-text.md) on `span`, `p` or
  `output` sets the text. Do not put child elements inside it.
- [`state-value`](../HTMShell.Elements/state-value.md) on `data` sets
  both the text and the raw `value`. Only this reader takes a
  `data-htm-format` from the tables. Without one it uses `raw`.
  Unknown numbers display a dash and have no `value` attribute.
- [`state-token`](../HTMShell.Elements/state-token.md) on `div`,
  `span` or `section` sets `data-htm-state` for CSS. It adds no text.
  It can wrap other readers.

Leave `value` and `data-htm-state` to HTMShell. Neither a binding nor
a capability flag grants control of a device. These readers belong to
the surface, including when passed through a [slot](HtmlWidget.md#slots-and-ownership).
A widget definition cannot look up a service. Instead, a panel or card
can [pass a typed reading](HtmlWidget.md#live-reading-inputs) from these
tables. [Mute actions](../../guide/audio-actions.md) and [profile choices](../../guide/power-actions.md)
are separate permissions, not state bindings. [Manifest shells](../HTMShell.Component/StateReferenceInput.md)
also support other scopes, repeated items and controls.

## Availability and updates

Validation checks the key, element and format without contacting
services. Live surfaces share their providers. A service can disappear
and return without restarting the panel or editing the file. The
reading changes to its unavailable state in the meantime. Repeated
equal readings don't request another frame.

Numbers that measure a missing device are unknown, not zero.
Counts are different: `upower.device_count`, `power_profile.hold_count`
and the three PipeWire counts describe the currently published lists.
Those lists can be empty when disconnected. Pair a count with
`upower.availability`, `power_profile.availability` or
`pipewire.availability` to distinguish an empty list from a missing service.
See [layout with changing readings](HtmlOverlay.md#layout-with-changing-readings)
before placing controls next to live text.

## Clock

For [local time](../HTMShell.Services.Clock/Clock.md) in fixed `HH:mm`
use the key below. For seconds, dates and other time zones use a
[`clock-text`](../HTMShell.Elements/clock-text.md) declaration instead.

| Key | Element | Numeric formats |
| --- | --- | --- |
| `clock.time` | `state-text` |  |

## Battery and power source

See [UPower](../HTMShell.Services.UPower/UPower.md),
[aggregate battery](../HTMShell.Services.UPower/Battery.md) and
[display device](../HTMShell.Services.UPower/DisplayDevice.md) for
units and tokens. Charge and health are percentage points, so `75`
formats as `75%`. The text form of `battery.percentage` already includes
a percent sign when known. The icon name is text, not an image lookup.

| Key | Element | Numeric formats |
| --- | --- | --- |
| `upower.availability` | `state-text`, `state-token` |  |
| `upower.on_battery` | `state-text`, `state-token` |  |
| `upower.device_count` | `state-value` | `raw` |
| `battery.percentage` | `state-text`, `state-value` | `raw`, `percent` |
| `battery.status` | `state-text`, `state-token` |  |
| `battery.warning` | `state-token` |  |
| `battery.ready` | `state-text`, `state-token` |  |
| `battery.type` | `state-text`, `state-token` |  |
| `battery.energy` | `state-value` | `raw`, `energy` |
| `battery.energy_capacity` | `state-value` | `raw`, `energy` |
| `battery.change_rate` | `state-value` | `raw`, `power` |
| `battery.time_to_empty` | `state-value` | `raw`, `duration` |
| `battery.time_to_full` | `state-value` | `raw`, `duration` |
| `battery.is_present` | `state-text`, `state-token` |  |
| `battery.health_percentage` | `state-value` | `raw`, `percent` |
| `battery.health_supported` | `state-text`, `state-token` |  |
| `battery.icon_name` | `state-text` |  |
| `battery.is_laptop_battery` | `state-text`, `state-token` |  |
| `battery.power_supply` | `state-text`, `state-token` |  |
| `battery.native_path` | `state-text` |  |
| `battery.model` | `state-text` |  |

## Power profiles

[Power Profiles](../HTMShell.Services.UPower/PowerProfiles.md) can be
unavailable even when battery readings are present. See
[profile names](../HTMShell.Services.UPower/PowerProfile.md) for text and tokens.

| Key | Element | Numeric formats |
| --- | --- | --- |
| `power_profile.availability` | `state-text`, `state-token` |  |
| `power_profile.current` | `state-text`, `state-token` |  |
| `power_profile.performance_available` | `state-text`, `state-token` |  |
| `power_profile.degradation` | `state-text`, `state-token` |  |
| `power_profile.hold_count` | `state-value` | `raw` |

## Audio

[PipeWire](../HTMShell.Services.PipeWire/PipeWire.md) publishes one
graph for the process. Pair counts with availability when an empty
graph and a disconnected service must look different.

| Key | Element | Numeric formats |
| --- | --- | --- |
| `pipewire.availability` | `state-text`, `state-token` |  |
| `pipewire.ready` | `state-text`, `state-token` |  |
| `pipewire.node_count` | `state-value` | `raw` |
| `pipewire.link_count` | `state-value` | `raw` |
| `pipewire.link_group_count` | `state-value` | `raw` |

[Default devices](../HTMShell.Services.PipeWire/Defaults.md) are the
current output (`sink`) and input (`source`). Configured devices are
preferences and may be different or missing. [Volume](../HTMShell.Services.PipeWire/Volume.md)
is a ratio: `1.25` formats as `125%`. Mute state is separate. A
`can_set_*`, `can_clear` or `can_monitor_peaks` reading reports a
capability only. It does not write a setting or start a monitor.

### Current speaker or output

| Key | Element | Numeric formats |
| --- | --- | --- |
| `pipewire.default_sink.status` | `state-text`, `state-token` |  |
| `pipewire.default_sink.name` | `state-text` |  |
| `pipewire.default_sink.nickname` | `state-text` |  |
| `pipewire.default_sink.description` | `state-text` |  |
| `pipewire.default_sink.media_class` | `state-text` |  |
| `pipewire.default_sink.raw_id` | `state-value` | `raw` |
| `pipewire.default_sink.audio_status` | `state-text`, `state-token` |  |
| `pipewire.default_sink.volume` | `state-value` | `raw`, `percent` |
| `pipewire.default_sink.mute_state` | `state-text`, `state-token` |  |
| `pipewire.default_sink.can_set_volume` | `state-text`, `state-token` |  |
| `pipewire.default_sink.can_set_mute` | `state-text`, `state-token` |  |
| `pipewire.default_sink.can_monitor_peaks` | `state-text`, `state-token` |  |

### Current microphone or input

| Key | Element | Numeric formats |
| --- | --- | --- |
| `pipewire.default_source.status` | `state-text`, `state-token` |  |
| `pipewire.default_source.name` | `state-text` |  |
| `pipewire.default_source.nickname` | `state-text` |  |
| `pipewire.default_source.description` | `state-text` |  |
| `pipewire.default_source.media_class` | `state-text` |  |
| `pipewire.default_source.raw_id` | `state-value` | `raw` |
| `pipewire.default_source.audio_status` | `state-text`, `state-token` |  |
| `pipewire.default_source.volume` | `state-value` | `raw`, `percent` |
| `pipewire.default_source.mute_state` | `state-text`, `state-token` |  |
| `pipewire.default_source.can_set_volume` | `state-text`, `state-token` |  |
| `pipewire.default_source.can_set_mute` | `state-text`, `state-token` |  |
| `pipewire.default_source.can_monitor_peaks` | `state-text`, `state-token` |  |

### Preferred output

| Key | Element | Numeric formats |
| --- | --- | --- |
| `pipewire.configured_sink.status` | `state-text`, `state-token` |  |
| `pipewire.configured_sink.name` | `state-text` |  |
| `pipewire.configured_sink.nickname` | `state-text` |  |
| `pipewire.configured_sink.description` | `state-text` |  |
| `pipewire.configured_sink.media_class` | `state-text` |  |
| `pipewire.configured_sink.raw_id` | `state-value` | `raw` |
| `pipewire.configured_sink.audio_status` | `state-text`, `state-token` |  |
| `pipewire.configured_sink.volume` | `state-value` | `raw`, `percent` |
| `pipewire.configured_sink.mute_state` | `state-text`, `state-token` |  |
| `pipewire.configured_sink.can_set_volume` | `state-text`, `state-token` |  |
| `pipewire.configured_sink.can_set_mute` | `state-text`, `state-token` |  |
| `pipewire.configured_sink.can_clear` | `state-text`, `state-token` |  |

### Preferred input

| Key | Element | Numeric formats |
| --- | --- | --- |
| `pipewire.configured_source.status` | `state-text`, `state-token` |  |
| `pipewire.configured_source.name` | `state-text` |  |
| `pipewire.configured_source.nickname` | `state-text` |  |
| `pipewire.configured_source.description` | `state-text` |  |
| `pipewire.configured_source.media_class` | `state-text` |  |
| `pipewire.configured_source.raw_id` | `state-value` | `raw` |
| `pipewire.configured_source.audio_status` | `state-text`, `state-token` |  |
| `pipewire.configured_source.volume` | `state-value` | `raw`, `percent` |
| `pipewire.configured_source.mute_state` | `state-text`, `state-token` |  |
| `pipewire.configured_source.can_set_volume` | `state-text`, `state-token` |  |
| `pipewire.configured_source.can_set_mute` | `state-text`, `state-token` |  |
| `pipewire.configured_source.can_clear` | `state-text`, `state-token` |  |
