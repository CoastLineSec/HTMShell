# `PanelSurface`

**Module:** `HTMShell` | **Kind:** Surface | **Manifest kind:** `panel`

A panel is a persistent top-edge layer-shell surface created on every eligible output.

## Usage

```json
{
  "id": "panel",
  "kind": "panel",
  "document": "panel.html",
  "outputs": "all",
  "edge": "top",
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
| `edge` | Must be `top`. |
| `thickness` | Logical height from 1 through 512. |
| `reserveSpace` | Reserves `thickness` when true, otherwise reserves no space. |
| `resources` | Optional ordered strict raster or simple SVG catalog, at most 32 declarations. |
| `stateReferences` | Optional ordered finite state aliases, at most 64 declarations. |
| [`actionReferences`](../HTMShell.Component/ActionReferenceInput.md) | Up to 64 optional schema-v2 aliases. For example, authorize `overlay.toggle` as `show-details` and assign `action:show-details` from the panel. |

## Notes

For [plain legacy markup](../../guide/surfaces.md#required-live-markup),
the host maintains `panel` and `open` on `#panel-root` without removing
other classes.

The surface uses the top layer and top, left, and right anchors. Width is compositor-selected. Keyboard interactivity is disabled.

Every output owns an independent parsed document, protocol role, input state, buffer pool, and frame schedule. The panel remains mapped while its overlay opens or closes.

Compositor-preferred fractional presentation requires both fractional-scale and viewporter. Without that pair, only outputs advertising scale 1 are eligible.

Only one top panel template is supported. Other edges, multiple panels, keyboard focus, and persistent output selection are unavailable.

The surface catalog is assignment-only. The panel root may pass `resource:name` to a declared component `resource-reference` input. Ordinary root images keep the [root file provider](../../guide/packages.md#ordinary-root-files) and cannot use `resource:name`. The source remains panel-template-owned while the receiving component image owns its usage. See [resource-reference inputs](../HTMShell.Component/ResourceReferenceInput.md).

The state alias table is also assignment-only. The panel root may pass `state:name` to a matching required `state-reference` component input. Every alias resolves one eligible finite source with an exact `string`, `number`, `boolean`, or `token` projection. Components cannot enumerate or directly name this table. Existing root state consumers remain unchanged. Alias-only declarations create no live demand. See [state-reference inputs](../HTMShell.Component/StateReferenceInput.md).

See [`ShellManifest`](ShellManifest.md) and [`OverlaySurface`](OverlaySurface.md).
