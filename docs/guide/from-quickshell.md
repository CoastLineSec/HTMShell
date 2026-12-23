# Building a shell if you know Quickshell

Start with the [first shell](first-shell.md) to get a working bar and a
Details-style overlay. The table maps tasks from the
[Quickshell 0.2.1 guide](https://quickshell.org/docs/v0.2.1/guide/) and
[type index](https://quickshell.org/docs/v0.2.1/) to HTMShell. It compares
authoring tasks, not compatible APIs. You cannot load QML in HTMShell.
For placement, see [grid, flex and window geometry](layout.md).

| What you want to build | Where to start in HTMShell | What changes |
| --- | --- | --- |
| A [panel](https://quickshell.org/docs/v0.2.1/types/Quickshell/PanelWindow/) on each screen | [Panel placement](surfaces.md#panels), [top](../../examples/multi-output-shell/shell.json) and [bottom](../../examples/bottom-panel/shell.json) examples | Each eligible screen gets one full-width panel and one local overlay. Choose the same edge (`top` or `bottom`), thickness and space reservation for all screens. |
| A popup opened from the bar | [First shell](first-shell.md), [overlay type](../types/HTMShell/OverlaySurface.md) | The overlay covers the output. Position the card in CSS. Its rectangle receives input. Closing it retains its document. |
| A keyboard-operated control center | [Overlay keyboard navigation](surfaces.md#keyboard-navigation), [bottom panel example](../../examples/bottom-panel/shell.json) | Opt in to compositor-granted focus. Tab between enabled buttons, activate with Enter or Space, and dismiss with Escape. No exclusive capture or global shortcuts. |
| Reusable widgets with caller content | [Components](components.md), [package graph](../../examples/package-graph/shell.json) | Export HTML templates in a version 2 package. Pass typed inputs and use slots. A component cannot find surrounding services, IDs or actions. |
| A shared widget palette | [Theming walkthrough](components.md#give-one-button-two-palettes), [themed buttons](../../examples/themed-buttons/shell.json) | Inherit CSS custom properties from the caller. Component and caller selectors keep separate scopes. |
| Live text and buttons | [State and actions](state-and-actions.md), [built-in example](../../examples/built-in-panel/shell.json) | Pick a supported binding and a separate action. A component needs explicit authorization from the surface. There is no general expression or script language. |
| A [clock](https://quickshell.org/docs/v0.2.1/types/Quickshell/SystemClock/) | [Clocks and dates](clock.md), [formatted example](../../examples/formatted-clock/shell.json) | Format a root `clock-text` and choose a time zone. The format determines update frequency. A passed Clock string is already formatted. |
| Battery and [power profiles](https://quickshell.org/docs/v0.2.1/types/Quickshell.Services.UPower/) | [Power state](power.md), [power example](../../examples/power/shell.json) | Use the aggregate battery for one indicator, device rows for a list, and typed profile buttons for changes. Expect unavailable state on some systems. |
| A [PipeWire](https://quickshell.org/docs/v0.2.1/types/Quickshell.Services.Pipewire/) mixer | [Audio guide](audio.md), [basic controls](../../examples/audio-basic/shell.json), [inspector](../../examples/audio-inspector/shell.json) | Bind defaults, nodes, streams, channels, links and peaks through defined projections. Volume and mute have typed controls. Viewing links does not grant routing writes. |
| [Repeated instances](https://quickshell.org/docs/v0.2.1/types/Quickshell/Variants/) | [Repeat reference](../types/HTMShell.Elements/repeat.md), [device rows](../../examples/upower-device-rows/shell.json), [channel rows](../../examples/pipewire-channel-rows/shell.json) | Root templates use specific keyed collections. Reusable component rows support only UPower devices and PipeWire channels, not arbitrary lists. |
| Images and shadows | [Local files](packages.md#ordinary-root-files), [component images](../types/HTMShell.Component/ResourceReferenceInput.md), [filters](visual-effects.md) | Use a declared image in a component, not a CSS URL. Foreground filters do not blur desktop content behind a window. |
| Edit a loaded shell | [Edit and recover](reload-a-shell.md) | Use the live manifest option `--watch`. Keep the native surface configuration fixed. Replacements discard document-local input state. |

## What you still need to plan around

Use [development reload](packages.md#development-reload) for live manifest
edits. The host replaces all compatible documents together, not individual
objects. Restart for changes to native settings. See the
[current testing boundaries](../architecture/composition-status.md).

There are no equivalent author modules yet for system tray hosts,
notification servers, MPRIS players, Bluetooth or compositor workspace
management. If your shell depends on them, keep those functions outside
HTMShell. Check the [type reference](../types/README.md) for what you can
bind today.
