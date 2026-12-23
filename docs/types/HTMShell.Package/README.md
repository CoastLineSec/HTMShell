# `HTMShell.Package`

**Kind:** Local package graph | **Status:** Experimental

`HTMShell.Package` describes the validated ownership graph used by headless and live shell loading.

## Package metadata

Schema version 2 package metadata has this exact shape:

```json
{
  "package": {
    "id": "org.example.controls",
    "kind": "library",
    "version": "1.2.3"
  }
}
```

| Field | Requirement |
| --- | --- |
| `id` | Lowercase reverse-DNS package ID, maximum 255 bytes. |
| `kind` | `shell` for the graph root or `library` for an imported package. |
| `version` | Optional SemVer 2.0.0 metadata, maximum 255 bytes. |

The `local.` ID prefix is reserved for schema version 1 and manifestless headless compatibility identities.

## Dependency

A dependency declaration has exactly:

```json
{
  "alias": "controls",
  "id": "org.example.controls",
  "path": "packages/controls"
}
```

| Field | Requirement |
| --- | --- |
| `alias` | Unique lowercase name, maximum 64 bytes. |
| `id` | Exact expected logical package ID. |
| `path` | Normalized local directory relative to the declaring package. |

Aliases cannot be `self`, `root`, `input`, `state`, `action`, `service`, `surface`, `slot`, or `htm`.

Dependency paths cannot use parent traversal, absolute paths, backslashes, URLs, symbolic links, or special files. Every dependency remains inside the root shell directory.

## Ownership

One graph contains exactly one `shell`, at its root. Only that package may declare the supported panel and overlay topology. A `library` may depend on libraries but cannot create surfaces or load presentation content as an import side effect.

Schema version 2 shell and library packages may declare an ordered `components` export table with literal or required resource-, state-, or action-reference inputs, content slots, package-owned scoped stylesheet associations, and named static raster or simple SVG resources. Definitions remain inert until an explicit root or component [`htm-use`](../HTMShell.Component/README.md#component-use) references them. A schema version 2 surface may declare strict local image-resource, state-authorization, and action-authorization tables used only for typed component-input assignment. Declared sheets, image sources, and state and action aliases validate with the package. Unused definitions and aliases create no live style scope, reference value, resource usage, state consumer or action event binding, renderer object, surface, or service demand.

The graph is resolved in deterministic dependency-first order. Cycles, ID conflicts, location conflicts, version conflicts, and package-kind violations reject the complete candidate.

Validated package data is published as one immutable generation. Headless and live documents can share that generation while retaining independent document and surface identities.

An internal source inventory accompanies each candidate and published
snapshot. It records the already validated package files and their roles;
failed candidates do not replace the current inventory. It neither changes
filesystem authorization nor adds a watch or reload API. Ordinary root CSS
and image URLs remain outside this inventory.

## Limits

The graph permits at most 64 packages, 32 direct dependencies per package, dependency depth 16, 256 component exports per package, and 4,096 component exports per graph. Each component declares at most 64 inputs, 32 slots, 16 stylesheet paths, and 32 image resources. Each surface declares at most 32 strict image resources, 64 strict state aliases, and 64 strict action aliases. One package may use 64 unique component stylesheet files, 4,096 total component and surface resource associations, and 256 unique image source files. One prepared root may contain 16,384 concrete values of each reference family, 50,000 state consumer bindings, and 50,000 action event bindings. Each manifest is at most 256 KiB, each component source document is at most 2 MiB, each component stylesheet is at most 1 MiB, each encoded raster is at most 8 MiB, each SVG is at most 2 MiB, and one candidate may read at most 256 MiB.

There is no network resolution, package registry, version solver, optional dependency, global search path, dynamic component binding, package-global library style, SVG subresource access, CSS URL asset, font loading, or hot reload. Schema version 2 components support caller-owned projection, selector-isolated component styles, declared PNG, JPEG, and static WebP images, simple self-contained SVG geometry, and required resource-, state-, and parameterless action-reference inputs without `:host`, `::slotted()`, or Shadow DOM. Resource references grant no path or catalog authority and add no read, decode, or parse after candidate construction. State and action references grant no provider or registry access, resolve statically, and activate only final live consumer or event bindings after publication. Actions grant no arbitrary target, command, callback, or writable state authority. See [action-reference inputs](../HTMShell.Component/ActionReferenceInput.md).

See [local packages](../../guide/packages.md), [components](../../guide/components.md), [component inputs](../HTMShell.Component/Input.md), [resource-reference inputs](../HTMShell.Component/ResourceReferenceInput.md), [state-reference inputs](../HTMShell.Component/StateReferenceInput.md), [component styles](../HTMShell.Component/Style.md), [component resources](../HTMShell.Component/Resource.md), and [`ShellManifest`](../HTMShell/ShellManifest.md).
