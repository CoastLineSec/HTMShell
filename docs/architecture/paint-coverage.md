# Paint, retained damage, and hit coverage

Parsing a CSS value is not a guarantee of browser-equivalent painting. This
table records the outline and clipping boundaries used by the current renderer.
CPU frames and Vello frame preparation share the same computed styles and paint
recording. A modeled GPU preparation test does not replace native presentation
or visual acceptance.

| Property | Parse and computed value | Layout | CPU and Vello paint recording | Retained invalidation and damage | Control hit selection |
| --- | --- | --- | --- | --- | --- |
| `outline` color, width, and style | Computed by Stylo | Does not change the layout box | Painted outside the element's own overflow and basic-shape clip; an ancestor's external clip still applies | Complete computed outline signature; old and new exterior bounds include the painted width and an antialiasing guard | Outline pixels do not enlarge the control target |
| `outline-offset` | Computed by Stylo | Does not change layout | Not applied by the current painter | Included in the outline signature, but does not expand painted bounds | Does not enlarge the control target |
| `clip-path` basic shapes | Computed by Stylo | Does not change the layout box | Clips the element and its painted descendants, not its separately painted outline | Canonical computed shape signature; old and new bounded subtree damage covers overflow descendants, including when the clip is removed | Same pinned-painter reference boxes and shape conversion; applies to descendants and transformed ancestors |
| `clip-path: url(...)` | A URL value can parse | Does not change layout | Not resolved or painted as a clip | No URL loader or resource authority is introduced | No URL-based hit clip is introduced |
| `border-radius` | Computed by Stylo | Does not change the layout box | Uses CSS's common overlap-reduction factor across all corners | Included in the existing border signature and overflow-clip metadata | Same common factor; an isolated large corner is not clamped to half the box |

The painter renders `none`, `hidden`, and `auto` outlines as absent. Solid
outlines use the resolved width and color. Other parsed outline styles currently
use the painter's solid-outline fallback; this is not a claim of distinct dashed,
dotted, double, or three-dimensional outline support.

Hit testing skips a hidden paint subtree, including controls that try to
override visibility inside it. A child lifted into another stacking context
is visited through its actual paint parent.

Inline control positions already include the containing box's border and
padding. Hover, press, release and range drags use those positions without
adding the inset again. Only inline text uses the content origin. Its hit
test stays within the current layout and does not revisit clipped children.

Range inputs record a track, fill and thumb in the same transformed and
clipped scene as the control. Pointer position and paint use the local
border-box width. The thumb center stops short of either end to keep the
circle inside the border. In addition to computed style, the range's paint
signature includes its bounds attributes, value and disabled flag. A change
to the reading alone therefore damages the control, including the old and
new thumb positions, without forcing a full repaint.

Basic-shape clipping follows the locked painter, not a broader browser profile.
If the opposing edges of an `inset()` meet or overlap on either axis, the
clip is empty. Unlike `clip-path: none`, this hides the element's contents and
descendants and lets clicks reach controls underneath. The element's own
outline can still paint, but a descendant's outline is clipped.

Its current limitations include unrounded `inset(... round ...)` clipping and
nonzero polygon fill. Unsupported URL clips and unsupported radius variants do
not gain support through interaction or retained-scene metadata.

Regression coverage exercises ordinary, nonforced CPU rendering and GPU frame
preparation after initial frame acceptance, hover changes, exterior outline
damage, overflow descendants, and return to an unchanged idle frame. Pixel and
action tests separately cover circles, asymmetric radii, transformed ancestor
clips, and a clipped upper control exposing a lower one.

## Transformed scrolling

The pinned [Blitz painter](https://github.com/CoastLineSec/blitz/blob/05e33130ea08b1dcac199054c8f65d047838fa02/packages/blitz-paint/src/render.rs#L413-L449)
installs the overflow clip **before** translating the contents. Work in
logical surface pixels. With column vectors, write the stationary box and
moving content maps as:

```text
B = parent_content × translate(paint_offset + layout_location) × CSS
C = translate(-scroll_x, -scroll_y) × B
```

Start with the negative viewport scroll. CSS includes the transform origin.
Use the stacking context's paint offset for a hoisted child instead of
replaying skipped layout parents. Output scaling converts the logical scene
to the presentation buffer; it is not another multiplier on pointer input.

Test the box, clip path and rounded overflow boundary with the inverse of
`B` at the original pointer. Descend with `C`; for inline text, invert
`C` before subtracting border and padding. Subtracting an untransformed
offset from a content-local point does not recover a stationary point.
For example, inside a 2× ancestor with a child starting at surface Y=20,
a button centered at local Y=44 after a 50-pixel scroll paints at
`20 + 2 × 44 − 50 = 58`. The stationary Y is `(58 − 20) / 2 = 19`, not −6.

The runtime also uses the clipped hit for hover and press styles in a
scrolled document or when entering a transformed scrollport at offset zero.
Visual state never authorizes an action. A captured range can leave the
clip: invert its current box map, keep its original owner and clamp the
value. Singular or non-finite maps supply no usable coordinate.

Native regions remain rectangular. A transformed overlay's enclosing
rectangle is not proof that its Close button is reachable. The runtime
also checks the actual hit at the required point. Standalone panel button
restrictions are unchanged. See the runtime and host `transformed_scroll`
tests, plus the runtime `pointer::scroll::tests::range` cases.
