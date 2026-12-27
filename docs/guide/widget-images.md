# Choose a widget's image

If you already have an `img`, try a slot first. You can decide its size,
class and alternative text right where you use the widget. For example,
put this in `head`:

```html
<template data-htm-component="bookmark-label">
  <span style="display: flex; align-items: center; gap: 8px">
    <slot name="icon"></slot>
    <slot></slot>
  </span>
</template>
```

Then put this inside a panel:

```html
<htm-use component="bookmark-label">
  <img slot="icon" src="assets/star.svg" width="24" height="24" alt="">
  Favorites
</htm-use>
```

The widget provides the space. You supply an ordinary [local image](single-file.md#show-a-local-image).
There is no resource declaration. You could even replace the image with
`<span slot="icon">+</span>`.

## Pass one image

What if you want every instance to keep the same image size and styling,
but let each panel pick the artwork? Put the `img` in the template instead
and give the widget an **image input**.

Copy [minimal.html](../../examples/widget-images/minimal.html) and
[assets/star.svg](../../examples/widget-images/assets/star.svg), keeping
the `assets` directory next to the HTML file. Here is the whole document:

```html
<!doctype html>
<html lang="en">
<head>
  <title>One icon</title>
  <template data-htm-component="icon-label">
    <htm-input name="icon" type="resource-reference" resource-types="raster svg" required></htm-input>
    <span style="display: flex; align-items: center; gap: 8px">
      <img src="input:icon" width="24" height="24" alt="">
      <slot></slot>
    </span>
  </template>
</head>
<body style="margin: 0">
  <header id="bar" data-htm-surface="panel" style="background: #161930; color: white; padding: 8px">
    <htm-resource name="star" src="assets/star.svg"></htm-resource>
    <htm-use component="icon-label" input-icon="resource:star">Favorites</htm-use>
  </header>
</body>
</html>
```

Run these commands in your copy, with [HTMShell installed](running-from-source.md#local-install-and-rollback):

```sh
htmshell-live minimal.html --validate-live
htmshell-live minimal.html --watch
```

Look for a gold star beside **Favorites**. Follow that image from the file
to the screen:

1. At the start of the panel, `htm-resource` gives the file a name: `star`.
2. `input-icon="resource:star"` passes that image to the widget's required
   `icon` input. The input accepts a raster image or a simple SVG.
3. `src="input:icon"` displays it. The widget sets the dimensions and
   the panel supplies the label through the slot.

Change the path in `htm-resource` to another local image. The name and
widget code can stay the same. Stop with Ctrl+C.

## Follow an icon through Orbit

Copy the entire [widget-images directory](../../examples/widget-images).
Keep the `dials` library, `theme.css` and `assets` beside
[desktop.html](../../examples/widget-images/desktop.html). Run:

```sh
htmshell-live desktop.html --watch
```

The top bar shows a gold star beside **ORBIT** and a blue ring beside
the local clock. The footer has the blue ring on the left and the gold
star on the right. Both panels call their first image `mark`. Each name
belongs to just one panel, so changing one declaration won't change the
other panel's choice.

Click **Details**. The local and UTC clocks should show matching seconds.
The clocks belong to the card. Each fills the slot of a `time-chip`.
Look at the local clock:

```html
<htm-use component="time-chip" input-icon="resource:local">
  <time id="local-time" data-htm-element="clock-text" data-htm-format="%H:%M:%S"></time>
</htm-use>
```

The inline `time-chip` passes its `icon` to the `image` input of an
[imported widget](widget-libraries.md):

```html
<htm-use component="ui.dial-frame" input-image="input:icon"></htm-use>
```

Inside [Dials](../../examples/widget-images/dials/widgets.html),
`dial-frame` draws a ring and forwards its `image` to `dial-icon`.
Only `dial-icon` creates an `img`. Neither widget has to know the file
name or which panel supplied it.

## Change just the image

With Details open, try these edits in your copy:

1. In `assets/star.svg`, change both occurrences of `#ffcf84` to `#ff42dc`.
   Save only the SVG. The three stars turn pink. The blue rings stay blue.
2. Rename `assets/orb.png` to `backup.png`. The terminal reports a rejected
   edit. The previous images stay on screen and the clocks keep updating.
3. Restore the name `orb.png`. No HTML edit or restart is needed. Close
   and reopen Details to check that both clocks show the current time.

If you misspell `resource:local`, check the declarations at the start
of that same panel or card. For a missing file, check the path relative
to `desktop.html`, not the library or your terminal's working directory.
A failed first launch has no previous desktop to keep.

## Choose the simplest option

| What you want | What to use |
| --- | --- |
| Decide how an image or other HTML looks at the place you use it | A [named slot](widgets.md#supply-both-slots). |
| Supply just the image and let the widget size, style or forward it | A [resource-reference input](../types/HTMShell/HtmlWidget.md#image-inputs). |
| Show a live reading directly on a surface or in a slot | A [clock](clock.md) or a [native reading](native-readings.md) such as battery charge, even without a manifest. |
| Pass a changing native value to a component without giving it access to the whole service | A state-reference input in [standalone HTML](widget-readings.md) or a [version 2 manifest shell](../types/HTMShell.Component/StateReferenceInput.md). |

A clock in a slot is still your own `time` element. It doesn't give the
widget access to a native service. An image input is fixed until the next
successful reload, not a live data source.
