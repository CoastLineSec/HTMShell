# Running from source

HTMShell currently runs from its Cargo workspace. There is no packaged installation.

## Requirements

For all Linux builds, install Rust 1.99.0 with Cargo, a C toolchain
(compiler and linker), `pkg-config`, and the Fontconfig development files
(`fontconfig`). Install DejaVu Sans for the reference pixel tests.

The full workspace and `htmshell-live` also need these build dependencies,
even for CPU rendering or manifest validation without a running audio service:

- D-Bus development files (`dbus-1`)
- PipeWire and SPA headers and libraries (`libpipewire-0.3` and `libspa-0.2`)
- Clang and `libclang` to generate the PipeWire and SPA Rust bindings

Check that `pkg-config` can find the libraries for a full build:

```sh
pkg-config --modversion fontconfig dbus-1 libpipewire-0.3 libspa-0.2
```

If you only need local document rendering, build the standalone headless
tool instead. It uses Fontconfig but does not build the host, D-Bus or
PipeWire bindings, or require a Wayland session:

```sh
cargo build -p htm-headless --locked
```

Running native surfaces additionally requires a Wayland compositor with layer
shell, an ARGB8888 shared-memory buffer format and a seat with a pointer.
Install the libxkbcommon runtime for [overlay keyboard navigation](surfaces.md#keyboard-navigation)
and the full workspace tests. The host loads it dynamically for opted-in
overlays. A pointer-only session does not need it.
See [output eligibility](surfaces.md#outputs-and-scaling) if a display is missing.
The GPU renderer requires a compatible Vulkan or OpenGL ES driver; a
Wayland session is not needed for manifest validation or ordinary unit tests.

The locked workspace also contains pinned Git dependencies. Cargo must fetch them once before an offline build can succeed.

Keep the tracked `third-party` dependency patches when building. In particular,
[`blitz-dom`](../../third-party/blitz-dom/PATCHES.md) preserves CSS inheritance
across component boundaries, `blitz-paint` preserves complete offscreen filter
inputs, and `vello_encoding`
contains the pinned renderer's raster-atlas correction. These are local
dependency sources, not separate applications. Patch provenance and scope are
recorded beside their sources; removing a patch is not a supported build option.

## Reproduce validation

`rust-toolchain.toml` pins the compiler used for repository acceptance. The
workspace's `rust-version` is a compatibility floor, not a record that every
older compiler was tested. The pinned validation compiler is currently 1.99.0;
select it explicitly when using distribution packages rather than rustup.

After fetching the locked dependencies once, run:

```sh
scripts/validate.sh all
```

`cpu` and `gpu` select an individual configuration. The gate rejects a compiler
mismatch, then runs formatting, all-target checks and tests, strict Clippy, and
release builds with the lockfile and offline mode. Documentation and public
example checks are part of the workspace tests. Ignored hardware tests are
not included; run the applicable ones explicitly and serially on physical
hardware. Native visual acceptance remains a separate user-observed procedure.

## Build

From the repository root:

```sh
cargo build --workspace --locked
```

## Validate a manifest

To check a shell before you start it, run:

```sh
cargo run -p htmshell-live --locked -- \
  manifest examples/static-panel/shell.json --validate-live
```

`--validate-live` checks the package and the [required live markup](surfaces.md#required-live-markup)
of both expanded documents, even if the overlay starts closed. It uses the
same checks as startup, then exits without connecting to Wayland or services,
invoking actions, rendering frames or watching files. It does not test your
compositor, display sizes, service availability or visual layout.

Success prints `manifest_result=valid`, `manifest_validation=live` and a summary
listing the two templates. On failure the command exits nonzero. For example,
if the error names `overlay.html` and `#overlay-status`, add the missing status
element to that document and check again. Use `--validate-live` by itself
after the manifest path, not with `--validate-only`, `--watch` or `--exit-after-*`.

For a package-only check and the full package graph diagnostic, use:

```sh
cargo run -p htmshell-live --locked -- \
  manifest examples/static-panel/shell.json --validate-only
```

A valid package reports `manifest_result=valid`. This checks the package
candidate, including [ordinary root file capture](packages.md#ordinary-root-files).
It does not mean every optional image exists or decodes. A missing ordinary
image is reported when requested; a missing declared component resource
rejects the package. This command does not check
[required live markup](surfaces.md#required-live-markup), compositor support
or the appearance of a mapped window.

For a package directory with an `index.html`, `htm-headless` renders that
entry without a compositor. It writes JSON and PNG artifacts under the
package's `output/` directory and can overwrite an earlier run there. This is
not a preview of every surface in a manifest.

## Watch package edits

In a Wayland session, run a development copy with:

```sh
cargo run -p htmshell-live --release --locked -- \
  manifest examples/static-panel/shell.json --watch
```

Change a label and save. Look for `installed package generation` on standard
error. If you break a required live ID, the host reports `reload rejected`
and keeps the prior shell. Restore the ID and save the file again to recover.
Do not combine `--watch` with either validation flag. Restart to change the panel
geometry or other native settings. See [development reload](packages.md#development-reload)
for the watched files, limits and state that survives an edit.

## Run an example

Run the tracked static panel on the current Wayland display:

```sh
cargo run -p htmshell-live --release --locked -- \
  manifest examples/static-panel/shell.json
```

Startup repeats the live checks on the files as they are now, then connects
to Wayland.

The process creates one panel and one initially closed overlay for every eligible output. Use the panel button to open the overlay. Exit the process to remove its surfaces and panel reservation.

To try [component device rows](../types/HTMShell.Elements/repeat.md#component-device-rows), run:

```sh
cargo run -p htmshell-live --release --locked -- \
  manifest examples/upower-device-rows/shell.json
```

Open **Details** to see the UPower availability and device rows. If UPower
is unavailable or reports no devices, the list is empty. To validate the
same manifest without opening surfaces, add `--validate-only`.

The example also uses its overlay document as the headless entry:

```sh
cargo run -p htm-headless --locked -- examples/upower-device-rows
```

To try [component channel rows](../types/HTMShell.Elements/repeat.md#component-channel-rows), run:

```sh
cargo run -p htmshell-live --release --locked -- \
  manifest examples/pipewire-channel-rows/shell.json
```

Open **Details** to see the PipeWire nodes and their readable channels. Nodes
without a readable channel layout have no channel rows. The example observes
volume and does not change it. Use `--validate-only` to check the manifest or
`cargo run -p htm-headless --locked -- examples/pipewire-channel-rows` to render
the overlay without opening live surfaces.

Headless previews do not request native service snapshots. They show the
overlay layout with the inert repeat template and no live rows.

If no Wayland display is available, startup fails with a Wayland connection error. HTMShell remains experimental and is not a complete desktop shell.

See [create the first shell](first-shell.md) for the package files.
