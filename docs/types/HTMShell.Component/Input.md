# `HTMShell.Component.Input`

**Kind:** Typed component value | **Status:** Experimental

A schema version 2 component export may declare at most 64 ordered inputs:

```json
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
      "name": "count",
      "type": "number",
      "default": 0
    },
    {
      "name": "enabled",
      "type": "boolean",
      "default": true
    }
  ]
}
```

Literal declarations contain exactly `name`, `type`, and either `required: true` or `default`. `required: false` is valid only with a default. A required literal input cannot have a default. Resource-reference declarations use `resourceTypes`. State-reference declarations use one exact `valueType`. Action-reference declarations have no additional type or signature field. All reference families are required-only. Unknown declaration fields, duplicate names, unsupported types, and invalid defaults reject the complete package candidate.

## Name

An input name contains 1 through 64 lowercase ASCII bytes. It starts with a lowercase letter; the remaining characters are lowercase letters, digits, or single interior hyphens. It cannot end with a hyphen or contain consecutive hyphens, dots, whitespace, or uppercase letters.

These names are reserved:

```text
component slot id class style input state action service resource repeat surface host
```

## Types

Six literal types are available:

| Type | Manifest default | Invocation literal | Normalization |
| --- | --- | --- | --- |
| `string` | JSON string | HTML-decoded attribute text | Preserves Unicode, casing, and whitespace; maximum 4,096 UTF-8 bytes |
| `number` | JSON number | Complete finite decimal | Normalizes negative zero; no units or arithmetic |
| `boolean` | JSON boolean | Exactly `true` or `false` | Lowercase explicit values only |
| `token` | JSON string | One existing state token | Uses the existing canonical state-token vocabulary |
| `color` | JSON string | Context-free CSS color | Resolves to canonical encoded-sRGB RGBA; no `currentColor` or variables |
| `length` | JSON string | Finite `px` length or unitless zero | Normalizes to logical px; no percentages or context-dependent units |

Color defaults and invocation literals reject CSS token nesting beyond 64
levels before entering semantic color parsing. Strings and comments do not
count as nested functions or blocks.

The seventh type is `resource-reference`. It carries one immutable caller-owned raster or simple SVG source. Its declaration requires a nonempty unique `resourceTypes` set containing `raster`, `svg`, or both, plus `required: true`:

```json
{
  "name": "icon",
  "type": "resource-reference",
  "resourceTypes": ["raster", "svg"],
  "required": true
}
```

Resource-reference inputs have no optional, null, or default form. See [`HTMShell.Component.ResourceReferenceInput`](ResourceReferenceInput.md) for assignment, forwarding, image consumption, ownership, and limits.

