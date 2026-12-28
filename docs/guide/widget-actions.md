# Give a widget a button

Use one template for **Details** and **Close**. The panel gives its copy
permission to toggle a particular card. The card gives its copy permission
to dismiss itself. Neither button needs a script or an ID.

## Try it in one file

Save this as `desktop.html`, or copy [minimal.html](../../examples/widget-actions/minimal.html):

```html
<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <title>Interactive widgets</title>
  <style>
    body { margin: 0; font: 15px sans-serif; }
    header {
      display: flex; align-items: center; justify-content: center;
      height: 100vh; background: #172033;
    }
    aside {
      margin: 56px 12px; padding: 16px; width: 240px;
      background: #202b40; color: white; border-radius: 16px;
      --accent: #94efd2;
    }
  </style>
  <template data-htm-component="action-pill">
    <htm-input name="label" required></htm-input>
    <htm-input name="press" type="action-reference" required></htm-input>
    <style>
      button {
        background: var(--accent, #bcd7ff); color: #111827;
        padding: 8px 16px; border: none; border-radius: 20px; font: inherit;
      }
      button:hover { background: white; }
      button:focus { outline: 3px solid #ffce73; }
    </style>
    <button type="button" data-htm-element="action-button" data-htm-action="input:press">
      <span data-htm-element="state-text" data-htm-bind="input.label"></span>
    </button>
  </template>
</head>
<body>
  <header id="bar" data-htm-surface="panel" data-htm-thickness="48">
    <htm-action name="show-details" source="overlay.toggle" target="details"></htm-action>
    <htm-use component="action-pill" input-label="Details" input-press="action:show-details"></htm-use>
  </header>
  <aside id="details" data-htm-surface="overlay" data-htm-keyboard-interactivity="on-demand">
    <htm-action name="dismiss" source="overlay.close"></htm-action>
    <p>Desktop details</p>
    <htm-use component="action-pill" input-label="Close" input-press="action:dismiss"></htm-use>
  </aside>
</body>
</html>
```

