# Composition status and remaining acceptance

The repository implements schema-v2 packages, immutable component definitions,
literal inputs, default and named slots, ownership-scoped styles, static raster
and simple-SVG resources, and required resource-reference inputs.

Required typed state-reference inputs are implemented and experimental. Their
manifest, authorization, forwarding, consumer, and modeled lifecycle tests do
not close native visual acceptance. In particular, the long-lived native Vello
case involving Clock updates with an open Details overlay still needs direct
live verification after renderer corrections. Passing CPU or offscreen GPU
tests does not establish the result of that case.

Do not treat the presence of syntax or an example as completion of its live
acceptance requirements. Closed retained overlays may keep provider demand and
retained-DOM updates, but must not present while closed.

Action-reference inputs and component-local state or actions are not
implemented. Component repeat integration, CSS catalog images, hot reload,
animation, and physics remain separate future work. Close the current state
capability and lifecycle acceptance before adding the next capability.

See [state-reference inputs](../types/HTMShell.Component/StateReferenceInput.md)
and the [renderer architecture](renderer.md) for their implemented contracts.
