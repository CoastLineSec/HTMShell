# Give a widget a live reading

Build one percentage display, then use it for the battery, speaker and
microphone. The panel picks a reading and a color for each copy. The
widget decides how to display it.

If you only need one reading, [put it directly in the panel](native-readings.md).
If you want to supply the entire element, [put it in a slot](widgets.md#supply-both-slots).
Use a **state input** when the widget should format the value itself.

## Start in one file

Save this as [minimal.html](../../examples/widget-readings/minimal.html):

```html
<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <title>Three levels</title>
  <style>
    body { margin: 0; font: 15px sans-serif; }
    header {
      display: flex; justify-content: center; align-items: center; gap: 24px;
      height: 100vh; background: #151925; color: white;
    }
  </style>
  <template data-htm-component="level-chip">
    <htm-input name="label" required></htm-input>
    <htm-input name="level" type="state-reference" value-type="number" required></htm-input>
    <style>
      .chip { display: flex; align-items: center; gap: 6px; }
      data { color: var(--accent); font-weight: bold; }
    </style>
    <div class="chip">
      <slot name="icon"></slot>
      <span data-htm-element="state-text" data-htm-bind="input.label"></span>
      <data data-htm-element="state-value" data-htm-bind="input.level" data-htm-format="percent"></data>
    </div>
  </template>
</head>
<body>
  <header id="bar" data-htm-surface="panel">
    <htm-state name="charge" source="battery.percentage" value-type="number"></htm-state>
    <htm-state name="sound" source="pipewire.default_sink.volume"></htm-state>
    <htm-state name="mic" source="pipewire.default_source.volume"></htm-state>

    <div style="--accent: #94efd2">
      <htm-use component="level-chip" input-label="Battery" input-level="state:charge">
        <span slot="icon">+</span>
      </htm-use>
    </div>
    <div style="--accent: #98ceff">
      <htm-use component="level-chip" input-label="Speaker" input-level="state:sound">
        <span slot="icon">♪</span>
      </htm-use>
    </div>
    <div style="--accent: #ffc49f">
      <htm-use component="level-chip" input-label="Microphone" input-level="state:mic">
        <span slot="icon">●</span>
      </htm-use>
    </div>
  </header>
</body>
</html>
```

With [HTMShell installed](running-from-source.md#local-install-and-rollback),
run these commands in the same directory:

```sh
htmshell-live minimal.html --validate-live
htmshell-live minimal.html --watch
```

You should see three labels and their readings. A **dash** means the
measurement isn't available. It doesn't mean an empty battery or a volume
of zero. Real zero displays as **0%**. Stop the panel with Ctrl+C.

Follow the speaker reading:

1. The panel names the default speaker volume `sound` in `htm-state`.
2. The second copy passes `state:sound` to the widget's `level` input.
3. The widget requires a live number. Its `data` element reads
   `input.level` and displays that number as a percentage.

Why does only the battery declaration say `value-type="number"`? The
battery offers **text or a number**. Choose the number so the widget can
format it. Speaker and microphone volumes offer **only a number**, so
the panel can omit the type. Always specify the type on the widget input.

A charge of `75` and a volume of `0.75` both display as **75%**.
The widget uses the units of the reading you pass. Don't multiply the
numbers yourself. A volume of `1.25` displays as **125%**.

## Bring your own artwork

Use your checkout or choose **Code > Download ZIP** in the
[HTMShell repository](https://github.com/CoastLineSec/HTMShell) and unpack it.
From [examples/widget-readings](../../examples/widget-readings), copy
`meters` and `art` next to your HTML file. Only the library needs a manifest.
Your folder might look like this:

```text
desktop.html
meters/
  shell.json
  widgets.html
  face.css
art/
  battery.svg
  speaker.png
  mic.svg
```

Add this link inside `head`:

```html
<link rel="htm-library" href="meters" data-htm-alias="ui" data-htm-package="org.example.meters">
```

Place these declarations **before any visible content** directly inside
your panel. If you already declared `sound`, don't repeat it.

```html
<htm-state name="sound" source="pipewire.default_sink.volume"></htm-state>
<htm-resource name="speaker" src="art/speaker.png"></htm-resource>
```

Put this where you want the widget to appear. Allow 154 by 52 pixels for
the widget. A panel with `data-htm-thickness="72"` leaves room above and below it.

```html
<div style="--accent: #98ceff">
  <htm-use component="ui.level-chip" input-label="Speaker"
           input-level="state:sound" input-icon="resource:speaker"></htm-use>
</div>
```

Try [imported.html](../../examples/widget-readings/imported.html) for a
complete panel with all three copies. Run `htmshell-live imported.html --watch`
in the example directory. Try these changes one at a time:

- Replace `art/speaker.png` in the declaration with the path to your own
  [local image](widget-images.md). The library accepts raster images and
  simple SVGs. A square icon works best.
- Change the label to **Headphones** and the wrapper color to `#ffc4ee`.
  Optionally set `--tint` on that wrapper to change its background.
- Change the second widget to `input-level="state:mic"`. Two copies now
  follow the microphone setting. Neither changes a device setting.

You haven't changed a single library file. Inside
[Meters](../../examples/widget-readings/meters/widgets.html), `level-chip`
forwards its live number and image to `meter-face`:

```html
<htm-use component="meter-face" input-value="input:level" input-image="input:icon">
  <span data-htm-element="state-text" data-htm-bind="input.label"></span>
</htm-use>
```

The colon in `input:level` **passes** the input to a child. The dot in
`input.label` **reads** the label in the current widget, here as content
for the child's slot. The child formats `input.value`. Neither widget
has to know which device, file or panel you chose.

## Recover from a wrong assignment

In a copy of `imported.html`, add this beside the existing declarations:

```html
<htm-state name="devices" source="upower.device_count"></htm-state>
```

Save the file. This declaration by itself doesn't subscribe to anything.
Now change only `input-level="state:sound"` to `input-level="state:devices"`.
The count is a number, but it isn't a percentage. The terminal reports
the incompatible reading and format. All panels keep the previous working
bindings. Restore `input-level="state:sound"` and save. The shell retries
automatically. On the very first launch there's no previous desktop to keep.

## Try Loft

Keep [desktop.html](../../examples/widget-readings/desktop.html),
[theme.css](../../examples/widget-readings/theme.css), `meters` and `art`
together. Run `htmshell-live desktop.html --watch`.

- The panel shows the local clock, three color-coded levels and **Details**.
  At widths up to 770 logical pixels, open **Details** to see the levels.
- Each display has its own card. The same imported widget appears in both
  the panel and the card. Each surface names its own readings and images.
  Try changing the speaker icon on just the card.
- The inline `device-note` shows the device description and mute status.
  It uses the same mute key twice: `string` supplies the words and `token`
  colors the dot. A muted device can still have a nonzero volume.
- Look for the battery status beside the battery level. A desktop with
  no battery can still report a power profile. Click **Close** to dismiss
  the card. Reopening it shows current readings.

See the [widget input rules](../types/HTMShell/HtmlWidget.md#live-reading-inputs)
and [available sources and formats](../types/HTMShell/HtmlReading.md).
