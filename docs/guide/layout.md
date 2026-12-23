# Lay out a panel and an overlay

The [surface manifest](surfaces.md) chooses where a window goes. CSS lays out
content inside that window. In the [static panel](../../examples/static-panel/shell.json)
the compositor reserves 62 logical pixels for the panel. Making a child taller
in CSS does not reserve more screen space.

## Keep a clock in the middle

Start with the three sections inside [the panel](../../examples/static-panel/panel.html):
branding and output name, clock, and controls. Compare their rules in
[style.css](../../examples/static-panel/style.css). These are the key declarations:

```css
.panel {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr);
  width: 100%;
  height: 100%;
  align-items: center;
}

.panel-region {
  display: flex;
  min-width: 0;
  align-items: center;
  gap: 9px;
}

.panel-end { justify-content: flex-end; }
```

The outer tracks share the remaining width equally, so a longer output
name need not move the clock. Flex places the items inside each track.
`min-width: 0` lets the group shrink, but it does not shorten long labels.
Check the narrowest output with real labels. Remove secondary text or reduce
spacing before clipping a control. Give image icons explicit sizes and allow
room for the widest clock string you display.

When extracting a section into a [component](components.md), put the layout
class on an actual element inside the template. Neither `htm-use` nor
`slot` produces a layout box. Put styles for component-owned nodes in the
component sheet, not a root selector targeting the widget's internals.

## Position an overlay card

The [overlay document](../../examples/static-panel/overlay.html) fills the
output. Its transparent `#overlay-root` uses flex to center the card. To
place the same card near the top right, change the existing rule:

```css
#overlay-root {
  display: flex;
  width: 100%;
  height: 100%;
  align-items: flex-start;
  justify-content: flex-end;
  background: transparent;
}
```

Keep the buttons inside `#overlay-card`. The input rectangle follows the
card's border box when you move it with CSS, including transforms on
ancestors. Shadows and outlines do not enlarge it. A rotated card still
reserves a rectangle, including the empty corners. See
[overlay input](../types/HTMShell/OverlaySurface.md#notes).

On a narrow output, check the card width as well as the panel. Use
logical pixels; do not multiply CSS dimensions by the output scale.

## Check the result

Restart the example after editing. Check that the clock and labels fit, the
button opens the overlay on its own output, and clicks outside the card go
through. For unsupported CSS and interaction details, see [paint and hit
coverage](../architecture/paint-coverage.md) and [foreground filters](visual-effects.md).
