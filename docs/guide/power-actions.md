# Choose a power profile

Give your panel three choices. HTMShell enables only the ones the
[Power Profiles service](../types/HTMShell.Services.UPower/PowerProfiles.md)
currently offers. A desktop without a battery can still offer power profiles.

## Start with three choices

Save this as [minimal.html](../../examples/power-actions/minimal.html):

```html
<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <title>Power profiles</title>
  <style>
    body { margin: 0; font: 14px sans-serif; }
    header {
      height: 100vh; display: flex; align-items: center; justify-content: center;
      gap: 8px; background: #f2f6f9; color: #142a36;
    }
    button { font: inherit; }
    @media (max-width: 560px) {
      header { flex-wrap: wrap; gap: 4px; }
      #current { width: 100%; text-align: center; }
    }
  </style>
</head>
<body>
  <header id="bar" data-htm-surface="panel" data-htm-thickness="64">
    <span id="current" data-htm-element="state-text" data-htm-bind="power_profile.current"></span>
    <button id="save" type="button" data-htm-element="action-button"
            data-htm-action="power_profile.set_power_saver">Power saver</button>
    <button id="balanced" type="button" data-htm-element="action-button"
            data-htm-action="power_profile.set_balanced">Balanced</button>
    <button id="performance" type="button" data-htm-element="action-button"
            data-htm-action="power_profile.set_performance">Performance</button>
  </header>
</body>
</html>
```

```sh
htmshell-live minimal.html --validate-live
htmshell-live minimal.html --watch
```

Validation doesn't select a profile. Clicking an enabled button requests
a change to the **system's** profile, not just this panel. The label
displays the actual profile reported by the service, including changes
made by other applications. If you only need the label, keep the
[reading](native-readings.md#power-profile-and-time) and omit the buttons.

| Button | `data-htm-action` | Service value |
| --- | --- | --- |
| Power saver | `power_profile.set_power_saver` | `power-saver` |
| Balanced | `power_profile.set_balanced` | `balanced` |
| Performance | `power_profile.set_performance` | `performance` |

These names are complete. Don't add a target, even an empty one, a
profile parameter or a `data-htm-enabled-bind`. The service's presence
doesn't guarantee all three choices. HTMShell checks each independently,
both on a panel and in an open card. An HTML `disabled` attribute
continues to disable that button even if the choice is available.

## Reuse one button

Put a template in `head`:

```html
<template data-htm-component="profile-button">
  <htm-input name="label" required></htm-input>
  <htm-input name="press" type="action-reference" required></htm-input>
  <button type="button" data-htm-element="action-button" data-htm-action="input:press">
    <span data-htm-element="state-text" data-htm-bind="input.label"></span>
  </button>
</template>
```

Declare each choice at the start of its own surface, before any visible
content.

### Give each instance one grant

```html
<header id="bar" data-htm-surface="panel">
  <htm-action name="save" source="power_profile.set_power_saver"></htm-action>
  <htm-action name="normal" source="power_profile.set_balanced"></htm-action>
  <htm-use component="profile-button" input-label="Power saver" input-press="action:save"></htm-use>
  <htm-use component="profile-button" input-label="Balanced" input-press="action:normal"></htm-use>
</header>
```

In [reusable.html](../../examples/power-actions/reusable.html), the
`power_profile.current` token sets the active button's colors through CSS
custom properties. The `htm-action` passes permission to request one
specific change. A reading doesn't grant that permission. The widget
can't pick a different operation or supply its own target.

## Import a control

Copy [imported.html](../../examples/power-actions/imported.html),
[controls](../../examples/power-actions/controls) and
[art](../../examples/power-actions/art) together. Run
`htmshell-live imported.html`. The desktop imports `ui.profile-strip`
and supplies three local images, a read-only profile token and three
separate actions. Only the library needs a manifest.

In the [library templates](../../examples/power-actions/controls/widgets.html),
the strip forwards each action to a specific child, for example
`input-press="input:save"`. The leaf button consumes `input:press`.
Change the caller's artwork or styles without changing the grant.
[Action inputs](../types/HTMShell/HtmlWidget.md#action-inputs) have no
defaults, arguments or runtime lookup.

## Try Solstice

Keep the [whole directory](../../examples/power-actions) together and
run `htmshell-live desktop.html --watch`. On a wide screen the panel
shows a clock, three profile choices, two default-device mute toggles and
**Details**. Below 1080 logical pixels the profile strip moves out of the
panel; open Details to use the same library there. The desktop uses
[document breakpoints](../../examples/power-actions/theme.css) and
inherited properties to resize the imported buttons.

The card shows the confirmed profile, battery and power source. Tab
starts on Close, then visits eligible profile choices in order. Use
Shift+Tab to go back, Enter or Space to request a change and Escape to
dismiss the card. Each display owns its card, but the profile is shared.
The [audio buttons](audio-actions.md) toggle mute on the actual default
devices. Microphone status reports the selected PipeWire device, not a
hardware privacy guarantee.

## Read the feedback

The green tile follows the **confirmed** active profile. An amber button
means pending, a pink border means failed and a dim button is unavailable.
None of these is an active profile reading. Style
`button[data-htm-state="pending"]`, `button[data-htm-state="failed"]`
and `button:disabled` separately. For reusable buttons use scoped styles.
Idle means no pending feedback, not necessarily the active choice.

Only fresh service properties confirm the active profile. A successful
write alone isn't confirmation. Another choice can remain active and
the requesting control can show `failed` despite a successful write. A
denied write doesn't change the reading and isn't retried automatically.

All displays share one in-flight selection. With no pending change,
selecting the current profile does nothing. During a request, the latest
different choice replaces any waiting choice. Selecting the in-flight
choice again clears that alternative. A waiting choice must still be
authorized, supported and necessary when the first request completes.

For example, if Power saver is in flight, tapping Performance and then
Balanced keeps only Balanced waiting. Tapping Power saver again instead
cancels that waiting request. A second copy of the same button doesn't
take ownership of an existing request.

Closing the originating card, replacing the document or removing its
output retires queued intent. If the service owner changes or support is
lost during a press, release and click again. Recovery doesn't revive an
old press. HTMShell can react only to changes it observes. It can't undo
a request already sent.

## Troubleshooting

| Symptom | Check |
| --- | --- |
| All choices disabled at startup | Wait for the service's first valid report. If it's absent, other controls still work. Recovery is automatic. |
| One choice unavailable | Check whether the service advertises that choice and remove any unintended HTML `disabled`. A hold or a performance limit isn't a list of supported profiles. |
| Active label differs from the choice | Read the service's actual selection. Check for failure feedback, permission denial or a change by another app. |
| Service lost | Losing Power Profiles alone leaves UPower active. A timeout on their shared connection can temporarily interrupt both. |
| Invalid action | Use the exact names above, no `target` or parameters. Give a widget `action:name` from its own surface, not `state:name`. |
| Edit didn't appear | Invalid edits keep the last working desktop on every display. Fix the invalid declaration and save again. Changing an existing button's operation or adding or removing controls requires a restart; compatible labels, styles, images and readings can reload. |

A profile button cannot replace a required opener or Close button.
The [64-button file limit](../types/HTMShell/HtmlWidget.md#limits-and-editing)
includes disabled and expanded controls. HTMShell doesn't create profiles,
manage holds, change CPU governors or charge limits, provide an authentication
agent or expose arbitrary D-Bus calls. For the existing manifest syntax,
see [Power state](power.md#power-profiles).
