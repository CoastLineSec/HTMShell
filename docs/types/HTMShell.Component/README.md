# `HTMShell.Component`

**Kind:** Declarative composition | **Status:** Experimental

`HTMShell.Component` describes manifest-owned inert templates, literal, resource-reference, state-reference, and action-reference inputs, bounded default and named content slots, scoped package-owned stylesheets, declared static raster and simple SVG resources, explicit references, and deterministic component uses in schema version 2 packages.

## Component definition

A package exports a definition from its ordered manifest `components` table:

```json
{
  "components": [
    {
      "name": "status-card",
      "source": "components/status-card.html",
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
  ]
}
```

The entry has `name`, `source`, an optional ordered `inputs` array with literal or required reference declarations, an optional ordered `slots` array with up to 32 unique declarations, an optional ordered `styles` array with up to 16 package-owned stylesheet paths, and an optional ordered `resources` array with up to 32 named raster or simple SVG declarations. Shell and library packages may export definitions. Schema version 1 and manifestless headless packages cannot.

The source declares the exported definition exactly once:

```html
<template data-htm-component="status-card">
  <article class="status-card">
    <strong>Ready</strong>
    <slot><p>No content</p></slot>
  </article>
</template>
```

The template wrapper is inert and is not part of rendered content. Every declaration must be exported and every export must have one matching declaration. Renderable content outside top-level declarations, nested declarations, scripts, and unsupported static-profile features reject the package candidate.

One definition may contain at most 10,000 normalized source nodes. A component source document is at most 2 MiB. It is read and parsed once per immutable package snapshot candidate, regardless of its instance count.

## Component name

`ComponentName` has this grammar:

```text
letter (lowercase-letter | digit | "-")* "-" (lowercase-letter | digit | "-")*
```

The complete value contains 3 through 64 ASCII bytes, starts with a lowercase letter, ends with a lowercase letter or digit, contains at least one hyphen, and has no consecutive hyphens. Uppercase letters, dots, whitespace, and empty hyphen-separated segments are invalid.

The eight built-in element names, `htm-use`, and names beginning with `htm-`, `xml-`, or `xlink-` are reserved.

## Component reference

`ComponentReference` accepts either:

```text
status-card
controls.status-card
```

A bare name resolves in the package that owns the root document or current definition. A qualified name resolves through one direct dependency alias owned by that same package. Exactly zero or one dot is permitted. Package IDs, paths, inherited parent aliases, and transitive aliases are not accepted.

References are resolved before publication. Unknown aliases, unknown exports, direct recursion, indirect cycles, cross-package recursion, or nesting beyond 32 reject the candidate.

## Component use

`ComponentUse` is the public `htm-use` directive:

```html
<htm-use
  component="controls.status-card"
  input-label="Connected">
</htm-use>
```

It requires one `component` attribute. Its only additional attributes are `input-<declared-name>` assignments. Literal declarations accept typed literals. Resource-reference declarations accept caller-local `resource:name` or static forwarding from `input:name`. State-reference declarations accept surface-local `state:name` at the root or static forwarding from `input:name`. Action-reference declarations accept surface-local `action:name` at the root or static forwarding from `input:name`. Renderable direct children are accepted only when they route to a declared slot. Unqualified children route to `default`; direct child `slot="<name>"` attributes route to named slots. Unprefixed inputs, undeclared inputs, host attributes, unknown slots, nested routing attributes, and content without a matching slot are invalid. Invalid uses reject the complete package candidate before rendering.

Each use creates an internal `ComponentInstance` host with one resolved definition and cloned normalized template children. The source and associated stylesheets are not reparsed per instance, and no string substitution occurs.

The host has no visual box, paint, input region, accessibility node, or public CSS selector. Its ordinary expanded children participate directly in the current root document layout and selected stylesheet ownership mode.

