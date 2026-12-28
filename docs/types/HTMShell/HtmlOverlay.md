# `HtmlOverlay`

**Module:** `HTMShell` | **Kind:** Standalone document | **Declaration:** `data-htm-surface="overlay"`

One optional `aside` can open above the other windows on a display.
It starts closed. Use it alongside one or two [HTML panels](HtmlPanel.md)
in the same HTML document. For a JSON package see [`OverlaySurface`](OverlaySurface.md).

## Usage

Place both roots directly inside `body`. The `aside` **is** the card.
There are no special IDs to reserve and no required status or counter.

```html
<header id="bar" data-htm-surface="panel">
  <button id="open-details" type="button" data-htm-element="action-button"
          data-htm-action="overlay.toggle" data-htm-target="details">Details</button>
</header>
<aside id="details" data-htm-surface="overlay">
  <button id="close-details" type="button" data-htm-element="action-button"
          data-htm-action="overlay.close">Close</button>
</aside>
```

Use CSS on the card for its size, position and background. Keep it clear
of the panel. See the [styled walkthrough](../../guide/single-file.md#open-a-details-card)
and Meridian Details with [embedded CSS](../../../examples/single-file/details.html)
or a [linked theme](../../guide/single-file.md#link-a-local-stylesheet).
Put [local images](HtmlPanel.md#local-images) inside the card just as
you would in a panel. Even images used only in a closed card must load
successfully before the shell starts.
The card can share [inline widgets](HtmlWidget.md) and
[imported widgets](HtmlLibrary.md) with the panel. To [pass an image](HtmlWidget.md#image-inputs)
from the card, declare it with `htm-resource` inside the card.
To [pass a reading](HtmlWidget.md#live-reading-inputs), declare it
with `htm-state` there too. A widget can also receive a
[surface action](HtmlWidget.md#action-inputs) declared with `htm-action`.
None of the panel's names carry over to the card.

## Members

| Attribute | Values | Default |
| --- | --- | --- |
| `id` | A file-wide unique [surface ID](HtmlPanel.md#members) | Required |
| `data-htm-surface` | `overlay` on `aside` | Required |
| `data-htm-output` | One [exact output name](HtmlPanel.md#output-selection) | All eligible outputs |
| `data-htm-keyboard-interactivity` | `none` or `on-demand` | `none` |

Don't set panel edge, thickness or reservation on an overlay. Its native
window spans the configured output and reserves no desktop space. It is
not a popup attached to the button. [Shared CSS](HtmlPanel.md#shared-css)
applies, but viewport units here refer to the overlay window, not the
panel or card.

## Routing

Use [`action-button`](../HTMShell.Elements/action-button.md) with
`type="button"`. A direct surface button takes a unique `id`.
These routes open and close the card:

| Location | `data-htm-action` | `data-htm-target` |
| --- | --- | --- |
| Panel | `overlay.toggle` | Exact overlay ID, no `#` |
| Card | `overlay.close` | Omit |

For a [widget button](../../guide/widget-actions.md), put the same route
on an `htm-action` using `source` and, for toggle only, `target`. Pass it
as an action input. The widget button has no ID and names only its input.
Both forms can coexist. Either surface can contain
[mute controls](../../guide/audio-actions.md) with a default device target
or [profile choices](../../guide/power-actions.md) without a target.
Neither counts as an opener or a Close button.

Every panel with a toggle must match the overlay's output selection:
omit it on both, or give both the same name. This is checked even if
that display isn't connected. A panel without a toggle is independent.
With an overlay the file needs at least one enabled opener and one enabled
Close after widget expansion and slot selection. The limit is 64 buttons
across the file after expansion, including disabled buttons.
Don't rely on controls under `hidden` or `inert`. Leave `disabled`
off an enabled button; even `disabled="false"` disables it.

## Input

- On the panel, only the individual eligible button rectangles take
  pointer input. Leave gaps between buttons for clicks to pass through.
  Keep the buttons and their ancestors free of rotation, skew and `clip-path`.
  Hidden, fully clipped or `pointer-events: none` buttons don't provide a
  working opener. Keep at least one in view at every display width.
- The card takes input across the rectangle enclosing its transformed
  border box, including gaps between controls. The rest of the output
  stays click-through. Outside clicks don't close the overlay.
- Input rectangles are clipped to the viewport and rounded outward to
  whole logical pixels. Transparent corners inside a rectangle aren't
  click-through holes. Activation still requires pressing and releasing on
  the same button. Child labels and images count as part of their button.
  Releasing over another copy, leaving the surface, losing the pointer,
  unmapping, output removal or successful replacement cancels a press.
  Keep Close inside the card, visible and unobstructed.
  Layout must leave a reachable Close button, including after resize or reload.
  The host checks that a click at the center of the visible part of a
  Close button reaches that button. Check the actual layout on each display;
  `--validate-live` doesn't know the size the compositor will grant.
  If the initial size or a resize leaves no reachable Close button, the
  card stays closed or is dismissed. Open it again after correcting the
  layout or restoring enough space.
- `on-demand` allows [keyboard navigation](../../guide/surfaces.md#keyboard-navigation)
  when the compositor grants focus. The default is pointer-only. Neither
  mode grabs exclusive focus.

### Layout with changing readings

Keep Close in a header, with variable content like long device names in
a separate scrolling area. [Tide](../../../examples/native-readings/desktop.html)
uses this layout. Check CSS for unavailable values and longer labels,
including rules that match `data-htm-state`.

- If a [reading](HtmlReading.md) or hover style makes Close unreachable, the card closes
  on that display. Reopen it once the layout works again. A change on one
  display doesn't dismiss a valid card on another.
- A panel with enabled toggles, even without readings, must keep
  at least one opener reachable. A second panel with only disabled, hidden
  or inert controls stays click-through and doesn't block a reload. Hiding
  an enabled opener with CSS doesn't count as disabling it.
  If a live change blocks all enabled openers or makes the input
  shape invalid, the panel lets clicks through. Readings continue to update.
  Input can return when the layout is valid again.
- A panel with only unavailable mute or profile buttons remains valid and
  click-through. Input returns as choices become available. A service
  button can change size through `:disabled` styling, so check both
  states when placing Close or Details next to one.
- In watch mode the shell checks a proposed edit with current readings
  at known viewport sizes. A layout that fails these checks rejects the
  edit everywhere. A later service update is not a file edit: it doesn't
  roll back your configuration.

## Lifecycle

Opening or closing affects only the source display. Closing removes the
native role but keeps the document. Its [clocks](../HTMShell.Services.Clock/Clock.md)
and readings can keep their service demand and update without requesting
frames, rendering or presenting while closed. Reopening creates a new
native role with current content. Removing
the display discards its instances; a returning display starts closed.

With [`--watch`](../../guide/single-file.md#edit-and-recover), compatible
edits preserve which cards are open. The same [stylesheet links](HtmlPanel.md#linked-stylesheets)
style the card and the panels. If a theme edit hides the only Close button
on an open card, the shell rejects the edit on all outputs. Fix the
stylesheet and save it again. You can change labels, artwork, styling,
readings and compatible inline or library definitions. Keep direct button
IDs, widget names, action inputs, forwarding chains, the order of
reusable controls, selected fallback slots and assigned action names stable.
Restart to add, remove,
retarget or change the authorization of a control, or if the shell can't
match a button unambiguously. Changing keyboard policy or native surface
settings also requires a restart. A rejected edit leaves the previous
configuration running. A successful save cancels an in-progress press.
