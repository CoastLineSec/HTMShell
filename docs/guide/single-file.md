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

Watch mode follows saves of this file, including a save that replaces it by
rename. Keep the file's directory in place. Restart for changes to the
surface ID, edge, height or space reservation. Normal launches don't watch
for changes. Validation checks the panel declaration and clocks, not whether
every CSS property will paint as expected.

## Try another design

Copy either example anywhere, then run its filename as above:

- [Clock](../../examples/single-file/clock.html) is the exact file in this guide.
- [Meridian](../../examples/single-file/polished-clock.html) uses a gradient,
  a three-column grid and flex groups. The local date appears on the left,
  the local time stays centered, and UTC appears on the right. The panel
  requests 52 logical pixels. Edit the gold and blue CSS variables to
  change the accents.

## Add controls or an overlay

For buttons, other services, an overlay, external assets or reusable
components, start with the [manifest walkthrough](first-shell.md). Copy
the `time` element into its panel, keeping its ID unique. You can keep
the clock's CSS in a `style` block or move it to the package stylesheet.
Move the native settings to the manifest's [panel entry](surfaces.md#panels):
`data-htm-edge` becomes `edge`, `data-htm-thickness` becomes `thickness`
(a number) and `data-htm-reserve-space` becomes `reserveSpace` (a boolean).
Remove the surface attributes from the HTML. Keep the manifest's required
controls. Adding a button to the single HTML file is an error, not a way to
make it receive clicks.
