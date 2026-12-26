# `OverlaySurface`

**Module:** `HTMShell` | **Kind:** Surface | **Manifest kind:** `overlay`

An overlay is a transient, output-local layer-shell surface. This page covers
manifests. For the single-file version, see [`HtmlOverlay`](HtmlOverlay.md).

## Usage

```json
{
  "id": "overlay",
  "kind": "overlay",
  "document": "overlay.html",
  "outputs": "all",
  "initiallyOpen": false,
  "resources": [
    {
      "name": "profile-photo",
      "type": "raster",
      "source": "assets/profile.webp"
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
| `initiallyOpen` | Controls initial mapping. |
| `keyboardInteractivity` | Optional in both schemas. `"none"` (default) or `"on-demand"` for [button navigation](../../guide/surfaces.md#keyboard-navigation). Restart to change. |
| `resources` | Optional ordered strict raster or simple SVG catalog, at most 32 declarations. |
| `stateReferences` | Optional ordered finite state aliases, at most 64 declarations. |
| [`actionReferences`](../HTMShell.Component/ActionReferenceInput.md) | Up to 64 optional schema-v2 aliases. For example, authorize `overlay.close` as `dismiss` and assign `action:dismiss` from the overlay. |

## Notes

For [plain legacy markup](../../guide/surfaces.md#required-live-markup),
the host maintains `overlay-card` and `activated` on `#overlay-card`
without removing other classes.

The surface uses the overlay layer, all four anchors and no exclusive zone.
The compositor selects its full-output logical size. Only a mapped overlay
with on-demand keyboard interactivity can accept compositor-granted keyboard
focus. This requires layer shell v4 or newer. Exclusive focus is unavailable.

The input region is one axis-aligned rectangle enclosing the transformed
border box of `#overlay-card`, including ancestor transforms. It is clipped
to the surface and rounded outward to whole logical pixels. A collapsed or
fully offscreen card reserves no input. Shadows, outlines and overflowing
children do not enlarge the region. Space outside it is click-through;
transparent pixels, rounded corners and gaps around a rotated card inside
it are not. Controls still use their own hit tests within that rectangle.

Closing attaches a null buffer and removes the transient role after presentation resources are released. The parsed document and its element index remain available. Reopening creates a fresh Wayland role and configure lifecycle for that document.

Each output has an independent overlay document and open state. A panel action affects only the overlay on the same output.

Scale 1 and compositor-preferred fractional presentation follow the same rules as panels. Multiple overlays and moving a live role between outputs are unavailable.

The surface catalog is visible only to resource-reference assignments made by this overlay root. It does not affect ordinary root image, CSS, or external SVG loading and is not visible to the panel or another overlay. See [resource-reference inputs](../HTMShell.Component/ResourceReferenceInput.md).

The state alias table is visible only to state-reference assignments made by this overlay root. It does not change ordinary root state bindings and is not visible to the panel or another overlay. Alias validation creates no binding or demand. A live consumer may retain existing provider demand and update retained DOM state while the overlay is closed, but the closed overlay requests no frame and performs no presentation. See [state-reference inputs](../HTMShell.Component/StateReferenceInput.md).

See [`ShellManifest`](ShellManifest.md), [`PanelSurface`](PanelSurface.md), and [overlay actions](../HTMShell.Actions/Overlay.md).
