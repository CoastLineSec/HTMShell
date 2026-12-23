# Foreground filters

HTMShell supports a bounded subset of the standard CSS `filter` property. The CPU reference renderer faithfully renders these functions:

- `blur()`
- `brightness()`
- `contrast()`
- `drop-shadow()`
- `grayscale()`
- `hue-rotate()`
- `invert()`
- `opacity()`
- `saturate()`
- `sepia()`

Use ordinary CSS:

```css
.media-art {
  filter: saturate(1.25) contrast(105%);
}
```

Functions run from left to right, and repeated functions remain separate stages. Each stage clamps its result before the next stage runs, so changing the order can change the output.

## Values and limits

Brightness, contrast, and saturation accept nonnegative numbers or percentages up to `8` or `800%`. Grayscale, invert, opacity, and sepia accept nonnegative numbers or percentages; values above `1` or `100%` normalize to `1`. Hue rotation accepts `deg`, `grad`, `rad`, `turn`, or unitless zero, with a maximum absolute authored magnitude of 100 turns.

Blur accepts a nonnegative CSS length in `px`, `in`, `cm`, `mm`, `q`, `pt`, `pc`, `em`, `rem`, `ex`, `ch`, `vw`, `vh`, `vmin`, or `vmax`. Stylo resolves the computed value to logical pixels before rendering. Percentages are invalid. The value is a Gaussian standard deviation with a maximum of 64 logical pixels. `blur(0)` is an identity, and repeated blur functions execute as separate stages.

A filter list may contain at most 16 functions. Its canonical normalized semantics may contain at most 1,024 UTF-8 bytes. One document may contain at most 256 distinct normalized foreground-filter declarations, one surface may contain at most 256 active filtered elements, and the nesting limit is eight filtered levels, including the element itself. Ordered spatial expansion is limited to 512 logical pixels on each side. An unknown function, URL filter, unsupported unit, second drop shadow, excessive value, or excessive list invalidates the complete declaration. No valid prefix is applied by itself.

## Rendering model

The filter input is the element's complete SourceGraphic: its background, border, content, text, local images and SVG, descendants, generated subparts, and existing box shadows. Descendant filters run before ancestor filters. Pixels from a parent, sibling, another surface, the compositor, or behind the element are not part of that SourceGraphic.

Color operations run on straight RGBA values in encoded sRGB. Consecutive color stages safely unpremultiply the isolated image, clamp after each function, then produce canonical premultiplied RGBA for the next spatial stage or final composition. Every color function except `opacity()` preserves alpha.

Blur processes premultiplied encoded-sRGB RGBA directly. It convolves every channel with the same spatial weights and samples transparent black beyond the SourceGraphic. Its finite support is `ceil(3 * sigma)` logical pixels on each side. Sigma values below 2 physical pixels use a direct separable Gaussian kernel. Values at or above 2 physical pixels use a deterministic three-box Gaussian approximation. The output always preserves `RGB <= alpha`, including fully transparent pixels.

`drop-shadow()` derives a scalar mask from the alpha of the current ordered stage. It optionally blurs that mask with the same bounded blur implementation, offsets and colors it, then composites the current source above the shadow. The syntax accepts X and Y lengths, an optional blur sigma, and an optional color. The blur defaults to zero, and the color defaults to computed `currentColor`. One occurrence is permitted per list. Blur is limited to 64 logical pixels, and each offset is limited to plus or minus 256 logical pixels. Spread and inset forms are invalid.

Drop shadow follows rendered alpha rather than box geometry. Transparent image holes, text glyphs, SVG silhouettes, descendants, completed child effects, and existing box shadows therefore shape its mask. This differs from `box-shadow`, which follows box geometry. Samples outside the current stage are transparent. Color alpha multiplies the mask, the colored shadow is premultiplied exactly once, and source-over composition keeps the shadow beneath the source.

The element's external clip, element opacity, and transform apply after its filter list. Consequently, blur may extend outside the SourceGraphic before the external clip is applied. `filter: opacity(50%)` is distinct from the `opacity` property and both apply when both are present.

Content overflow clips constrain descendant pixels while SourceGraphic is
built. They do not crop the completed blur of the element's own background or
border. A clipping ancestor constrains the child's completed filtered result.
Offscreen source pixels are retained when blur or drop shadow can bring them
into view, including through a nested filter. The same image and surface
budgets still apply to those complete inputs.

At most 1,024 clip or effect layers can be pushed in one recording, including
subdocuments. This counts all pushes, not just nesting depth. With no filters,
culled content does not count. A recording with foreground filters includes
offscreen inputs. A larger recording reports a preparation limit error instead
of silently omitting clips or effects.

CPU headless and CPU Wayland presentation use the same reference compositor. The optional experimental Vello path executes all ten functions with bounded native GPU effect layers. It uses the same encoded-sRGB matrices, function order, repeated stages, per-stage clamping, Gaussian parameters, three-box widths, shadow alpha semantics, and transparent-edge behavior as the CPU reference.

Successful Vello foreground-effect frames do not use CPU frame rasterization, GPU readback, or shared-memory presentation. Identity-only lists skip unnecessary GPU effect work. The GPU pipeline converts straight RGBA to premultiplied RGBA before a spatial stage and converts back only when a later color stage or Vello composition requires it. Consecutive premultiplied spatial stages avoid redundant conversions.

Native drop shadow extracts current-stage alpha into a bounded exact-byte alpha-carrier texture. Source RGB does not affect the mask. The shared GPU blur passes process the mask, manual transparent-zero bilinear sampling preserves fractional physical offsets, encoded-sRGB tinting applies color alpha once, and premultiplied source-over keeps the current source above the shadow. GPU failure requests complete CPU-frame fallback for the entire ordered list; one list is never split across backends. The GPU effect layer uses canonical `Rgba8Unorm`, permits at most 16 functions, and follows the same 4,096 pixel dimension, 64 MiB image, 256 MiB per-surface, and nesting limits.

Damage-limited Vello replay expands each 64 by 64 pixel tile by the complete ordered spatial dependency plus the existing two-pixel antialias guard. Blur contributes its physical support. Drop shadow contributes mask blur support, physical offset reach, and fractional sampling reach. Only damaged pixels within the tile core enter persistent backing. The guarded replay area, not just the core area, controls the 30 percent partial-render threshold. Unsafe transformed spatial layers and excessive guarded areas use a complete GPU render. Backing-to-surface conversion remains full target.

## Current boundary

All ten functions in this bounded foreground profile render through the CPU reference compositor and have experimental native Vello execution. Vello remains optional and experimental. GPU failures use complete CPU fallback. URL filters, multiple drop shadows in one list, spread, inset shadows, and `backdrop-filter` are not supported.

Foreground filters are static. Animation and transitions are not implemented.

Filter layers are bounded to 4,096 physical pixels per dimension and 64 MiB per image, with at most 256 MiB of effect images for one surface. The Vello effect implementation uses no more than 32 finite pipeline variants. An executable filter that cannot obtain its bounded layer reports a rendering error rather than silently drawing unfiltered content.

Filters can reduce contrast, obscure focus indicators, or make text difficult to read. Keep labels readable outside decorative filtered regions and preserve sufficient contrast.

See the [filter reference](../types/HTMShell.CSS/Filter.md), [color function reference](../types/HTMShell.CSS/ColorFilterFunctions.md), [`blur()` reference](../types/HTMShell.CSS/Blur.md), and [`drop-shadow()` reference](../types/HTMShell.CSS/DropShadow.md). The [filter example](../../examples/color-filters/index.html) demonstrates the rendered subset.
