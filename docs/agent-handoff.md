# Agent handoff

Read this first when continuing work in a new Claude Code session. Keep it current: update it before every handoff.

## Working rules (from the project owner)

- Branch: `claude/friendly-dirac-wbty95`. Commit and push at every working checkpoint.
- Priority: make the app functionally complete first; UI polish comes last. The owner reviews only the UI, using the CI `ui-review` artifact (screenshots, GIFs and contact sheets).
- Order of work: (1) make features work, (2) UI polish once the owner's review is in. If the technical work is done, the owner hasn't sent a UI review yet and usage remains, simplify over-complex code. Keep behaviour identical and keep checks green. Build first, make it efficient later.
- Schedule: the overnight plan is over. On 2026-11-29 at about 05:30 UTC the owner was awake and said "continue working". Keep working on the Pending list; check five_hour utilization via `rate_limit_event` entries and stop at about 90% of a window. Use Opus 5.5 at medium effort, without ultracode. Don't stop to ask for permission for routine work.
- Plan usage caps apply. Check five_hour utilization through this session's `rate_limit_event` entries (`list_events`) and stop at the cap the owner set for the current window.
- Hand off to a fresh session at a clean checkpoint once a session's context reaches about 50% of its window (about 500k tokens of a 1M window), or once its context has been compressed: push, update this file, start the new session on this repo and branch, point it here. The new session recreates any scheduled wake-ups, and the old session's ones are deleted.
- Verification before pushing: `cargo fmt --all --check`, `cargo clippy --locked --workspace --all-targets -- -D warnings`, `cargo test --locked --workspace`, and the GUI smoke test under Xvfb (see `.github/workflows/ci.yml`). Changing files under `crates/editor-core/src` or the pinned data requires `python3 scripts/generate_graph_model.py`.
- Local builds need `liblua5.4-dev` in addition to the README's GTK dependencies. `scripts/runtime_path_probe.py --check` records host library paths and fails outside CI; that is expected.

## State (2026-11-29, about 06:25 UTC; window resetting ~10:20 UTC at 12%)

Done:
- Animation Studio (`crates/editor-app/src/studio.rs`, `preview.rs`): every animation node, a simulated preview, curve presets, whole-tree presets, live trial on Hyprland (`eval` for Lua drafts, a `[[BATCH]]` of `keyword` commands for native `hyprland.conf` drafts) and revert with `reload`.
- The header "Try live" button handles native drafts too (`live_native.rs`). Settings, animations and monitors go as a keyword batch; other families are held back because keywords would add duplicates. IPC replies were checked against Hyprland 0.55.4 and 0.57.2 source: see `docs/live-mode-wire-format.md`. Hyprland can't run in the cloud container (no `/dev/dri`); don't retry.
- Theme and home page (`theme.rs`), CI `ui-review` job (`review.rs`, `scripts/ui_review.sh`).
- Simplification pass (behaviour unchanged): shared helpers `family_changed`, `live_accepted`, `studio::revert_live`, `prepend_rebuilt`/`rename_colliding`, `controls::{editor_window, confirm_discard_on_close}`, `test_support::{capture, descendants}`.
- Real-config import, checked against Hyprland's own stock configs, which are now fixtures in `crates/editor-core/tests/fixtures/stock/` (BSD-3-Clause, LICENSE beside them, noted in THIRD_PARTY_NOTICES.md):
  - `crates/editor-core/tests/stock_configs.rs` pins what each imports. Stock 0.55.4 `hyprland.lua`: 34 values, 23 animations, 46 binds, 3 rules; the two `{ mouse = true }` diagnostics are correct for 0.56.2. Stock 0.52 `hyprland.conf`: 33 values, 47 binds, 22 animations, round-trips byte for byte; its 4 unresolved lines (`togglesplit`, `dwindle:pseudotile`, two pre-0.53 window rules) are correct for 0.56.2.
  - GUI end to end (`workflow::test_stock_configs`, run alone with `HYE_STOCK_ONLY=1`): real import, edit, save .hye, reopen unchanged, edited source copy differs only on the edited line. Passes for both files.
  - Fixed: whole-line `#` comments (hyprlang drops them before `##` escapes; banner lines were reported unresolved). Import status messages now name every family with proper plurals (`workflow::counted`).
  - Lua projection (`lua.rs`): static `if`/`elseif`/`else`, `==`/`~=`/numeric ordering, `ipairs` and nested loops over static tables, bind tables (dispatchers inside table constructors, `t[i]`/`t.x`), `local function` helpers whose body only binds/declares rules (expanded at static calls with their upvalues), rules allowed in loops, `tostring`, a 4096-statement expansion budget. Opaque code still turns later API calls off.
  - Lua source copies (`lua/workspace_copy.rs`): a changed family whose declarations sit in top-level loops (only that family, locals, comments) or in `local h = hl.bind(...)` handles is rewritten slot by slot; loops become their expansion in place. Exporters write bare identifier keys and omit empty bind options.
  - The stock Lua file only resolves fully for the Development Snapshot (`mouse = true`); its 0.56.2 import says so. Lua imports with `require` point to Inspect Source Modules; native files with `source =` point to Included Files.
  - GUI fixes found on stock data: the Lua binding editor opened on the last bind (`controls::shown_index`), intro text showed pre-selected (`gtk-label-select-on-focus` off app-wide), and several windows had no header bar (`controls::titled`).
  - Pinned files changed: `import.rs`, `lua.rs`, `lua/workspace_copy.rs`, `action.rs`, `binding.rs`, `lib.rs`, `rule.rs`, `workspace_rule.rs`. One reviewed transition (`graph-model-before-lua-number-colors.json`, `transition()` in `graph_migration.rs`) lists exactly these. This has landed on main, so a further pinned-core change needs a new reviewed transition (save the current model under `data/migrations/`, as the previous transitions do).
