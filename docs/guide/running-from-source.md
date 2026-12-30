# Running from source

Build HTMShell from its Cargo workspace. You can run it there or
[keep a local copy](#local-install-and-rollback). There is no distribution package.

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
shell and an ARGB8888 shared-memory buffer format. Interactive shells need
a seat with a pointer; a standalone HTML file without controls does not.
Even initially disabled or unavailable buttons count. An unused action
declaration or a forwarded action with no final button doesn't count.
Install the libxkbcommon runtime for [overlay keyboard navigation](surfaces.md#keyboard-navigation)
and the full workspace tests. The host loads it dynamically for opted-in
overlays. A pointer-only session does not need it.
See [output eligibility](surfaces.md#outputs-and-scaling) if a display is missing.
The GPU renderer requires a compatible Vulkan or OpenGL ES driver; a
Wayland session is not needed for manifest validation or ordinary unit tests.

The locked workspace also contains pinned Git dependencies. Cargo must fetch them once before an offline build can succeed.

Use the exact [Blitz integration revision](../architecture/blitz-integration.md)
recorded in the workspace manifest and lockfile. It preserves component CSS
inheritance, responsive rules, inline hits and complete filter inputs. Keep
the separate `libspa-sys` build patch. Vello Encoding 0.12.1 includes the
[upstream atlas fix](https://github.com/linebender/vello/pull/2090); no
local Vello Encoding patch is needed.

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
hardware. For a discoverable adapter list, per-renderer evidence and strict
[offscreen GPU validation](../architecture/gpu-validation.md), use:

```sh
python3 scripts/validate-gpu.py list
python3 scripts/validate-gpu.py auto --output /tmp/htmshell-auto.json
```

Choose a new report filename for each invocation. The script uses the
standard library and the locked offline GPU test build. CPU-only developers
can still run `scripts/validate.sh cpu` without a GPU or this script.
Native Wayland presentation remains a separate check.

## Build

From the repository root:

```sh
cargo build --workspace --locked
```

## Run a single HTML file

Check a [self-contained panel](single-file.md) from the repository root.
This command needs no running compositor:

```sh
cargo run -p htmshell-live --release --locked -- \
  examples/single-file/clock.html --validate-live
```

Look for `html_result=valid`, `surface_templates=1` and `input=passive`.
To open it in a Wayland session, run:

```sh
cargo run -p htmshell-live --release --locked -- examples/single-file/clock.html
```

Use `examples/single-file/polished-clock.html` for a design with local
time, date and UTC. For [two panels](single-file.md#add-a-bottom-panel),
substitute `examples/single-file/two-panels.html` or
`examples/single-file/meridian-duo.html`. Validation should report
`surface_templates=2`. On three eligible outputs that means six native
panels for those examples. To [choose one display](single-file.md#choose-one-display),
copy `examples/single-file/targeted-footer.html` to `desktop.html` and
change `DP-4` to your output name. Validation checks the two declarations
without looking for a connected display. Run the copy to check placement.
Pass `--watch` after the filename to [reload edits](single-file.md#edit-and-recover).
Stop with Ctrl+C. Do not add `manifest` before an HTML entry.

For an [interactive card](single-file.md#open-a-details-card), try:

```sh
cargo run -p htmshell-live --release --locked -- \
  examples/single-file/details.html --validate-live
cargo run -p htmshell-live --release --locked -- \
  examples/single-file/details.html --exit-after-actions 2
```

Validation should report `input=buttons target=details` on the panel and
`input=card keyboard=on-demand` on the overlay. In the live run, click
**Details** on one panel and **Close** in the UTC card. The shell exits
after those two actions and any required frames.

For [reusable controls](widget-actions.md), substitute
`examples/widget-actions/minimal.html`. To try a library button,
run [Beacon](../../examples/widget-actions/desktop.html) with its
`controls` and `art` directories and `theme.css` in place:

```sh
cargo run -p htmshell-live --release --locked -- \
  examples/widget-actions/desktop.html --watch
```

In Beacon click a volume reading to open the card. The reading is
informational; clicking doesn't set the volume. Stop with Ctrl+C.

To check [Cadence](audio-actions.md#try-cadence) without opening any
windows or changing device state:

```sh
cargo run -p htmshell-live --release --locked -- \
  examples/audio-actions/desktop.html --validate-live
```

Omit `--validate-live` to run it. Unlike Beacon, Cadence's speaker and
microphone buttons can **mute and unmute your actual default devices**.

You can also check [Solstice](power-actions.md#try-solstice) without
changing the system power profile. When launched without validation,
its profile buttons can request a system change and its audio buttons
can toggle mute.

```sh
cargo run -p htmshell-live --release --locked -- \
  examples/power-actions/desktop.html --validate-live
```

For the UTC card with a [separate local theme](single-file.md#link-a-local-stylesheet),
keep `theme.css` beside `details.html`. The filename on the command line
is still the HTML entry:

```sh
cargo run -p htmshell-live --release --locked -- \
  examples/modular/details.html --validate-live
cargo run -p htmshell-live --release --locked -- \
  examples/modular/details.html --watch
```

Look for `stylesheet=theme.css` during validation. Watch mode follows
edits to both files. Stop with Ctrl+C.

For [local images](single-file.md#show-a-local-image), run the minimal
panel or try Meridian Atlas with two panels and a UTC card:

```sh
cargo run -p htmshell-live --release --locked -- \
  examples/images/image.html --validate-live
cargo run -p htmshell-live --release --locked -- \
  examples/images/meridian.html --watch
```

The first command should list `image=assets/mark.png`. The second also
uses a compass SVG and a linked theme. Keep the `assets` directory next
to the HTML when copying these examples.

To [reuse widgets](widgets.md), validate Twins or open Meridian Relay:

```sh
cargo run -p htmshell-live --release --locked -- \
  examples/widgets/twins.html --validate-live
cargo run -p htmshell-live --release --locked -- \
  examples/widgets/meridian.html --watch
```

Twins is self-contained. Meridian Relay needs the adjacent `theme.css`
and `assets` folder. Click **Details** to compare the projected clocks.

To [import a local library](widget-libraries.md), try Night Ferry:

```sh
cargo run -p htmshell-live --release --locked -- \
  examples/widget-library/desktop.html --validate-live
cargo run -p htmshell-live --release --locked -- \
  examples/widget-library/desktop.html --watch
```

Look for `library=ui package=org.example.harbor` in the first command's
output. The second also watches the nested library in `harbor/beacons`.

To [pass images to widgets](widget-images.md), validate the one-icon
example or run Orbit:

```sh
cargo run -p htmshell-live --release --locked -- \
  examples/widget-images/minimal.html --validate-live
cargo run -p htmshell-live --release --locked -- \
  examples/widget-images/desktop.html --watch
```

Open **Details**. The local clock has a blue ring and UTC has a gold star.
Replace `assets/orb.png` in a copy to change the rings without editing the library.

For [native readings without a manifest](native-readings.md), validate a
battery indicator or run Tide:

```sh
cargo run -p htmshell-live --release --locked -- \
  examples/native-readings/battery.html --validate-live
cargo run -p htmshell-live --release --locked -- \
  examples/native-readings/desktop.html --watch
```

Try `audio.html` or `profile.html` in that folder for one service at a time.
Missing hardware or services don't prevent the panel from opening.

To [pass live readings to widgets](widget-readings.md), validate the
single file and library versions. Then launch Loft and open **Details**:

```sh
cargo run -p htmshell-live --release --locked -- \
  examples/widget-readings/minimal.html --validate-live
cargo run -p htmshell-live --release --locked -- \
  examples/widget-readings/imported.html --validate-live
cargo run -p htmshell-live --release --locked -- \
  examples/widget-readings/desktop.html --watch
```

For a short check, standalone HTML also supports
[automatic exit](#automatic-exit-checks) after initial frames, output
events, scale changes or Clock updates. The action option requires
controls and the battery option requires a manifest shell. An exit
threshold is not a timeout: for example,
a panel with no clock cannot reach an expected Clock update. If no panel
matches a connected output, an initial-frame check waits for a match.

## Local install and rollback

Start at the root of a fresh checkout with the pinned compiler and the
requirements above. Fetch the locked dependencies once, then build the CPU
release and test it without opening windows:

```sh
cargo fetch --locked
cargo build -p htmshell-live --release --locked --offline --target-dir target
scripts/smoke-local-install.sh target/release/htmshell-live
```

The [smoke test](../../scripts/smoke-local-install.sh) needs Bash, GNU
coreutils, awk, grep and a temporary directory that permits execution.
It installs a disposable copy, assembles the [first tutorial](first-shell.md)
from its snippets and PNG, and checks it from an empty working directory.
It then validates the [package graph](../../examples/package-graph/shell.json),
checks that an update missing the nested library manifest fails with
`DependencyMissing`, and validates the previous copy again. Look for
`local install and rollback passed`. The test removes its own temporary tree.

To keep a copy, run this from the same checkout. Each run creates a new
directory under your home directory, leaving earlier copies untouched:

```sh
(
  set -eu
  release="$(mktemp -d -- "$HOME/htmshell.XXXXXXXX")"
  printf 'Release directory: %s\n' "$release"
  install -Dm755 target/release/htmshell-live "$release/bin/htmshell-live"
  cp -R examples/package-graph "$release/shell"
  cd /
  "$release/bin/htmshell-live" manifest "$release/shell/shell.json" --validate-live
)
```

Expect `manifest_validation=live`, `package_count=3` and `surface_templates=2`.
Copy the whole shell directory, including HTML, CSS, assets and both
[local libraries](packages.md#local-resolution). Do not symlink the package
root or its dependencies. The paths inside the package stay relative.
Running the copy needs the host's runtime libraries, but not Cargo or the
checkout. Moving it to another machine requires a compatible Linux system.

Save the printed path for each working release. To check one again from
any directory, set `release` to that absolute path and run:

```sh
"$release/bin/htmshell-live" manifest "$release/shell/shell.json" --validate-live
```

If a new copy fails, leave the old one in use. To roll back after a switch,
stop the new process and select the previous directory for **both** the
executable and the shell. Repeat the check above. Only remove
`--validate-live` to [launch native surfaces](#run-an-example) in a Wayland
session. This is a manual restart, not an automatic update or live reload.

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

### Automatic exit checks

For a short interaction test, append `--exit-after-actions 2` to the manifest
command above. Click **Overlay**, then **Close**. The host counts actions
across all outputs and exits once the requested count is reached and pending
frames have finished. If closing the overlay needs no repaint, you don't
need another click or clock tick.

For a startup check without input, use `--exit-after-initial-frames`. This
waits for the first callback on each requested surface, not for later service
updates. `--exit-after-output-events N` also requires at least one active
output and counts output additions and removals, including initial additions.
Neither option waits for subsequent repaints to finish.

To check an update and its presentation, use one of these options with a
positive integer:

| Manifest option | What counts toward the limit |
| --- | --- |
| `--exit-after-scale-changes` | Preferred scale changes across current surfaces, including the first scale received for each |
| `--exit-after-clock-updates` | Changed Clock values, not elapsed seconds or timer wakeups |
| `--exit-after-battery-updates` | Changed power snapshots, not individual device rows |

Like the action check, these three checks wait for requested surfaces to map
and pending repaints and callbacks to finish. Initial values can count.

With any manifest `--exit-after-*` option, a terminal presentation error
stops the check with a nonzero exit status. The error identifies the surface
instance and the cause, even if the surface previously displayed a frame.
Without an exit option, the host reports the stopped surface and continues
serving the others. These checks are not timeouts: a missing source or an
event the compositor never sends can still leave a check waiting.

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

## Directory examples without a manifest

Use the directory itself for these examples. The first two render headlessly
and write artifacts to the example's `output/` directory:

```sh
cargo run -p htm-headless --locked -- examples/basic-shell
cargo run -p htm-headless --locked -- examples/color-filters
```

The other two use a Wayland session. These short checks exit after one frame
or one automatic open and close cycle, respectively:

```sh
cargo run -p htmshell-live --release --locked -- \
  examples/live-overlay --exit-after-frames 1
cargo run -p htmshell-live --release --locked -- \
  two-surface examples/two-surface-shell --automatic-overlay-cycles 1 --exit-after-automatic-cycles
```

These checks exercise presentation, not pointer or keyboard interaction.
