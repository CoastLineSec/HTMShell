# Renderer architecture

## Review boundaries

Production renderer modules do not suppress unused imports or dead code as a
whole. Test-only offscreen facades, semantic probes, and diagnostic serializers
are compiled for tests. The remaining dead-code allowances name the finite
shared error vocabulary or retained metadata field they preserve and state why
the current backend does not consume it. Keep future allowances equally narrow.
Paint support must also cover retained invalidation, damage, and interaction;
the [coverage matrix](paint-coverage.md) records those distinct boundaries.

HTMShell builds one immutable retained scene from document, style, layout, text,
SVG, image, and paint state. Scene nodes and individual resource usages use
generation-scoped identities that do not depend on memory addresses, HTML IDs,
paint order, or renderer handles. Neutral component resource sources are
identified by their owning package, canonical package-relative logical path,
resource kind, and snapshot generation. Host absolute paths are not source
identity. Several usages can share one neutral source. Incremental document changes
produce a new scene revision, a bounded scene delta, and conservative logical
damage.

An immutable frame plan is the common renderer boundary. It contains the target
generation, scene revision, logical and physical geometry, scale, pixel
requirements, resources, damage, and finite diagnostic reasons. Renderers do
not parse HTML or CSS, mutate documents, schedule frames, own native services,
or select layer-shell policy.

Physical target geometry is checked before rendering or allocation, including
GPU targets that may fall back to CPU. Physical width must be between 1 and
65,280 pixels, height between 1 and 65,532 pixels, and the RGBA8 pixel buffer
must not exceed 256 MiB. The locked CPU rasterizer uses 16-bit coordinates and
requires representable exclusive 256-pixel column and 4-pixel row tile ends,
not merely dimensions that fit in 16 bits. A larger GPU-capable target is not
accepted if portable fallback could not paint it. An adapter may impose
a smaller texture limit. Logical viewport axes are limited to 16,384 pixels.
Live fractional targets use coverage-preserving ceiling; headless targets keep
nearest-pixel rounding and reject scales that produce a zero physical axis or
an unrepresentable nonzero renderer scale ratio.

## Rendering paths

The CPU renderer is the default reference renderer. Headless rendering and live
shared-memory presentation consume the same retained scene and frame-plan
contract. Exact CPU fixtures remain the source of truth for deterministic
pixels.

Internal CPU frames use premultiplied RGBA8 for rendering and native buffer
conversion. Headless PNG exports convert to straight RGBA8 at serialization,
as required by PNG, without changing the retained frame pixels. Fully
transparent exported pixels have zero RGB.

CPU foreground filters isolate the complete element SourceGraphic in a bounded image. The reference compositor applies normalized brightness, contrast, grayscale, hue rotation, invert, opacity, saturation, sepia, blur, and drop-shadow stages from left to right in encoded sRGB. Color runs use safe straight-RGBA matrix processing, while blur convolves canonical premultiplied RGBA with transparent-black edge samples. Direct separable Gaussian convolution handles sigma below 2 physical pixels; a deterministic three-box approximation handles larger sigma. Drop shadow extracts the current stage alpha into a bounded scalar mask, reuses the blur primitives, colors and offsets the mask, and composites the source above it. Scratch and output images share the existing per-surface effect budget. Backdrop filters remain outside this execution path.

Complete filter input/output dependencies are separate from final visible and
damage bounds. Viewport and ancestor clips do not trim spatial filter inputs.
Internal content clips remain in the recorded SourceGraphic, and external
clips remain around its completed output. Filtering occurs before the complete
element/ancestor transform chain. A nested filter retains off-target samples
when an enclosing filter needs them, including during tile replay. A wholly
noncontributing filtered subtree consumes its ordered plan entries without
allocating effect images.

The pinned `blitz-paint` integration adds an opt-in complete-recording
mode that bypasses geometric early culling, not authored clip commands.
Ordinary painter calls retain their default culling policy. HTMShell selects
complete recording only when the resolved document contains foreground filters;
the same bounded recording feeds CPU and Vello. All recordings admit at
most 1,024 clip/effect layer pushes, including subdocuments. Ordinary
recordings count pushes after culling. Complete filter recordings include
the offscreen inputs needed for spatial effects. Preparation rejects
a larger recording before accepting the new retained scene or rendering with
silently omitted clips at the pinned painter's layer cap. This is a render
preparation limit, not a manifest validation rule. See the patch's
[provenance](blitz-integration.md).

The optional `gpu-renderer` build feature provides an experimental Vello
backend. It supports offscreen rendering and readback for tests. Repeated
GPU draws can differ by one 8-bit channel step at a few pixels even without
a document change. The CPU reference remains exact. Vello can also present
directly to an existing Wayland layer-shell surface. The
live path reuses the host's Wayland connection and keeps frame callbacks as the
scheduling authority. [Offscreen validation](gpu-validation.md) verifies
adapter choice and mapped output separately from presentation.
Successful live GPU frames use neither CPU frame
rasterization, GPU readback, nor shared-memory presentation.

