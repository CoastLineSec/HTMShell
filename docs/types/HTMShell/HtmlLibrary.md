# `HtmlLibrary`

**Module:** `HTMShell` | **Kind:** Standalone document | **Declaration:** `link rel="htm-library"`

Import a local [version 2 library](../HTMShell.Package/README.md) directly
inside `head`. Your desktop needs no manifest. A link makes the library's
widgets available by name. It does not insert markup or load global CSS.

```html
<link rel="htm-library" href="harbor" data-htm-alias="ui"
      data-htm-package="org.example.harbor">
```

Use a widget inside a [panel](HtmlPanel.md), [card](HtmlOverlay.md) or
[inline template](HtmlWidget.md):

```html
<htm-use component="ui.station-mark" input-label="Home"></htm-use>
```

See the [walkthrough](../../guide/widget-libraries.md) for complete files.

## Attributes

All four attributes are required. No others are allowed.

| Attribute | Value |
| --- | --- |
| `rel` | One token, `htm-library` (ASCII case-insensitive). |
| `href` | A directory below the HTML file's directory, up to 512 bytes. Its `shell.json` must declare `version: 2` and package kind `library`. |
| `data-htm-alias` | A unique name in this document. Start with a lowercase ASCII letter. Use lowercase ASCII letters, digits and interior hyphens. Maximum 64 bytes. |
| `data-htm-package` | Exact `package.id` expected at that directory. Use a lowercase reverse-DNS ID, at most 255 bytes. The prefix `local.` is reserved. |

Do not use the [reserved aliases](../HTMShell.Package/README.md#dependency).
Use ASCII letters, digits, `.`, `_`, `~` and `-` in directory names.
Separate them with `/`. A single leading `./` is optional and counts
against the limit. No empty, `.` or `..` segments, trailing slash, spaces,
absolute paths, escapes, URLs, queries, fragments or symbolic links.

## Names and ownership

- Write `alias.name` for an export of a direct dependency. An unqualified
  name inside the desktop still means an inline definition. A package ID,
  path or chain of aliases is not a widget name.
- A library can use its own definitions and its own direct imports.
  Its aliases are private. To use a nested dependency directly, link it
  yourself with its correct directory and ID.
- [Literal inputs](HtmlWidget.md#literal-inputs), [image inputs](HtmlWidget.md#image-inputs),
  [live readings](HtmlWidget.md#live-reading-inputs),
  [action inputs](HtmlWidget.md#action-inputs) and slots work across packages.
  The library manifest declares its inputs, slots, styles and
  images. Its [component images](../HTMShell.Component/Resource.md) use
  `resource:name`, not paths relative to the desktop. For an image chosen
  by the desktop, export a [resource-reference input](../HTMShell.Component/ResourceReferenceInput.md)
  and use `<img src="input:icon" alt="">` for an input named `icon`.
  The library cannot look up names declared on the surface.
- Each use gets its own content and layout. Instances share immutable
  definitions and image resources. Styles stay scoped even when a widget
  has no stylesheet. Inherited properties and CSS variables still cross
  boundaries. [Slot content](HtmlWidget.md#slots-and-ownership) retains
  its caller's styles and resources.

## Supported widgets

A library can also export controls for manifest shells. Importing it
does not give any widget permission to perform an action.
All exports must be valid package components. Every widget used from the
desktop or an inline template must also meet the standalone rules, even
inside an unused inline template, projected content or slot fallback.
These checks include nested widget uses.

Pass a surface-owned
`clock-text` or [native reading](HtmlReading.md) through a slot instead
of defining it in the library.
For a widget that formats a reading itself, export a required
[state-reference input](../HTMShell.Component/StateReferenceInput.md)
with `valueType` set to `string`, `number` or `token`. The surface
chooses the reading with `htm-state`. See the
[Meters walkthrough](../../guide/widget-readings.md).

An interactive widget can take a required `action-reference`. Declare
it in the library manifest, then pass `action:name` in the desktop.
The panel or card supplies the authority with `htm-action`. See
[Controls](../../guide/widget-actions.md#import-a-pair-of-buttons)
for a nested example with an image, a number and an action,
[Cadence](../../guide/audio-actions.md#import-a-control) for mute controls
or [Solstice](../../guide/power-actions.md#import-a-control) for power profiles.
Boolean state references and actions outside the [standalone set](HtmlWidget.md#action-declarations)
require a [manifest shell](../../guide/first-shell.md).

## Validation and editing

Use `htmshell-live desktop.html --validate-live` to check the desktop
without opening a panel. Each direct import prints a line such as
`library=ui package=org.example.harbor` in declaration order. A missing
dependency, conflicting ID, cycle or invalid export rejects the whole file.
An ID identifies a package, not a version constraint or content signature.

Use `--watch` to follow changes in the HTML file and the libraries it
imports, including nested manifests, templates, stylesheets and images.
An invalid edit leaves the last working configuration on all displays.
Fix and save the broken file. [Surface configuration changes](HtmlPanel.md#validation-and-editing)
can still require a restart.

Import up to **32** libraries directly. The [package limits](../HTMShell.Package/README.md#limits)
include **64** packages counting the desktop, dependency depth **16**
and **4,096** definitions across the graph. [Widget expansion limits](HtmlWidget.md#limits-and-editing)
apply to inline and imported widgets together.
