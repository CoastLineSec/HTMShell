# `PowerProfile`

**Module:** `HTMShell.Actions` | **Kind:** Action group | **Scope:** Process

Power profile actions request one profile from Power Profiles.

## Actions

| Action | Effect |
| --- | --- |
| `power_profile.set_power_saver` | Request power saver |
| `power_profile.set_balanced` | Request balanced |
| `power_profile.set_performance` | Request performance |

Actions may originate from a panel or mapped overlay. They never accept
`data-htm-target`. No action accepts a profile parameter.

## Standalone HTML

```html
<button id="normal" type="button" data-htm-element="action-button"
        data-htm-action="power_profile.set_balanced">Balanced</button>
```

No availability binding is required or allowed. Each choice is disabled
until the service is available, has a current owner and advertises that
exact profile. Permission to change the profile is still a decision
for the system. An explicit HTML `disabled` remains effective.

For a widget, declare the same operation on the surface with
`<htm-action name="normal" source="power_profile.set_balanced"></htm-action>`
and pass `action:normal` to a required
[action-reference input](../HTMShell/HtmlWidget.md#action-inputs).
Omit `target` entirely, even on an unused declaration.
See [standalone profile examples](../../guide/power-actions.md).

## Confirmation and ownership

With no change pending, selecting the current profile sends no request.
While one request is in flight, only the latest different selection waits.
Selecting the in-flight profile again cancels that waiting selection.
After a successful write, HTMShell checks fresh service properties before
deciding whether the waiting selection still needs a request.

The confirmed [current profile](../HTMShell.Services.UPower/PowerProfile.md)
can differ from the requested profile. On standalone buttons,
`data-htm-state` reports request feedback, not the current profile:

| State | Meaning |
| --- | --- |
| `idle` | No pending request or failure feedback on this control |
| `pending` | A request from this control is in flight or waiting |
| `failed` | The request failed or the requested selection wasn't confirmed |
| `unavailable` | The service or choice isn't available |

An observed change of service owner or connection, or loss of this
choice's eligibility, cancels a standalone press even if support returns.
Requests go to the observed service's unique D-Bus owner. Closing the
originating overlay, retiring its output or replacing the document
discards its waiting request. A second button for the same choice
doesn't take over the first one's request. A submitted request cannot
be recalled. Displayed state follows authoritative service updates.

A denied write does not itself change the confirmed profile. Stale replies are
ignored. Service loss, a request timeout, or failure to read the profile
after a successful write clears stale state and discards queued selections.
HTMShell does not automatically retry a failed write.

## Manifest packages

Existing manifest shells can specify `data-htm-enabled-bind`.
An unavailable service rejects every request. Performance is also
rejected when `power_profile.performance_available` is false.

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
