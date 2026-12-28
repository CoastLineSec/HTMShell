# Native state

In [standalone HTML](native-readings.md) and manifest shells, use
[`state-text`](../types/HTMShell.Elements/state-text.md) for a label,
[`state-value`](../types/HTMShell.Elements/state-value.md) for a number
or [`state-token`](../types/HTMShell.Elements/state-token.md) for CSS.
Standalone HTML reads [specific process-wide keys](../types/HTMShell/HtmlReading.md).
Pass one to an inline or imported widget with [`htm-state`](widget-readings.md).
Grant a [mute action](audio-actions.md) or [power profile selection](power-actions.md)
separately to request a change.
A manifest adds output and surface state, device lists and more controls.

## Clock

[`clock.time`](../types/HTMShell.Services.Clock/Clock.md) is process-scoped local time in fixed `HH:mm` form. For custom time and date output, use [`clock-text`](../types/HTMShell.Elements/clock-text.md). It supports validated formats, local time, UTC, and named IANA zones.

One scheduler serves every clock declaration and fixed binding. It uses the earliest visible deadline and remains idle between deadlines. See [clocks and dates](clock.md).

## Power

UPower supplies aggregate battery state, external-power state, and a live device collection. Power Profiles supplies the active power mode, availability, holds, and degradation state. Both services share one process connection when used.

An absent battery and an unavailable UPower service are different states. The Power Profiles service may also be unavailable without affecting UPower. HTMShell does not read battery hardware directly from sysfs.

See the [power guide](power.md) and [`HTMShell.Services.UPower`](../types/HTMShell.Services.UPower/README.md).

## PipeWire

PipeWire provides process-scoped nodes, read-only links and link groups, actual and configured default relationships, audio state, and typed volume and mute controls. Documents request graph, relation, node, and audio details automatically through their bindings and controls. See [PipeWire audio](audio.md) and [`HTMShell.Services.PipeWire`](../types/HTMShell.Services.PipeWire/README.md).

Clock, power, and PipeWire updates are event-driven. They do not use state polling or per-output sources.
