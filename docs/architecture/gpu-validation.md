# Verify the offscreen renderer

Use these checks when you need to know which device produced a result.
They do not select a backend for your desktop. You don't need any of them
to write HTML or CSS.

Start with the [pinned build environment](../guide/running-from-source.md#reproduce-validation),
Python 3.9+ and a populated Cargo cache (`cargo fetch --locked`). From the
repository root, choose one command per run:

```sh
python3 scripts/validate-gpu.py list
python3 scripts/validate-gpu.py auto --output auto.json
python3 scripts/validate-gpu.py vulkan --output vk.json
python3 scripts/validate-gpu.py gl --output gl.json
python3 scripts/validate-gpu.py software --output software.json
python3 scripts/validate-gpu.py cpu --output reference.json
python3 scripts/validate-gpu.py fallback --output fallback.json
```

- **list** enumerates visible adapters and capability checks; it doesn't
  initialize devices, draw or prove presentation compatibility.
- **auto** runs the ignored physical suite using normal offscreen ordering.
  It checks the winner, not a filtered approximation. A software or
  unverified winner cannot pass as hardware.
- **vulkan** and **gl** restrict the WGPU instance and require physical
  execution on that backend. They run the same suite as auto.
- **software** requires a WGPU CPU adapter and exercises the component
  boundary comparison. **cpu** checks HTMShell's reference renderer.
  **fallback** models an absent adapter and verifies the complete CPU
  result. These are separate controls, not equivalent runs of the hardware
  suite. Each command uses the GPU-feature test build. CPU-only development
  still uses `scripts/validate.sh cpu`.

To require a particular adapter, copy values from **list**. IDs on the
command line are hexadecimal; the JSON report uses integers. For example,
replace these illustrative values with your own:

```sh
python3 scripts/validate-gpu.py vulkan --pci 0000:03:00.0 --vendor 8086 --device 56a0
python3 scripts/validate-gpu.py gl --vendor 8086 --name 'Exact WGPU renderer name'
python3 scripts/validate-gpu.py auto --test render::gpu::live::tests::package_graph_inline_counter_partial_backing_matches_fresh_full_render
```

`--test` takes one full ignored test name, not a substring. Unknown names and
empty selections fail. The console and JSON identify the scope: `full` for
the discovered physical suite, `filtered` with the exact `filter` for one
test, or `control` for discovery and nonphysical checks. A successful
filtered run is not a suite pass. Use a new path for each optional
`--output`; existing reports are never loaded or overwritten.
Run the tests of the reporting logic with
`python3 -B -m unittest scripts/test_validate_gpu.py`.

## Adapter identity and compatibility

The shared renderer checks RGBA8 storage, sampling, render attachment and
copy-source support. It ranks eligible devices by reported class (integrated,
discrete, virtual, CPU, other), backend (Vulkan before GL within a class),
then lowercase name, vendor and device. Selected-device limits, device
creation and Vello initialization can still fail.

Every supplied filter must match exactly. Use a full lowercase PCI address,
a vendor/device pair or the full case-sensitive name. A vendor alone, index,
partial name or inferred address isn't a device selector. Multiple matching
adapters are ambiguous even if one lacks a required capability. No filter
means a backend request, not a request for a particular board.

Physical validation checks class, vendor, renderer name, available IDs and
contradictory evidence such as a software or virtual renderer. A PCI match
identifies a bus location on this host, not a permanent serial number.
WGPU GL can expose only the current model, with a different classification
than Vulkan and no device ID or PCI address. Unknown fields remain null.
The reported class is a ranking input, not hardware identity. The matching
candidate's `evidence.basis` distinguishes `wgpu-pci` (a reported location)
from `wgpu-model` (model-level evidence only).
An exact GL model match cannot disambiguate boards hidden by the driver.
For board-specific proof use a reported PCI address or independently verify
the render node and test environment. An unavailable PCI match fails;
the runner never infers it from a driver environment setting. Listing is
specific to the current process environment. `WGPU_BACKEND` alone is not a
validation contract.

## Read the report

The script builds the locked offline unit-test binary, discovers the
ignored hardware cases and starts a serial child with a private temporary
directory. Each process gets one request. The report contains the request,
test exit code, per-test results, events and the combined verdict. Retain
the console log alongside it for assertion text and driver warnings.

For each workload, correlate `test`, `process`, renderer `id` and `generation`:

1. **Selection**: `init` records all candidates seen by this instance,
   eligibility, acceptance, identity evidence, rejection reasons, rank,
   selected adapter and initialization status. Eligibility is not proof
   of identity. A failed initialization has no usable generation.
2. **Execution**: a successful GPU texture map provides evidence for a
   frame, hybrid-resource composition, backing or texture proof. A retained
   read alone is insufficient. CPU-prepared resources composed by the GPU
   are not complete CPU fallback. A CPU result after GPU initialization
   invalidates a physical run even if an earlier frame succeeded. A renderer
   reset advances its generation; a fresh initialization gets its own ID.
   Each renderer starts at sequence zero. Its `finish` record counts all
   execution records, including any later CPU fallback. Gaps, duplicates,
   wrong process IDs, missing completions and generations with only a
   retained read fail validation. The listing has no renderer to close.
3. **Functional**: the original Rust tests, including pixel assertions,
   must pass independently. Inspect individual tests to separate a strict
   comparison failure from selection or execution failure. Do not retry
   until green or discard failed samples.

For a physical campaign require `scope: "full"` and `success: true` as well
as a zero runner exit status. The report's `exit_code` belongs to the Rust
child; the runner can fail even if the child exits successfully. It also
checks the final test summary against the requested workloads.

An invalid command, unavailable device, incomplete evidence, wrong path
or failed test returns nonzero. A configuration or build failure before
the test process starts need not produce a report. Missing or ambiguous
hardware is not a skip. An explicit request never retries on another
backend, board or CPU to obtain a passing verdict.

These diagnostics are confined to unit tests. Normal startup and device
recreation do not read the test selector. Validate [Wayland presentation](renderer.md)
separately: the first surface must also support a compatible RGBA/BGRA
format, FIFO and alpha composition. Later presenters check compatibility
against the shared device. A working offscreen GL context is not proof
of transparent native presentation. Check live backend, fallback, frame
and callback counters, not offscreen JSON, for a native session.

## Check a retained update

Choose **one** existing workload. The counter updates a label in a clipped
package graph with raster and SVG artwork. The second test removes a shape,
moves another across tile boundaries, then rejects a stale update. The
opt-in text test checks label growth, shrinkage, a clip-to-ellipsis
style change and restoration of clipping. The Axis focus test adds and
clears the offset Close outline at 100% and 125%, without live services.
The shared-image test moves just one of two placements of a single
decoded image, then restores it at both scales. These three diagnostics
are explicit and outside the ordinary automatic inventory.
Each command below runs just one workload.

```sh
counter=render::gpu::live::tests::package_graph_inline_counter_partial_backing_matches_fresh_full_render
removal=render::gpu::live::tests::persistent_backing_partial_removal_matches_fresh_full_render
python3 scripts/validate-gpu.py auto --test "$counter" --diagnostics counter-run
python3 scripts/validate-gpu.py auto --test "$removal" --diagnostics movement-run
fitting=render::gpu::live::tests::text_overflow_partial_backing_matches_fresh_full_render
python3 scripts/validate-gpu.py auto --test "$fitting" --diagnostics fitting-run
focus=render::gpu::live::tests::axis_focus_partial_backing_matches_fresh_full_render
python3 scripts/validate-gpu.py vulkan --test "$focus" --diagnostics focus-run
placement=render::gpu::live::tests::shared_image_position_partial_backing_matches_fresh_full_render
python3 scripts/validate-gpu.py vulkan --test "$placement" --diagnostics placement-run
```

Use a new directory per invocation. The parent must exist. This option
writes `report.json` itself; omit `--output`. For a specific adapter use
`vulkan` or `gl` instead of `auto` with the exact filters described above.
For example, to investigate a strict mismatch, substitute the PCI address
from your own inventory:

```sh
python3 scripts/validate-gpu.py vulkan --pci 0000:03:00.0 --test "$counter" --diagnostics vk-counter
```

Save the console assertion and entire directory, even on nonzero exit.
The ordinary test still decides the functional result. The report links
each capture to a test, process, renderer, device generation and exact
map sequence. See `events` for backend, identity and terminal counts.
Supplemental reads count toward completion but cannot prove a missing
primary draw. Captures are saved before the pixel assertions. A failure
before all captures finish, including a missing second case, is incomplete.

In each case directory (`counter/`, `removal/`, `movement/`, the text
test's `grow/`, `shrink/`, `clip/` and `restore/`, or the focus test's
`show/`, `clear/`, `show125/` and `clear125/`, or the image test's
`shift/`, `reset/`, `shift125/` and `reset125/`), `capture.json`
describes six tightly packed RGBA8 files (top-left origin; no row padding).
These are actual offscreen texture bytes, not converted desktop screenshots.

| Bytes | What to check |
|---|---|
| `I.rgba` | Initial full image. Movement inherits removal's P, already compared to its fresh full. |
| `P.rgba` | Retained image after partial rendering. Compare I:P outside damage, including hidden RGB. |
| `F.rgba` | Fresh full of the update without partial selection. Check P:F inside damage and I:F outside it. |
| `I2.rgba`, `F2.rgba` | One new full draw each of the same initial and updated recordings on independent targets, same device. |
| `R.rgba` | One additional map of the unchanged F texture before either extra draw. No replay. |

For example, inspect the copy descriptors and exact counts, then the
individual raw pixel records:

```sh
python3 -c 'import json; c=json.load(open("counter-run/report.json"))["diagnostics"]["cases"]["counter"]; print(c["capture"], c["geometry"], c["comparisons"])'
head -n 8 counter-run/counter/differences.jsonl
python3 -B -m unittest scripts/test_validate_gpu.py scripts/test_gpu_compare.py
```

### Interpret the evidence

- Physical rectangles are `[x,y,width,height]`. `dst` is the actual backing
  write; `src` is relative to the larger scratch texture, whose origin
  is in surface coordinates. Check `scratch.origin + src = dst.origin`.
  The tile core limits what may be copied. The independent scanline union
  reports gaps, extra pixels, overlaps and invalid mappings. Equal summed
  areas alone cannot establish coverage.
- `diagnostics.cases` has SHA-256 hashes, geometry and six comparisons.
  `raw` includes every changed pixel. `visible` requires nonzero alpha
  on at least one side. `outside` and `visible_outside` are subsets of
  those counts. Bounds are half-open [left, top, right, bottom].
  Each JSON line identifies the pair, coordinate, both RGBA values,
  signed deltas, damage membership and indices of intersecting copies.
- A changed I:F pixel outside damage calls for investigation even when
  I:P is unchanged. A visible difference stable in the sampled controls
  is a missing-damage **candidate**, not proof of causality. Only synthetic
  fixtures supply independently known changed regions. Likewise, an
  inside P:F mismatch with an unstable F needs both findings retained.
- A new draw differing from the same prepared scene indicates observed
  full-render variability; F:R differences instead flag readback
  instability. Neither identifies a faulty layer. One stable pair cannot
  establish universal reproducibility. Do not retry failures until green.
- `diagnostics.success` fails on incomplete evidence, execution or
  selection failures, coverage or mapping errors, out-of-damage writes,
  incorrect partial results, missing damage or a missing-damage candidate,
  and unstable readback. Full-draw variability and unresolved differences
  alone require review without assigning a partial failure. Inspect the
  actual counts even when this gate passes. Top-level success **also**
  requires the original assertion and GPU execution to pass. No historical
  pixel coordinates are special.

Each case saves six raw buffers (24 bytes per physical pixel on disk;
about 105 MiB for the counter). Analysis streams six rows at a time,
up to 8 Mi pixels per image, 8,192 per edge, 256 damage rectangles and
4,096 copies. Each detail stream is capped at 64 MiB. If exceeded, totals
and fingerprints still cover all pixels, but `truncated` is true,
`complete` is false and validation fails. A missing or malformed artifact
is not a clean comparison. Keep the directory private and budget disk
space before starting.

### Compare engine revisions

Record both source and lockfile revisions, example and font inputs,
viewport, scale, driver, adapter evidence and command line. Run the same
exact workload and sample plan into different directories for each build.
First check selection and execution, then retained correctness and the
repeat controls **within each build**. Only then compare the fresh frames
across builds. Inspect layout, text, artwork and clipping changes visually.
An intentional, documented layout or rasterization improvement can change
pixels between builds. It cannot excuse missed damage, stale content or a
failed strict same-build comparison. Preserve both original reports.
