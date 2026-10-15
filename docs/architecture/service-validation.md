# Service contract validation

Service checks run from tracked source, tests, examples, and type references in
every checkout. Missing required documentation is an error, not a skipped check.
The executable public inventory covers Clock formats and attributes, UPower and
Power Profiles scalar keys and finite enum tokens, and PipeWire scalar, item,
channel, link, and peak binding keys. Provider unit tests exercise lifecycle and
update semantics without making real service changes.

Run the documentation inventory with:

```sh
cargo test -p htm-shell-host --test documentation --locked --offline
```

The documentation inventory is not a proof of external API parity. Historical
comparisons with other shells are design evidence, not executable acceptance
gates. A passing name inventory also does not prove native rendering, device
reconnection, or visual behavior. Those require the relevant provider, retained
renderer, hardware, and direct live-observation checks.

See the [type reference](../types/README.md) for the public service contracts.
