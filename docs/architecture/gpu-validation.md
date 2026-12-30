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
