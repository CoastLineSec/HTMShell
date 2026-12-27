# `HTMShell`

The `HTMShell` module describes standalone HTML surfaces and the layer-shell
surfaces and resources of local manifests. Package identity and local
dependencies are documented by [`HTMShell.Package`](../HTMShell.Package/README.md).

## Types

- [`HtmlPanel`](HtmlPanel.md): One or two panels with embedded CSS, [local stylesheets](HtmlPanel.md#linked-stylesheets) and [images](HtmlPanel.md#local-images).
- [`HtmlReading`](HtmlReading.md): Read-only native data for panels and cards, with exact keys, elements and numeric formats.
- [`HtmlOverlay`](HtmlOverlay.md): An optional card opened by a button in the same file.
- [`HtmlWidget`](HtmlWidget.md): Inline templates with literal, image, reading and [action inputs](HtmlWidget.md#action-inputs), slots and scoped styles.
- [`HtmlLibrary`](HtmlLibrary.md): Import widgets from a local library.
- [`ShellManifest`](ShellManifest.md): Version 1 compatibility and version 2 package manifest.
- [`PanelSurface`](PanelSurface.md): Persistent full-width panel at the top or bottom.
- [`OverlaySurface`](OverlaySurface.md): Output-local transient overlay.

See [create the first shell](../../guide/first-shell.md) for a complete package.