The [component device row](../HTMShell.Elements/repeat.md#component-device-rows)
and [component channel row](../HTMShell.Elements/repeat.md#component-channel-rows)
profiles also allow a single `htm-use` as a repeat row. They pass a finite set
of item projections through explicit `item:` assignments to required
state-reference inputs. The component cannot declare a repeat or look up
`item.*` directly.

## Ownership and identity

A definition belongs to one immutable package snapshot. Its logical identity contains the package snapshot generation, owning package ID, and component name. Its source path is diagnostic ownership metadata, not identity.

An instance identity additionally contains its document generation, parent component instance when nested, invocation position, and finite host role. Descendant provenance contains the instance identity, template source-node ordinal, and fresh DOM slot generation. Separate uses and separate outputs cannot alias identities. Input and slot content have separate deterministic semantic versions and never define instance or descendant identity.

Library definitions do not own or create surfaces. Package validation reads declared stylesheets and eagerly reads, validates, and decodes or parses declared resources. An unused definition creates no live style scope, concrete reference value, resource usage, native-service demand, state consumer or action event binding, renderer object, GPU upload, frame, or Wayland object.

## Content profile

Definitions may contain ordinary static HTML geometry and text, classes, non-resource inline styles, self-contained inline SVG, nested component uses, manifest-associated component stylesheets, and manifest-associated raster images referenced as `<img src="resource:name">`.

Definitions cannot contain:

- clock, repeat, range, peak, or contextual-repeat declarations;
- direct or arbitrary state, action, service, or dynamic resource behavior;
- undeclared or duplicate slots, invalid named routing, nested `slot` attributes, and invocation children without a matching slot;
- component-local IDs or local-reference attributes;
- scripts, component style elements, stylesheet links, `@import`, or `url()`;
- undeclared or ordinary relative images, advanced or subresource-bearing SVG, fonts, media, or other component-owned resources.

The existing `state-text`, `state-token`, and `state-value` declarations may consume compatible literal values from the nearest `input.*` host namespace. A component image may consume a resource-reference value through `<img src="input:name">`. Exact typed state consumers may consume a state-reference through `data-htm-bind="input.name"`, while a component-owned button may consume a Boolean enabled projection through `data-htm-enabled-bind="input.name"`. See [component inputs](Input.md).

A component-owned or fallback `action-button` may invoke a required action
reference with `data-htm-action="input:name"`. It has no public ID or target
attribute, and no direct service or action-name lookup. Primary pointer activation
uses one already-resolved bounded action. See [action-reference inputs](ActionReferenceInput.md).

Up to 32 standard-like default or named `slot` insertion points are available when the manifest declares them. Caller children retain caller input, state, action, ID, resource, and CSS ownership. Fallback children belong to the callee. Internal slot boundaries create no box or paint. See [slots](Slot.md).

Component styles match only definition and fallback nodes owned by the same component instance. Root styles, nested component styles, and projected caller styles retain separate ownership. Inheritance follows rendered ancestry across those selector boundaries. Roots without a reachable styled component retain legacy global matching. See [component styles](Style.md).

Declared PNG, JPEG, and static WebP sources are eagerly decoded once per immutable package candidate. Declared simple SVG sources are structurally validated under a geometry-only allowlist and parsed once into immutable trees. Both are shared by definitions, instances, headless and live documents, and outputs. Definition and fallback images use the callee catalog. Assigned content retains the caller resource owner. See [component resources](Resource.md).

Required resource-reference inputs pass a caller-owned raster or simple SVG source without exposing a path or catalog. Surface and component callers assign `resource:name`; components statically forward `input:name`; callee images consume `input:name`. The source retains caller ownership while the consumer usage is callee-owned. Optional values, defaults, runtime mutation, and consumers other than HTML image sources are unavailable. See [resource-reference inputs](ResourceReferenceInput.md).

Required state-reference inputs pass one read-only finite state projection without exposing a registry or provider. Surface roots assign `state:name` and components can statically forward that scalar source with `input:name`. A supported repeat row can instead receive a field through a direct `item:` assignment. Exact existing consumers use `input.name`. The provider owns the source while the final component instance owns each live binding. Optional values, defaults, mutable setters, dynamic rebinding, and action authority are unavailable. See [state-reference inputs](StateReferenceInput.md).

Required action-reference inputs separately pass one surface-authorized
parameterless action. Surface roots assign `action:name`, components statically
forward `input:name`, and final `action-button` consumers use `input:name` in
`data-htm-action`. The provider or host owns the action and exact target; the final
component instance owns each event binding. A state reference cannot be cast into
an action. See [action-reference inputs](ActionReferenceInput.md).

`:host`, `::slotted()`, Shadow DOM, package-global library styles, dynamic state rebinding, local state, action exports, parameterized actions, item assignments outside the documented row profiles, advanced or subresource-bearing SVG, CSS URL assets, fonts, optional reference inputs, and hot reload are unavailable.

## Limits and errors

| Resource | Limit |
| --- | ---: |
| Exports per package | 256 |
| Exports per package graph | 4,096 |
| Instances per prepared document | 4,096 |
| Referenced definitions per prepared document | 256 |
| Nesting depth | 32 |
| Expanded nodes per prepared document | 50,000 |
| Inputs per component | 64 |
| Supplied inputs per use | 64 |
| String input | 4,096 UTF-8 bytes |
| Supplied literal bytes per use | 16 KiB |
| Concrete resource-reference values per prepared root | 16,384 |
| State-reference aliases per surface | 64 |
| Concrete state-reference values per prepared root | 16,384 |
| State consumer bindings per prepared root | 50,000 |
| Action-reference aliases per surface | 64 |
| Concrete action-reference values per prepared root | 16,384 |
| Action event bindings per prepared root | 50,000 |
| Slots per component | 32 |
| Slot name | 64 bytes |
| Stylesheets per component | 16 |
| Unique stylesheet files per package | 64 |
| Stylesheet path | 512 UTF-8 bytes |
| Stylesheet file | 1 MiB |
| Image resources per component | 32 |
| Image resources per surface | 32 |
| Resource associations per package | 4,096 |
| Unique image sources per package | 256 |
| Resource name | 64 ASCII bytes |
| Resource path | 512 UTF-8 bytes and 32 components |
| Encoded raster | 8 MiB |
| Raster dimensions | 4,096 by 4,096 pixels |
| Raster pixels | 16,777,216 |
| Decoded raster | 64 MiB |
| Snapshot decoded raster resources | 256 MiB |
| Encoded SVG source | 2 MiB |
| SVG geometry | 4,096 nodes, depth 64, 65,536 path segments |

All definitions, dependencies, and root invocations validate in the package-candidate transaction. Missing or duplicate declarations, invalid names, invalid sources, unknown references, cycles, forbidden content, and limit failures reject the candidate. No partial definition table or subtree is published, and a failed replacement retains the last successfully published snapshot.

Headless and live loading use the same immutable definitions and prepared root documents. Multi-output live loading shares definition data but creates output-local document, instance, descendant, scene, and surface identities.

See [components](../../guide/components.md), [component inputs](Input.md), [resource-reference inputs](ResourceReferenceInput.md), [state-reference inputs](StateReferenceInput.md), [slots](Slot.md), [component styles](Style.md), [component resources](Resource.md), [local packages](../../guide/packages.md), and [`HTMShell.Package`](../HTMShell.Package/README.md).
