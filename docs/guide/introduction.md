# Introduction

Design your desktop like a website. Run it like a native application.

Start with [one HTML file](single-file.md) for a panel with embedded CSS
and a native clock. You can [use both edges of the screen](single-file.md#add-a-bottom-panel)
and [open a Details card](single-file.md#open-a-details-card) in that
file. If you prefer a separate theme, [link a local stylesheet](single-file.md#link-a-local-stylesheet).
You can also [use local images](single-file.md#show-a-local-image),
[reuse widgets in the same file](widgets.md) or
[import a local library](widget-libraries.md). To show battery or audio
levels, [add native readings](native-readings.md) directly in the HTML.
To open a card from a reusable button, [pass an overlay action](widget-actions.md).
To control your default speaker or microphone, [add a mute button](audio-actions.md).
To change power modes, [add profile buttons](power-actions.md).
Choose a manifest for device lists or volume sliders.

An HTMShell package is a local directory with a manifest, HTML documents,
CSS and optional assets:

```text
shell.json
panel.html
overlay.html
style.css
assets/
```

The manifest creates shell surfaces. HTML defines their structure. CSS controls layout and appearance. Validated built-in elements bind native state and typed actions to ordinary HTML.

HTMShell parses, lays out, paints, and presents each document through Wayland. It does not embed a browser or toolkit. JavaScript is not supported.

The runtime and its authoring interfaces are experimental. The tracked [static panel example](../../examples/static-panel/shell.json) shows the complete package shape.

Continue with [running from source](running-from-source.md) or [create the first shell](first-shell.md).
