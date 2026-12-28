# Building a shell if you know Quickshell

Start with [one HTML file](single-file.md) for a clock bar, native readings
and an optional card, or the [manifest walkthrough](first-shell.md)
for device lists and more actions.
The table maps tasks from the
[Quickshell 0.3.2 guide](https://quickshell.org/docs/v0.3.2/guide/introduction/) and
[type index](https://quickshell.org/docs/v0.3.2/) to HTMShell. It compares
authoring tasks, not compatible APIs. You cannot load QML in HTMShell.
For placement, see [grid, flex and window geometry](layout.md).

| What you want to build | Where to start in HTMShell | What changes |
| --- | --- | --- |
| A single entry file | [Clock panel](../../examples/single-file/clock.html) | Run `htmshell-live clock.html` in its folder. The file supplies HTML, CSS and native clock declarations. No manifest or scripts. |
| A shared theme file | [Link a local stylesheet](single-file.md#link-a-local-stylesheet) | Use a stylesheet link in the HTML head. Run the HTML file with `--watch` to pick up edits to either file. |
| A [panel](https://quickshell.org/docs/v0.3.2/types/Quickshell/PanelWindow/) on each screen | [Two panels in HTML](single-file.md#add-a-bottom-panel), [top](../../examples/multi-output-shell/shell.json) and [bottom](../../examples/bottom-panel/shell.json) manifest examples | Standalone HTML defaults to all eligible screens, with at most one panel per edge (top and bottom) on each. A manifest creates one interactive panel and an overlay on each eligible screen. |
| A panel on just one screen | [Choose one display](single-file.md#choose-one-display), [targeted footer](../../examples/single-file/targeted-footer.html) | In standalone HTML, set `data-htm-output` to the exact Wayland output name. There is no screen index or script to run. If the display disconnects, the panel waits for that name to return. |
| A popup opened from the bar | [One-file Details card](single-file.md#open-a-details-card), [manifest overlay](../types/HTMShell/OverlaySurface.md) | This is not an anchored popup. The overlay covers the output. Position the card in CSS. Its rectangle receives input. Closing it retains its document. |
| A keyboard-operated control center | [Overlay keyboard navigation](surfaces.md#keyboard-navigation), [bottom panel example](../../examples/bottom-panel/shell.json) | Opt in to compositor-granted focus. Tab between enabled buttons, activate with Enter or Space, and dismiss with Escape. No exclusive capture or global shortcuts. |
| Reusable widgets with caller content | [Inline widgets](widgets.md), [local libraries](widget-libraries.md), [package components](components.md) | Define or import widgets in the HTML head. Pass literals, images, [typed live readings](widget-readings.md), [overlay actions](widget-actions.md), [mute actions](audio-actions.md) and [profile choices](power-actions.md). Use slots for content, including clocks. Use a version 2 package to export a library or pass other actions. |
| A shared widget palette | [Theming walkthrough](components.md#give-one-button-two-palettes), [themed buttons](../../examples/themed-buttons/shell.json) | Inherit CSS custom properties from the caller. Component and caller selectors keep separate scopes. |
| Live text and buttons | [State and actions](state-and-actions.md), [built-in example](../../examples/built-in-panel/shell.json) | Pick a supported binding and a separate action. A component needs explicit authorization from the surface. There is no general expression or script language. |
| A [clock](https://quickshell.org/docs/v0.3.2/types/Quickshell/SystemClock/) | [Clocks and dates](clock.md), [formatted example](../../examples/formatted-clock/shell.json) | Format a root `clock-text` and choose a time zone. The format determines update frequency. A passed Clock string is already formatted. |
| A read-only status bar | [Native readings](native-readings.md), [Tide](../../examples/native-readings/desktop.html) | Use a [fixed key and format](../types/HTMShell/HtmlReading.md) to display the battery, power profile and default audio devices directly in HTML. No service objects or device controls. |
| Battery and [power profiles](https://quickshell.org/docs/v0.3.2/types/Quickshell.Services.UPower/) | [Power state](power.md), [Solstice](power-actions.md#try-solstice), [power example](../../examples/power/shell.json) | Read the aggregate battery or select an advertised profile directly in standalone HTML. The display follows confirmed service state. Use a manifest for device lists and holds. No hold creation or release. |
| A [PipeWire](https://quickshell.org/docs/v0.3.2/types/Quickshell.Services.Pipewire/) mixer | [Cadence](audio-actions.md#try-cadence), [audio guide](audio.md), [basic controls](../../examples/audio-basic/shell.json), [inspector](../../examples/audio-inspector/shell.json) | Standalone HTML can mute and unmute the actual default output and input. Use a manifest for volume sliders, nodes, streams, channels, links and peaks. Viewing links does not grant routing writes. |
| [Repeated instances](https://quickshell.org/docs/v0.3.2/types/Quickshell/Variants/) | [Repeat reference](../types/HTMShell.Elements/repeat.md), [device rows](../../examples/upower-device-rows/shell.json), [channel rows](../../examples/pipewire-channel-rows/shell.json) | Root templates use specific keyed collections. Reusable component rows support only UPower devices and PipeWire channels, not arbitrary lists. |
| Images and shadows | [Standalone images](single-file.md#show-a-local-image), [widget images](widget-images.md), [package files](packages.md#ordinary-root-files), [component images](../types/HTMShell.Component/Resource.md), [filters](visual-effects.md) | Pass a local image to an inline or imported widget. This is not an icon theme lookup or CSS URL. Foreground filters do not blur desktop content behind a window. |
| Edit a loaded shell | [Edit and recover](reload-a-shell.md) | Append `--watch` to the standalone or manifest command. Keep the native surface configuration fixed. Replacements discard document-local input state. |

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
