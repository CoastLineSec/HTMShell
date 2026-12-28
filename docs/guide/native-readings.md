# Show native readings in one HTML file

Start with a battery indicator, or [skip to audio](#speaker-and-microphone)
if you're on a desktop without a battery. Each example runs on its own.
You don't need a manifest, scripts or a separate service configuration.

## Battery indicator

Save this as [battery.html](../../examples/native-readings/battery.html):

```html
<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <title>Battery</title>
  <style>
    body { margin: 0; font: 15px sans-serif; }
    header {
      display: flex; align-items: center; justify-content: center;
      gap: 10px; height: 100vh; color: white; background: #102b33;
    }
    data { color: #81ead0; }
    data:not([value]) { color: #ffd3a5; }
  </style>
</head>
<body>
  <header id="bar" data-htm-surface="panel">
    <span id="status" data-htm-element="state-text" data-htm-bind="battery.status"></span>
    <data id="charge" data-htm-element="state-value"
          data-htm-bind="battery.percentage" data-htm-format="percent"></data>
  </header>
</body>
</html>
```

Check the file, then open it on your Wayland desktop:

```sh
htmshell-live battery.html --validate-live
htmshell-live battery.html --watch
```

[Running from source?](running-from-source.md#run-a-single-html-file)
Validation checks your markup without needing a battery or a desktop.
The live panel reads the current aggregate battery, not an individual
peripheral. Stop it with Ctrl+C before starting another example.

- **Charging 75%** is one possible reading. The `span` displays the status
  text; the `data` element displays the number with its unit.
- **No battery** means the service is available but doesn't report a
  battery. **Battery unavailable** means HTMShell can't get that state.
  Neither means the battery is empty.
- A dash in the number's place means the measurement isn't known.
  `data:not([value])` styles that case. A real **0%** still has a
  `value`. Don't add a percent sign after the element yourself.

## Speaker and microphone

Try [audio.html](../../examples/native-readings/audio.html). Copy just
this part into an existing panel to show the speaker:

```html
    <div id="output" data-htm-element="state-token" data-htm-bind="pipewire.default_sink.mute_state">
      Speaker
      <data id="speaker" data-htm-element="state-value"
            data-htm-bind="pipewire.default_sink.volume" data-htm-format="percent"></data>
      <span id="speaker-mute" data-htm-element="state-text" data-htm-bind="pipewire.default_sink.mute_state"></span>
    </div>
```

`default_sink` means the current output. For the microphone, replace
all three occurrences with `default_source`, change the label and
give the three elements fresh IDs. The default may be a virtual device.

The volume is a setting, not a sound meter. The `percent` format displays
a PipeWire volume of `0.75` as **75%** and `1.25` as **125%**. A muted
speaker can still have a setting of 75%. Reading the microphone setting
doesn't record audio or tell you whether another program is recording.

The two uses of `mute_state` do different jobs. One shows text, the other
lets you style the whole group. Add these rules inside your `style` block:

```css
[data-htm-state="muted"] { color: #ffd3a5; }
[data-htm-state="unavailable"] { color: #b3c5c7; }
```

If you change mute in your usual audio controls, the text and color
follow the device. Clicking the reading itself doesn't change the setting.
For an actual control, [add a mute button](audio-actions.md).

## Power profile and time

[profile.html](../../examples/native-readings/profile.html) puts your
current power mode next to the local time. Here is the panel content:

```html
    <time id="local" data-htm-element="clock-text" data-htm-format="%H:%M"></time>
    <div id="mode" data-htm-element="state-token" data-htm-bind="power_profile.current">
      <span id="profile" data-htm-element="state-text" data-htm-bind="power_profile.current"></span>
    </div>
```

The profile can be unavailable even on a laptop that shows a charge.
To request a change, [add separate profile buttons](power-actions.md).
Change the format to `%H:%M:%S` to show seconds. See [clocks and dates](clock.md).

## Try Tide

Copy [desktop.html](../../examples/native-readings/desktop.html) by itself
and run `htmshell-live desktop.html --watch`. The bar shows local time,
output volume, input volume and battery charge. Click **Details** for the
device names, mute readings, battery status and power profile. **Close**
dismisses the card on that display. No device settings are changed.
At widths of 560 logical pixels or less the bar keeps just the clock
and **Details**. All the readings are still available in the card.

Keep growing content like device names in a separate, scrollable section
below Close. Leave space for the longest status, not just the one on your
computer. See [how the card handles layout changes](../types/HTMShell/HtmlOverlay.md#layout-with-changing-readings).

## Edit a reading

1. In a copy of `battery.html`, change `#102b33` to `#452545` and
   `battery.percentage` to `upower.device_count` in the same save.
   Leave `percent` in place. A device count isn't a percentage, so
   HTMShell rejects both changes. The original bar keeps running.
2. Restore `battery.percentage` and save. The new background should
   appear automatically. Correcting the name fixes the format mismatch.

Look up the [supported readings and formats](../types/HTMShell/HtmlReading.md)
before changing a key. If a service disconnects, a valid binding stays
in place and follows its return without a file edit. If you want to
reuse the surrounding design, put the reader in a [widget slot](widgets.md).
The reader stays part of your panel or card. If you want the widget
to choose the format instead, [pass a live reading](widget-readings.md).
