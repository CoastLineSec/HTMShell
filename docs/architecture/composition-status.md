# Composition status and remaining acceptance

The repository implements schema-v2 packages, immutable component definitions,
literal inputs, default and named slots, ownership-scoped styles, static raster
and simple-SVG resources, and required resource-reference inputs.

## What package loading guarantees

A successful package load publishes the validated graph and its
[source inventory](../types/HTMShell.Package/README.md#source-inventory)
together with the [ordinary root file responses](../guide/packages.md#ordinary-root-files)
of each prepared document. The inventory records ownership and file roles;
the separate response table pins the bytes used by later loads of the same
snapshot. A rejected candidate leaves the previous snapshot in place.
Live manifest runs can opt in to [development reload](../guide/packages.md#development-reload).
A compatible edit stages new documents for every output before switching.
The native failed-edit and recovery sequence still needs direct verification.

## Which entry point to use

| Entry point | What it checks | What happens when you edit a file |
| --- | --- | --- |
| Headless package | Renders the root `index.html` where present | Run it again. It does not host a panel or overlay. |
| Manifest with `--validate-only` | Validates the local package graph and prepared roots | Run it again. It does not check all required live controls. |
| Manifest with [`--validate-live`](../guide/running-from-source.md#validate-a-manifest) | Also checks both expanded live templates without a desktop or services | Run it again. It does not watch files or test a specific output. |
| Live manifest, schema 1 or 2 | Checks both live documents, then creates an output-local pair on each eligible output | Existing documents keep their snapshot. Restart to pick up changes. |
| Live manifest with `--watch` | Also checks new generations against the existing surface settings and aggregate provider limits | A valid edit replaces all documents. A rejected edit leaves the previous generation active. |

Only schema 2 exposes component definitions and local libraries. Neither
schema enables dynamic input rebinding. Replacement preserves compatible
host state, not document identities. See [the edit and recovery walkthrough](../guide/reload-a-shell.md).

An [installed local copy](../guide/running-from-source.md#local-install-and-rollback)
uses the same manifest entry points. Validating it from outside the checkout
checks the copied package, not native presentation or desktop integration.

## What needs live verification

Required typed state-reference inputs are implemented and experimental. The
previous raster-disappearance case did not reproduce in a long-lived native
Vello run with Details open through 12 Clock changes. A subsequent direct user
check also kept images visible while hovering with Details confirmed open and
then crossing a Clock update. This verifies that bounded case, not every state
source, interaction, or lifecycle acceptance criterion. Passing CPU or offscreen
GPU tests alone does not establish native visual acceptance.

Do not treat the presence of syntax or an example as completion of its live
acceptance requirements. Closed retained overlays may keep provider demand and
retained-DOM updates, but must not request frames, render, or present while
closed. Live output reconnect and scale changes still require direct checks
on the target compositor.

Required parameterless action-reference inputs provide surface-local aliases,
explicit assignment, static forwarding, and component-owned `action-button`
consumers for 14 existing finite actions. A primary click or
[opted-in overlay keyboard activation](../guide/surfaces.md#keyboard-navigation)
uses the same resolved action. Their source and exact
target authority remain with the host or provider. Native visible action
acceptance requires direct user verification; the presence of syntax or an
example does not establish it.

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

## Current limits

Components cannot declare local state or actions, accept parameters for an
action reference, or load CSS URL assets or fonts. The two row profiles do
not enable general list inputs. Animation and physics remain
separate future work. Feature and documentation parity with Quickshell is a
project goal, not an acceptance result.

See [state-reference inputs](../types/HTMShell.Component/StateReferenceInput.md)
and [action-reference inputs](../types/HTMShell.Component/ActionReferenceInput.md),
plus the [renderer architecture](renderer.md), for their implemented contracts.
