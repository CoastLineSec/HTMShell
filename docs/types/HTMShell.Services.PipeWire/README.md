# `HTMShell.Services.PipeWire`

Process-scoped PipeWire graph state and typed audio controls.

## Types

- [`PipeWire`](PipeWire.md): service state and node collection
- [`Node`](Node.md): repeated node fields and identity
- [`NodeType`](NodeType.md): node classification tokens
- [`NodeState`](NodeState.md): runtime node state tokens
- [`Defaults`](Defaults.md): actual and configured audio defaults
- [`DefaultControls`](DefaultControls.md): preferred output and input selection
- [`Properties`](Properties.md): bounded exact-key lookup
- [`AudioNode`](AudioNode.md): volume, mute, and control capability
- [`AudioControls`](AudioControls.md): typed item-local and actual-default controls
- [`Volume`](Volume.md): perceptual average and amplification bounds
- [`AudioChannel`](AudioChannel.md): ordered channel state and position tokens
- [`Channels`](Channels.md): contextual repetition, ordering, and fallback layouts
- [`ChannelControls`](ChannelControls.md): full-vector per-channel writes
- [`Link`](Link.md): individual PipeWire port links
- [`LinkGroup`](LinkGroup.md): source-target groups and member links
- [`LinkState`](LinkState.md): complete link state tokens
- [`Relations`](Relations.md): typed source, target, and peer projections
- [`NodeLinks`](NodeLinks.md): contextual node connection tracking
- [`PeakMonitoring`](PeakMonitoring.md): explicit shared stream and publication model
- [`PeakMonitor`](PeakMonitor.md): monitor-local state and lifecycle
- [`PeakChannel`](PeakChannel.md): ordered per-channel scalar peaks

The module does not expose channel mute, channel-map writes, link mutation,
stream movement, arbitrary metadata or property writes, waveforms, spectra,
recording, persistent peak history, or spatial graph rendering.

## Examples

- [Standalone mute buttons](../../../examples/audio-actions/minimal.html) and [Cadence](../../guide/audio-actions.md#try-cadence)
- [`audio-basic`](../../../examples/audio-basic/shell.json)
- [`audio-control-center`](../../../examples/audio-control-center/shell.json)
- [`audio-inspector`](../../../examples/audio-inspector/shell.json)
