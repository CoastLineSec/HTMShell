# Fit a changing label beside fixed controls

Give the buttons the room they need. Let the label take the rest. Then
decide what to do when the text is too long for that space.

## Compare three treatments

Run the [one-file example](../../examples/text-fitting/minimal.html)
from the checkout. If the command isn't installed, see
[running from source](running-from-source.md#run-a-single-html-file).

```sh
htmshell-live examples/text-fitting/minimal.html --watch
```

All three rows contain the same title. In a copy of the file, change
`width: 380px` on `.row` to `260px`, then to `600px`. The width is also
capped at 94% of the panel.

| Row | What happens when the title runs out of room |
| --- | --- |
| Wrap | Words continue on another line. The row needs more height. |
| Clip | The text stops at the edge, even partway through a letter. |
| Ellipsis | The renderer makes space for a shaped **…** at the end of the line. |

Once the whole line fits, Clip and Ellipsis look the same. The original
title never changes. Stop the panel with Ctrl+C.

## Keep one line in a panel

Here is the output row from [dynamic.html](../../examples/text-fitting/dynamic.html).
The device name is a [native reading](native-readings.md). It can change
while the panel is running.

```html
<div class="device">
  <strong>Output</strong>
  <span class="name" id="speaker" data-htm-element="state-text"
        data-htm-bind="pipewire.default_sink.description"></span>
  <button id="toggle-output" type="button" data-htm-element="action-button"
          data-htm-action="pipewire.audio.toggle_mute"
          data-htm-target="pipewire.default_sink">Toggle mute</button>
</div>
```

**The audio buttons in Dynamic and Axis change real device settings.**
They can unmute your microphone. You can check the files without
opening a panel or changing a setting:

```sh
htmshell-live examples/text-fitting/dynamic.html --validate-live
htmshell-live examples/text-fitting/axis.html --validate-live
```

Choose one of these layouts for the row. In both, put these rules on
the box that holds the text:

```css
.name {
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
```

`nowrap` keeps the text on one line. `hidden` clips what doesn't fit.
`ellipsis` requests a marker when the line overflows at its end.
Use `text-overflow: clip` to keep the same geometry without a marker.

### Grid

```css
.device {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr) auto;
  align-items: center;
  gap: 10px;
}
```

The outer columns fit the label and button. The middle column gets the
remaining width. Use `minmax(0, 1fr)` when this track must be able to
shrink below its contents' natural minimum. A bare `1fr` has an automatic
minimum, which can keep a long name from shrinking.

### Flexbox

```css
.device { display: flex; align-items: center; gap: 10px; }
.device > strong, .device > button { flex-shrink: 0; }
.name { flex: 1; min-width: 0; }
```

`flex: 1` gives the name the spare space. `min-width: 0` explicitly lets
that flex item get narrower than its content. Don't reset every element's
minimum width. If a wrapper is the flex item, put the sizing rules on
**that wrapper**. Keep the clipping rules on the text box inside it, and
make that box `display: block` if it's an ordinary inline `span`.

## Let a card show the full value

```css
.description { white-space: normal; overflow-wrap: break-word; }
.identifier { white-space: normal; overflow-wrap: anywhere; }
```

Use normal wrapping for sentences. Both rules allow emergency breaks
inside a long word. For an unbroken ID or file path, `anywhere` also
counts those breaks when calculating `min-content`, so the label can
have a smaller natural minimum width. `break-word` doesn't. Neither
overrides `white-space: nowrap`.

Wrapping doesn't make the panel itself taller. Allow enough height for
the extra lines or put the full name inside a
[scrollable card](layout.md#scroll-a-long-list). Keep **Close** outside
the scrolling area.

## Reuse a label

[Reusable](../../examples/text-fitting/reusable.html) supplies the same
title to three copies of one [inline widget](widgets.md). Each outer
`div` sets its own width. The template styles the text inside the widget.
Try changing just the first `input-title` to `Studio`. It should now fit
without a marker. The other two copies should look exactly as before.

Use the same split in an [imported library](widget-libraries.md) or
[package component](components.md). Neither `htm-use` nor `slot` creates
a layout box. Put the size on a real wrapper. If the caller supplies the
text element through a slot, it still owns that element's styles.

## Try Axis

Keep [axis.html](../../examples/text-fitting/axis.html),
[axis.css](../../examples/text-fitting/axis.css) and the
[art directory](../../examples/text-fitting/art) together.

```sh
htmshell-live examples/text-fitting/axis.html --watch
```

Axis fits the current output name between the logo and two reusable
[mute buttons](audio-actions.md). The `.now` group shrinks; the `.title`
inside it draws the marker. On a wide display, try changing `max-width`
on `.rail` from `1760px` to `860px` in your copy of the stylesheet.
Long names should get shorter without moving the buttons off the bar.

Open **Details** to read the full output and input names. The curves are
decorative artwork, not an audio meter. Once the card has keyboard focus,
use Tab to move between available controls and Escape to dismiss it.
Opening and closing the card doesn't change mute.

On narrower outputs the branding gives way to the name, and the buttons
switch to icons with status text. At 375 logical pixels or less the bar
drops the clock. At 315 or less use **Details** for the audio buttons.
The card's **Close** button remains separate from the device names.

## If the result looks wrong

- **The name pushes a button away.** Check the nearest flex item or grid
  track and any wrappers around it. Allow for gaps, padding and borders.
  If the controls alone are too wide, use a media query to simplify them.
- **There's no marker.** Check that the text actually overflows, doesn't
  wrap and has a clipping box. Put the rules on the text box, not the
  whole row. On a very narrow line the first visible character or inline
  object takes priority; even the marker itself can be clipped.
- **The marker is on the wrong side.** Try `text-align: start` and set
  `direction: rtl` for a right-to-left paragraph. The end is on the left
  for RTL and on the right for LTR. Alignment changes what overflows;
  text clipped only at the start doesn't get an end marker.
- **A button label needs shortening.** Put the clipping rules on a block
  inside the button, leaving its padding and focus outline intact. The
  marker is part of the painted text, not a second control or action.
- **The title fits on one machine only.** Fonts, weight and letter spacing
  affect the cut. Test the narrowest width with your actual text and fonts.
  Don't count letters or append dots to the reading.

Use this pattern for horizontal, single-line end ellipsis. It doesn't
limit a paragraph to a fixed number of lines. Don't depend on custom
markers, simultaneous markers at both ends or horizontal scrolling to
reveal hidden text. See the [CSS reference](../types/HTMShell.CSS/TextOverflow.md)
for current coverage.
