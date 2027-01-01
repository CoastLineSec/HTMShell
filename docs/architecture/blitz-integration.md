# Blitz integration provenance

The workspace selects a single revision of [CoastLineSec/blitz](https://github.com/CoastLineSec/blitz)
for DOM, HTML, Paint and Traits. See the workspace manifest and lockfile for
the exact revision. This beta.8-line integration uses DioxusLabs/blitz
`b439e7440eabbc74e69a6ec311c3311ba12943ee`. The [prior integration register](https://github.com/CoastLineSec/blitz/blob/05e33130ea08b1dcac199054c8f65d047838fa02/docs/htmshell-integration.md)
records the original corrections and attribution (MIT OR Apache-2.0).
Both license texts remain in the fork. The MIT notice for adapted hit
geometry remains in HTMShell.

| Fork commit | Owner and scope |
| --- | --- |
| `c3253acd7` | DOM document, selector scope and Stylo bridge: generational membership, isolated selector matching, true document root, media change invalidation |
| `75b562544` | DOM node: exact vertical line hit and glyph-only query |
| `065502172` | UA CSS and paint: marked range dimensions, track and thumb |
| `591941e98` | Paint: opt-in complete source recording |
| `a8a730fa8` | DOM: explicitly enable legacy hidden-filter hoisting for this consumer only |
| `e61dc388c` | DOM: seed Fontique's system Latin fallback once per default Linux font context; preserve shaping language |
| `1a69d6d68` | DOM and paint: respect overflow and zero-opacity barriers when hoisting across a hidden filter |
| `ef3a0a51` through `6cb700c6` | Nico Burns, [#2032](https://github.com/DioxusLabs/blitz/pull/2032), through `f00f1822656d03428252a64aa358fa2fc3fc3a0f`: Parley marker layout, cluster and inline cuts |
| `8f830ad8`, `97380774` | Nico Burns, [#2033](https://github.com/DioxusLabs/blitz/pull/2033), through `a1187b80954bd5d49cab66f6cd9dc79ded009095`: block ownership and paint integration |
| `eb79b9c0` | Compare fractional advances in layout space before pixel rounding |
| `84220058` | Refresh wrap-mode shaping and anonymous block cuts; skip hidden run ink, shadows and decoration |
| `64be5545` | Share the painter's suppressed inline-box identities with native consumers |
| `f10fe6b5` | DOM, state matching and default button outline: explicit focus origin and same-node indication changes |
| `4648c2ac` | Paint: clip loaded raster and external SVG images once at the curved content edge, preserving narrower SVG viewport clips |
| `543e37a1` | DOM and Stylo/Taffy: distinguish an automatic fallback ratio from an explicit preferred ratio when an image has a natural ratio |

The image changes extend the existing viewport and sizing paths, without
importing [#1250](https://github.com/DioxusLabs/blitz/pull/1250)'s alternate
Taffy interface. Retire the clip change when upstream passes the paired
rounded raster/SVG tests with padding, fractional scale and both overflow
settings. Retire the ratio bridge when loaded and missing images, block,
Flexbox, Grid and intrinsic contributions pass the redirected-image tests
without it. The host still owns retained image placement invalidation:
changing a crop must not invalidate the shared decoded resource.

The focus change adapts Nico Burns's [#799](https://github.com/DioxusLabs/blitz/pull/799)
(`047389e0ec238218f8e980f2527e13d7a2dbc40b`, MIT OR Apache-2.0) to
timestamped events and per-scope invalidation. Cue-only changes request
a redraw without focus events. It does not import the broader modality,
scrolling, editing or Dioxus APIs of [#1567](https://github.com/DioxusLabs/blitz/pull/1567)
(`296936f9a8ac89bbf66a31f72d0250ed0a27a735`). HTMShell owns traversal,
seat lifetime, control eligibility and dismissal. Retire the patch only
when the replacement passes the fork's focus redraw and pointer tests
and HTMShell's scoped, two-output, reachability and retained Axis checks
without changing activation or automatically scrolling.

The six upstream commits retain the original authors, license and origin
trailers. These changes are carried by revision, not by following live PR
branches. On synchronization, check the upstream equivalents first. Run
the fork's `parley_web` and `blitz-tests` tests, HTMShell's fitting and
text overflow regressions and the [retained GPU workload](gpu-validation.md#check-a-retained-update)
before retiring a change. The fork measures and paints; HTMShell owns the
source value, retained invalidation, control eligibility and authorization.

Keep versions synchronized across DOM, HTML, Paint and Traits. The same
repository supplies the layout and text bridges. Use an exact Git revision,
not a floating branch. For an update, start from a clean upstream revision,
replay the focused changes in order, compare with and without each change
and pin the verified result together with its Cargo lockfile. Do not drop
a patch solely because an upstream issue closed. Repeat the consumer
regressions below, including physical and retained-frame comparisons.

## Independent overrides

The [former Vello Encoding patch](https://github.com/CoastLineSec/HTMShell/blob/190fd6a134aa068958fdae3d169283c617d8f6f7/third-party/vello_encoding/HTMSHELL-PATCH.md)
protected raster residency across image-free passes. Registry Vello and
Vello Encoding 0.12.1 include the [atlas fix](https://github.com/linebender/vello/pull/2090).
Keep the resolver and hardware persistence checks when upgrading; test
alternating resources, partial updates and device reconstruction, not just
the first frame. The separate libspa-sys patch belongs to PipeWire build
compatibility and is not part of this engine integration.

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
padding in the position of each inline box. The upstream hit path visits
child boxes before subtracting those insets for inline text. This keeps
hover and pressed styles aligned with the painter's child transforms.

`Node::hit_inline_text` queries only the current layout's glyphs. HTMShell
uses it after testing the children so a text lookup cannot revisit a clipped
button. Check the selected line's vertical bounds because Parley's exact
cluster lookup can select the nearest line above or below the text.

When updating this patch, run the `inline_pointer` runtime tests and the
host's `first_shell_overlay_buttons_hit_their_painted_positions` test.

## Paint integration

The current engine supplies padded inline placement, scrolled inline
positioning and empty inset clips directly. The tests below remain important
even though these local corrections were retired. An explicit compatibility
feature preserves an explicitly visible, raised child when a hidden parent
would otherwise isolate it for a filter alone. It does not bypass a mask,
transform, opacity or overflow boundary. Recheck
`filter_plans_follow_hidden_and_hoisted_painter_reachability` before removal.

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
