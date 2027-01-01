# Build a clock panel in one HTML file

Save the file below and run it with `htmshell-live`. No manifest, other
files, or web browser are needed. If you don't have the executable on your
`PATH`, [build and run from source](running-from-source.md#run-a-single-html-file)
instead. Launching a panel requires a Wayland desktop with layer shell.

## Save as desktop.html

```html
<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <title>Clock</title>
  <style>
    html, body { margin: 0; height: 100%; }
    header {
      height: 100%;
      display: flex;
      align-items: center;
      justify-content: center;
      background: #162233;
      color: #f5f7ff;
    }
  </style>
</head>
<body>
  <header id="bar" data-htm-surface="panel">
    <time id="local-time" data-htm-element="clock-text" data-htm-format="%H:%M"></time>
  </header>
</body>
</html>
```

## Run the panel

From the folder containing `desktop.html`:

```sh
htmshell-live desktop.html
```

Look for the local time in a dark bar at the top of each eligible display.
The time advances at minute boundaries. The bar doesn't take focus or
intercept clicks. Stop it with Ctrl+C in the terminal that launched it.

The `header` is the panel because it has `data-htm-surface="panel"`. Its
`id` names the surface. The `time` element has its own ID and uses the
native [clock](clock.md). CSS controls the content, not the amount of
desktop space reserved. See the [panel attributes](../types/HTMShell/HtmlPanel.md)
to move the bar or change its height.

For a battery level, volume or power profile next to the clock,
[add a native reading](native-readings.md). These are read-only and
don't take pointer input.

## Edit and recover

Check the file without opening any windows, then launch it in watch mode:

```sh
htmshell-live desktop.html --validate-live
htmshell-live desktop.html --watch
```

The first command should report `html_result=valid`, one template and
`input=passive`. The second keeps running while you edit the file.

1. Change `%H:%M` to `%H:%M:%S` and save. You should see seconds ticking.
2. Try `%H:%M:%` with a trailing percent sign. Save and read the error in
   the terminal. The last working clock should keep ticking.
3. Restore `%H:%M` and save. The seconds should disappear. Change
   `#162233` to `#382252` to try another background.

Watch mode follows the HTML file, [linked stylesheets](#link-a-local-stylesheet)
and [local images](#show-a-local-image),
including saves that replace a file by rename. Keep the HTML directory in
place. Normal launches don't watch for changes. Validation checks the
surface declarations, clocks, reading keys and formats, button targets,
widgets, stylesheet links and images,
not whether every CSS property will paint as expected.

| Edit | How to apply it |
| --- | --- |
| Change CSS, add or remove a stylesheet link, edit text, clock format or time zone | Save with `--watch` running. |
| Add or remove a reading, change its key or choose a compatible number format | Save with `--watch` running. Live value changes don't need watch mode. |
| Add or remove an `img`, change its path or replace the image file | Save with `--watch` running. No HTML edit is needed to replace the file. |
| Change an [inline widget](widgets.md), its label, reading or scoped styles | Save with `--watch` running. All uses must still be valid. |
| Edit an [imported library](widget-libraries.md) | Save with `--watch` running. Nested library files are watched too. |
| Add, remove or rename a surface, change its output, edge, thickness, space reservation or keyboard policy | Stop and restart the shell. A watch run keeps the previous configuration. |
| Add, remove, rename or retarget a control, or change a [widget button's authorization](widget-actions.md) | Stop and restart the shell. Changing the text on a button is fine with `--watch`. |

## Add a bottom panel

Stop the running example. In `desktop.html`, put this footer **after**
`</header>` and before `</body>`:

```html
  <footer id="status" data-htm-surface="panel" data-htm-edge="bottom"
          data-htm-thickness="32" data-htm-reserve-space="false">
    Studio
  </footer>
```

Change the CSS selector `header` to `header, footer`. Restart with
`htmshell-live desktop.html --watch`. Look for the clock at the top and
**Studio** at the bottom of each display. The top panel reserves 40 logical
pixels. The bottom one is 32 pixels high and lets windows extend behind it.
Clicks pass through both. With three eligible displays you get six panels.

Placement comes from `data-htm-edge`, not the tag or its order. Omitting it
means `top`, even on a footer. Two panels can't share an edge on the same
display. To try recovery, switch `bottom` to `top` and edit the shared
background color in the same save. The conflict should leave **both**
panels unchanged on every display. Restore `bottom` and save. Both
backgrounds should update.

## Share a theme, not a layout

Put colors on `:root` and fonts on `body`. A shared class or selector list
can style both panels. Use each panel's ID to customize just that panel.
For example, add these rules to the end of the style block:

```css
:root { --accent: #97e6ef; }
body { font-family: sans-serif; }
header, footer { color: var(--accent); gap: 12px; }
#status { justify-content: flex-start; }
```

Each panel lays out its own contents, not the other panel. A selector such
as `header + footer` won't match. Use `100vh` for the height of the current
panel, not the whole monitor. See [how CSS is scoped](../types/HTMShell/HtmlPanel.md#shared-css).

Change the clock to `%H:%M:%S`. The top panel updates every second, but that
tick alone doesn't request a frame for the static footer. The
[Clock service](../types/HTMShell.Services.Clock/Clock.md) shares one timer
across all panels and displays.

## Choose one display

To keep local time on every display but show UTC only on your studio
monitor, replace the **Studio** footer with this one. The new footer
reserves 32 logical pixels on that monitor by default:

```html
  <footer id="status" data-htm-surface="panel" data-htm-edge="bottom"
          data-htm-output="DP-4" data-htm-thickness="32">
    <span>STUDIO UTC</span>
    <time id="utc-time" data-htm-element="clock-text"
          data-htm-time-zone="UTC" data-htm-format="%H:%M"></time>
  </footer>
```

Replace `DP-4` with the exact output name in your compositor's display
list. For example, on Hyprland run `hyprctl monitors` and look for the
name after `Monitor`, not the monitor model. Restart the shell. The
header has no `data-htm-output`, so it still appears everywhere.

With three eligible displays including `DP-4`, expect three headers and
one footer. Unplugging that display leaves the two other headers running.
Reconnect it under the same name and both of its panels return. If the
footer is missing, check the terminal and the [output matching rules](../types/HTMShell/HtmlPanel.md#output-selection).
Remove the attribute and restart to show the footer everywhere again.

## Open a Details card

Start from the [original clock](../../examples/single-file/clock.html).
Replace just the `header` with these **two siblings** inside `body`.
The button's target is the card's ID, without a `#`:

```html
  <header id="bar" data-htm-surface="panel">
    <time id="local-time" data-htm-element="clock-text" data-htm-format="%H:%M"></time>
    <button id="open-details" type="button" data-htm-element="action-button"
            data-htm-action="overlay.toggle" data-htm-target="details">Details</button>
  </header>
  <aside id="details" data-htm-surface="overlay" data-htm-keyboard-interactivity="on-demand">
    <time id="utc-time" data-htm-element="clock-text"
          data-htm-time-zone="UTC" data-htm-format="UTC %H:%M:%S"></time>
    <button id="close-details" type="button" data-htm-element="action-button"
            data-htm-action="overlay.close">Close</button>
  </aside>
```

Add these rules at the end of the existing `style` block. Keep the page
background transparent: the overlay window covers the display, but only
the card should be painted.

```css
header, #details { gap: 16px; }
#details {
  display: flex;
  justify-content: space-between;
  align-items: center;
  width: 240px;
  margin: 96px auto 0;
  padding: 16px;
  background: #162233;
  color: white;
}
button { padding: 4px 10px; background: #97e6ef; color: #162233; border: 0; }
button:focus { outline: 3px solid #ffcf84; }
```

Restart with `htmshell-live desktop.html --watch`. Click **Details**.
Only this display should show the UTC card. Click **Close**, or click
**Details** again to hide it. Reopening shows the current time. The rest
of the panel and the space outside the card let clicks through. An
outside click doesn't dismiss the card.

If your compositor grants keyboard focus, press Tab to highlight **Close**,
then Enter to activate it. Escape also closes the focused card. You may
need to click inside the card first. The pointer works without keyboard focus.

To show this pair on only one monitor, set the **same** `data-htm-output`
on `header` and `aside` and restart. An additional panel without a Details
button can still use its own output setting. See [overlay rules](../types/HTMShell/HtmlOverlay.md).

## Try another design

Copy any one of these files anywhere, then run its filename as above:

- [Clock](../../examples/single-file/clock.html) is the exact file in this guide.
- [Meridian](../../examples/single-file/polished-clock.html) uses a gradient,
  a three-column grid and flex groups. The local date appears on the left,
  the local time stays centered, and UTC appears on the right. The panel
  requests 52 logical pixels. Edit the gold and blue CSS variables to
  change the accents.
- [Two panels](../../examples/single-file/two-panels.html) adds a static
  footer below a clock that displays seconds.
- [Meridian Duo](../../examples/single-file/meridian-duo.html) shares a
  gradient and accent colors. A 52-pixel top grid centers local time with
  seconds. A 36-pixel bottom flex row shows UTC on the right, changing
  once a minute. Edit `--gold` to recolor the sun and the start of the
  bottom rule together.
- [Targeted footer](../../examples/single-file/targeted-footer.html) shows
  a blue **LOCAL** bar on every eligible display and a green **STUDIO UTC**
  bar only on `DP-4`. Edit the output name to match your setup.
- [Meridian Details](../../examples/single-file/details.html) pairs a
  centered local clock with a **Details** button on the right. Open it
  to see a second clock in UTC.
- [Tide](../../examples/native-readings/desktop.html) shows power and
  volume levels on the bar. Open **Details** to identify the devices.

## Link a local stylesheet

You can move the theme out of the HTML without adding a manifest.
Start with a copy of [Meridian Details](../../examples/single-file/details.html).
Save the CSS between `<style>` and `</style>` in `theme.css` beside
`details.html`. Replace the whole `style` element in `head` with:

```html
<link rel="stylesheet" href="theme.css">
```

Or copy the finished pair: [details.html](../../examples/modular/details.html)
and [theme.css](../../examples/modular/theme.css). Run these commands
from the folder containing your copies:

```sh
htmshell-live details.html --validate-live
htmshell-live details.html --watch
```

Validation should list `stylesheet=theme.css`. The second command opens
the same panel as before. Click **Details** and leave the UTC card open.

1. In `theme.css`, change `--ice` from `#97e6ef` to `#ff80de` and save.
   Both the **Details** and **Close** buttons should turn pink.
2. Rename `theme.css` to `theme-old.css`. Expect `reload rejected` in the
   terminal. Both clocks should keep ticking and both buttons stay pink.
3. Change `--ice` back to `#97e6ef` in the renamed file, then rename it
   back to `theme.css`. Both buttons should return to cyan without saving
   the HTML again. Stop with Ctrl+C.

Paths are relative to the HTML file, even if you launch it from another
directory. For `styles/theme.css`, keep the `styles` folder when you copy
the shell. Only linked files are loaded. Keep the CSS embedded if you want
to distribute just one file. See [stylesheet paths and limits](../types/HTMShell/HtmlPanel.md#linked-stylesheets).

## Show a local image

Put [mark.png](../../examples/images/assets/mark.png) in an `assets`
folder beside your HTML file. Place this element inside a panel or card:

```html
<img src="assets/mark.png" width="28" height="28" alt="Meridian">
```

Try it in [image.html](../../examples/images/image.html), which only needs
that PNG. Run `htmshell-live image.html` from the folder with your copy.
Look for a coral, mint and blue mark centered in a dark bar. Stop with
Ctrl+C. Paths start at the HTML file's directory, even if you launch
the file from elsewhere. Use `alt=""` for a decorative image.

To try **Meridian Atlas**, copy the [images folder](../../examples/images)
including [meridian.html](../../examples/images/meridian.html),
[theme.css](../../examples/images/theme.css) and both files in `assets`.
Run these commands from your copy:

```sh
htmshell-live meridian.html --validate-live
htmshell-live meridian.html --watch
```

Validation lists `image=assets/mark.png` and `image=assets/compass.svg`
once each, even though both images appear on all three surfaces.
Click **Details**. The top panel shows local time, the card shows UTC,
and the bottom strip is static. Look for the colored mark and the gold
compass on each.

1. In your copy of [compass.svg](../../examples/images/assets/compass.svg),
   replace both occurrences of `#ffcf84` with `#ff42dc`. Save just the SVG.
   The three compasses should turn pink. Both clocks should keep ticking.
2. Rename `assets/mark.png` to `assets/backup.png`. The terminal should
   report `reload rejected`, but all three marks should stay visible.
3. Rename it back. You can now replace `mark.png` with another PNG, or
   restore the original gold compass without touching HTML or CSS.

Every referenced image must be present and valid **before launch**.
If validation fails, check the path, file type and
[image limits](../types/HTMShell/HtmlPanel.md#local-images), then try again.

### Frame the same picture two ways

Try [framing.html](../../examples/images/framing.html) with
[the local illustration](../../examples/images/assets/harbor.svg).
One copy fits the whole picture; the second crops it to a circle.
Narrow the preview or try a different `object-position` in the second rule.

```html
<img class="view" src="assets/harbor.svg" alt="Lighthouse above the sea">
<img class="portrait" src="assets/harbor.svg" alt="">
```

```css
.view { width: 160px; height: auto; aspect-ratio: auto 1 / 1; }
.portrait {
    width: 80px; height: 80px;
    object-fit: cover; object-position: 75% center;
    border-radius: 50%;
}
@media (max-width: 480px) {
    .view { width: 112px; }
}
```

The first image keeps its natural 2:1 proportions. The second shifts the
crop toward the lighthouse. Use the same CSS with a PNG. The file is
resolved relative to the HTML, not fetched through CSS. See
[image layout](../types/HTMShell/HtmlPanel.md#image-layout) for SVG
viewport alignment and fractional output scaling.

## Move to a manifest

To reuse markup within this file, [define an inline widget](widgets.md).
To let each panel pick a widget's icon, [use a slot or an image input](widget-images.md).
To let each copy follow a different reading, [pass a state input](widget-readings.md).
To give a widget a working Details or Close button, [pass an overlay action](widget-actions.md).
To mute your default speaker or microphone, [add an audio control](audio-actions.md).
To choose a power mode, [add profile buttons](power-actions.md).
To share your widgets between desktops, [import a local library](widget-libraries.md).
None of these requires a desktop manifest.

For device lists, volume sliders or more actions, start with the
[manifest walkthrough](first-shell.md). A
manifest defines one panel and one overlay, not two panels. Copy
the `time` element into its panel, keeping its ID unique. You can keep
the clock's CSS in a `style` block or move it to the package stylesheet.
Move the native settings to the manifest's [panel entry](surfaces.md#panels):
`data-htm-edge` becomes `edge`, `data-htm-thickness` becomes `thickness`
(a number) and `data-htm-reserve-space` becomes `reserveSpace` (a boolean).
Manifests require `"outputs": "all"`; there is no named-output equivalent.
Remove the surface attributes from the HTML. Keep the manifest's required
controls. In a manifest panel, `overlay.toggle` uses the paired overlay
implicitly: omit `data-htm-target`. For direct mute buttons, add the
[matching enabled binding](audio.md) for the selected default role.
