# `state-value`

**Module:** `HTMShell.Elements` | **Kind:** Built-in element

`state-value` presents typed numeric state in a semantic `data` element.

## Usage

This works in both [standalone HTML](../HTMShell/HtmlReading.md)
and manifest shells:

```html
<data id="battery-energy"
      data-htm-element="state-value"
      data-htm-bind="battery.energy"
      data-htm-format="energy"></data>
```

## Members

| Item | Requirement |
| --- | --- |
| Allowed tag | `data` |
| `id` | Required on ordinary root bindings |
| `data-htm-local-id` | Required on ordinary repeat descendants; component consumers use internal identities |
| `data-htm-bind` | Required typed numeric key |
| `data-htm-format` | Optional, defaults to `raw` |
| `value` | Runtime-owned |

Authors cannot provide `value`. The runtime updates text and `value` incrementally. Unknown values display the unknown marker and have no `value`.

Formats are:

| Format | Display |
| --- | --- |
| `raw` | Canonical number without a unit |
| `percent` | Rounded whole percentage plus `%` |
| `energy` | One decimal place plus `Wh` |
| `power` | One decimal place plus `W` |
| `duration` | Compact seconds, minutes, hours, or days |

The binding determines which formats are valid. Literal component numbers support only `raw`. Numeric [state-reference inputs](../HTMShell.Component/StateReferenceInput.md#percentage-format) also support `percent` for battery charge, battery health, and default or configured PipeWire volume. The same format works for [device rows](repeat.md#component-device-rows) bound to `item:percentage` and [channel rows](repeat.md#component-channel-rows) bound to `item:volume`.

PipeWire volume treats `1.0` as 100 percent and preserves amplification above that value. Negative durations, nonfinite numbers, and out-of-domain battery percentages are rejected.

## See also

- [`repeat`](repeat.md)
- [Display device](../HTMShell.Services.UPower/DisplayDevice.md)
