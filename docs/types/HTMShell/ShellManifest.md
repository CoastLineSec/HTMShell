# `ShellManifest`

**Module:** `HTMShell` | **Kind:** JSON manifest | **Status:** Experimental

`ShellManifest` defines the root local package and the documents used for portable shell surfaces. Schema version 1 remains supported. Schema version 2 adds package identity, optional version metadata, local library dependencies, components, strict surface-local resources, and strict surface-local state and action aliases without changing the supported surface topology.

## Usage

```json
{
  "version": 1,
  "id": "static-panel-demo",
  "surfaces": [
    {
      "id": "panel",
      "kind": "panel",
      "document": "panel.html",
      "outputs": "all",
      "edge": "top",
      "thickness": 62,
      "reserveSpace": true
    },
    {
      "id": "overlay",
      "kind": "overlay",
      "document": "overlay.html",
      "outputs": "all",
      "initiallyOpen": false
    }
  ]
}
```

## Members

Schema version 1 root fields:

| Field | Requirement |
| --- | --- |
| `version` | Integer `1`. |
| `id` | Lowercase ASCII letters, digits, and interior hyphens. Maximum 64 bytes. |
| `surfaces` | Exactly one `panel` and one `overlay`. IDs must be unique. |

Schema version 2 replaces the root `id` with package metadata and may add local dependencies and component exports:

```json
{
  "version": 2,
  "package": {
    "id": "org.example.shell",
    "kind": "shell",
    "version": "1.0.0"
  },
  "dependencies": [],
  "components": [
    {
      "name": "status-card",
      "source": "components/status-card.html",
      "styles": [
        "components/status-card.css"
      ],
      "resources": [
        {
          "name": "status-icon",
          "type": "raster",
          "source": "assets/status-icon.png"
        },
        {
          "name": "status-symbol",
          "type": "svg",
          "source": "assets/status-symbol.svg"
        }
      ]
    }
  ],
  "surfaces": [
    {
      "id": "panel",
      "kind": "panel",
      "document": "panel.html",
      "outputs": "all",
      "edge": "top",
      "thickness": 52,
      "reserveSpace": true,
      "resources": [
        {
          "name": "warning-icon",
          "type": "svg",
          "source": "assets/warning.svg"
        }
      ],
      "stateReferences": [
        {
          "name": "current-time",
          "source": "clock.time",
          "valueType": "string"
        }
      ]
    },
    {
      "id": "overlay",
      "kind": "overlay",
      "document": "overlay.html",
      "outputs": "all",
      "initiallyOpen": false
    }
  ]
}
```

The `package.id` uses the bounded reverse-DNS syntax, `package.kind` must be `shell` at the root, and `package.version` is optional SemVer 2.0.0 metadata. The optional ordered `components` array contains `name`, `source`, optional typed `inputs`, optional content `slots`, optional package-owned `styles`, and optional named `resources`. Resource types are `raster` and `svg`, both consumed by component-owned `<img src="resource:name">`. A component may instead receive either kind through a required resource-reference input.

Shared surface fields (both versions unless marked otherwise):

| Field | Requirement |
| --- | --- |
| `id` | Unique surface ID with the schema version 1 root ID character rules, even in version 2. |
| `kind` | `panel` or `overlay`. |
| `document` | Local relative HTML path, maximum 512 bytes. |
| `outputs` | Only `all`. |
| `resources` | Version 2 only. Optional ordered surface-local raster or simple SVG declarations, at most 32. |
| `stateReferences` | Version 2 only. Optional ordered surface-local state aliases, at most 64. |
| `actionReferences` | Version 2 only. Optional ordered surface-local parameterless action aliases, at most 64. |

