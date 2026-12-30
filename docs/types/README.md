# Type reference

## `HTMShell.CSS`

Bounded CSS rendering behavior.

- [`text-overflow` and wrapping](HTMShell.CSS/TextOverflow.md)
- [`filter`](HTMShell.CSS/Filter.md)
- [Color filter functions](HTMShell.CSS/ColorFilterFunctions.md)
- [`blur()`](HTMShell.CSS/Blur.md)
- [`drop-shadow()`](HTMShell.CSS/DropShadow.md)

## `HTMShell`

HTML entry, manifest and surface types.

- [`HtmlPanel`](HTMShell/HtmlPanel.md)
- [`HtmlOverlay`](HTMShell/HtmlOverlay.md)
- [`HtmlReading`](HTMShell/HtmlReading.md)
- [`HtmlWidget`](HTMShell/HtmlWidget.md)
- [`HtmlLibrary`](HTMShell/HtmlLibrary.md)
- [`ShellManifest`](HTMShell/ShellManifest.md)
- [`PanelSurface`](HTMShell/PanelSurface.md)
- [`OverlaySurface`](HTMShell/OverlaySurface.md)

## `HTMShell.Package`

Local package identity, dependencies, and immutable graph snapshots.

- [`Package`](HTMShell.Package/README.md)

## `HTMShell.Component`

Component definitions, typed inputs, content projection, scoped stylesheets, declared raster and simple SVG resources, resource-reference values, read-only state-reference values, bounded action-reference values, and explicit uses.

- [`Component`](HTMShell.Component/README.md)
- [`Component.Input`](HTMShell.Component/Input.md)
- [`Component.ResourceReferenceInput`](HTMShell.Component/ResourceReferenceInput.md)
- [`Component.StateReferenceInput`](HTMShell.Component/StateReferenceInput.md)
- [`Component.ActionReferenceInput`](HTMShell.Component/ActionReferenceInput.md)
- [`Component.Slot`](HTMShell.Component/Slot.md)
- [`Component.Style`](HTMShell.Component/Style.md)
- [`Component.Resource`](HTMShell.Component/Resource.md)

## `HTMShell.Elements`

Validated behavior declarations on ordinary HTML.

- [`state-text`](HTMShell.Elements/state-text.md)
- [`state-token`](HTMShell.Elements/state-token.md)
- [`action-button`](HTMShell.Elements/action-button.md)
- [`clock-text`](HTMShell.Elements/clock-text.md)
- [`state-value`](HTMShell.Elements/state-value.md)
- [`repeat`](HTMShell.Elements/repeat.md)
- [`range-control`](HTMShell.Elements/range-control.md)
- [`peak-monitor`](HTMShell.Elements/PeakMonitor.md)

## `HTMShell.State`

Output, overlay, surface, and shell state.

- [`Output`](HTMShell.State/Output.md)
- [`Overlay`](HTMShell.State/Overlay.md)
- [`Surface`](HTMShell.State/Surface.md)
- [`Shell`](HTMShell.State/Shell.md)

## `HTMShell.Actions`

Typed actions for built-in buttons and audio range controls.

- [`Overlay`](HTMShell.Actions/Overlay.md)
- [`Clock`](HTMShell.Actions/Clock.md)
- [`PowerProfile`](HTMShell.Actions/PowerProfile.md)
- [`PipeWireAudio`](HTMShell.Actions/PipeWireAudio.md)
- [`PipeWireDefaults`](HTMShell.Actions/PipeWireDefaults.md)
- [`PipeWirePeaks`](HTMShell.Actions/PipeWirePeaks.md)

## `HTMShell.Services.Clock`

Process-scoped clock and date presentation.

- [`Clock`](HTMShell.Services.Clock/Clock.md)

## `HTMShell.Services.UPower`

Process-scoped UPower devices and power-profile state.

- [`UPower`](HTMShell.Services.UPower/UPower.md)
- [`Battery`](HTMShell.Services.UPower/Battery.md)
- [`DisplayDevice`](HTMShell.Services.UPower/DisplayDevice.md)
- [`DeviceCollection`](HTMShell.Services.UPower/DeviceCollection.md)
- [`UPowerDevice`](HTMShell.Services.UPower/UPowerDevice.md)
- [`UPowerDeviceState`](HTMShell.Services.UPower/UPowerDeviceState.md)
- [`UPowerDeviceType`](HTMShell.Services.UPower/UPowerDeviceType.md)
- [`PowerProfiles`](HTMShell.Services.UPower/PowerProfiles.md)
- [`PowerProfile`](HTMShell.Services.UPower/PowerProfile.md)
- [`PowerProfileHold`](HTMShell.Services.UPower/PowerProfileHold.md)
- [`PerformanceDegradationReason`](HTMShell.Services.UPower/PerformanceDegradationReason.md)

## `HTMShell.Services.PipeWire`

Process-scoped PipeWire graph and audio state.

- [`PipeWire`](HTMShell.Services.PipeWire/PipeWire.md)
- [`Node`](HTMShell.Services.PipeWire/Node.md)
- [`NodeType`](HTMShell.Services.PipeWire/NodeType.md)
- [`NodeState`](HTMShell.Services.PipeWire/NodeState.md)
- [`Defaults`](HTMShell.Services.PipeWire/Defaults.md)
- [`DefaultControls`](HTMShell.Services.PipeWire/DefaultControls.md)
- [`Properties`](HTMShell.Services.PipeWire/Properties.md)
- [`AudioNode`](HTMShell.Services.PipeWire/AudioNode.md)
- [`AudioControls`](HTMShell.Services.PipeWire/AudioControls.md)
- [`Volume`](HTMShell.Services.PipeWire/Volume.md)
- [`AudioChannel`](HTMShell.Services.PipeWire/AudioChannel.md)
- [`Channels`](HTMShell.Services.PipeWire/Channels.md)
- [`ChannelControls`](HTMShell.Services.PipeWire/ChannelControls.md)
- [`Link`](HTMShell.Services.PipeWire/Link.md)
- [`LinkGroup`](HTMShell.Services.PipeWire/LinkGroup.md)
- [`LinkState`](HTMShell.Services.PipeWire/LinkState.md)
- [`Relations`](HTMShell.Services.PipeWire/Relations.md)
- [`NodeLinks`](HTMShell.Services.PipeWire/NodeLinks.md)
- [`PeakMonitoring`](HTMShell.Services.PipeWire/PeakMonitoring.md)
- [`PeakMonitor`](HTMShell.Services.PipeWire/PeakMonitor.md)
- [`PeakChannel`](HTMShell.Services.PipeWire/PeakChannel.md)
