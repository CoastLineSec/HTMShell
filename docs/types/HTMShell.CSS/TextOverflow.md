# `text-overflow`

Use this on the box that lays out the line. A width constraint on an
ordinary inline span does not give it a line box of its own. In a row,
give the text a separate block or flex item. See
[Fit a changing label](../../guide/text-fitting.md) for complete examples.

| CSS | Effect in horizontal text |
| --- | --- |
| `text-overflow: clip` (initial) | Cut ink at the effective clip; a partial character can show. |
| `text-overflow: ellipsis` | If the inline end overflows a non-visible overflow box, make room for a shaped ellipsis. |
| `overflow: visible` | No marker with visible horizontal overflow. |
| `white-space: nowrap` | Prevent ordinary line breaks. It doesn't introduce a clip. |
| `white-space: normal; overflow-wrap: break-word` | Allow emergency breaks in a constrained line without using them to lower its min-content width. |
| `overflow-wrap: anywhere` | Emergency breaks can also reduce the min-content width. Use this for paths, URLs and long identifiers. |

A label that fits keeps its ordinary rendering. Layout measures the source,
not a shortened string. The marker takes its font and color from the block,
shares the line baseline and uses the measured advance of the shaped glyphs.
The cut respects shaping clusters, ligatures and in-flow atomic inline boxes.
The first visible unit takes precedence, even if that clips it or the marker.
Set a line height that accommodates the largest font. Fonts, letter spacing,
padding, borders and fractional positions all affect fitting.

`direction` establishes the paragraph direction. The inline end is on the
right in LTR and the left in RTL, even with runs in the other direction.
Use `text-align: start` for predictable placement. Alignment positions a
line; it doesn't reverse the paragraph or request a second marker.

An ellipsis is paint, not a node or a new hit target. Within the clip,
the underlying label still belongs to its button. A label change does
not change the button's grant. HTMShell additionally requires usable
native controls: don't put a separate action inside the disappearing end
of a line. Keep controls, especially the only Close button, beside the
shrinking item.

This is single-line end fitting, not a multiline clamp or a general text
editor. The underlying layout can shape custom strings and re-evaluate a
cut at a horizontal offset. Don't rely on custom strings, markers on both
edges, vertical text, or horizontal input scrolling in standalone shells.
A missing font cannot be repaired by changing overflow properties.

Reference: [CSS Overflow Level 3, overflow ellipsis](https://www.w3.org/TR/css-overflow-3/#text-overflow).
