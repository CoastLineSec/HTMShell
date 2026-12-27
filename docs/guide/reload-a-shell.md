# Edit a running shell

For standalone HTML panels and cards, try the [one-file recovery walkthrough](single-file.md#edit-and-recover),
[edit a linked stylesheet](single-file.md#link-a-local-stylesheet),
[replace a local image](single-file.md#show-a-local-image),
[edit a shared widget](widgets.md#edit-both-instances-together),
[correct a reading's format](native-readings.md#edit-a-reading),
[replace an icon across widgets](widget-images.md#change-just-the-image),
[recover from an incompatible reading](widget-readings.md#recover-from-a-wrong-assignment),
[correct a misspelled button action](widget-actions.md#customize-beacon) or
[repair an imported library](widget-libraries.md#repair-a-library-without-restarting).
The steps below cover manifest packages.

Use a copy of the example files and the [source build prerequisites](running-from-source.md).
The first command checks the package and both live templates without a
desktop. The second requires a Wayland session with layer shell. It opens
the panel on each eligible output and keeps running until you stop it.

```sh
cargo run -p htmshell-live --release --locked -- \
  manifest examples/package-graph/shell.json --validate-live
cargo run -p htmshell-live --release --locked -- \
  manifest examples/package-graph/shell.json --watch
```

If you made a copy, substitute its path in both commands. Keep the whole
directory tree together. The example uses two local libraries.

## Follow one button

1. The [surface manifest](../../examples/package-graph/shell.json) gives the
   panel a local name, `details-toggle`, for the action `overlay.toggle`.
2. The [panel](../../examples/package-graph/panel.html) passes
   `input-activate="action:details-toggle"` to `controls.action-forwarder`.
3. The [controls library](../../examples/package-graph/packages/controls/components/status-card.html)
   forwards the same action with `input-activate="input:activate"`. The
   [shared library](../../examples/package-graph/packages/controls/shared/components/badge-label.html)
   supplies the label **Details** and binds the final button.
4. The [overlay](../../examples/package-graph/overlay.html) uses the same
   button definition for **Update** and **Close**, each with its own action.
   Click **Update** once. Only this output's activation count should advance.

## Make a change, break it and recover

Leave Details open on one output. If you have another output, keep Details
closed there.

1. In the [shared button stylesheet](../../examples/package-graph/packages/controls/shared/components/action-control.css),
   change the background from `#354264` to `#ff00ff` and save. Look for
   `installed package generation` in the terminal. The Details, Update and
   Close buttons should all use the new color. Your count should stay put.
2. In the root manifest, change the panel's `thickness` from 52 to 64.
   This is a valid panel size, but a running shell cannot replace its native
   geometry. Expect `reload rejected`. The current panel and overlay should
   still work. Revert the color while the incompatible size is still saved:
   the buttons should stay magenta.
3. Restore the thickness to 52 and save. The host should accept the current
   files together. Expect the original color again and no second panel.
   Close and reopen Details. Its clock should be current and its count
   preserved. A clock can still tick when you stop editing.

Restart for a deliberate native configuration change. To troubleshoot other
edits, see [watched files and limits](packages.md#development-reload).

## Pick the smallest example for your shell

| Task | Start with | What to keep in mind |
| --- | --- | --- |
| Make a small reusable label | [Inline widget](widgets.md) or [component definition](../types/HTMShell.Component/README.md#component-definition) | Define it in one file or use schema 2 to export it. A literal label needs no provider. |
| Share a library of buttons | [Package graph](../../examples/package-graph/shell.json) | Pass the label and the action separately. Each surface authorizes its own actions. |
| Put a panel on each display | [Multi-output shell](../../examples/multi-output-shell/shell.json) | Each output owns its overlay and count. The panel settings apply to all eligible outputs. |
| Build a device dashboard | [Audio control center](../../examples/audio-control-center/shell.json) and [audio guide](audio.md) | The panel reports the default output. The dashboard uses real PipeWire controls. Use validation only if you do not want to interact with your devices. |