The eighth type is `state-reference`. It carries one read-only live finite state projection authorized by the calling surface or explicitly assigned from a [UPower device](../HTMShell.Elements/repeat.md#component-device-rows) or [PipeWire channel](../HTMShell.Elements/repeat.md#component-channel-rows) row. Its declaration requires `valueType` set to `string`, `number`, `boolean`, or `token`, plus `required: true`:

```json
{
  "name": "time",
  "type": "state-reference",
  "valueType": "string",
  "required": true
}
```

State-reference inputs have no optional, null, or default form. See [`HTMShell.Component.StateReferenceInput`](StateReferenceInput.md) for surface authorization, assignment, forwarding, consumers, availability, demand, and limits.

The ninth type is `action-reference`. It carries one parameterless finite action authorized by the surface:

```json
{
  "name": "activate",
  "type": "action-reference",
  "required": true
}
```

It has no optional, null, default, `valueType`, or parameter form. See [action-reference inputs](ActionReferenceInput.md) for the 14 eligible actions, exact target rules, static forwarding, and `action-button` consumption. A literal string that resembles `resource:name`, `state:name`, `action:name`, or `input:name` remains a string when the target declaration has a literal type.

## Invocation

Pass values with `input-<name>`:

```html
<htm-use
  component="controls.status-card"
  input-label="Connected"
  input-count="3"
  input-enabled="false">
</htm-use>
```

`component` remains required. Except for `slot` routing on a direct child of another invocation, every other attribute must be an `input-*` attribute matching one declared input. A resource-reference target accepts direct caller-owned `resource:name` assignment or static `input:name` forwarding. A scalar state-reference target accepts a surface-local `state:name` assignment at the root or static `input:name` forwarding in a component. A [component device row](../HTMShell.Elements/repeat.md#component-device-rows) or [component channel row](../HTMShell.Elements/repeat.md#component-channel-rows) may instead receive supported `item:` fields. An action-reference target accepts a surface-local `action:name` assignment at the root or static `input:name` forwarding in a component. Unprefixed inputs, undeclared inputs, duplicate attributes, presence-only booleans, `id`, `class`, `style`, and arbitrary host attributes are invalid. One use supplies at most 64 input attributes and 16 KiB of literal attribute bytes.

Renderable invocation children are accepted only when they route to a declared default or named slot. Inputs and projection remain separate contracts. See [slots](Slot.md).

## Required values and defaults

Required values must be present at every use. Literal defaults are parsed and normalized while the package candidate is built. All reference defaults are forbidden. An invalid default, missing required value, unknown input, invalid supplied literal, unresolved resource, state or action alias, incompatible resource kind or state projection, invalid action target or consumer, or invalid forwarding relation rejects the complete candidate before a surface or renderer observes it.

Resolved instance maps preserve declaration order and are immutable. A defaulted literal and an explicitly supplied equivalent literal produce the same semantic input version. Invocation attribute order and raw equivalent spellings do not affect that version. Reference assignments and forwarding hops have distinct generation-safe value identities while sharing the underlying authorized source or action. Input values do not define component instance, descendant DOM, or scene identity.

## Local visibility

Within a component, `state-text` (`span`, `p`, `output`), `state-token`
(`div`, `span`, `section`) and `state-value` (`data`) own their displayed
content. They accept only text or comments as children. Put a slot or another
element beside the display, not inside it. A Boolean enabled binding on a
button does not replace the button's label.

The nearest component host exposes its map through:

```text
input.<name>
```

This namespace is instance-local and does not exist in root documents. A nested component receives only explicitly assigned values. It does not inherit or discover parent or sibling inputs. A component may statically forward a resource-reference value when the parent accepted-kind set is a subset of the child set. It may statically forward a state-reference value when both declarations use the exact same `valueType`, or an action-reference value when both declarations are action references.

Three existing display declarations can consume compatible literal inputs:

| Consumer | Compatible input types |
| --- | --- |
| `state-text` | `string`, `number`, `boolean`, `token`, `color`, `length` |
| `state-token` | `token`, `boolean` |
| `state-value` | `number`, raw format only |

State-reference inputs use a narrower exact compatibility table:

| Consumer | State `valueType` |
| --- | --- |
| `state-text` with `data-htm-bind="input.name"` | `string` |
| `state-token` with `data-htm-bind="input.name"` | `token` |
| `state-value` with `data-htm-bind="input.name"` | `number`, raw or [source-compatible percent](StateReferenceInput.md#percentage-format) |
| Component-owned `button` with `data-htm-enabled-bind="input.name"` | `boolean` |

Example:

```html
<template data-htm-component="status-card">
  <article>
    <span data-htm-element="state-text" data-htm-bind="input.label"></span>
    <data data-htm-element="state-value" data-htm-bind="input.count"></data>
    <span data-htm-element="state-token" data-htm-bind="input.enabled"></span>
  </article>
</template>
```

Literal consumers resolve from immutable host-local data and create no state demand. State-reference consumers attach to an already-resolved finite source after publication and use the existing provider snapshots, demand accounting, equal-value suppression, and update scheduler. They add no registry lookup, polling, worker, executor, or renderer-specific state.

Resource-reference values have one separate consumer:

```html
<img src="input:icon" alt="">
```

Only component-owned or component-fallback HTML `<img src>` accepts that form. The binding is resolved before publication and does not enter the ordinary URL loader. Other elements, ordinary attributes, SVG image references, `srcset`, and CSS cannot consume it.

Action-reference values have one separate event consumer:

```html
<button type="button"
        data-htm-element="action-button"
        data-htm-action="input:activate">Details</button>
```

It has no component-local `id` or `data-htm-target`. Primary pointer activation invokes one already-resolved action through the existing finite dispatcher. A component cannot name a root action or surface alias directly. See [action-reference inputs](ActionReferenceInput.md).

Text nodes, ordinary attributes, and CSS are not scanned for placeholders. String substitution, interpolation, expressions, implicit input forwarding, component-local IDs, and item assignments outside the documented row profiles are not supported. Component stylesheets are static and do not interpolate input values.

## Limits

| Unit | Limit |
| --- | ---: |
| Input declarations per component | 64 |
| Supplied inputs per invocation | 64 |
| Input name bytes | 64 |
| String input bytes | 4,096 |
| Supplied literal bytes per invocation | 16 KiB |
| Resource-reference kinds per declaration | 2 |
| Concrete resource-reference values per prepared root | 16,384 |
| Surface state-reference aliases | 64 |
| Concrete state-reference values per prepared root | 16,384 |
| State consumer bindings per prepared root | 50,000 |
| Surface action-reference aliases | 64 |
| Concrete action-reference values per prepared root | 16,384 |
| Action event bindings per prepared root | 50,000 |

Immutable declarations, defaults, and literal-only input maps share storage
across repeated instances. Sharing does not change component instance identity,
caller provenance, or ownership. Concrete state, action, and resource references remain
instance- and document-local.

Semantic versions retain exact length-framed values, not a collision-prone
digest. Their strings are materialized only when requested. Each encoded
semantic version is limited to 256 MiB during candidate construction;
`ComponentInputSemanticVersionLimit` rejects an oversized candidate before
materialization. Package diagnostic
serialization has a conservative 256 MiB expanded component-input payload
budget, including repeated defaults, values, versions, record overhead, and
worst-case JSON escaping. Exceeding it returns `ComponentInputDiagnosticLimit`
through the diagnostic serialization error; it does not invalidate a published
package, truncate values, or change the current snapshot.
