# HTMShell contributor instructions

These instructions apply to this repository. They consolidate the project's
existing contracts; they do not authorize additional features or recover any
unavailable historical instruction file.

## Scope and contracts

- Read the relevant public guide and type reference before changing behavior.
  Start at `docs/README.md`; renderer contracts are in
  `docs/architecture/renderer.md`.
- Preserve renderer-neutral identities, explicit component ownership, bounded
  local resources, strict surface authorization, and atomic publication with
  last-known-good retention. Components must not discover service registries.
- Do not infer support from CSS parsing alone. Check computed style, layout,
  CPU and Vello painting, retained invalidation, damage, and hit testing.
- Do not broaden an audit or correction into an unrequested feature.
  Action-reference inputs, component CSS images, component-local state,
  dynamic binding, hot reload, animation, and physics remain separate work.

## Working tree and evidence

- Preserve unrelated or pre-existing changes. Do not reset, revert, stash,
  discard, amend, stage, commit, or push unless the user authorizes that action.
- Keep private research, plans, logs, and fixtures under ignored `.internal/`.
  Never stage them. Public documentation must not depend on private files.
- Commit each completed feature or cohesive correction once, including its
  tests and documentation. Do not split it into micro-commits. Record the
  focused regression and its result; do not claim an unrun check passed.
- Keep the controlled Blitz pin and local dependency patches unless a
  dependency change is explicitly within scope. The local `vello_encoding`
  patch is not a second renderer executable.

## Validation and native acceptance

- Run formatting, focused regressions, and the applicable locked CPU/GPU
  checks. Use `rust-toolchain.toml` and the source-running guide for toolchain
  requirements. Hardware tests require explicit, serial execution.
- Do not launch native surfaces or invoke real service actions as a side
  effect of an ordinary unit-test run. Explain any proposed live procedure.
- Visible native behavior requires direct user verification; logs, counters,
  CPU screenshots, and offscreen GPU tests are supporting evidence only.
- Closed retained overlays may retain provider demand and DOM updates, but
  must produce no presentation, frame callback, CPU/GPU rendering, or SHM frame.
- Do not mark the original Details-open/Clock/raster disappearance accepted
  until the corresponding long-lived native case is directly verified.

Keep public prose accurate, concise, and free of U+2013/U+2014 characters.
