# <img src="../assets/branding/htmshell-icon.png" alt="" width="40"> HTMShell documentation

HTMShell runs native desktop interfaces written in HTML and CSS. Start with
[a clock in one file](guide/single-file.md), open a card from the bar, or
use a [JSON package](guide/first-shell.md) for more controls and assets.

## Usage Guide

Follow the [step-by-step guide](guide/README.md) or go directly to a topic:

- [Introduction](guide/introduction.md)
- [Building a shell if you know Quickshell](guide/from-quickshell.md)
- [Running from source](guide/running-from-source.md)
- [Local install and rollback](guide/running-from-source.md#local-install-and-rollback)
- [Build a clock panel in one HTML file](guide/single-file.md)
- [Add a second panel with a shared theme](guide/single-file.md#add-a-bottom-panel)
- [Show a panel on one display](guide/single-file.md#choose-one-display)
- [Open a Details card in the same file](guide/single-file.md#open-a-details-card)
- [Show battery, audio and power readings in HTML](guide/native-readings.md)
- [Link a local stylesheet without a manifest](guide/single-file.md#link-a-local-stylesheet)
- [Show a local image in a panel or card](guide/single-file.md#show-a-local-image)
- [Reuse a widget in one HTML file](guide/widgets.md)
- [Share widgets between desktops](guide/widget-libraries.md)
- [Choose a widget's image](guide/widget-images.md)
- [Give a widget a live reading](guide/widget-readings.md)
- [Give a widget a button](guide/widget-actions.md)
- [Mute the speaker or microphone](guide/audio-actions.md)
- [Choose a power profile](guide/power-actions.md)
- [Create a panel and overlay package](guide/first-shell.md)
- [Lay out a panel and an overlay](guide/layout.md)
- [Fit a changing label beside fixed controls](guide/text-fitting.md)
- [Local packages](guide/packages.md)
- [Components](guide/components.md)
- [Edit a running shell](guide/reload-a-shell.md)
- [Surfaces](guide/surfaces.md)
- [State and actions](guide/state-and-actions.md)
- [Native state](guide/native-state.md)
- [Clocks and dates](guide/clock.md)
- [Power state](guide/power.md)
- [PipeWire audio](guide/audio.md)
- [Foreground filters](guide/visual-effects.md)

## HTMShell API

Browse the [full type reference](types/README.md) or start with a module:

- [`HTMShell`](types/HTMShell/README.md)
  - [Inline widgets](types/HTMShell/HtmlWidget.md)
  - [Standalone reading keys and formats](types/HTMShell/HtmlReading.md)
  - [Widget library imports](types/HTMShell/HtmlLibrary.md)
- [`HTMShell.Package`](types/HTMShell.Package/README.md)
- [`HTMShell.Component`](types/HTMShell.Component/README.md)
  - [Component inputs](types/HTMShell.Component/Input.md)
  - [Resource-reference inputs](types/HTMShell.Component/ResourceReferenceInput.md)
  - [State-reference inputs](types/HTMShell.Component/StateReferenceInput.md)
  - [Action-reference inputs](types/HTMShell.Component/ActionReferenceInput.md)
  - [Default and named slots](types/HTMShell.Component/Slot.md)
  - [Component styles](types/HTMShell.Component/Style.md)
  - [Component resources](types/HTMShell.Component/Resource.md)
- [`HTMShell.Elements`](types/HTMShell.Elements/README.md)
- [`HTMShell.State`](types/HTMShell.State/README.md)
- [`HTMShell.Actions`](types/HTMShell.Actions/README.md)
- [`HTMShell.Services.Clock`](types/HTMShell.Services.Clock/README.md)
- [`HTMShell.Services.UPower`](types/HTMShell.Services.UPower/README.md)
- [`HTMShell.Services.PipeWire`](types/HTMShell.Services.PipeWire/README.md)
- [`HTMShell.CSS`](types/HTMShell.CSS/README.md)

## Architecture

- [Renderer architecture](architecture/renderer.md)
- [Offscreen GPU validation](architecture/gpu-validation.md)
- [Paint, damage and hit coverage](architecture/paint-coverage.md)
- [Service contract validation](architecture/service-validation.md)
- [Composition status and native checks](architecture/composition-status.md)