Vello renders solid and rounded geometry, text, SVG, opacity, clips, affine
transforms, background layers, and box shadows. Raster images are decoded by
the existing bounded resource path and composed by the GPU. Foreground filter
lists isolate the complete SourceGraphic into bounded `Rgba8Unorm` textures.
One fixed color shader consumes ordered semantic color runs and clamps after
every operation. Finite conversion passes premultiply before spatial processing
and safely restore straight alpha before a later color run or Vello
composition. Direct Gaussian and three-box render passes use the CPU reference
renderer's derived parameters and transparent-black exterior sampling.

Native drop shadow extracts current-stage alpha into an `Rgba8Unorm`
alpha-carrier mask, reuses the native blur passes, translates the mask with
manual transparent-zero bilinear sampling, colors it in encoded sRGB, and
composites the current premultiplied source above it. Later color and blur
stages consume the combined result. Nested filters resolve inside-out, and the
filtered texture returns to Vello without CPU rasterization or readback.
Identity-only lists skip unnecessary layers and shaders.

Backdrop filters remain unsupported. GPU execution failures request complete
CPU fallback so an accepted foreground list is never presented without its
effects. GPU effect textures, parameter buffers, and device-generation-scoped
pipelines obey the renderer's bounded effect limits: 256 active filtered
elements per surface, 4,096 physical pixels per effect-layer dimension,
64 MiB per image, 256 MiB per surface, and 32 finite pipeline variants.
The [filter](../types/HTMShell.CSS/Filter.md) nesting limit is eight filtered levels, including the element itself.
Count along the paint ancestry, not by the number of functions in each list.

## Damage and presentation

The [paint coverage matrix](paint-coverage.md) distinguishes parsed/computed
outline and clip values from painting, retained damage, and control hit support.

Each live GPU presenter owns a complete persistent backing image. Small logical
damage is converted conservatively to physical coordinates and replayed through
bounded 64 by 64 pixel tiles. Pointwise content uses a 2 pixel antialias guard.
Blur adds its cumulative physical support to that guard. Drop shadow also adds
its translated mask dependency, including blur support, absolute physical
offset, and fractional sampling reach. Each tile copies only the parts of
its core inside the physical damage rectangles into persistent backing.
This preserves unchanged pixels between disjoint updates even when they
share a tile. The guarded replay area drives the 30 percent threshold.
Partial work is limited to 16 tile replays; larger,
transformed spatial, or uncertain changes use a complete GPU render. A partial
transaction becomes current only after all selected tiles have rendered and
copied successfully.

A change to shaped text or a retained text node uses one scratch replay
with absolute glyph X. In a single tile row its guarded top is aligned to
Vello's 16-pixel raster grid. Across rows prefer the surface origin. A
single contiguous update that exceeds the budget from that origin can use
one guarded, vertically aligned band spanning all its rows. This keeps the
entire glyph in one coordinate system. Disjoint damage still produces
separate writes: no prefix or gap is copied. Budget
the actual guarded replay including the prefix. If it exceeds 30 percent
of the target or 64 MiB, render the complete frame on the GPU. In particular,
a centered clock on a thin panel may need a full render, while a small
left-aligned update can stay partial. Never substitute compact translated
text tiles to meet the budget. This limits coordinate-dependent coverage
changes; it does not guarantee reproducible antialiasing across draws.

Inline text damage uses the bounds of the layout root that paints the glyphs.
Nested inline elements can own text without owning its layout. The bounds use
the layout root's border and padding inset once, matching the paint origin.
They include each line's alignment offset. For example, when the last
digit of a centered clock changes, its repaint area follows the text
rather than starting at the left edge of the wider block.

Damage for a transform, clip or opacity change includes overflowing
descendants. Transformed children and outlines use their painted coordinates;
a child lifted into another stacking context follows that paint parent, not
an intermediate DOM clip that did not clip its pixels.

Swapchain image contents are never assumed to persist and buffer age is not
used. Every acquired image is populated completely from the current backing by
a GPU conversion pass. That pass handles RGBA or BGRA channel order, sRGB or
non-sRGB targets, and compatible straight or premultiplied alpha modes.
Backing-to-surface conversion therefore remains full target even when Vello
raster work and backing updates are damage-limited.

The host queues bounded physical `damage_buffer` rectangles before presentation
when the Wayland surface version supports them. Older versions use a
conservative full logical damage fallback. Damage, conversion, presentation,
and frame callbacks remain distinct responsibilities.

## Resources, ownership, and recovery

The Vello backend cache is keyed by device generation, neutral resource
identity, resource version, and prepared representation. Entry, byte, and
single-resource limits bound the cache. Device reset discards backend handles,
including foreground-effect pipelines and layers, while neutral scenes and
resources remain authoritative.

Exactly one presenter owns a Wayland surface generation. GPU absence,
unsupported effects, allocation or preparation failure, surface failure, and
device loss are contained by typed errors and complete CPU fallback. A fallback
surface remains on CPU until a fresh surface generation, preventing presenter
ping-pong. Closed surfaces perform no presentation work, and idle surfaces
submit no frames.

The retained scene and frame plan are backend-neutral. A future backend can
replace Vello behind the same resource, rendering, recovery, and presentation
boundaries without changing the document authoring model.
