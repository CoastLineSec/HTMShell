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
