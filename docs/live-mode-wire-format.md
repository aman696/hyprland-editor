# Live mode: what Hyprland replies

The cloud test machine has no GPU device, so Hyprland itself cannot run there. Its renderer, Aquamarine, needs a DRM render node even for headless outputs. Instead, these replies come from reading the IPC handlers of two Hyprland releases from nixpkgs: 0.55.4 (`src/debug/HyprCtl.cpp`) and 0.57.2 (`src/ipc/s1/S1.cpp`, `Commands.cpp`). 0.56.2 itself was not reachable. 0.55.4 is the nearest release that still has the hyprland.conf parser.

## What the editor sends

| Draft | Wire bytes | Expected reply |
|---|---|---|
| Lua | `eval <generated Lua>` | `ok`, or Lua's error text |
| hyprland.conf | `[[BATCH]]keyword k1 v1;keyword k2 v2` | one reply per command, joined by `\n\n\n`; each is `ok` or the parser's error |
| Revert | `reload` | `ok` |

## Version facts

- **0.55.x / 0.56.x**: one config parser per session. `keyword` works only with hyprland.conf; with a Lua config it replies `keyword can't work with non-legacy parsers. Use eval.`. `eval` works only with Lua; otherwise it replies `eval is only supported with the lua config manager`. The batch splitter ignores `;` inside `[...]`.
- **0.57.x**: Lua only. There is no `keyword` command, so it replies `unknown request`. Batches accept `\;` and `\\` escapes.
- Flags such as `j/` are read only from the first word, so `/` inside values is safe in both versions.

## How the editor handles it

- Each of the three mismatch replies becomes a clear error: the draft's format doesn't match the running Hyprland, so save and reload instead.
- Keyword values must not contain `;` or newlines, and their brackets must balance, so one command can't swallow the next.
- Only settings, animations and single-line monitor rules are sent as keywords. Binds, rules, gestures, devices and startup entries would add duplicates, so they wait for a save.

Still unverified: the identity check in `ReadSession::attach` against a real compositor, and the exact parser error strings for invalid values.
