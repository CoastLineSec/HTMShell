# `HTMShell.Actions`

The `HTMShell.Actions` module lists typed actions accepted by [`action-button`](../HTMShell.Elements/action-button.md).

Standalone HTML supports [overlay toggle and close](../HTMShell/HtmlOverlay.md#routing),
[three default-device mute operations](PipeWireAudio.md#mute-actions)
and [three power profile choices](PowerProfile.md).
Use [`htm-action`](../HTMShell/HtmlWidget.md#action-declarations) to supply
one of these actions to a widget. The full list below is for manifests.

## Action groups

- [`Overlay`](Overlay.md): Open, close, and mutate an output-local overlay.
- [`Clock`](Clock.md): Enable, disable, or toggle one document-local clock.
- [`PowerProfile`](PowerProfile.md): Select a process power profile.
- [`PipeWireAudio`](PipeWireAudio.md): Control mute and average volume on one audio node.
- [`PipeWireDefaults`](PipeWireDefaults.md): Select or clear configured audio defaults.
- [`PipeWirePeaks`](PipeWirePeaks.md): Enable, disable, or toggle one explicit peak monitor.

Actions are validated against their source surface during document initialization and again at dispatch.

A surface can pass one of the 14 non-contextual parameterless actions through a
strict local `actionReferences` alias and required
[action-reference input](../HTMShell.Component/ActionReferenceInput.md). The
component receives only that resolved action and exact target, never this action
table, a registry, or authority to construct another name. The existing root,
repeat, range-control, and peak-monitor action profiles remain separate.
