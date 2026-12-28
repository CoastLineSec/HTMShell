# Power state

HTMShell reads UPower and Power Profiles through one event-driven system bus connection. Both services are optional.

Try the [standalone HTML examples](native-readings.md) to read charge and
profile without a manifest. You can also [choose a profile](power-actions.md)
from standalone HTML. Use a manifest for device lists and hold rows.

## Aggregate state

The aggregate display device provides the `battery.*` keys. `upower.on_battery` distinguishes battery power, external power, and an unavailable service.

```html
<span id="power-source"
      data-htm-element="state-text"
      data-htm-bind="upower.on_battery"></span>
<data id="battery-level"
      data-htm-element="state-value"
      data-htm-bind="battery.percentage"
      data-htm-format="percent"></data>
```

A desktop without a battery reports `No battery`. Missing UPower reports `Battery unavailable`. Neither state stops the shell.
In both cases `battery.percentage` displays a dash as text and reports an unknown numeric value. A present battery can report a fractional numeric percentage even when the text rounds to a whole percent.

For a [reusable percentage widget](components.md#reusable-percentage-widget),
pass `battery.percentage` or `battery.health_percentage` as a numeric state
reference. Both are already in percentage points: `75` displays as `75%`.

## Devices

Use a standard inert `template` to render every connected UPower device:

```html
<ul>
  <template id="device-row"
            data-htm-element="repeat"
            data-htm-source="upower.devices">
    <li>
      <span data-htm-element="state-text"
            data-htm-local-id="model"
            data-htm-bind="item.model"></span>
      <data data-htm-element="state-value"
            data-htm-local-id="percentage"
            data-htm-bind="item.percentage"
            data-htm-format="percent"></data>
    </li>
  </template>
</ul>
```

The repeat is keyed by service generation and device identity. Insertions,
removals, moves, and property changes preserve unchanged items. UPower rows
are read-only and cannot contain another repeat. To reuse a row across
surfaces, see [typed component rows](../types/HTMShell.Elements/repeat.md).

Removing a device retires its outstanding property reads. A delayed response
cannot fill in a replacement row, even if the system reuses the device path.
HTMShell accepts successful replies only from the expected service owner
and tracks owner changes through the system bus.

## Power profiles

When choices change quickly, [the latest selection](../types/HTMShell.Actions/PowerProfile.md)
supersedes any queued choice. No button changes the displayed profile directly.

`power_profile.current` presents the active profile. In standalone HTML,
use [targetless profile buttons](power-actions.md) without an enabled
binding. HTMShell checks each advertised choice independently. In a
**manifest shell**, you can specify an availability binding:

```html
<button id="performance"
        data-htm-element="action-button"
        data-htm-action="power_profile.set_performance"
        data-htm-enabled-bind="power_profile.performance_available">
  Performance
</button>
```

The button is disabled when performance is unavailable. HTMShell waits for confirmed service state instead of changing the binding optimistically. It does not create or release profile holds.

`power_profile.holds` is a second repeat source with `item.profile`, `item.application_id`, and `item.reason`.

See the tracked [`examples/power`](../../examples/power/) shell and the [`UPower` reference](../types/HTMShell.Services.UPower/README.md).
