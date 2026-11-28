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

## State (2026-11-28, about 18:05 UTC)

Done:
- Animation Studio (`crates/editor-app/src/studio.rs`, `preview.rs`): every animation node, a simulated preview, curve presets, whole-tree presets, live trial on Hyprland (`eval` for Lua drafts, a `[[BATCH]]` of `keyword` commands for native `hyprland.conf` drafts) and revert with `reload`.
- Theme and home page (`theme.rs`): panes styled as tiled windows using Hyprland's stock border colours.
- CI `ui-review` job (`review.rs`, `scripts/ui_review.sh`).
- Engine review fixes: wrapped executables (Nix), legacy import robustness, 3-value gaps, a cached live session.
- Merged `codex/source-graph` (107 commits). All `codex/*` branches are contained in this branch.

- Simplification pass (behaviour unchanged, all checks green): shared helpers for dirty tracking (`family_changed`), live reply checks and Revert, retained-source rebuilds (`prepend_rebuilt`), editor windows and the discard-on-close dialog (`controls.rs`), and test helpers (`test_support::{capture, descendants}`).

Pending:
- Owner's overnight request (2026-11-28): get the app into the best working condition possible. Drive every editor under Xvfb (open, edit, save, reopen, export), check Lua and hyprland.conf round trips, and fix what breaks. Functional fixes come before more simplification.
- TOP BUG (found 18:05 UTC): Hyprland's stock `example/hyprland.lua` (0.55.4) imports with 0 binds and 0 animations. Its `decoration.shadow.color = 0xee1a1a1a` (a hex integer color) is unresolved, and that makes every later call opaque. Fix in `editor-core` (Lua color values; pinned, so it needs a reviewed transition in `graph_migration.rs`). Repro: import the stock file. Fetch it via nix: `nix-build -E '(import (fetchTarball "https://channels.nixos.org/nixos-26.05/nixexprs.tar.xz") {}).hyprland.src'` (Nix is installed single-user: `. /root/.nix-profile/etc/profile.d/nix.sh`).
- Fix in progress for the top bug (verified with the probe: values 20→34, animations 0→23). The color is a `Gradient` setting; Hyprland stringifies Lua numbers and parses them as uint32 ARGB (`ParserUtils::parseColor`, 0.55.4). Still to do: add a unit test, run `python3 scripts/generate_graph_model.py`, add a reviewed transition, run the checks, push. Patch:

```diff
diff --git a/crates/editor-core/src/lua.rs b/crates/editor-core/src/lua.rs
index f65354f..7fd6962 100644
--- a/crates/editor-core/src/lua.rs
+++ b/crates/editor-core/src/lua.rs
@@ -365,6 +365,9 @@ fn as_color(v: &Expr) -> Option<u32> {
             }
             parse_color(s).ok()
         }
+        // Hyprland stringifies a Lua number and reads it as a uint32 ARGB color,
+        // so `0xee1a1a1a` (as in the stock example config) is valid.
+        Expr::Int(n) => u32::try_from(*n).ok(),
         _ => None,
     }
 }
@@ -398,8 +401,8 @@ fn typed(setting: &Setting, expr: Expr) -> Option<Value> {
             Value::CssGap(gaps)
         }
         ("CssGap", v) => Value::CssGap([integer(&v)?; 4]),
-        ("Gradient", Expr::Text(v)) => Value::Gradient {
-            colors: vec![as_color(&Expr::Text(v))?],
+        ("Gradient", v @ (Expr::Text(_) | Expr::Int(_))) => Value::Gradient {
+            colors: vec![as_color(&v)?],
             angle: 0.,
         },
         ("Gradient", Expr::Table(v)) => {
```
- After that, binds in the stock Lua file are still lost: line 258 `local closeWindowBind = hl.bind(mainMod .. " + C", ...)` is an unresolved initializer, and everything after it stays unresolved.
- Stock 0.52 `hyprland.conf` round-trips byte-identically, but window rules project as 0, and `dwindle:pseudotile` plus `animations:enabled = yes, please :)` stay unresolved. Check these after the Lua bug.
- `main` was fast-forwarded to 5656197. Deleting the nine merged `codex/*` branches was refused (HTTP 403 from the session's git proxy); the owner deletes them on GitHub.
- The header "Try live" button now handles native drafts (`live_native.rs`): settings, animations and monitors go as a keyword batch, other families are held back. The IPC replies were checked against Hyprland 0.55.4 and 0.57.2 source: see `docs/live-mode-wire-format.md`. Hyprland can't run in the cloud container (no `/dev/dri`); don't retry.
- Non-studio editors still use the older modal forms. That is UI work, so it comes last.
- Live mode has never run against a real Hyprland (wire format checked from source only). The first report from the owner decides whether the `eval`/`keyword` wire format needs changes.
