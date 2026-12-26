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
rename. Keep the file's directory in place. Normal launches don't watch
for changes. Validation checks panel declarations and clocks, not whether
every CSS property will paint as expected.

| Edit | How to apply it |
| --- | --- |
| Change CSS, text, clock format or time zone | Save with `--watch` running. |
| Add or remove a panel, rename its surface ID, change its output, edge, thickness or space reservation | Stop and restart the shell. A watch run keeps the previous configuration. |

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

## Add controls or an overlay

For buttons, other services, an overlay, external assets or reusable
components, start with the [manifest walkthrough](first-shell.md). A
manifest defines one panel and one overlay, not two panels. Copy
the `time` element into its panel, keeping its ID unique. You can keep
the clock's CSS in a `style` block or move it to the package stylesheet.
Move the native settings to the manifest's [panel entry](surfaces.md#panels):
`data-htm-edge` becomes `edge`, `data-htm-thickness` becomes `thickness`
(a number) and `data-htm-reserve-space` becomes `reserveSpace` (a boolean).
Manifests require `"outputs": "all"`; there is no named-output equivalent.
Remove the surface attributes from the HTML. Keep the manifest's required
controls. Adding a button to the single HTML file is an error, not a way to
make it receive clicks.
