# Blitz integration provenance

The workspace selects a single revision of [CoastLineSec/blitz](https://github.com/CoastLineSec/blitz)
for DOM, HTML, Paint and Traits. See the workspace manifest and lockfile for
the exact revision. The [integration register](https://github.com/CoastLineSec/blitz/blob/05e33130ea08b1dcac199054c8f65d047838fa02/docs/htmshell-integration.md)
links each change to its source and tests. These corrections build on selector ownership
revision `74b51b07ac0562b8de7a52bc6c1ba4511706af93`, based on DioxusLabs/blitz
`389e3762fc0ac19f6de7c0cec7201d0c8bde393a`.
The two packages use MIT OR Apache-2.0; both license texts remain in the
integration tree. The MIT notice for adapted hit geometry remains in HTMShell.

DOM: `packages/blitz-dom` (0.3.0-beta.1); changed paths are
`src/stylo.rs`, `src/node/node.rs`, `assets/default.css` and `src/document.rs`.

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

When updating the integration, carry the document-local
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
See the shared range painter below.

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

Inline layout (`src/layout/inline.rs`) includes the container's border and
padding in the position of each inline box. `Node::hit_inner` now visits
child boxes before subtracting those insets for inline text. This keeps
hover and pressed styles aligned with the painter's child transforms.

`Node::hit_inline_text` queries only the current layout's glyphs. HTMShell
uses it after testing the children so a text lookup cannot revisit a clipped
button. Check the selected line's vertical bounds because Parley's exact
cluster lookup can select the nearest line above or below the text.

When updating this patch, run the `inline_pointer` runtime tests and the
host's `first_shell_overlay_buttons_hit_their_painted_positions` test.

## Paint integration

Paint: `packages/blitz-paint` (0.3.0-beta.1); changed paths are
`src/lib.rs`, `src/render.rs`, `src/render/clip_path.rs` and
`src/render/form_controls.rs`.

## Range controls

Record the track and, for known values, the filled portion and thumb for
HTMShell range controls. The existing element transform and clips apply to
these shapes. The painter reads the input's numeric attributes and disabled
flag, not the audio service. HTMShell includes these attributes in the
retained paint signature. Run the runtime's `range_paint` and
`range_thumb_updates_damage_both_positions_and_return_to_idle` tests and the
serial `hardware_range_thumb_moves_with_authoritative_volume` GPU test when
updating this patch.

## Scrolled inline content

The content transform already subtracts the scroll offset. Keep the inline
origin relative to that transform so text and markers move once, at the same
rate as child boxes. The container background and clip remain stationary.

## Empty inset clips

When the opposing edges of an `inset()` meet or overlap, the clip conversion
returns an empty path instead of no clip. Both recording modes keep the clip
layer around the element and its descendants. This preserves the painter's
separate own-outline pass and does not skip any nested filter commands.

## Complete SourceGraphic recording

The ordinary `paint_scene` API retains the pinned painter's culling policy. It
delegates with default `PaintOptions`, whose `disable_culling` flag is false.

The opt-in `paint_scene_with_options` API accepts
`PaintOptions { disable_culling: true }`. This disables geometric early returns
for viewport/ancestor-scrollport bounds and effectively zero-area clips. It
allows a caller to record complete filter-bearing ancestry and SourceGraphic
commands before applying spatial filters. It does not mutate the document,
change layout, remove explicit clip layers, or change any filter, opacity,
transform, mask, or layer command. The option propagates into subdocument
painters. Existing `display:none`, hidden, and zero-opacity no-paint behavior
is unchanged.

The caller is responsible for bounding the complete recording and intermediate
effect images, preserving recorded filter-plan order, avoiding work for
noncontributing outputs, and applying final external clipping. This is not a
cache or presentation workaround and does not add a rendering backend.

HTMShell admits at most 1,024 layer pushes in a complete recording. The pinned
layer manager can otherwise silently omit later layers after its cumulative
cap; the caller rejects such a recording rather than accepting missing clips
or filters. The layer-manager implementation itself is unchanged.
