# `Output`

**Module:** `HTMShell.State` | **Kind:** State group | **Scope:** Per key

Output state describes the output associated with one surface instance. The label
is output-scoped; the effective preferred scale is surface-scoped.

## Keys

### `output.label`

**Presentation:** Text | **Scope:** Output

Format:

```text
Output: <diagnostic label>
```

The label comes from the current Wayland output name when available. Otherwise HTMShell creates a session-local label such as `output-global-12`.

> **Warning:** Output labels are diagnostics. They are not persistent output identifiers or manifest selectors.

### `output.scale`

**Presentation:** Text | **Scope:** Surface

Format:

```text
Scale: 1.60×
```

The value uses the effective compositor-provided scale and two decimal places. It changes when the surface's effective preferred scale changes.

The existing key remains `output.scale`, but it describes this surface rather
than one shared output value. A panel and Details overlay on the same output can
have different compositor-preferred scales, particularly before a retained
overlay is first mapped. Their scale sources therefore have different surface
identities. Closing and reopening a retained surface preserves its identity;
removing and recreating its runtime creates a new identity. This does not change
buffer scaling or the compositor's preferred-scale behavior.

## Usage

```html
<span id="output"
      data-htm-element="state-text"
      data-htm-bind="output.label"></span>
```

## See also

- [`Surface`](Surface.md)
- [Surfaces guide](../../guide/surfaces.md)
