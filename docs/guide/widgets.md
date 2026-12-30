# Reuse a widget in one HTML file

Define a piece of markup once in `head`. Place it in a panel or a Details
card with `htm-use`. An inline widget is part of that document, so you
don't need a manifest or a separate component file.

## Start with a slot

Save this as `desktop.html`, or copy [minimal.html](../../examples/widgets/minimal.html):

```html
<!doctype html>
<html lang="en">
<head>
  <title>First widget</title>
  <template data-htm-component="note-chip">
    <strong><slot>Ready</slot></strong>
  </template>
</head>
<body style="margin: 0">
  <header id="bar" data-htm-surface="panel" style="background: white; color: black; padding: 8px">
    <htm-use component="note-chip"></htm-use>
    <htm-use component="note-chip">Desktop</htm-use>
  </header>
</body>
</html>
```

Run these commands in that directory. If you don't have `htmshell-live`
installed, see [running from source](running-from-source.md#run-a-single-html-file).

```sh
htmshell-live desktop.html --validate-live
htmshell-live desktop.html --watch
```

Look for **Ready Desktop**. Both uses create a `strong` element. The first
uses the fallback text inside `slot`. The second supplies its own text
instead. Try putting a comment or a blank line between the first pair of
`htm-use` tags. It still shows **Ready**. Now type `Hello` there and save.
Only the first label changes. Stop the panel with Ctrl+C.

## Give each copy its own time and color

Copy just [twins.html](../../examples/widgets/twins.html) into an empty
directory and run `htmshell-live twins.html --watch`. Both chips use
`time-chip`, which in turn uses `zone-index` for the numbered circle.

| What to look for | Left | Right |
| --- | --- | --- |
| Theme inherited from the wrapper | Mint | Apricot |
| Required number | 1 | 2 |
| Label | LOCAL (default) | UTC |
| Named slot `interval` | SEC (fallback) | MIN |
| Default slot | Local clock with seconds | UTC clock with minutes |

The definition starts by declaring its inputs:

```html
<htm-input name="index" type="number" required></htm-input>
<htm-input name="label" default="LOCAL"></htm-input>
```

The first input requires a number. The second takes a string because
`type` is omitted. The template displays the label with
`data-htm-element="state-text" data-htm-bind="input.label"`. Despite the
element name, reading this literal does not start a service.

## Supply both slots

Here's how the second copy supplies both slots:

```html
<div class="away">
  <htm-use component="time-chip" input-index="2" input-label="UTC">
    <span slot="interval">MIN</span>
    <time id="utc-time" data-htm-element="clock-text"
          data-htm-time-zone="UTC" data-htm-format="%H:%M"></time>
  </htm-use>
</div>
```

The `span` goes to `<slot name="interval">`. The `time` goes to the
unnamed slot. Each clock belongs to the panel and keeps its own unique
ID and format. Keep the actual `time` declarations at the use sites,
not in the template. You can supply a [battery or audio reading](native-readings.md)
the same way. The widget receives the rendered content, not access to
the service.

The two wrappers set different `--accent` and `--tint` values. These
inherit all the way to `zone-index`. Style the wrapper, not `htm-use`:
the latter has no box. The document rule for `time` still matches the
clocks you supplied, while the template's `.chip` rule only styles the
box it creates.

When copies have different amounts of space, set each wrapper's width
and [fit the text inside the widget](text-fitting.md#reuse-a-label).
The [title strip](../../examples/text-fitting/reusable.html) shows one
title at three widths without shortening the input.

## Edit both instances together

With your copy of Twins still running:

1. In the style inside `time-chip`, replace `#101729` with `#442458`.
   Both chip backgrounds should turn purple. Their numbers, colors,
   labels and clock formats should still differ.
2. Change `input-index="2"` to `input-index="two"` and save. The terminal
   reports an error. Both working chips stay visible and the clocks
   keep updating.
3. Set `input-index="3"` instead. Only the second number changes.
   Restore the original number and color, then stop with Ctrl+C.

## Share images across panels and a card

Copy [meridian.html](../../examples/widgets/meridian.html),
[theme.css](../../examples/widgets/theme.css) and the
[assets directory](../../examples/widgets/assets) together. Run
`htmshell-live meridian.html --watch` in your copy.

**Meridian Relay** uses the same three templates in different combinations:

- `station-mark` pairs a PNG with the words MERIDIAN, LOCAL or UTC.
- `route-star` shows a gold SVG compass, with extra text in the bottom panel.
- `time-window` frames a clock supplied by the panel or the card.

Click **Details**. The card and upper clock should show matching seconds.
The bottom panel has no clock. The open and close buttons sit **beside**
widgets, not inside them. On the top panel, only **Details** takes clicks.

Change `letter-spacing: 2px` inside `station-mark` to `letter-spacing: 4px`.
The three station labels should spread out while keeping their own colors
and sizes. Try renaming `assets/mark.png` in your copy. The shell keeps
the last good images. Restore the file and try a different image at the
same path without saving the HTML. Click **Close** and stop with Ctrl+C.

For the complete rules, see [inline widgets](../types/HTMShell/HtmlWidget.md).
To give each copy its own icon, [use a slot or an image input](widget-images.md).
To share definitions between files, [import a local library](widget-libraries.md).
To let a widget format a live reading, [pass a state input](widget-readings.md).
To reuse a Details or Close button, [pass an overlay action](widget-actions.md).
To control a default audio device, [pass a mute action](audio-actions.md#reuse-one-button).
To request a specific power mode, [pass a profile action](power-actions.md#reuse-one-button).
For other actions use [package components](components.md) in a manifest shell.