With [HTMShell installed](running-from-source.md#local-install-and-rollback),
run these commands from the same directory:

```sh
htmshell-live desktop.html --validate-live
htmshell-live desktop.html --watch
```

Click **Details** in the middle of the bar. A card should appear near the
top left of *that display*. Click **Close** or click **Details** again.
With keyboard focus on the open card, press Tab to outline **Close** in
gold and Enter or Space to activate it. Escape dismisses the card directly.
Stop the shell with Ctrl+C.

## Follow one click

1. In the panel, `htm-action` names a permission `show-details`. Its
   `target="details"` matches the card's ID, without a `#`. Put declarations
   before the first visible content. They don't draw anything.
2. `input-press="action:show-details"` gives that permission to one copy
   of `action-pill`. The template declares `press` as a required action,
   separate from the text label.
3. `data-htm-action="input:press"` connects the button to the supplied action.
   Click the text or the padding. Press and release on the **same** button.
4. The card has its own declaration, `dismiss`. It supplies `overlay.close`
   without a target. The button can only dismiss its own card.

Changing `input-label="Details"` to `input-label="Info"` changes the
caption, not what happens when you click. The card also sets `--accent`
so its copy has a different color. Use inherited CSS variables to customize
a shared button without styling its private elements from the document.

### When a direct button is simpler

If you need a one-off control, [use a regular button on the surface](single-file.md#open-a-details-card).
For example, replace the panel's declaration and widget use with:

```html
<button id="open" type="button" data-htm-element="action-button"
        data-htm-action="overlay.toggle" data-htm-target="details">Details</button>
```

This direct button needs its own ID. It names the action and target
itself. The card can still use the widget. Restart after changing the
controls, even if the buttons look the same.

## Import a pair of buttons

Copy [imported.html](../../examples/widget-actions/imported.html),
[controls](../../examples/widget-actions/controls) and [art](../../examples/widget-actions/art)
together, then run `htmshell-live imported.html`. Both audio buttons open
the same card. **They do not change your volume or mute status.** Try
pressing the speaker icon and releasing over the microphone: nothing
should open. Then click either icon normally. The card uses a direct Close
button. Readings can show a dash if unavailable.

Alongside its text label, each button takes three independent inputs:
its picture, the level to display and the permission to open the card.
Here's the speaker's part:

```html
<htm-action name="show-details" source="overlay.toggle" target="details"></htm-action>
<htm-resource name="speaker" src="art/speaker.png"></htm-resource>
<htm-state name="sound" source="pipewire.default_sink.volume"></htm-state>

<htm-use component="ui.level-button" input-label="Speaker" input-icon="resource:speaker"
         input-level="state:sound" input-press="action:show-details"></htm-use>
```

The [library manifest](../../examples/widget-actions/controls/shell.json)
declares `press` on **both** widgets as
`{"name":"press","type":"action-reference","required":true}`.
Only the library needs a manifest. In its [templates](../../examples/widget-actions/controls/widgets.html),
`level-button` passes all three references to `button-face`:

```html
<htm-use component="button-face" input-icon="input:icon"
         input-level="input:level" input-press="input:press">
  <span data-htm-element="state-text" data-htm-bind="input.label"></span>
</htm-use>
```

Notice the colon in `input:press`: pass an action unchanged. The dot in
`input.label` reads the parent's label, here as content for the child's
slot. Don't write `input-label="input:label"` for a string. That would
display the literal text `input:label`. The child puts the image, label
and percentage **inside** its button. The library never needs to know the
card ID or the name of an action declared by the desktop.

## Customize Beacon

Keep the whole [widget-actions directory](../../examples/widget-actions)
together and work in a copy. Run `htmshell-live desktop.html --watch`.
In [Beacon](../../examples/widget-actions/desktop.html), the two level
buttons and the **Details** pill all toggle this screen's card. On narrow
screens the bar drops the extra labels, then the level buttons if needed.
The card still shows audio, battery and power profile readings. A missing
battery is different from a battery reporting 0%.

Try this while the card is open:

1. In a single save, change the panel button's `input-label="Details"`
   to `input-label="Info"` **and** mistype its `input-press="action:inspect"`
   as `input-press="action:inspec"`.
2. The terminal should report the unknown name. The old **Details** label
   should stay visible, the clock should keep ticking and Close should
   still work. None of the rejected save takes effect.
3. Fix just the spelling of `inspect` and save again. **Info** should now
   toggle the card without restarting. Try changing the colors under
   `.speaker` in [theme.css](../../examples/widget-actions/theme.css).

## Troubleshooting

| Symptom | What to check |
| --- | --- |
| Unknown action name | Look for the matching `htm-action` in this panel or card, above the first content. An alias from another surface won't work. |
| Expected an action reference | Pass `action:name` at the surface or forward `input:name` in a widget. A reading like `state:status` is read-only and can't grant permission. |
| Missing or invalid target | A standalone toggle needs the overlay ID, not a CSS selector. Match the output settings. A close action takes no target. |
| Can't reach Close | Keep an enabled Close button visible, inside the card and uncovered. Put long content in a scrolling area below it, as in Beacon. |
| Tab doesn't select a button | Set `data-htm-keyboard-interactivity="on-demand"` on the card, restart and check that the compositor granted focus. Panels do not take focus. |
| Restart required | Keep the controls and their actions in place during visual edits. Restart after adding, removing or rerouting a button. |

See the [action input rules](../types/HTMShell/HtmlWidget.md#action-inputs)
and [overlay input and reload rules](../types/HTMShell/HtmlOverlay.md).
For a widget that changes a device setting instead of opening a card,
see [mute the speaker or microphone](audio-actions.md) or
[choose a power profile](power-actions.md). Other device controls
require [manifest packages](state-and-actions.md).
