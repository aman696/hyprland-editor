# Agent handoff

Read this first when continuing work in a new Claude Code session. Keep it current: update it before every handoff.

## Working rules (from the project owner)

- Branch: `claude/friendly-dirac-wbty95`. Commit and push at every working checkpoint.
- Priority: make the app functionally complete first; UI polish comes last. The owner reviews only the UI, using the CI `ui-review` artifact (screenshots, GIFs and contact sheets).
- Order of work: (1) make features work, (2) UI polish once the owner's review is in. If the technical work is done, the owner hasn't sent a UI review yet and usage remains, simplify over-complex code. Keep behaviour identical and keep checks green. Build first, make it efficient later.
- Schedule for the night of 2026-11-28: use the current window to 100%, then the 23:51 IST window to 100%, then the morning window (around 06:05 IST) only to 50%. Use Opus 5.5 at medium effort for the morning session, without ultracode. After the morning 50% stop, start NO further sessions or scheduled wake-ups, and wait for the owner.
- Plan usage caps apply. Check five_hour utilization through this session's `rate_limit_event` entries (`list_events`) and stop at the cap the owner set for the current window.
- Hand off to a fresh session at a clean checkpoint once a session's context reaches about 50% of its window (about 500k tokens of a 1M window), or once its context has been compressed: push, update this file, start the new session on this repo and branch, point it here. The new session recreates any scheduled wake-ups, and the old session's ones are deleted.
- Verification before pushing: `cargo fmt --all --check`, `cargo clippy --locked --workspace --all-targets -- -D warnings`, `cargo test --locked --workspace`, and the GUI smoke test under Xvfb (see `.github/workflows/ci.yml`). Changing files under `crates/editor-core/src` or the pinned data requires `python3 scripts/generate_graph_model.py`.
- Local builds need `liblua5.4-dev` in addition to the README's GTK dependencies. `scripts/runtime_path_probe.py --check` records host library paths and fails outside CI; that is expected.

## State (2026-11-28, about 19:40 UTC)

Done:
- Animation Studio (`crates/editor-app/src/studio.rs`, `preview.rs`): every animation node, a simulated preview, curve presets, whole-tree presets, live trial on Hyprland (`eval` for Lua drafts, a `[[BATCH]]` of `keyword` commands for native `hyprland.conf` drafts) and revert with `reload`.
- The header "Try live" button handles native drafts too (`live_native.rs`). Settings, animations and monitors go as a keyword batch; other families are held back because keywords would add duplicates. IPC replies were checked against Hyprland 0.55.4 and 0.57.2 source: see `docs/live-mode-wire-format.md`. Hyprland can't run in the cloud container (no `/dev/dri`); don't retry.
- Theme and home page (`theme.rs`), CI `ui-review` job (`review.rs`, `scripts/ui_review.sh`).
- Simplification pass (behaviour unchanged): shared helpers `family_changed`, `live_accepted`, `studio::revert_live`, `prepend_rebuilt`/`rename_colliding`, `controls::{editor_window, confirm_discard_on_close}`, `test_support::{capture, descendants}`.
- Real-config import, checked against Hyprland's own stock configs, which are now fixtures in `crates/editor-core/tests/fixtures/stock/` (BSD-3-Clause, LICENSE beside them, noted in THIRD_PARTY_NOTICES.md):
  - `crates/editor-core/tests/stock_configs.rs` pins what each imports. Stock 0.55.4 `hyprland.lua`: 34 values, 23 animations, 46 binds, 3 rules; the two `{ mouse = true }` diagnostics are correct for 0.56.2. Stock 0.52 `hyprland.conf`: 33 values, 47 binds, 22 animations, round-trips byte for byte; its 4 unresolved lines (`togglesplit`, `dwindle:pseudotile`, two pre-0.53 window rules) are correct for 0.56.2.
  - GUI end to end (`workflow::test_stock_configs`, run alone with `HYE_STOCK_ONLY=1`): real import, edit, save .hye, reopen unchanged, edited source copy differs only on the edited line. Passes for both files.
  - Fixed: whole-line `#` comments (hyprlang drops them before `##` escapes; banner lines were reported unresolved). Import status messages now name every family with proper plurals (`workflow::counted`).
  - Lua projection (`lua.rs`): static `if`/`elseif`/`else`, `==`/`~=`/numeric ordering, `ipairs` loops over static tables, `local function` helpers whose body only binds/declares rules (expanded at static calls with their upvalues), rules allowed in loops, `tostring`. Opaque code still turns later API calls off.
  - These touched pinned `lua.rs` and `import.rs`; one reviewed transition (`graph-model-before-lua-number-colors.json`, `transition()` in `graph_migration.rs`) covers all of it. If you change a pinned core file again before this lands on main, widen that transition (update `TO` after `generate_graph_model.py`, after `cargo fmt`); otherwise add a new one.
- `main` is at e487aa9. CI for 94620f1 passed, but main was held so it moves straight to the newer commit that widened the transition again (6a9a2d1 or later).

Tools in this container (a new session must reinstall them): Nix single-user (`sh <(curl -L https://nixos.org/nix/install) --no-daemon` after `sudo mkdir -m 0755 /nix && sudo chown $(id -u) /nix`, then `. ~/.nix-profile/etc/profile.d/nix.sh`). Hyprland and hyprlang sources: `nix-build -E '(import (fetchTarball "https://channels.nixos.org/nixos-26.05/nixexprs.tar.xz") {}).hyprland.src' --no-out-link` (0.55.4, its `example/hyprland.lua`); `nixos-25.11` gives 0.52.2 with `example/hyprland.conf`; `nixpkgs-unstable` gives 0.57.2. GitHub downloads are blocked. A throwaway probe that imports a config and prints coverage: write a test under `crates/editor-core/tests/` that calls `legacy::Document::new` and `lua::parse`, run it with `--ignored --nocapture`, and never commit it.

Pending (owner's overnight request: get the app into the best working condition possible; functional fixes first):
1. Wait for CI on 6a9a2d1 (or newer). When every job passes, fast-forward `main` to that commit (`git push origin <sha>:main`).
2. More Lua shapes left opaque, by likely value: bind tables (`local binds = {{"Q", hl.dsp.exec_cmd("kitty")}}` then `for _, b in ipairs(binds) do hl.bind(mainMod .. " + " .. b[1], b[2]) end`: needs actions inside table constructors and `t[i]`/`t.x` indexing in `evaluate`), nested loops, `string.format`. Leave `require` (folder import builds a source graph), `os.getenv`, `pairs` (unordered) and assignments opaque.
3. Non-studio editors still use the older modal forms. That's UI work, so it comes last.
4. Live mode has never run against a real Hyprland (wire format checked from source only). The owner's first report decides whether it needs changes.
