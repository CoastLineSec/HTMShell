# `PanelSurface`

**Module:** `HTMShell` | **Kind:** Surface | **Manifest kind:** `panel`

A panel is a persistent, full-width horizontal bar at the top or bottom of every eligible output.

This page covers manifest panels. See [`HtmlPanel`](HtmlPanel.md) for the
standalone, click-through HTML form.

## Usage

```json
{
  "id": "panel",
  "kind": "panel",
  "document": "panel.html",
  "outputs": "all",
  "edge": "bottom",
  "thickness": 62,
  "reserveSpace": true,
  "resources": [
    {
      "name": "status-symbol",
      "type": "svg",
      "source": "assets/status-symbol.svg"
    }
  ],
  "stateReferences": [
    {
      "name": "current-time",
      "source": "clock.time",
      "valueType": "string"
    }
  ]
}
```

## Members

| Field | Behavior |
| --- | --- |
| `id` | Identifies the template and layer-shell namespace. |
| `document` | Selects the local HTML document. |
| `outputs` | Must be `all`. |
| `edge` | Required in versions 1 and 2. Exactly `"top"` or `"bottom"`. |
| `thickness` | Logical height from 1 through 512. |
| `reserveSpace` | Reserves `thickness` when true, otherwise reserves no space. |
| `resources` | Optional ordered strict raster or simple SVG catalog, at most 32 declarations. |
| `stateReferences` | Optional ordered finite state aliases, at most 64 declarations. |
| [`actionReferences`](../HTMShell.Component/ActionReferenceInput.md) | Up to 64 optional schema-v2 aliases. For example, authorize `overlay.toggle` as `show-details` and assign `action:show-details` from the panel. |

## Notes

For [plain legacy markup](../../guide/surfaces.md#required-live-markup),
the host maintains `panel` and `open` on `#panel-root` without removing
other classes.

Both edges use the layer-shell **Top** layer. The panel anchors to the left,
right and selected edge. The compositor chooses the width. Keyboard
interactivity is disabled.

Every output owns an independent parsed document, protocol role, input state, buffer pool, and frame schedule. The panel remains mapped while its overlay opens or closes.

Compositor-preferred fractional presentation requires both fractional-scale and viewporter. Without that pair, only outputs advertising scale 1 are eligible.

One manifest panel template serves all eligible outputs. Manifests cannot
declare side panels, floating docks, multiple panels per output or per-output
placement. A passive [HTML panel](HtmlPanel.md#output-selection) can select
one named display.
Restart to change the edge, thickness or reservation. [`--watch`](../../guide/packages.md#development-reload)
rejects such edits and keeps the previous generation active.

The surface catalog is assignment-only. The panel root may pass `resource:name` to a declared component `resource-reference` input. Ordinary root images keep the [root file provider](../../guide/packages.md#ordinary-root-files) and cannot use `resource:name`. The source remains panel-template-owned while the receiving component image owns its usage. See [resource-reference inputs](../HTMShell.Component/ResourceReferenceInput.md).

The state alias table is also assignment-only. The panel root may pass `state:name` to a matching required `state-reference` component input. Every alias resolves one eligible finite source with an exact `string`, `number`, `boolean`, or `token` projection. Components cannot enumerate or directly name this table. Existing root state consumers remain unchanged. Alias-only declarations create no live demand. See [state-reference inputs](../HTMShell.Component/StateReferenceInput.md).

See [panel placement](../../guide/surfaces.md#panels), [`ShellManifest`](ShellManifest.md) and [`OverlaySurface`](OverlaySurface.md).
