# `PowerProfile`

**Module:** `HTMShell.Actions` | **Kind:** Action group | **Scope:** Process

Power profile actions request one profile from Power Profiles.

## Actions

| Action | Effect |
| --- | --- |
| `power_profile.set_power_saver` | Request power saver |
| `power_profile.set_balanced` | Request balanced |
| `power_profile.set_performance` | Request performance |

Actions may originate from a panel or mapped overlay. They do not accept `data-htm-target`. An unavailable service rejects every request. Performance is also rejected when `power_profile.performance_available` is false.

With no change pending, selecting the current profile sends no request.
While one request is in flight, only the latest different selection waits.
Selecting the in-flight profile again cancels that waiting selection.
After a successful write, HTMShell checks fresh service properties before
deciding whether the waiting selection still needs a request.

A denied write does not change the confirmed profile. Stale replies are
ignored. Service loss, a request timeout, or failure to read the profile
after a successful write clears stale state and discards queued selections.
HTMShell does not automatically retry a failed write.

## Usage

```html
<button id="performance"
        data-htm-element="action-button"
        data-htm-action="power_profile.set_performance"
        data-htm-enabled-bind="power_profile.performance_available">
  Performance
</button>
```

HTMShell does not create or release profile holds and does not provide a Polkit agent.

## See also

- [`action-button`](../HTMShell.Elements/action-button.md)
- [`PowerProfiles`](../HTMShell.Services.UPower/PowerProfiles.md)
