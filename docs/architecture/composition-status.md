# Composition status and native checks

The repository implements schema-v2 packages, immutable component definitions,
literal inputs, default and named slots, ownership-scoped styles, static raster
and simple-SVG resources, and required resource, state and action references.

## What package loading guarantees

A successful package load publishes the validated graph and its
[source inventory](../types/HTMShell.Package/README.md#source-inventory)
together with the [ordinary root file responses](../guide/packages.md#ordinary-root-files)
of each prepared document. The inventory records ownership and file roles;
the separate response table pins the bytes used by later loads of the same
snapshot. A rejected candidate leaves the previous snapshot in place.
Live manifest runs can opt in to [development reload](../guide/packages.md#development-reload).
A compatible edit stages new documents for every output before switching.
An incompatible edit leaves the running documents and their controls in place.

## Which entry point to use

| Entry point | What it checks | What happens when you edit a file |
| --- | --- | --- |
| [Standalone HTML](../guide/single-file.md) with `--validate-live` | Checks surface declarations, output names, edge conflicts, clocks, [reading keys and formats](../types/HTMShell/HtmlReading.md), button routes, [inline widgets](../types/HTMShell/HtmlWidget.md), [library imports](../types/HTMShell/HtmlLibrary.md), [linked stylesheets](../types/HTMShell/HtmlPanel.md#linked-stylesheets) and [local images](../types/HTMShell/HtmlPanel.md#local-images) without testing connected displays or devices | Run it again. No file watching or rendering. |
| Standalone HTML, live | Creates panels on [matching outputs](../guide/surfaces.md#outputs-and-scaling). An optional [card](../guide/single-file.md#open-a-details-card) starts closed. | With `--watch`, edit HTML, linked CSS, local images or imported libraries. A rejected edit keeps the previous configuration on every output. Restart to change output selection or button routes. |
| Headless package | Renders the root `index.html` where present | Run it again. It does not host a panel or overlay. |
| Manifest with `--validate-only` | Validates the local package graph and prepared roots | Run it again. It does not check all required live controls. |
| Manifest with [`--validate-live`](../guide/running-from-source.md#validate-a-manifest) | Also checks both expanded live templates without a desktop or services | Run it again. It does not watch files or test a specific output. |
| Live manifest, schema 1 or 2 | Checks both live documents, then creates an output-local pair on each eligible output | Existing documents keep their snapshot. Restart to pick up changes. |
| Live manifest with `--watch` | Also checks new generations against the existing surface settings and aggregate provider limits | A valid edit replaces all documents. A rejected edit leaves the previous generation active. |

Standalone HTML can reuse [widgets](../guide/widgets.md) within one
document or [import them](../guide/widget-libraries.md) from schema 2 libraries.
Both forms accept [images chosen by the panel or card](../guide/widget-images.md).
The surface owns the named source; the final widget owns the `img` and
its layout. Forwarding a reference does not authorize loading other files.
The surface can also supply a [native reading](../guide/native-readings.md)
through a slot or [pass a typed reading](../guide/widget-readings.md).
Only the surface can choose the source. Forwarding preserves its units
and gives no widget access to the service. A standalone surface can
independently pass an [overlay action](../guide/widget-actions.md),
a [mute operation](../guide/audio-actions.md) or a
[profile selection](../guide/power-actions.md). The final button
receives one action and, where required, its exact target. A card
belongs to one display. Audio buttons on multiple displays share
the same process-wide default role. A pointer press belongs to one
instance and one observed device lifetime, not the role alone.
Profile requests share a single provider. An observed service owner change
or loss of the selected choice retires that choice's held press. A waiting
selection remains tied to the authorizing control, not just the profile name.
For live value changes see [input safety](../types/HTMShell/HtmlOverlay.md#layout-with-changing-readings).
Only schema 2 packages export components. Neither entry point enables
dynamic input rebinding. Replacement preserves compatible
host state, not document identities. See [the edit and recovery walkthrough](../guide/reload-a-shell.md).

An [installed local copy](../guide/running-from-source.md#local-install-and-rollback)
uses the same manifest entry points. Validating it from outside the checkout
checks the copied package, not native presentation or desktop integration.

## What was verified on a Wayland desktop

### Standalone HTML

[Twins](../../examples/widgets/twins.html) demonstrated independent
inputs, inherited themes and projected clocks. Adding or removing a
widget's first stylesheet did not change which elements document
selectors could match.

With [Meridian Relay](../../examples/widgets/meridian.html) open on
three displays, a valid theme edit combined with an invalid widget input
left the previous configuration active on every display. Correcting just
the input applied both changes. Replacing a missing or invalid PNG also
recovered without an HTML edit.

On Vello, removing one output through the compositor retired its panels
and open card. The other displays kept updating. When the output returned,
it received fresh panels and its card started closed. This completed the
widget reconnection check. Physical cable disconnection and reconnection
were skipped.

### Manifest packages

Direct checks on both CPU and Vello covered the following manifest
scenarios:

- [Reload and recovery](../guide/reload-a-shell.md): a valid edit changed
  the buttons, incompatible edits left the previous shell usable, and the
  next valid edit restored the original colors. The activation count survived
  closing and reopening Details. Releasing a press held across replacement
  did not activate the new control.
- Wheel scrolling in nested containers, clicks on transformed and clipped
  controls, and retained scroll position after reopening Details.
- Slider dragging and release, matching percentage labels, and disabling
  and recovering the slider when the test audio output disappeared and returned.

Physical touchpad scrolling at the ends of a container remains unverified.
Wheel and simulated finger events do not substitute for that check.

In the [package graph example](../../examples/package-graph/shell.json),
the raster and SVG icons stayed visible without flicker through 12 directly
observed Clock changes with Details open on Vello. This covers the earlier
disappearance case, not every device, state source or duration.

Direct checks on a multi-output Wayland desktop covered disconnecting and
reconnecting one output and changing its scale from 100% to 125% and back.
The reconnected output started with fresh controls. Changing scale kept the
open overlay's counter and the buttons responded at their visible positions.
Repeat these checks on your target compositor. Closed retained overlays may
keep provider demand and retained-DOM updates, but must not request frames,
render, or present while closed.

Required parameterless action-reference inputs provide surface-local aliases,
explicit assignment, static forwarding, and component-owned `action-button`
consumers for 14 existing finite actions. A primary click or
[opted-in overlay keyboard activation](../guide/surfaces.md#keyboard-navigation)
uses the same resolved action. Their source and exact
target authority remain with the host or provider. Direct checks of the
Details counter and Close button cover output-local actions, not every
provider action.

The experimental [component device row profile](../types/HTMShell.Elements/repeat.md#component-device-rows)
allows a schema-v2 root to pass three read-only UPower projections into one
reusable component per keyed device. It does not add a general list input or
give components access to the collection. An empty collection cannot serve
as a native visual proof of repeated rows.

The [component channel row profile](../types/HTMShell.Elements/repeat.md#component-channel-rows)
allows one read-only component per item in `item.channels` below a root-owned
`pipewire.nodes` repeat. It exposes three explicit projections and adds no
parent access, write control, or new service subscription. A native visual
check requires a readable channel layout.

Direct checks with test devices covered a changing battery percentage,
device removal and return, and two stereo channels updating in place. These
checks do not establish behavior for every physical device.

The [automatic exit checks](../guide/running-from-source.md#automatic-exit-checks)
can check presentation and report failures, but cannot establish that the
visible result is correct.

## Current limits

Components cannot declare local state or actions, accept parameters for an
action reference, or load CSS URL assets or fonts. The two row profiles do
not enable general list inputs. Animation and physics remain
separate future work. Feature and documentation parity with Quickshell is a
project goal, not an acceptance result.

See [state-reference inputs](../types/HTMShell.Component/StateReferenceInput.md)
and [action-reference inputs](../types/HTMShell.Component/ActionReferenceInput.md),
plus the [renderer architecture](renderer.md), for their implemented contracts.
