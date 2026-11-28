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

## State (2026-11-28, about 18:35 UTC)

Done:
- Animation Studio (`crates/editor-app/src/studio.rs`, `preview.rs`): every animation node, a simulated preview, curve presets, whole-tree presets, live trial on Hyprland (`eval` for Lua drafts, a `[[BATCH]]` of `keyword` commands for native `hyprland.conf` drafts) and revert with `reload`.
- The header "Try live" button handles native drafts too (`live_native.rs`). Settings, animations and monitors go as a keyword batch; other families are held back because keywords would add duplicates. IPC replies were checked against Hyprland 0.55.4 and 0.57.2 source: see `docs/live-mode-wire-format.md`. Hyprland can't run in the cloud container (no `/dev/dri`); don't retry.
- Theme and home page (`theme.rs`), CI `ui-review` job (`review.rs`, `scripts/ui_review.sh`).
- Simplification pass (behaviour unchanged): shared helpers `family_changed`, `live_accepted`, `studio::revert_live`, `prepend_rebuilt`/`rename_colliding`, `controls::{editor_window, confirm_discard_on_close}`, `test_support::{capture, descendants}`.
- Real-config import fixes, checked against Hyprland's own stock configs:
  - Stock 0.55.4 `example/hyprland.lua`: was 20 values, 0 animations, 0 binds; now 34 values, 23 animations, 46 binds. Lua number colors (`0xee1a1a1a`), declaration handles in locals (`local r = hl.bind(...)`), static bind loops (at most 64 iterations), and integer `%` and `..` now resolve. The two remaining diagnostics, `{ mouse = true }` binds, are correct for 0.56.2.
  - Stock 0.52 `hyprland.conf`: round-trips byte-identically. Booleans follow hyprlang's prefix rule (`yes, please :)` = true). Its old-syntax window rules and `dwindle:pseudotile` are correctly unresolved for 0.56.2.
  - These touched pinned `lua.rs` and `import.rs`; one reviewed transition (`graph-model-before-lua-number-colors.json`) covers both. If you change a pinned core file again before this lands on main, you may widen that unreleased transition; otherwise add a new one.
- `main` was fast-forwarded to e487aa9 (green). Deleting the nine merged `codex/*` branches was refused (HTTP 403 from the session's git proxy); the owner deletes them on GitHub.

Tools in this container (a new session must reinstall them): Nix single-user (`sh <(curl -L https://nixos.org/nix/install) --no-daemon` after `sudo mkdir -m 0755 /nix && sudo chown $(id -u) /nix`, then `. ~/.nix-profile/etc/profile.d/nix.sh`). Hyprland and hyprlang sources: `nix-build -E '(import (fetchTarball "https://channels.nixos.org/nixos-26.05/nixexprs.tar.xz") {}).hyprland.src' --no-out-link` (0.55.4, its `example/hyprland.lua`); `nixos-25.11` gives 0.52.2 with `example/hyprland.conf`; `nixpkgs-unstable` gives 0.57.2. GitHub downloads are blocked. A throwaway probe that imports a config and prints coverage: write a test under `crates/editor-core/tests/` that calls `legacy::Document::new` and `lua::parse`, run it with `--ignored --nocapture`, and never commit it.

Pending (owner's overnight request: get the app into the best working condition possible; functional fixes first):
1. Wait for CI on 94620f1 (or newer). When every job passes, fast-forward `main` to that commit (`git push origin <sha>:main`).
2. Drive the app end to end under Xvfb with the stock configs: import, open each editor, edit, save the workspace, reopen it, export. Consider adding the stock files as test fixtures (Hyprland is BSD-3-Clause; keep the notice) plus an import regression test. Fix what breaks.
3. Probe more real-world Lua shapes the importer may leave opaque (e.g. `if` blocks, generic `for` over tables, helper functions) and decide case by case, as with the loop unrolling.
4. Non-studio editors still use the older modal forms. That's UI work, so it comes last.
5. Live mode has never run against a real Hyprland (wire format checked from source only). The owner's first report decides whether it needs changes.
