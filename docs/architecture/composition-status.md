# Composition status and remaining acceptance

The repository implements schema-v2 packages, immutable component definitions,
literal inputs, default and named slots, ownership-scoped styles, static raster
and simple-SVG resources, and required resource-reference inputs.

Required typed state-reference inputs are implemented and experimental. The
previous raster-disappearance case did not reproduce in a long-lived native
Vello run with Details open through 12 Clock changes. A subsequent direct user
check also kept images visible while hovering with Details confirmed open and
then crossing a Clock update. This verifies that bounded case, not every state
source, interaction, or lifecycle acceptance criterion. Passing CPU or offscreen
GPU tests alone does not establish native visual acceptance.

Do not treat the presence of syntax or an example as completion of its live
acceptance requirements. Closed retained overlays may keep provider demand and
retained-DOM updates, but must not present while closed.

Required parameterless action-reference inputs provide surface-local aliases,
explicit assignment, static forwarding, and component-owned primary-pointer
`action-button` consumers for 14 existing finite actions. Their source and exact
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

Component-local state or actions, parameterized actions, broader repeat
integration, CSS catalog images, hot reload, animation, and physics remain
separate future work.

See [state-reference inputs](../types/HTMShell.Component/StateReferenceInput.md)
and [action-reference inputs](../types/HTMShell.Component/ActionReferenceInput.md),
plus the [renderer architecture](renderer.md), for their implemented contracts.