- Loop variables, helper names and helper parameters named like API globals (`hl`, `_ENV`, `_G`, `ipairs`, `tostring`) stay opaque; new reviewed transition `graph-model-before-lua-shadowing.json` (`lua.rs` and `legacy_session.rs` changed; widen it while main is still at 41dfc89). The next pinned-core change after this lands on main needs another new transition.
- CI `ui-review` now also uploads `real-configs/`: every editor captured on both stock configs (stock GUI test run in release with `HYPRLAND_EDITOR_TEST_CAPTURE`).
- `main` was fast-forwarded to 6ab2319 (green; includes the shadowing transition).
- Native session entries (`exec-once = $terminal`, `env = X,$value`) now expand preceding `$name = value` locals like binds; an include or computed keyword drops them, and ambient names (`$PATH`) stay unresolved. New reviewed transition `graph-model-before-session-variables.json` (`legacy_binding.rs`, `legacy_binding/variables.rs`, `legacy_session.rs`). Widen it while main is still at 6ab2319; once main moves past it, add a new one.

Tools in this container (a new session must reinstall them): Nix single-user (`sh <(curl -L https://nixos.org/nix/install) --no-daemon` after `sudo mkdir -m 0755 /nix && sudo chown $(id -u) /nix`, then `. ~/.nix-profile/etc/profile.d/nix.sh`). Hyprland and hyprlang sources: `nix-build -E '(import (fetchTarball "https://channels.nixos.org/nixos-26.05/nixexprs.tar.xz") {}).hyprland.src' --no-out-link` (0.55.4, its `example/hyprland.lua`); `nixos-25.11` gives 0.52.2 with `example/hyprland.conf`; `nixpkgs-unstable` gives 0.57.2. GitHub downloads are blocked. A throwaway probe that imports a config and prints coverage: write a test under `crates/editor-core/tests/` that calls `legacy::Document::new` and `lua::parse`, run it with `--ignored --nocapture`, and never commit it.

Pending (owner's overnight request: get the app into the best working condition possible; functional fixes first):
1. When the newest branch commit (after 6ab2319) is green, fast-forward `main` to it (`git push origin <sha>:main`). If only the 26.04 jobs fail at apt, that is the runner; check the next run.
2. Smaller gaps left: Lua `string.format`, a copy is refused when a loop, `if` block or helper call that declares the changed family also declares something else. Leave `require`, `os.getenv`, `pairs` (unordered) and assignments opaque.
3. Non-studio editors still use the older modal forms. That's UI work, so it comes last.
4. Live mode has never run against a real Hyprland (wire format checked from source only). The owner's first report decides whether it needs changes.
