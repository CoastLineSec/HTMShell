# Use a local widget library

Want the same clock on two desktops without maintaining two copies of its
markup? Put a library next to your HTML file. Each desktop can choose its
own colors, clock format and position. The library supplies the widget's
layout. Only the library needs a `shell.json`.

## Get the example

Download the [HTMShell repository](https://github.com/CoastLineSec/HTMShell)
using **Code > Download ZIP**, or use an existing checkout. Unpack it and
copy the entire [widget-library folder](../../examples/widget-library) to
your workspace. Work in that copy. Keep the files and directories together:

```text
desktop.html      Two panels and a Details card
theme.css         Your desktop theme
inline.html       A clock with its template in the file
imported.html     The same clock using the library
harbor/           The library you can share
  shell.json
  widgets.html
  widgets.css
  signal.svg
  beacons/        A second library used by Harbor
    shell.json
    light.html
    mark.png
```

If someone sends you just the library, copy the whole `harbor` directory
beside your own `desktop.html`. HTMShell reads local files. It does not
fetch a library from a URL or install anything.

## Add a label to an existing panel

Put this link directly inside `head` in your `desktop.html`:

```html
<link rel="htm-library" href="harbor" data-htm-alias="ui"
      data-htm-package="org.example.harbor">
```

Then put this inside a panel, next to your clock or other content:

```html
<div style="--harbor-accent: #ffb482">
  <htm-use component="ui.station-mark" input-label="Home"></htm-use>
</div>
```

Change `Home` to a name of your own. The blue light comes from the
library, and the text picks up the color set on the surrounding `div`.
Reuse the same widget in a second panel with a different label or color.
Both panels share the same link.

## Import a clock

Start with [inline.html](../../examples/widget-library/inline.html).
The `time-window` template puts a short bar on each side of the time.
To use Harbor's version, replace that entire template inside `head`
with the library link above:

- `href` points to the library directory, not its manifest.
- `data-htm-package` matches `package.id` in [harbor/shell.json](../../examples/widget-library/harbor/shell.json).
- `ui` is the short name you chose for this library in this document.

In your panel, change `component="time-window"` to
`component="ui.time-window"`. Keep your original `time`:

```html
<htm-use component="ui.time-window">
  <time id="local-time" data-htm-element="clock-text" data-htm-format="%H:%M:%S"></time>
</htm-use>
```

The result is [imported.html](../../examples/widget-library/imported.html).
Use it as a starting point if you already have a panel. The clock belongs
to your panel and fills the widget's required slot. To change the time
format, edit the `time` in your file, not the library.

With [htmshell-live installed](running-from-source.md#local-install-and-rollback),
run these commands from the copied folder:

```sh
htmshell-live imported.html --validate-live
htmshell-live imported.html
```

Look for `library=ui package=org.example.harbor` during validation.
You should see the same centered clock with two peach bars as in the
inline version. Stop with Ctrl+C. Use `inline.html` by itself if you
prefer a self-contained file.

## Customize Night Ferry

Open [desktop.html](../../examples/widget-library/desktop.html) and
[theme.css](../../examples/widget-library/theme.css). Then run:

```sh
htmshell-live desktop.html --validate-live
htmshell-live desktop.html --watch
```

The same `ui.station-mark` shows **NIGHT FERRY** by default on the top
panel, **LOCAL** in the footer and **UTC** in Details. Click **Details**
to compare the local and UTC clocks. Their seconds should match.

Try these edits one at a time:

1. In `desktop.html`, change `input-label="LOCAL"` to `input-label="HOME"`.
   Only the footer label changes.
2. In `theme.css`, change `--harbor-accent: #7ef0d9` to
   `--harbor-accent: #f4afff`. The top and bottom labels and the top clock
   accents turn pink. The card keeps its own sunset color.
3. In [harbor/widgets.css](../../examples/widget-library/harbor/widgets.css),
   change `letter-spacing: 2px` to `letter-spacing: 4px`. All three
   station labels spread out. Each keeps its own text and color.

The document sets inherited custom properties on the surrounding elements.
Harbor uses those values in its own stylesheet. A document rule targeting
Harbor's private `.station` class would not reach inside the widget.

The footer also mixes both kinds of widgets. Its inline `crossing-guide`
uses `ui.route-sign` and supplies **UTC** to its `destination` slot.
The sailboat belongs to Harbor. The blue light beside each station name
comes from Harbor's own dependency, `beacons`. You do not need to import
it separately to use the station mark.

Want the desktop to choose the artwork instead? See
[Orbit](widget-images.md#follow-an-icon-through-orbit), which passes a
local image through an inline widget into a library.

## Repair a library without restarting

In your copy, keep Details open. Rename `harbor/signal.svg` to
`signal-backup.svg`. The terminal reports a rejected reload. The
previous sailboats remain visible, the clocks continue, and the buttons
still work. Restore the name `signal.svg`. HTMShell retries without
requiring an edit to `desktop.html`. Stop with Ctrl+C.

On a first launch there is no working copy to retain. If validation fails:

| Problem | What to check |
| --- | --- |
| Library not found | Check that `harbor/shell.json` exists beside the HTML at the specified path. Don't point `href` at a ZIP file or a symlink. |
| Package ID mismatch | Verify you have the intended library, then compare its `package.id` with the link. Renaming a directory does not change the ID. |
| Unknown component | Use the alias from your own link and an export name from that library. Harbor's private `lights` alias is not available in your desktop. |
| Image input required | Declare the image in the panel or card and [pass it by name](widget-images.md#pass-one-image). |
| Widget requires a reading | Declare the source on the surface and [pass it as a typed input](widget-readings.md). |
| Widget requires an action | Supply an [overlay action](widget-actions.md#import-a-pair-of-buttons), [default-device mute action](audio-actions.md#import-a-control) or [power profile choice](power-actions.md#import-a-control) from that surface. For Boolean state inputs or other actions, use a [manifest shell](first-shell.md). |

## Share your own widgets

Copy the [Harbor directory](../../examples/widget-library/harbor) as a
starting point. Give it your own package ID. List the exports, inputs,
slots, styles and images in its [library manifest](components.md#export-a-definition).
Unlike [inline widgets](widgets.md), the packaged templates do not contain
`htm-input` or `style` declarations. Share the whole directory, including
its dependencies. Include a sample link, the customizable properties and
one working use in your instructions.

See the [library link reference](../types/HTMShell/HtmlLibrary.md) for
exact rules and limits.
