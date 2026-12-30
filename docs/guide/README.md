# Usage Guide

Start with the [introduction](introduction.md), then [run HTMShell from source](running-from-source.md).

If you know Quickshell, [compare common tasks and limits](from-quickshell.md).

## Build a shell

1. [Build a clock panel](single-file.md) and [open a card](single-file.md#open-a-details-card) in one HTML file.
2. [Create a shell package](first-shell.md) with a panel and an overlay.
3. [Arrange the layout](layout.md) with grid and flex.
4. [Choose surface settings](surfaces.md) for sizing, outputs and scaling.
5. [Connect state and actions](state-and-actions.md) to HTML controls.
6. [Edit a running shell](reload-a-shell.md) and recover from an invalid edit.

## Reuse and style

- [Fit text beside fixed controls](text-fitting.md): wrap, clip or show an ellipsis as a label changes.
- [Link a local stylesheet](single-file.md#link-a-local-stylesheet): edit a shared panel and card theme without a manifest.
- [Show a local image](single-file.md#show-a-local-image): share a PNG and a simple SVG across two panels and a card.
- [Reuse a widget in one file](widgets.md): give each clock its own label, content and colors.
- [Use a local widget library](widget-libraries.md): import, theme and share widgets between desktops.
- [Choose a widget's image](widget-images.md): use a slot or pass an image to an inline or imported widget.
- [Give a widget a live reading](widget-readings.md): build one percentage display for the battery, speaker and microphone.
- [Give a widget a button](widget-actions.md): reuse Details and Close controls in a single file or a library.
- [Mute the speaker or microphone](audio-actions.md): add a button in standalone HTML, then reuse it for both devices.
- [Choose a power profile](power-actions.md): request a supported mode from a panel or card and show the confirmed selection.
- [Local packages](packages.md): manifests, libraries, dependencies and asset paths.
- [Components](components.md): templates, inputs, slots, scoped styles and images.
- [Theme a reusable button](components.md#give-one-button-two-palettes): caller colors, typography, labels and shared icons.
- [Foreground filters](visual-effects.md): colors, blur, shadows and rendering limits.
- [Paint and hit coverage](../architecture/paint-coverage.md): what a parsed CSS value actually draws and where controls accept clicks.

## Connect native data

- [Native state](native-state.md): shared services and update behavior.
- [Show native readings in one HTML file](native-readings.md): battery, speaker, microphone and power profile.
- [Clocks and dates](clock.md): formats, time zones and pause controls.
- [Power state](power.md): battery, devices and power profiles.
- [PipeWire audio](audio.md): nodes, links, volume, mute, channels and peak monitors.

Exact fields, values, and limitations are listed in the [type reference](../types/README.md).
