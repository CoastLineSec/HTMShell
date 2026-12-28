# Local Blitz DOM patch

- Repository: https://github.com/CoastLineSec/blitz
- Revision: `74b51b07ac0562b8de7a52bc6c1ba4511706af93`
- Crate: `packages/blitz-dom`, version `0.3.0-beta.1`
- License: MIT OR Apache-2.0. Both upstream license files are retained here.

The source and assets are copied from this revision. Local changes affect
`selectors::Element::is_root` in [src/stylo.rs](src/stylo.rs), inline hit
testing in [src/node/node.rs](src/node/node.rs), range defaults in
[assets/default.css](assets/default.css), and scoped media updates in
[src/document.rs](src/document.rs).

## Responsive selector scopes

The fork builds a separate Stylo author set for each selector scope.
Keeping only its initial cascade froze media results at installation
time. Changing the stylist device checks document origins, not these
separate sets. The first native configure can already cross a breakpoint.

Keep parsed sheets for conditional scopes in the owning document.
On a device change, compare effective media results and flush only
affected sets. Rebind existing memberships before style traversal and
retire cache-only cascades. Definition and instance handles identify a
scope, not an old cascade, so a new repeated row or a delayed attachment
uses the current rules. No sheet reparsing or changes to selector parents.

When synchronizing this change to the fork, carry the document-local
storage, device update and membership assignment together. Recheck the
Stylo author set and cache APIs on dependency changes. Run the debug
and release `component_styles` tests, `component_repeat_rows`, the
`scoped_breakpoint` runtime tests and the host's `replacement::responsive`
tests. Include changes before first layout and documents without a
matching document-level media query.

## Range control defaults

Give HTMShell's range controls a usable default box and a transparent
background instead of the generic text field's border and padding. Author
styles can override these defaults. Other input types are unchanged.
See the [shared range painter](../blitz-paint/PATCHES.md#range-controls).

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

## Inline pointer coordinates

[Inline layout](src/layout/inline.rs) includes the container's border and
padding in the position of each inline box. `Node::hit_inner` now visits
child boxes before subtracting those insets for inline text. This keeps
hover and pressed styles aligned with the painter's child transforms.

`Node::hit_inline_text` queries only the current layout's glyphs. HTMShell
uses it after testing the children so a text lookup cannot revisit a clipped
button. Check the selected line's vertical bounds because Parley's exact
cluster lookup can select the nearest line above or below the text.

When updating this patch, run the `inline_pointer` runtime tests and the
host's `first_shell_overlay_buttons_hit_their_painted_positions` test.

## Standalone manifest

`Cargo.toml.orig` is the upstream manifest. The standalone manifest expands
workspace metadata and dependency settings, points the three sibling
dependencies at the same controlled revision, and disables publication.
The workspace Git-source patch selects one DOM implementation for HTMShell,
Blitz HTML and Blitz paint. No dependency versions or features change.
