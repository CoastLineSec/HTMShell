# Local Blitz paint patch

Upstream source:

- Repository: https://github.com/CoastLineSec/blitz
- Revision: `74b51b07ac0562b8de7a52bc6c1ba4511706af93`
- Crate: `packages/blitz-paint`, version `0.3.0-beta.1`
- License: MIT OR Apache-2.0. Both upstream license files are retained here.
- The original crate manifest is retained as `Cargo.toml.orig`.

All source files are copied from that revision. The only source changes are in
`src/lib.rs`, `src/render.rs`, and `src/render/clip_path.rs`.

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

## Standalone manifest

The workspace-inherited package metadata and dependency settings are expanded
into a standalone manifest. Registry dependencies use the versions already in
HTMShell's lockfile, with the same enabled/default-feature settings. The
upstream optional tracing requirement remains optional. The internal
`blitz-dom` and `blitz-traits` dependencies still select the exact upstream Git
revision above, so there is only one document/type universe.

The root Git-source patch selects this local `blitz-paint` only. The lockfile
changes its source from Git to the local patch without changing its version,
dependency list, or any other resolved package version. The root controlled
Blitz revision remains unchanged.
