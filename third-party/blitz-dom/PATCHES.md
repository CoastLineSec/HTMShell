# Local Blitz DOM patch

- Repository: https://github.com/CoastLineSec/blitz
- Revision: `74b51b07ac0562b8de7a52bc6c1ba4511706af93`
- Crate: `packages/blitz-dom`, version `0.3.0-beta.1`
- License: MIT OR Apache-2.0. Both upstream license files are retained here.

The source and assets are copied from this revision. The only source change
is `selectors::Element::is_root` in [src/stylo.rs](src/stylo.rs).

## Document root and selector ownership

The selector parent deliberately stops at an ownership boundary. An element
there may still have a rendered parent and inherit its custom properties.
Testing for a missing selector parent marked these nodes as document roots.
Stylo then asserted that the inherited map was empty in debug builds and
used initial values instead of the inherited map in release builds.

Check for a document parent via `TNode` instead. This also keeps `:root`
from matching a component or projected element just because it has no
visible selector parent. Selector traversal, scope assignment, inheritance
parents and Stylo's assertions are unchanged.

Run `cargo test --locked --offline -p htm-runtime --test component_styles`
in both debug and release profiles when updating or retiring this patch.
Keep the inheritance, projection and live resize regressions in HTMShell.

## Standalone manifest

`Cargo.toml.orig` is the upstream manifest. The standalone manifest expands
workspace metadata and dependency settings, points the three sibling
dependencies at the same controlled revision, and disables publication.
The workspace Git-source patch selects one DOM implementation for HTMShell,
Blitz HTML and Blitz paint. No dependency versions or features change.
