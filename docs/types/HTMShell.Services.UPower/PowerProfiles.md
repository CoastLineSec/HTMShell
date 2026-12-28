# `PowerProfiles`

**Module:** `HTMShell.Services.UPower` | **Kind:** Native state source | **Scope:** Process

`PowerProfiles` presents state from `org.freedesktop.UPower.PowerProfiles`.

## State keys

| Key | Presentation |
| --- | --- |
| `power_profile.availability` | Text, token, and Boolean enable binding |
| `power_profile.current` | Text and token |
| `power_profile.performance_available` | Text, token, and Boolean enable binding |
| `power_profile.degradation` | Text and token |
| `power_profile.hold_count` | Value: `raw` |

Availability text and tokens are `available` and `unavailable`.

Performance availability text and tokens are `true`, `false`, or `unavailable`.
The Boolean projection indicates advertised support, not permission to
change a system setting. Boolean bindings are for manifest shells.
[Standalone buttons](../../guide/power-actions.md) automatically check
the service and each choice's availability, including Power saver and
Balanced. A missing battery, performance degradation or a hold doesn't
tell you which profiles are offered.

## Updates

Only service properties confirm the active profile. A successful write
triggers a fresh read. Losing Power Profiles clears stale profile state,
disables bound buttons and leaves UPower working. A timeout on the shared
bus connection can temporarily make both services unavailable.

One system bus connection is shared with UPower. Normal operation does not poll. HTMShell does not create or release holds.

## Usage

```html
<span id="profile"
      data-htm-element="state-token"
      data-htm-bind="power_profile.current"></span>
```

## See also

- [`PowerProfile`](PowerProfile.md)
- [`PerformanceDegradationReason`](PerformanceDegradationReason.md)
- [Power profile actions](../HTMShell.Actions/PowerProfile.md)
