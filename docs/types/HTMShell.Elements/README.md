# `HTMShell.Elements`

The `HTMShell.Elements` module contains 8 immutable built-in behavior declarations.
[Standalone HTML](../HTMShell/HtmlPanel.md) supports `clock-text`,
three [read-only bindings](../HTMShell/HtmlReading.md) and `action-button`
for [toggling and closing one overlay](../HTMShell/HtmlOverlay.md#routing),
[muting and unmuting default audio devices](../../guide/audio-actions.md)
and [selecting a power profile](../../guide/power-actions.md).
Inside [inline](../HTMShell/HtmlWidget.md#literal-inputs) and
[imported](../HTMShell/HtmlLibrary.md) widgets, `state-text`,
`state-token` and `state-value` can also display literal inputs.
Repeats, range controls and peak monitors require a manifest shell.

## Elements

- [`state-text`](state-text.md): Projects typed state into text content.
- [`state-token`](state-token.md): Projects finite state into `data-htm-state`.
- [`action-button`](action-button.md): Dispatches one approved pointer or keyboard action.
- [`clock-text`](clock-text.md): Formats one wall-clock instant in a semantic `time` element.
- [`state-value`](state-value.md): Projects a numeric value into text and a `value` attribute.
- [`repeat`](repeat.md): Expands a keyed service collection from an inert template.
- [`range-control`](range-control.md): Sets one approved PipeWire node or channel volume target.
- [`peak-monitor`](PeakMonitor.md): Explicitly scopes mapped PipeWire scalar peak monitoring.

Declarations use ordinary HTML. Ordinary registered descendants inside a repeat use `data-htm-local-id` instead of `id`. [Component device rows](repeat.md#component-device-rows) and [component channel rows](repeat.md#component-channel-rows) use internal consumer identities. Unknown HTMShell behavior attributes are rejected.

User-defined kinds, dynamic loading, recursive repetition, scripting, and a
general event model are unavailable. `item.channels`, `item.links`,
`item.link_groups`, and monitor-local `peak.channels` provide one narrow
contextual repeat level under their documented PipeWire parents.

See [state and actions](../../guide/state-and-actions.md).
