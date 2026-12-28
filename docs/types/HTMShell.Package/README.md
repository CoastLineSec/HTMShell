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

Use at least two dot-separated segments. Each must start with a lowercase
ASCII letter, contain only lowercase ASCII letters, digits and interior
hyphens, and fit in 63 bytes.
The `local.` ID prefix is reserved for internal identities, including schema
version 1, manifestless headless entries and standalone HTML.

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

In standalone HTML, [a library link](../HTMShell/HtmlLibrary.md) supplies
the same dependency through `data-htm-alias`, `data-htm-package` and
`href`. The desktop can use widgets, including [overlay buttons](../../guide/widget-actions.md),
[mute buttons](../../guide/audio-actions.md) and [profile buttons](../../guide/power-actions.md),
without declaring a manifest.

## Ownership

One graph contains exactly one `shell`, at its root. Only that package may declare the supported panel and overlay topology. A `library` may depend on libraries but cannot create surfaces or load presentation content as an import side effect.

Schema version 2 shell and library packages may declare an ordered `components` export table with literal or required resource-, state-, or action-reference inputs, content slots, package-owned scoped stylesheet associations, and named static raster or simple SVG resources. Definitions remain inert until an explicit root or component [`htm-use`](../HTMShell.Component/README.md#component-use) references them. A schema version 2 surface may declare strict local image-resource, state-authorization, and action-authorization tables used only for typed component-input assignment. Declared sheets, image sources, and state and action aliases validate with the package. Unused definitions and aliases create no live style scope, reference value, resource usage, state consumer or action event binding, renderer object, surface, or service demand.

The graph is resolved in deterministic dependency-first order. Cycles, ID conflicts, location conflicts, version conflicts, and package-kind violations reject the complete candidate.

Validated package data is published as one immutable generation. Headless and live documents can share that generation while retaining independent document and surface identities.

## Live document checks

`ValidatedManifest::load` and `--validate-only` check the package.
`ValidatedManifest::load_live` and [`--validate-live`](../../guide/running-from-source.md#validate-a-manifest)
also check the [required live markup](../../guide/surfaces.md#required-live-markup)
of both expanded templates. The host checks a package-only manifest against
its captured documents before starting a session.

For a candidate built with `PackageSnapshotLoader`, use `publish_live` to
require both checks before advancing the generation. A missing control or
bad action target in either document leaves the previous snapshot current.
The check does not subscribe to services, invoke actions, create surfaces or
test layout on a particular output. Publishing a snapshot does not replace
running documents.

## Source inventory

The loader records the validated manifests, surface documents, headless
entry when present, component documents and stylesheets, and declared raster
and SVG files. Entries are ordered by package ID and logical path. For example,
an `index.html` used for both a surface and a headless entry has one entry
with both roles. Each entry also includes its path relative to the shell root.

For [standalone HTML](../HTMShell/HtmlPanel.md#linked-stylesheets), the
inventory records the entry document, each distinct linked stylesheet and
each [local image](../HTMShell/HtmlPanel.md#local-images), including images
declared in [inline widgets](../HTMShell/HtmlWidget.md) or named by
[surface resources](../HTMShell/HtmlWidget.md#image-inputs). Imported libraries
add their own manifests, templates, stylesheets and declared images to this
inventory. The HTML file's directory acts as the root. Both stylesheets and images are required,
unlike ordinary manifest root files that can retain a missing-file response.

The inventory is ownership metadata. It neither scans directories nor
grants path access. [Ordinary root files](../../guide/packages.md#ordinary-root-files)
are captured separately. Each prepared document retains its own URL responses,
including missing files, while sharing encoded file bytes within a candidate.
A late request outside that document's captured set is rejected without
opening a file. Loading another output from an old snapshot uses that
snapshot's responses, even after an edit or deletion.

The inventory and captured responses become current together. A failed
candidate leaves both unchanged. For opt-in [development hot reload](../../guide/packages.md#development-reload),
the live host uses both sets of files. It does not publish rejected dependencies.

## Limits

The graph permits at most 64 packages, 32 direct dependencies per package, dependency depth 16, 256 component exports per package, and 4,096 component exports per graph. Each component declares at most 64 inputs, 32 slots, 16 stylesheet paths, and 32 image resources. Each surface declares at most 32 strict image resources, 64 strict state aliases, and 64 strict action aliases. One package may use 64 unique component stylesheet files, 4,096 total component and surface resource associations, and 256 unique image source files. One prepared root may contain 16,384 concrete values of each reference family, 50,000 state consumer bindings, and 50,000 action event bindings. Each manifest is at most 256 KiB, each component source document is at most 2 MiB, each component stylesheet is at most 1 MiB, each encoded raster is at most 8 MiB, each SVG is at most 2 MiB, and one candidate may read at most 256 MiB.

There is no network resolution, package registry, version solver, optional
dependency, or global search path.

Component stylesheets are selector-isolated. They cannot load CSS URL assets
or fonts, style a whole package, or use `:host`, `::slotted()`, or Shadow DOM.
Component images support declared PNG, JPEG, static WebP, and simple SVG
geometry without subresources. Resource references grant no path or catalog
authority and add no read, decode, or parse after candidate construction.

State and action references resolve statically. Only final live consumer
or event bindings activate after publication. Components cannot access a
provider or registry, choose a different target, invoke arbitrary commands
or callbacks, or write state. See [action-reference inputs](../HTMShell.Component/ActionReferenceInput.md).

See [local packages](../../guide/packages.md), [components](../../guide/components.md), [component inputs](../HTMShell.Component/Input.md), [resource-reference inputs](../HTMShell.Component/ResourceReferenceInput.md), [state-reference inputs](../HTMShell.Component/StateReferenceInput.md), [component styles](../HTMShell.Component/Style.md), [component resources](../HTMShell.Component/Resource.md), and [`ShellManifest`](../HTMShell/ShellManifest.md).
