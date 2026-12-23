# Running from source

HTMShell currently runs from its Cargo workspace. There is no packaged installation.

## Requirements

- Rust 1.99.0 and Cargo for the pinned validation toolchain
- A C linker and `pkg-config`
- Development files for the system `libdbus-1` library
- Development headers and libraries for `libpipewire-0.3` and `libspa-0.2`
- Clang and `libclang`, used to generate the PipeWire and SPA Rust bindings
- DejaVu Sans fonts for the reference pixel tests

These are build-time requirements, including for a CPU-only build. PipeWire is a
host build dependency even when no audio service is used at runtime.

Running native surfaces additionally requires a Wayland compositor with layer
shell, an ARGB8888 shared-memory buffer format and a seat with a pointer.
See [output eligibility](surfaces.md#outputs-and-scaling) if a display is missing.
The GPU renderer requires a compatible Vulkan or OpenGL ES driver; a
Wayland session is not needed for manifest validation or ordinary unit tests.

The locked workspace also contains pinned Git dependencies. Cargo must fetch them once before an offline build can succeed.

Keep the tracked `third-party` dependency patches when building. In particular,
`blitz-paint` preserves complete offscreen filter inputs, and `vello_encoding`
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

Manifest validation does not connect to Wayland:

```sh
cargo run -p htmshell-live --locked -- \
  manifest examples/static-panel/shell.json --validate-only
```

A valid package reports `manifest_result=valid`. This checks the package
candidate, not [required live markup](surfaces.md#required-live-markup),
compositor support or the appearance of a mapped window.

For a package directory with an `index.html`, `htm-headless` renders that
entry without a compositor. It writes JSON and PNG artifacts under the
package's `output/` directory and can overwrite an earlier run there. This is
not a preview of every surface in a manifest.

## Run an example

Run the tracked static panel on the current Wayland display:

```sh
cargo run -p htmshell-live --release --locked -- \
  manifest examples/static-panel/shell.json
```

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