In both versions, a [panel](PanelSurface.md) requires `edge` (`"top"` or
`"bottom"`), `thickness` and `reserveSpace`. An [overlay](OverlaySurface.md)
requires `initiallyOpen` and does not accept panel fields. Only the overlay
accepts `keyboardInteractivity` (`"none"` by default, or `"on-demand"` for
[keyboard navigation](../../guide/surfaces.md#keyboard-navigation)).

### Version 2 surface tables

Omit all three tables in version 1. Even empty arrays are invalid there.

Surface resource entries contain exactly `name`, `type`, and `source`; use the component resource name, path, filesystem, raster, and SVG contract. The catalog is visible only to typed `resource-reference` assignments made by that surface root. Ordinary root image URLs resolve from the shell package root, even for HTML in a subdirectory. See [ordinary root files](../../guide/packages.md#ordinary-root-files). An `<img src="resource:name">` remains invalid in root markup.

Surface state-reference entries contain exactly `name`, `source`, and `valueType`. The source is one eligible finite non-contextual state binding, and its projection must exactly match `string`, `number`, `boolean`, or `token`. The alias is visible only to a typed `state-reference` assignment made by that surface root. Existing root state bindings remain unchanged. Alias validation alone creates no live binding or provider demand.

Surface action-reference entries contain exactly `name`, `source`, and `target`
only where required by that action. For example, a panel can authorize
`{"name":"show-details","source":"overlay.toggle"}`. The source is one of the
14 eligible finite parameterless actions. Its target and source surface must
match the action's existing contract. A root assigns `action:show-details` to a
required action-reference input. Components can only forward received actions
and cannot discover aliases or choose a target. Unused declarations create no
event binding, demand, or invocation. See [action-reference inputs](../HTMShell.Component/ActionReferenceInput.md).

See [`HTMShell.Package`](../HTMShell.Package/README.md) for dependency fields and graph rules, [`HTMShell.Component`](../HTMShell.Component/README.md) for component syntax, [resource-reference inputs](../HTMShell.Component/ResourceReferenceInput.md) for surface catalog assignment and ownership, and [state-reference inputs](../HTMShell.Component/StateReferenceInput.md) for surface authorization and live binding behavior.

## Notes

The manifest is limited to 256 KiB. Document paths cannot be absolute, remote, or escape the package directory through parent components or symbolic links. Validation completes before the Wayland connection.

Package validation, checking [required live markup](../../guide/surfaces.md#required-live-markup)
and assigning the pair to an output are separate steps. A live launch checks
both expanded templates, their required controls and declared action targets
before connecting to Wayland. [`--validate-live`](../../guide/running-from-source.md#validate-a-manifest)
performs the same checks and exits before that connection. `--validate-only`
remains package-only.
A rejected output pair does not replace the validated package
snapshot or remove instances on other outputs. See the [surfaces guide](../../guide/surfaces.md#outputs-and-scaling).

Dimensions are logical pixels. Scale is compositor-provided and cannot be selected by the manifest. Output names are not manifest selectors.

The optional [development watcher](../../guide/packages.md#development-reload)
uses the [source inventory](../HTMShell.Package/README.md#source-inventory)
and captured root requests. Only the live CLI enables it with `--watch`.
Persistent output selection, scale overrides,
additional surface kinds, and more than one panel or overlay template are
unavailable.

Each component export may declare up to 32 default or named slots, 16 scoped
stylesheet paths, and 32 static image resources. Component stylesheets cannot
load CSS URL assets or fonts, use host or slotted selectors, or style a whole
package. Component SVG must be simple and self-contained. Optional or dynamic
reference inputs, parameterized or component-local actions, dynamic state
rebinding, and contextual state forwarding are unavailable. Direct item
assignments are limited to [device rows](../HTMShell.Elements/repeat.md#component-device-rows)
and [channel rows](../HTMShell.Elements/repeat.md#component-channel-rows).

See the tracked [static panel manifest](../../../examples/static-panel/shell.json), [`PanelSurface`](PanelSurface.md), and [`OverlaySurface`](OverlaySurface.md).
