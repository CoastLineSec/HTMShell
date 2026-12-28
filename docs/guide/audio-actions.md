# Mute the speaker or microphone

Use an ordinary button in a standalone HTML file. You don't need a
manifest, script or Details card.

**These controls change your actual default devices.** Toggling a muted
microphone can unmute it. If you only want to display the state, use a
[read-only indicator](native-readings.md#speaker-and-microphone) instead.
The microphone reading describes the selected PipeWire device. It doesn't
tell you whether an application is recording or guarantee hardware privacy.

## Start with two buttons

Save this as [minimal.html](../../examples/audio-actions/minimal.html).
For just the speaker, remove the second button.

```html
<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <title>Audio controls</title>
  <style>
    body { margin: 0; }
    header { display: flex; align-items: center; justify-content: center; gap: 8px; height: 100vh; }
  </style>
</head>
<body>
  <header id="bar" data-htm-surface="panel">
    <button id="speaker" type="button" data-htm-element="action-button"
            data-htm-action="pipewire.audio.toggle_mute"
            data-htm-target="pipewire.default_sink">Toggle speaker mute</button>
    <button id="microphone" type="button" data-htm-element="action-button"
            data-htm-action="pipewire.audio.toggle_mute"
            data-htm-target="pipewire.default_source">Toggle mic mute</button>
  </header>
</body>
</html>
```

Check the file without opening a panel. Then launch it when you're ready
to use the buttons:

```sh
htmshell-live minimal.html --validate-live
htmshell-live minimal.html
```

Only activating a button requests a change. Loading the file, hovering,
opening a card or reconnecting a device does not. Leave space between
buttons so clicks in the gaps can pass through. A panel never takes
keyboard focus. Stop the shell with Ctrl+C.

### Choose what the button does

| `data-htm-action` | Request |
| --- | --- |
| `pipewire.audio.mute` | Mute. If already muted, stay muted. |
| `pipewire.audio.unmute` | Unmute. If already unmuted, stay unmuted. |
| `pipewire.audio.toggle_mute` | Invert the most recent mute state reported by PipeWire. |

All three require `data-htm-target`. Use `pipewire.default_sink` for the
actual default output (which might be headphones), or `pipewire.default_source`
for the actual default input. You cannot target a device by name, node ID
or configured preference. To avoid accidentally unmuting a microphone,
offer a **Mute** button instead of a toggle:

```html
<button id="silence" type="button" data-htm-element="action-button"
        data-htm-action="pipewire.audio.mute"
        data-htm-target="pipewire.default_source">Mute microphone</button>
```

### Show what's happening

The button's label is yours to write. To show the actual state, add a
reading, for example just before the speaker button in `minimal.html`:

```html
<span id="status" data-htm-element="state-text"
      data-htm-bind="pipewire.default_sink.mute_state"></span>
```

This text follows PipeWire, not your clicks. It can read **Muted**,
**Unmuted** or **Unavailable**. A device can be muted at 75% volume or
unmuted at 0%. Neither a percentage nor a disabled button tells you the
mute state. A reading never grants permission to change anything.

## Reuse one button

Open [reusable.html](../../examples/audio-actions/reusable.html). Its
`audio-pill` template takes a label, a read-only status and permission
to perform exactly one action. The panel declares both devices before
the first visible content. Here's just the speaker:

```html
<htm-state name="speaker-status" source="pipewire.default_sink.mute_state" value-type="string"></htm-state>
<htm-action name="speaker-mute" source="pipewire.audio.toggle_mute" target="pipewire.default_sink"></htm-action>

<htm-use component="audio-pill" input-label="Speaker"
         input-status="state:speaker-status" input-press="action:speaker-mute"></htm-use>
```

The microphone copy has its own label, reading and action. Keep each
reading paired with the matching target: the two inputs are independent.
The widget reads `input.status` and its button invokes `input:press`.
It cannot choose a device, override the action or look up another
permission. See [how to pass an action](../types/HTMShell/HtmlWidget.md#action-inputs).

### Import a control

Keep [imported.html](../../examples/audio-actions/imported.html),
[controls](../../examples/audio-actions/controls) and
[art](../../examples/audio-actions/art) together. Run
`htmshell-live imported.html`. The desktop chooses the speaker PNG,
microphone SVG, readings and actions. In the [library templates](../../examples/audio-actions/controls/widgets.html),
`audio-button` passes the action to `button-face` with
`input-press="input:press"`. The artwork and typed readings travel the
same way. The parent renders the label into a slot: writing
`input-label="input:label"` would pass those literal characters.

## Try Cadence

Copy the [audio-actions folder](../../examples/audio-actions) and run
`htmshell-live desktop.html --watch` inside it. The two dark buttons
toggle mute. **Details** opens a card on just that screen. The card has
separate Mute and Unmute buttons per device, battery status and a power
profile reading. Unlike the card, a device's mute state is shared across
screens. On narrow screens the panel drops details to keep the device
names and mute text clear. Below 336 logical pixels use the card instead.
To choose the breakpoints in the desktop, set custom properties like
`--button-width` and `--icon-display` in the desktop's media queries.
The [scoped style](../../examples/audio-actions/controls/face.css)
inherits these settings for each display. A library can also set its
own [viewport media queries](../types/HTMShell/HtmlWidget.md#adapt-a-widget-to-the-surface)
directly in its button stylesheet.

When the compositor gives the card keyboard focus, use Tab and Shift+Tab
to select an enabled button. Enter or Space activates it once. Escape
closes the card. The Close button stays outside the scrolling content.
An audio button cannot replace Details or Close.

Try editing a copy while Details stays open:

1. Change `--iris` in [theme.css](../../examples/audio-actions/theme.css)
   and save. The branding and Details and Close buttons should change color.
2. In **one save** of [desktop.html](../../examples/audio-actions/desktop.html),
   change `input-label="Speaker"` to `input-label="Output"` and mistype
   the `out` action's target as `pipewire.configured_sink`. The shell
   reports the invalid target. The label stays **Speaker** and the clock
   keeps running.
3. Correct just that target to `pipewire.default_sink`. **Output** should
   now appear without restarting.

Labels, images, styles, compatible readings and library edits can reload.
Restart after adding or removing a button, changing an operation or
authorized role, or changing how the control is identified. A system
default change needs no restart.

## Availability and confirmation

A direct or reusable button starts disabled until PipeWire identifies
the current default, reports its mute state and allows changes. HTMShell
checks the role's `can_set_mute` automatically. Don't write
`data-htm-enabled-bind` in standalone HTML. A literal `disabled` attribute,
even `disabled="false"`, keeps the button disabled. A missing service
doesn't invalidate the file. Other controls keep working and eligible
devices recover automatically.

You can style `button:disabled` and the runtime's request feedback on the
button (`data-htm-state`). `idle`, `pending`, `failed` and
`unavailable` are not mute readings. In Cadence, a yellow border means
pending, pink means failed. A disabled button may still show a known
read-only state.

```css
button[data-htm-state="pending"] { border-color: #ffca4d; }
button[data-htm-state="failed"] { border-color: #ff7687; }
```

- Press and release on the same enabled button. A change of default,
  device removal, lost eligibility, disconnection or successful document
  replacement cancels a held press. Even switching away and back cancels it
  if HTMShell observed the switch. A replacement with the same name or
  device number is still a new device. Start a new click. An unrelated
  level change doesn't cancel a valid press.
- A request never changes the displayed mute reading by itself. PipeWire
  must report the change. An already satisfied Mute or Unmute needs no
  write if nothing conflicts. Two toggles before a new reading request the
  **same** change, not a change followed by an undo.
- Buttons for the same device share one outstanding mute write. Only the
  latest conflicting request can follow it, after confirmation and another
  validity check. A request matching the outstanding write clears that
  follow-up. A retired control can't send a queued request. A denied write
  or a confirmation timeout (two seconds) can show as failed.
- HTMShell can check only changes it has observed. It can't retract a write
  already submitted to PipeWire. Later reports can still update the reading.

## Troubleshooting

| Symptom | Check |
| --- | --- |
| Invalid target | Use the actual default role on the direct button or on the surface's `htm-action`, not a configured default or a widget's inner button. |
| Expected an action reference | Pass `action:name` from this surface, not `state:name`. Forward only through another required action input. |
| Button stays disabled | Remove an accidental `disabled`. Check that the default exists and is writable. The shell can display a reading even on a read-only device. |
| Missed click after switching devices | Release, check the current device and click again. |
| Want a volume slider or device list? | Use the [manifest audio guide](audio.md). Direct mute buttons in manifests still need explicit matching availability bindings. |

Standalone audio actions do not set volume, change routes, select devices,
set preferences, control streams or channels, or start peak monitoring.
See [PipeWire audio actions](../types/HTMShell.Actions/PipeWireAudio.md)
for the distinction between standalone and manifest controls.
