<p align="center">
  <img src="assets/branding/htmshell-logo.png" alt="HTMShell logo" width="640">
</p>

# HTMShell

**HTMShell (Hypertext Theming & Markup Shell)** is an experimental native desktop-shell platform that uses HTML and CSS as authoring languages for Linux desktop interfaces.

The goal is to make it possible to build panels, launchers, widgets, overlays, notifications, and other shell components using familiar web-style markup and styling without embedding a browser, WebView, Electron, GTK, Qt, or QML.

[Developer documentation](docs/README.md)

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

The authoring API, runtime, and supported CSS profile are experimental and may change as development continues.

Rendering uses one retained renderer-neutral scene with a CPU reference path.
An optional experimental Vello backend supports offscreen rendering, direct
Wayland presentation, damage-limited scene rasterization, and complete CPU
fallback on GPU failure. All ten bounded foreground filter functions execute
through both the CPU reference renderer and native experimental Vello passes.
GPU surface population remains full target, and backdrop filters are
unsupported.

HTMShell includes direct native PipeWire integration for nodes, application
streams, actual and configured defaults, volume, mute, ordered channels,
read-only routing links and groups, and explicit scalar peak monitoring. The
integration uses no subprocess wrapper, browser, or WebView.

Local schema version 2 packages provide validated reverse-DNS identities,
optional SemVer metadata, and bounded offline library dependency graphs.
Only the root shell package creates panel and overlay surfaces. Shell and
library packages may export inert static HTML components with explicit,
deterministic instantiation, literal inputs, required static resource-reference,
read-only state-reference, and parameterless action-reference inputs, bounded
default or named content slots, package-owned scoped
stylesheets, and declared static raster or simple SVG resources. Strict
surface-local catalogs can pass caller-owned images into component image nodes
without exposing path authority. Strict surface-local state aliases can pass
finite provider-owned scalar state into exact component consumers without
exposing registry authority. Strict surface-local action aliases pass one of 14
existing finite actions and its exact target into component-owned buttons
without granting registry, command, callback, or writable-state authority. See
[action-reference inputs](docs/types/HTMShell.Component/ActionReferenceInput.md).
SVG subresources, CSS URL assets, component fonts, optional or dynamic reference
inputs, parameterized or component-local actions, and hot reload are not yet
available.
