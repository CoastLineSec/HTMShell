# Local packages

For panels and an optional card without a manifest, see [single-file authoring](single-file.md).
You can [link a local stylesheet](single-file.md#link-a-local-stylesheet)
or [import a widget library](widget-libraries.md) from the HTML itself.

For a manifest shell, HTMShell loads a local, read-only package graph. A graph contains one root `shell` package and zero or more `library` packages. The complete graph is validated before any live surface is instantiated.

Package loading is offline. Manifests cannot select network locations, global package search roots, registries, environment expansions, or renderer backends.

## Package kinds

A `shell` package owns the graph root, entry documents, and surface topology. It may depend on libraries. A shell cannot be imported.

A `library` package can export inert component definitions and depend on
other libraries. Validation reads the declared component stylesheets and image
assets even when the component is unused. A library cannot declare surfaces
or change root topology. An unused definition creates no document, provider
demand, GPU upload or frame.

## Schema version 2

The `shell.json` manifest uses a `package` object and an ordered `dependencies` array:

```json
{
  "version": 2,
  "package": {
    "id": "org.example.shell",
    "kind": "shell",
    "version": "0.1.0"
  },
  "dependencies": [
    {
      "alias": "controls",
      "id": "org.example.controls",
      "path": "packages/controls"
    }
  ],
  "components": [
    {
      "name": "shell-heading",
      "source": "components/shell-heading.html",
      "inputs": [
        {
          "name": "label",
          "type": "string",
          "required": true
        },
        {
          "name": "icon",
          "type": "resource-reference",
          "resourceTypes": ["raster", "svg"],
          "required": true
        },
        {
          "name": "time",
          "type": "state-reference",
          "valueType": "string",
          "required": true
        }
      ],
      "slots": [
        {
          "name": "default",
          "required": false
        },
        {
          "name": "icon",
          "required": false
        }
      ],
      "styles": [
        "components/shell-heading.css"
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

The corresponding library manifest is:

```json
{
  "version": 2,
  "package": {
    "id": "org.example.controls",
    "kind": "library",
    "version": "0.1.0"
  },
  "dependencies": [],
  "components": [
    {
      "name": "status-card",
      "source": "components/status-card.html"
    }
  ]
}
```

Package versions are optional SemVer 2.0.0 metadata. HTMShell records a declared version but does not solve ranges or select among versions.

Unknown fields are rejected. Omit optional fields instead of setting them to
`null`. Library manifests must omit `surfaces`. In schema version 1, omit the
surface fields `resources`, `stateReferences`, and `actionReferences` even
when the tables are empty.

The optional ordered `components` array is accepted only by schema version 2. Each entry has a `name`, a package-relative `source`, an optional ordered `inputs` array, an optional ordered `slots` array with up to 32 unique default or named declarations, an optional ordered `styles` array with up to 16 component-owned stylesheet paths, and an optional ordered `resources` array with up to 32 named raster or simple SVG declarations. Inputs may use the six literal types or the required `resource-reference`, `state-reference`, and `action-reference` types. The manifest export, input, slot, stylesheet, and resource association tables are authoritative. Every exported name must match exactly one inert template declaration, and every declaration must be exported. Inputs, slot projections, contained stylesheet sources, selector ownership, image sources, assignments, forwarding, and consumers resolve before publication. See [components](components.md).

Component stylesheet paths are relative to the package that owns the export. They are bounded to 512 UTF-8 bytes and 1 MiB per regular non-symlink file. One package may declare at most 64 unique component stylesheet files. A shared path is read and parsed once per package snapshot candidate, while each definition retains its own ordered association. Invalid CSS, imports, URL assets, font sources, or unsupported scope selectors reject the complete candidate without fetching resources.

Component resource declarations contain exactly `name`, `type`, and `source`. Supported types are `raster` and `svg`. Sources resolve from the owning package root, are opened without following any symlink component, and are eagerly validated even when the definition is unused. Raster sources accept PNG, JPEG, and static WebP and decode during candidate construction. Simple SVG sources parse once under a geometry-only allowlist with no CSS, text, fonts, images, references, IDs, fragments, subresources, scripts, or animation. See [component resources](../types/HTMShell.Component/Resource.md).

A schema version 2 panel or overlay may declare up to 32 strict local resources with the same entry shape and loader. Its catalog is visible only when that surface root assigns `resource:name` to a declared component `resource-reference` input. A component may assign one of its own resources in the same way or forward a received value with `input:name`; the callee consumes it through `<img src="input:name">`. The source stays caller-owned and the image usage is callee-owned. No path or catalog authority crosses the input boundary, and no read, decode, or parse occurs after catalog construction. Ordinary root file loading remains separate from strict catalogs and follows the [root SVG resource policy](#root-svg-resources). See [resource-reference inputs](../types/HTMShell.Component/ResourceReferenceInput.md).

A schema version 2 panel or overlay may also declare up to 64 strict local state aliases in `stateReferences`. Each entry contains exactly `name`, `source`, and `valueType`. Sources use the finite eligible non-contextual state table, and the declared `valueType` must match the source projection. The surface root assigns an alias with `state:name`; a component forwards only a received value with `input:name`; exact existing consumers use `data-htm-bind="input.name"`. Aliases do not change existing root state bindings and create no live demand until a final consumer is instantiated after publication. See [state-reference inputs](../types/HTMShell.Component/StateReferenceInput.md).

A surface may authorize up to 64 strict local action aliases in
`actionReferences`. Entries have `name`, `source`, and `target` only where the
finite action requires it. A root assigns `action:name`; components forward only
received `input:name` values; a final component-owned `action-button` invokes
`data-htm-action="input:name"`. No registry, command string, target selection,
component-local action, or parameter language crosses this boundary. Source
surface and exact target rules, forwarding, guards, and event bindings validate
atomically before publication. Unused aliases create no invocation or demand.
See [action-reference inputs](../types/HTMShell.Component/ActionReferenceInput.md).

## Ordinary root files

These rules cover package documents. An HTML entry passed directly to
`htmshell-live` resolves [stylesheet links](../types/HTMShell/HtmlPanel.md#linked-stylesheets)
and [image paths](../types/HTMShell/HtmlPanel.md#local-images) from the HTML
file's own directory. Both are required and use narrower loading rules.

For panel and overlay HTML, write local asset links relative to the shell
package root, even if the HTML file is in a subdirectory. Root documents use
a virtual `index.html` at that root. For example, in `views/panel.html`, use
`<img src="assets/logo.png" alt="">` for `assets/logo.png` in the package.
This is separate from the `resource:` syntax for component images.

A linked stylesheet resolves URLs relative to its own requested URL.
For example, if `styles/main.css` imports `cards/base.css`, a reference to
`url(icon.png)` inside that imported file selects `styles/cards/icon.png`.
This holds even when the stylesheet is an alias for a file elsewhere
inside the shell root. Inline styles use the document base.

During package loading HTMShell captures the local files referenced by
`<img src>`, stylesheet links, embedded styles, style attributes and nested
CSS imports. This includes background and mask image URLs in inactive
rules such as `:hover`, and potential font sources. A CSS variable can be
used in a different sheet, so capture conservatively includes possible URL
bases and fallbacks. Capturing a URL does not imply support for painting
that property or decoding that format.

The panel, overlay and headless entry share file bytes, but each can only
request its own captured URLs. An alias may point inside the shell root,
never outside. Each canonical file is read once for ordinary URLs in a
candidate. Separate hard-linked paths remain separate files. The loader
checks each opened file; this is not a single filesystem-wide point in time.

- A missing file stays missing for that snapshot. A blocked URL, special
  file or file over 8 MiB stays rejected. These are resource diagnostics
  when requested, not missing component declarations.
- An uncaptured request is rejected without opening a file. Editing,
  deleting or creating a file cannot change a later load from that snapshot.
  Restart the shell to load a new package.
- Import cycles, excessive capture work, excessive raster dimensions and
  detected changes during a read reject the candidate. A failed candidate
  leaves the previous snapshot available.

This applies to package snapshots, including manifestless headless entries.
Direct document loads without a package snapshot still read local files
on request. The strict component and surface catalogs remain separate.

## Root SVG resources

Root documents may load self-contained SVG files through the [root file provider](#ordinary-root-files). This is separate from the stricter geometry-only component SVG catalog. The root provider retains its own image lookup, caching, font, and symlink policies.

An SVG cannot load secondary images or other files. This restriction is checked on SVG content, including renamed files detected as SVG and inline SVG, not just on a `.svg` filename. DTDs, scripts, foreign objects, external references, and compressed SVG inputs are rejected. Local fragment references may be used only within a self-contained root SVG; they do not grant filesystem or network access.

## Package IDs and aliases

A package ID is a lowercase ASCII reverse-DNS name:

- Total length is at most 255 bytes.
- At least two dot-separated segments are required.
- Each segment contains 1 through 63 bytes.
- A segment starts with `a` through `z`.
- Remaining characters are lowercase letters, digits, or interior hyphens.
- The `local.` prefix is reserved for compatibility packages.

Each dependency has an alias, expected package ID, and local path. Aliases contain 1 through 64 lowercase ASCII letters, digits, or interior hyphens, start with a letter, contain no dots, and are unique within the declaring package. These aliases are reserved:

```text
self root input state action service surface slot htm
```

The resolved library must declare the exact expected package ID. Dependency versions and aliases do not change logical package identity.

## Local resolution

The root shell directory is the composition root. A dependency path is interpreted relative to the package that declares it, while every resolved directory must remain beneath the composition root.

Dependency paths must be normalized, relative UTF-8 paths. Absolute paths, empty components, parent traversal, backslashes, URL syntax, special files, and containment escapes are rejected. Symbolic links are rejected for the composition root, dependency directories, traversed dependency components, and package manifest files.

Search directories and network retrieval are not consulted. A manifest names the exact local directory to validate.

## Graph behavior

Dependencies retain declaration order. The validated graph uses deterministic dependency-first order, with the root shell last. A shared dependency at the same canonical directory, with the same package ID and version, appears once even when multiple parents reference it. The depth limit of 16 applies to every path from the shell, including paths through a shared dependency.

Package dependency cycles are rejected. The complete graph is also rejected when:

- one package ID is claimed by different directories;
- one package ID is associated with conflicting versions;
- one directory is associated with conflicting package IDs;
- a dependency resolves to a shell package;
- a library declares surface topology.

No partial graph is used. Candidate construction finishes before an immutable snapshot generation becomes current. A failed replacement leaves the last successfully published snapshot unchanged. Headless and live loading use this same graph boundary.

The loader also retains an internal, ordered inventory of the manifests,
documents, scoped component stylesheets, and declared raster and SVG files
accepted by each candidate. Shared logical files within a package can serve
multiple roles without duplicated inventory entries. The inventory is
ownership metadata, not a content cache or a complete list of rendered
resources. Each prepared document has a separate set of
[captured root files](#ordinary-root-files).

## Development reload

Use the [live manifest command with `--watch`](running-from-source.md#watch-package-edits)
to try edits without restarting. Ordinary launches do not watch files.
This is a developer option, not a manifest field or a component capability.

The watcher observes the current package graph, including local libraries,
component stylesheets and declared images. It also tracks ordinary local
requests captured for the two root documents, including missing filenames
and the resolved in-tree targets of successful aliases. It filters directory
events by name, so saving via a temporary file and rename works. It does not
scan directories, watch arbitrary link chains or follow links outside the
package. Keep the composition root in place. If you move it, restart.

After 75 ms of quiet or a 250 ms batch limit the host rebuilds the whole
graph. Only one candidate is prepared at a time, synchronously, so large
edits can delay a frame. A change to the file set is checked again under
its new watches. A failed edit leaves the last accepted documents running.
Fix a watched file and save it again. For a newly declared missing dependency,
creating its directory and `shell.json` also triggers a retry. The watcher can
retain one such retry path, not the rejected graph. If you fix a new file
that was never accepted, save its referring file in the current graph too.
Ordinary missing root resources still follow the [root file policy](#ordinary-root-files);
an absent image alone need not reject a package.

Watch mode requires Linux inotify, openat2 and access to `/proc/self/fd`.
Limits per watch set are 4,096 directory prefixes, 65,536 directory/name
entries including ancestors, 4,096 bytes per relative path and 16 MiB of
relative names. Local kernel limits may be lower. A setup failure rejects
watch startup or the proposed replacement; a notification descriptor failure
stops watching and leaves the current shell running.

The live replacement boundary keeps the shell package ID, surface IDs, roles,
output policy, panel edge, thickness, reservation and overlay
[keyboard policy](surfaces.md#keyboard-navigation) fixed. A replacement must
prepare both documents for every connected output before switching any of them.
Existing outputs keep their overlay open state, activation count and last
action. `initiallyOpen` seeds new outputs only. Documents, including unchanged
controls, get fresh identities and initial settings. A focused overlay
needs a new Tab selection. A press, drag or unsent
control request cannot carry over. If the pointer stays on the same mapped
surface, a fresh click uses the new layout without requiring a mouse move.
A request already sent to a service may
still take effect. Fresh bindings receive current provider state, including in
closed retained overlays, which do not render until reopened.

## Compatibility

Existing top panels stay in place without edits. Both schema versions support
[bottom panels](surfaces.md#panels). Older builds that only accept
`"edge": "top"` reject `"edge": "bottom"` instead of falling back to the top.

A schema version 1 shell ID is represented internally as `local.<shell-id>`,
with no version or dependencies. Its panel, overlay, namespaces, resources,
and multi-output behavior remain unchanged.

A manifestless headless directory containing `index.html` remains valid and uses the reserved compatibility identity `local.headless-root`. A manifest-backed headless package validates the same schema version 2 graph as live loading and still renders its root `index.html`.

## Limits

| Resource | Limit |
| --- | ---: |
| Packages per graph | 64 |
| Direct dependencies per package | 32 |
| Dependency depth | 16 |
| Package ID | 255 bytes |
| Dependency alias | 64 bytes |
| Package manifest | 256 KiB |
| Total candidate bytes read | 256 MiB |
| Ordinary root file | 8 MiB |
| Local URL in the root capture walk | 4,096 bytes |
| Root references per prepared document, including repeated uses, variable tokens, consuming bases and candidate combinations | 16,384 |
| Linked or imported stylesheet chain | 16 files |
| Expanded stylesheet bytes per prepared document, including repeated imports | 256 MiB |
| Ordinary raster footprint from header dimensions, per distinct URL | 64 MiB RGBA8 |
| Sum of ordinary raster footprints per prepared document | 256 MiB RGBA8 |
| Component exports per package | 256 |
| Component exports per graph | 4,096 |
| Component source document | 2 MiB |
| Component source nodes per definition | 10,000 |
| Component instances per prepared document | 4,096 |
| Referenced definitions per prepared document | 256 |
| Component nesting depth | 32 |
| Expanded nodes per prepared document | 50,000 |
| Input declarations per component | 64 |
| Supplied inputs per invocation | 64 |
| String input | 4,096 UTF-8 bytes |
| Supplied literal bytes per invocation | 16 KiB |
| Concrete resource-reference values per prepared root | 16,384 |
| State-reference aliases per surface | 64 |
| Concrete state-reference values per prepared root | 16,384 |
| State consumer bindings per prepared root | 50,000 |
| Action-reference aliases per surface | 64 |
| Concrete action-reference values per prepared root | 16,384 |
| Action event bindings per prepared root | 50,000 |
| Slots per component | 32 |
| Slot name | 64 bytes |
| Image resources per surface | 32 |

Manifest, package, component, input, slot, stylesheet, declared image resource, state or action authorization, and graph errors reject the candidate rather than truncating it. Component definitions, literal typed inputs, required static resource-reference inputs, required read-only state-reference inputs, required parameterless action-reference inputs, caller-owned default or named slot projection, scoped component stylesheets, named static raster images, and simple self-contained SVG geometry are supported. Schema version 2 roots also support [component device rows](../types/HTMShell.Elements/repeat.md#component-device-rows) and [component channel rows](../types/HTMShell.Elements/repeat.md#component-channel-rows). Component-local IDs, dynamic state rebinding, parameterized or component-local actions, item assignments outside those row profiles, advanced or subresource-bearing SVG, component CSS URL assets, component fonts and optional reference inputs are not implemented.

See the [package graph example](../../examples/package-graph/shell.json), the [`HTMShell.Package`](../types/HTMShell.Package/README.md) reference, and the [`HTMShell.Component`](../types/HTMShell.Component/README.md) reference.

Validate that example without creating Wayland surfaces:

```sh
cargo run -p htmshell-live --locked --offline -- \
  manifest examples/package-graph/shell.json --validate-only
```

The diagnostic lists the immutable snapshot generation and dependency-first package order. Its JSON is intended for development and deterministic testing, not as a stable package interchange format.

To check the panel and overlay controls as well, replace `--validate-only`
with [`--validate-live`](running-from-source.md#validate-a-manifest). This
prints a summary without requesting the optional JSON graph dump.

Expanded component-input diagnostics use a conservative 256 MiB payload budget.
Repeated defaults, values, semantic versions, record overhead, and worst-case
JSON escaping count toward it before output records are allocated. A valid
package can exceed this optional diagnostic budget: serialization then returns
`ComponentInputDiagnosticLimit` without truncating values or replacing the
current snapshot. This diagnostic limit is separate from candidate validation.
