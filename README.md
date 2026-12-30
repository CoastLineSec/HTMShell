<p align="center">
  <img src="assets/branding/htmshell-logo.png" alt="HTMShell logo" width="640">
</p>

# HTMShell

**HTMShell (Hypertext Theming & Markup Shell)** is an experimental native desktop-shell platform that uses HTML and CSS as authoring languages for Linux desktop interfaces.

The goal is to make it possible to build panels, launchers, widgets, overlays, notifications, and other shell components using familiar web-style markup and styling without embedding a browser, WebView, Electron, GTK, Qt, or QML.

[One-file clock](docs/guide/single-file.md) | [Panel and overlay](docs/guide/first-shell.md) | [Developer documentation](docs/README.md) | [Type reference](docs/types/README.md)

## Try a clock panel

With `htmshell-live` installed, run a standalone file in a Wayland session
with layer shell:

```sh
htmshell-live examples/single-file/clock.html
```

The [minimal clock](examples/single-file/clock.html) centers local time in a
click-through bar. [Meridian](examples/single-file/polished-clock.html)
adds the date, UTC and a gradient. To use both edges of the screen, try
[Two panels](examples/single-file/two-panels.html) or
[Meridian Duo](examples/single-file/meridian-duo.html). To put a UTC clock
on just one display, try the [targeted footer](docs/guide/single-file.md#choose-one-display).
[Meridian Details](examples/single-file/details.html) puts a **Details**
button on the right. Click it to open a UTC clock on that display.
Each of these examples contains its own CSS. Stop with Ctrl+C.

Prefer a separate theme? [Link a local stylesheet](docs/guide/single-file.md#link-a-local-stylesheet)
without adding a manifest. Try the same card with [details.html](examples/modular/details.html)
and [theme.css](examples/modular/theme.css):

```sh
htmshell-live examples/modular/details.html --watch
```

To [show a local image](docs/guide/single-file.md#show-a-local-image),
use `<img src="assets/mark.png" alt="Meridian">` inside a panel or card.
[Meridian Atlas](examples/images/meridian.html) shares a PNG and an SVG
across two panels and a UTC card. Try `htmshell-live examples/images/meridian.html --watch`.

To [reuse widgets in one file](docs/guide/widgets.md), try
[Twins](examples/widgets/twins.html). It uses one template for a mint
local clock and an apricot UTC clock. [Meridian Relay](examples/widgets/meridian.html)
shares widgets between two panels and an interactive card.

To [share widgets across desktops](docs/guide/widget-libraries.md),
try [Night Ferry](examples/widget-library/desktop.html). Its HTML file
imports a local library and customizes its widgets with labels, colors
and clocks. The desktop needs no manifest.

```sh
htmshell-live examples/widget-library/desktop.html --watch
```

To [pick the artwork for a widget](docs/guide/widget-images.md), try
[Orbit](examples/widget-images/desktop.html). The desktop supplies a PNG
and a simple SVG to a shared clock design. Only the library needs a manifest.

To [display native readings](docs/guide/native-readings.md), start with
[battery charge](examples/native-readings/battery.html) or
[speaker and microphone volume](examples/native-readings/audio.html).
[Tide](examples/native-readings/desktop.html) combines them with a clock
and a Details card for mute status, device names and the power profile.
Each example is a single HTML file.

To [give one widget different readings](docs/guide/widget-readings.md),
try the same battery, speaker and microphone display in
[one file](examples/widget-readings/minimal.html), with an
[imported library](examples/widget-readings/imported.html), or on the
[Loft panel and its Details card](examples/widget-readings/desktop.html).

To [give a widget a button](docs/guide/widget-actions.md), reuse a
[single template](examples/widget-actions/minimal.html) for Details
and Close. [Beacon](examples/widget-actions/desktop.html) combines
those controls with a local library. Click the speaker or microphone
reading to inspect sound and power on that display. The buttons open
the card without changing your device settings.

```sh
htmshell-live examples/widget-actions/desktop.html --watch
```

To [mute or unmute your default speaker and microphone](docs/guide/audio-actions.md),
start with [two buttons in one file](examples/audio-actions/minimal.html)
or try [Cadence](examples/audio-actions/desktop.html). Unlike Beacon,
**these audio buttons change real device settings**. Toggling a muted
microphone can unmute it.

To [choose the system power profile](docs/guide/power-actions.md),
try [three buttons in one file](examples/power-actions/minimal.html).
[Solstice](examples/power-actions/desktop.html) combines the same choices
with a clock, mute buttons and a Details card. Only profiles the service
offers are selectable. Validation alone won't change a setting:

```sh
htmshell-live examples/power-actions/desktop.html --validate-live
```

To [fit a changing name beside fixed buttons](docs/guide/text-fitting.md),
compare [wrapping, clipping and ellipsis](examples/text-fitting/minimal.html).
[Axis](examples/text-fitting/axis.html) keeps the current audio output on
one line and shows full device names in **Details**. Its mute buttons
change real speaker and microphone settings.

See [running from source](docs/guide/running-from-source.md#run-a-single-html-file)
if you haven't installed the executable.

## Vision

HTML and CSS provide a mature and flexible language for designing interfaces. HTMShell applies that authoring model to the desktop while keeping rendering, input, and Wayland presentation native.

```text
HTML and CSS
      │
      ▼
HTMShell runtime
      │
      ▼
Wayland layer-shell presentation
      │
      ▼
Wayland compositor
```

## Design goals

* Real HTML and CSS authoring
* Native rendering without an embedded browser
* Layer-shell panels and overlays
* Standard Wayland surface and input lifecycles
* Incremental document updates
* Extensible theming and component development

## Project status

Feature and documentation [parity with Quickshell](docs/guide/from-quickshell.md) is a goal. HTMShell does
not run Quickshell configurations. The authoring API, runtime, and supported
CSS profile are experimental. A standalone HTML file defines
[one or two panels](docs/guide/single-file.md#add-a-bottom-panel)
and an optional [overlay card](docs/guide/single-file.md#open-a-details-card).
Each runs on all eligible outputs or one named output, with at most one
panel per edge (top or bottom) on any display. A manifest instead defines
one [interactive panel](docs/guide/surfaces.md#panels) and one overlay per
output. An overlay can opt into [keyboard navigation](docs/guide/surfaces.md#keyboard-navigation)
for its action buttons without taking exclusive focus.

Rendering uses one retained renderer-neutral scene with a CPU reference path.
An optional experimental Vello backend supports offscreen rendering, direct
Wayland presentation, damage-limited scene rasterization, and complete CPU
fallback on GPU failure. All ten bounded foreground filter functions execute
through both the CPU reference renderer and native experimental Vello passes.
GPU surface population remains full target, and backdrop filters are
unsupported.

The [native state guide](docs/guide/native-state.md) covers clocks, UPower
devices, Power Profiles and PipeWire. The two reusable row examples show
how to display [power devices](examples/upower-device-rows/shell.json)
and [audio channels](examples/pipewire-channel-rows/shell.json).
The [button theming walkthrough](docs/guide/components.md#give-one-button-two-palettes)
shows how one component can inherit different colors and typography from its callers.

HTMShell includes direct native PipeWire integration for nodes, application
streams, actual and configured defaults, volume, mute, ordered channels,
read-only routing links and groups, and explicit scalar peak monitoring. The
integration uses no subprocess wrapper, browser, or WebView.

Schema version 2 [packages](docs/guide/packages.md) can import local libraries
by validated reverse-DNS identity. Only the root shell creates surfaces.
Shells and libraries can export [components](docs/guide/components.md) with
literal inputs, slots, scoped styles, and declared raster or simple SVG images.
Each surface can explicitly pass an image, a read-only scalar state source, or
one of [14 parameterless actions](docs/types/HTMShell.Component/ActionReferenceInput.md)
with its exact target. Components receive no filesystem paths or service registries.

Component stylesheets cannot load URL assets or fonts. Manifest root documents
use a [separate local resource policy](docs/guide/packages.md#ordinary-root-files).
Reference inputs are required and statically bound. To reload local files
during development, use [`--watch`](docs/guide/running-from-source.md#watch-package-edits).
Ordinary runs do not watch files. See
[composition status](docs/architecture/composition-status.md) for the limits
of current support and live testing.

## Run locally

[Build from source](docs/guide/running-from-source.md) and try the
[first shell](docs/guide/first-shell.md). To run outside the checkout,
[keep the executable and its shell package together](docs/guide/running-from-source.md#local-install-and-rollback).
You can validate a new copy before replacing a working one.
