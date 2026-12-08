# Hyprland Editor

A separately built [Lua 5.5 source-analysis component](docs/lua55-source-worker.md) is available for development verification. The GUI continues to use its explicit legacy profile; complete Lua 5.5 selection and source support remain in progress.

[Preview preparation](docs/preview-preparation.md) runs fresh sample staging in a restricted cancellable worker, with explicit layouts/mappings and a searchable fidelity review. [Review setting values](docs/preview-setting-layers.md) optionally compares pending values with reconstructed scalar source arguments and pinned default metadata; explicit choices affect only the sample. Preparation changes no configuration and starts no compositor. Full source/default resolution, assets and actual rendering/capture/input remain required.

A native GTK4/libadwaita workspace for making Hyprland configuration graphical, with a versioned catalogue and a safety-first editing core. The long-term goal is complete configuration coverage, including rules, monitors, bindings, animations, devices and isolated preview.

**Status: experimental 0.12 editor. This is the first working slice, not a complete Hyprland configuration manager.** Its live inspector is read-only. The only change it makes to a running compositor is the explicit, opt-in live trial (`eval` of generated Lua, reverted with `reload`); your config file is only written when you choose **Replace My Config…** in a source-copy review, which first checks the file is unchanged since import, makes a timestamped backup beside it and offers Undo.

![Native draft workspace](docs/screenshots/draft-workspace.png)

![Monitor draft editor](docs/screenshots/monitor-drafts.png)

The monitor editor includes an on-demand **Detected Outputs** picker for connector names and reported resolution/refresh modes. Refresh leaves the draft unchanged; explicit match and mode actions use the normal draft/undo path. See [monitor discovery](docs/monitor-discovery.md) for its read-only transport and current limits.

**Detected Devices** similarly fills device name/category controls from a read-only snapshot, with a separate draft match action. Pads/tools and switch observations cannot silently become unrelated override targets. See [device discovery](docs/device-discovery.md).

![Device draft editor](docs/screenshots/device-drafts.png)


![Home](docs/screenshots/home-dashboard.png)

![Animation Studio](docs/screenshots/animation-studio.png)

## Animation Studio

- All public animation nodes (windows, workspaces, special workspace, layers, every fade, borders/angles, zoom, monitor hot-plug) in one list, grouped. Each row shows its effective duration, curve and style, and which parent it inherits from.
- A built-in **simulated preview** plays each node on a mock desktop: windows opening/closing (`slide`, `popin N%`, `gnomed`), tiled windows swapping, workspace switches (`slide`, `slidevert`, `fade`, `slidefade N%`), the special workspace, bars sliding in, focus/border/dim transitions, rotating gradient borders, popups, DPMS and zoom. Includes pause, replay and ¼× slow motion, plus a live curve plot with a playhead.
- Pick curves from your own definitions or from presets (easeOutQuint, overshot, easeOutBack, snappy, springs…). Pick a preset and its `hl.curve` declaration is added for you.
- **Presets** (Smooth, Snappy, Bouncy, Slide, Off) give you a whole-tree starting point.
- **Live on Hyprland**: when this is on, every change is sent to your running compositor via `eval`, debounced. The ↶ button runs `reload` to restore your on-disk config. Generated Lua is shown under *Generated Lua*.
- The preview approximates Hyprland's renderer. Use Live mode for the real thing.

The main window also has a **Try live** button (▶ gear icon) that sends the whole draft to Hyprland, with a Revert action in the toast.

## Available now

- Edit recognized literal legacy shortcuts, native submap switches and unbind operations in declaration order. Use chord controls, behavior/device options, a 71-dispatcher picker, undo and combined source review. Preceding local definitions such as `$mainMod` now populate these controls, while unchanged fields retain their references. Older literal-only projects offer an explicit reviewed upgrade. Includes, ambient values, definition editing and complete action argument builders remain unfinished. See [legacy shortcut editing](docs/legacy-binding-editor.md) and [local variables](docs/legacy-binding-variables.md).

- Stage environment variables, startup/reload/shutdown commands and permission rules through ordered graphical forms, with undo, project persistence, source comparison and export. Literal application-match builders avoid writing regular expressions. No command or permission change is executed while editing. See [environment and startup editing](docs/session-editor.md) for supported shapes and remaining workflow gaps.
- Combine all nine graphical draft groups with captured multi-file source edits. Review explicit keep, append or replace choices, inspect each complete file, and save the reviewed tree into a new private folder. See [combined project copies](docs/combined-project-copy.md); verified path/asset relocation remains unfinished.
- Browse by category and search readable names or original setting keys for every audited scalar: 353 for **0.56.2**, 402 for **audited-main**, an exact development commit. Switch snapshots without losing their separate in-memory drafts.
- Adaptive sidebar navigation, focused value cards, expandable technical details, a main menu and keyboard shortcuts. The layout follows the [GNOME HIG](https://developer.gnome.org/hig/principles.html); see the [UI design rules](docs/ui-design.md).
- Graphical switches, number controls, text fields, color pickers, gradient stops, coordinates, four-sided gaps and font weights.
- Stage validated overrides, remove them, undo field and source revisions within a rolling 1,000-operation / estimated 8 MiB retained-data budget, and review generated Lua before saving a separate `.lua` file or copying it. See [GUI Lua export](docs/lua-export.md). Unsaved drafts require explicit confirmation before closure or replacement.
- Add, duplicate, edit and remove captured device, binding/submap, workspace/window/layer rule, animation/curve and gesture declarations through their graphical forms, compare the source patch, keep it in the project and undo. Files → Add a Declaration offers new templates; supported static submaps can be edited as a group. Complex submaps have a focused Name / Reset editor that preserves callbacks and module loads. Captured computed values can populate the form; edited arguments become explicit values. See [source declaration editing](docs/source-declaration-editing.md) for the workflow and remaining limits.
- Import legacy `.conf` scalar settings, environment variables, startup commands, permission rules, classic monitor declarations, literal `monitorv2` blocks and supported bindings/submap switches/unbinds. Edit them graphically, save/reopen and review a combined separate source copy while preserving comments, raw launch modes, partial monitor operations and unsupported lines. HDR/luminance block controls retain field comments. Includes, general/external variable expansion, more complex block syntax and other structured legacy families remain unfinished. See [legacy source workflow](docs/legacy-source-editor.md).
- Edit ordered workspace drafts with all 15 audited Lua fields, or import existing `.conf` workspace rules through the 14 native fields. Add/rename/remove typed layout options, use common orientation/direction choices, preserve comments and review combined source copies. Save/reopen and undo retain original-free edits and intentional empty targets. Commands are never run; complete dynamic, effective and live behavior remains open. See [workspace editing](docs/workspace-editor.md).
- Build binding/submap drafts with graphical chord choices and focused recording, all audited flags, ordered action forms for 51/52 public dispatcher constructors, automatic transitions, escape bindings and literal rename/subtree duplication. Save/reopen, reorder and undo without executing actions. Full selector/workflow builders and live behavior remain open; see [binding scope](docs/binding-editor.md).
- Edit device drafts for 47 fields (43 original plus four source-discovered tablet-tool fields) and the device name. Use linked layout/variant lists and grouped keyboard options from installed XKB metadata, numeric acceleration/scroll-point builders, touchpad choices, tablet coordinates, eraser/button choices, pressure defaults/ranges, transforms and keymap path selection. Save/reopen, unset, reorder, duplicate and undo. Categories are author hints, not detected capabilities; hardware is never changed. See [device scope and limitations](docs/device-editor.md).
- Edit ordered monitor drafts with all 22 audited monitor fields and fallback/name/description output matching. Use graphical resolution/refresh/modeline builders, automatic placement or signed coordinates, scale, rotation, mirroring, color/HDR/VRR controls, reserved space and ICC path selection. Add, duplicate, reorder, remove and undo; save/reopen rules in private `.hye` workspaces. A layout diagram supports dragging outputs with explicit dimensions, scale and position; it is **not a compositor preview**. See [monitor scope and limitations](docs/monitor-editor.md).
- Import a conservative static projection of Lua `hl.config`, `hl.monitor`, `hl.device`, `hl.bind`, `hl.define_submap`, `hl.workspace_rule`, `hl.window_rule` and `hl.layer_rule`, `hl.curve`, `hl.animation` and `hl.gesture` declarations and restricted pure local expressions. A separate parser process has CPU/memory/time limits and denies filesystem, networking and process-creation syscalls after startup. No Lua is executed. Per-line import diagnostics explain the unresolved parts.
- Prepare a copy of imported Lua with only changed, existing literal expressions replaced. Source hashes, spans, reparsing and semantic comparison guard the copy; comments and unaffected bytes remain intact. Adding/removing fields and editing derived expressions remain unsupported. The copy is saved as a new file, or, with **Replace My Config…**, written over the imported file: only while it still matches the imported bytes, after a `<name>.<YYYY-MM-DD-HHMM>.bak` backup that is never overwritten, atomically (temporary file, fsync, rename; the file mode is kept) and with Undo. A symlinked config has its recorded target replaced, and the dialog says so; a link that now points elsewhere is refused. Hyprland reloads changed config files; run `hyprctl reload` if it does not.
- **Overrides mode** for configs built by code (such as Caelestia's, which run file I/O and `require` a dozen modules): **Use Overrides File…** keeps your edits in `hyprland-editor.lua`, loaded last by one `require("hyprland-editor")` line added to your `hyprland.lua` after a backup. Current values are read from the running Hyprland, including builds the editor was not checked against (matched by setting name).
- **Your Shortcuts…** lists the binds your running Hyprland has (read-only `j/binds`). **Disable** writes `hl.unbind("<keys>")` to the overrides; **Replace…** disables the old keys and binds new ones to an action you choose (Hyprland reports only a Lua bind's dispatcher name, never its command or function body, so the old action cannot be copied). Hyprland matches unbind keys ignoring case and spaces but not modifier order; a disabled shortcut that is still active after applying can have its keys edited to match how your config writes them.
- Read a manually refreshed scalar snapshot from the compositor selected by your session environment. Runtime directories, held process lifetime, executable fingerprint, held socket-node identity and peer credentials are checked. Only `j/version` and `j/descriptions` can be sent. Exact audited commits receive typed observations; unsupported formats stay raw or unknown.
- Save private `.hye` workspaces in `$XDG_STATE_HOME/hyprland-editor` (normally `~/.local/state/hyprland-editor`), including scalar, monitor, device, binding, workspace, window/layer rule, animation and gesture drafts, exact upstream/catalogue identity and an imported Lua source snapshot. Reopening reparses snapshot bytes in the restricted worker; it never reopens recorded original paths or trusts saved parser spans. Value-only JSON drafts remain importable. Retain an analyzed graph of up to 32 Lua load views, with exact source bytes and resolution inputs; reopening rebuilds its model without opening original paths or restoring folder access. See [graph workspace scope](docs/source-graph-workspace.md). Forty exact older graph models can be rebuilt with [explicit review](docs/graph-model-migration.md), preserving the old file and saving a new private copy.
- Select Lua/legacy source files through bounded symlink-chain resolution; record resolved targets and link identities without executing config includes. Saved snapshots retain this evidence without accessing recorded paths.
- Inspect possible module/file-loader calls, then open **Review Dependency Files** to allow folders and capture selected files for temporary review. Forget access, inspect immutable source snapshots and remove captures without changing the draft or desktop. Captured graphs can be retained and reopened privately; complete dependency evaluation, source editing and graph reconciliation remain unfinished. See [capture scope and limits](docs/dependency-capture.md).
- With a retained source graph, capture an incoming configuration under temporary folder approval and review file matches, archive/discard choices, changed context and text conflicts. Resolve observed private imports through fresh folder capture, explicit preserved/archive reuse or an acknowledged missing-input assumption. Verify the proposal before returning to final review; keeping, saving/reopening and undo preserve the root and graph together. General ownership/export and full workflow acceptance remain unfinished. See [external merge review](docs/source-text-merge.md#graphical-review) and [private import resolution](docs/private-import-resolution.md).
- Verify an explicitly selected original source or identical relocated copy. The editor checks descriptor-derived device/inode/owner/mode/timestamps, link-chain identity and SHA-256; changed content is rejected. Recorded ownership is provenance, not permission to overwrite a file. Source identity changes require saving, and late saves cannot mark newer edits as saved.
- Compare an explicitly selected changed Lua file against the imported snapshot and your draft. Independent scalar declaration changes merge; conflicting edits/deletions require a choice. Incomplete projections require explicit acknowledgement and never infer a missing value as unset. Review both source texts, accept the captured revision into memory, and undo its source identity and changed values together. No original file is written.
- Inspect the 1,453 source-audited feature contracts and the engineering blueprint.

- Edit window/layer rule declarations with all 57/60 audited window effects, ten layer effects, consumed conditions, exact-text/regex sample matching, geometry inputs, named accumulation findings and explicit ordering. Save/reopen drafts, duplicate, remove, reorder and undo. Opacity, fullscreen, grouping, event/mode and border-pair controls are available. Complete geometry/selector/style builders and runtime conformance remain in progress; see [structured rule controls](docs/rule-semantic-controls.md). See [rule scope](docs/rule-editor.md).

- Import literal `.conf` Bézier/animation rules and edit them alongside ordered Lua branch, Bézier and spring drafts. Native controls retain their own ranges, disabled arguments and ordered curve registry. Use inherited draft values, versioned spring spelling, curve references, style presets, adaptive control-point diagrams and source-derived timing. Save/reopen, duplicate, reorder, remove and undo. The curve diagram is not a compositor preview. See [animation scope](docs/animation-editor.md).

- Import literal native `.conf` gestures and edit matching, motion, built-in actions or inert dispatcher text. Use common mode/argument choices, exact native clamp/unset identities, responsive management, undo and combined source review. Separate Lua callback phases remain available; no input is injected or command run. See [gesture editing](docs/gesture-editor.md).

The development worker also has an [ordered immutable-module evaluator](docs/ordered-module-evaluation.md), tested against independent Lua/source observations. It is connected to captured files in **Source analysis**, including a [graphical typed source comparison](docs/source-change-gui.md). Choose a settings declaration, change a typed value and compare its selected expression or a traceable original literal. The comparison identifies the source file and additional modeled effects. Keep it in the private draft, save/reopen its piece-based source revisions and undo within the current session. Original captures stay intact. From the source **Files** tab, **Review / Export This File** saves a full edited module as a separate Lua copy. **Review Value Overrides** compares the separate layers and lets you explicitly keep them separate, use the source or write a supported typed override into its last modeled declaration. Review the proposal before keeping it; one undo restores both layers. See [source/override review](docs/source-override-review.md). Override-only export remains blocked while source revisions exist because full source export is unfinished. See [private source revisions](docs/private-source-revisions.md). The source model now covers all nine scalar parser families, including colors, gradients, vectors, signed gaps and font weights, with exact numeric transport and versioned constraints. See [complex value codecs](docs/complex-value-codecs.md). Its `hl.config` records are argument observations, not verified effective settings.

Choose **Save Project As…** in the menu (**Ctrl+Shift+S**) to save the selected version’s full editor workspace to a named `.hye` file. **Save Draft** keeps its automatic-backup behavior. Captured files, private source revisions and all structured drafts stay together; this is separate from exporting a replacement compositor configuration. See [project files](docs/project-files.md).

For a single imported Lua file, **Review Source Copy** now combines scalar and all seven structured editor drafts, including scalar field insertion/removal. The worker preserves comments and checks every draft family after rebuilding the copy. Unresolved or overlapping source is refused with its project data retained. See [combined source copy](docs/combined-source-copy.md).

Import literal native `.conf` device blocks and edit all 47 registered fields using guided controls or exact native values. Valid pending edits survive selection changes; invalid input remains visible. Combined native source review now includes eight groups. Native drafts stay separate from Lua semantics; hardware activation remains unavailable. See [device editing](docs/device-editor.md#native-device-blocks).

Literal native window/layer rules now populate the rule editor. Native values, inline effect order and repeated effects remain separate from Lua semantics; named blocks retain their integer enable behavior. Combined native source review now covers nine configuration groups. See [native rule editing](docs/rule-editor.md#native-configuration-rules).

Edit ordered native shared definitions through **Edit Shared Variables…**, with color, number, modifier and switch helpers. Review dependent shortcut changes alongside other staged native edits, then keep a private source revision with atomic undo. Projects retain the original capture and edited source separately, and reopen without the original file. See [shared variables](docs/legacy-variable-editor.md).

Use **Edit Included Files…** to change the paths and order of top-level `source` directives in a native configuration. Review and keep the result as a private revision with undo, save, reopen and separate source export. Open **Linked File Snapshots…** to select files named by literal includes, inspect nested references, and edit a selected file using the same graphical controls. Save the revisions in the project or export a separate copy of a selected file. [Native source editor guide](docs/legacy-source-editor.md)

Use **Review Entire Configuration Folder…** in **Linked File Snapshots…** to export a native root and its reachable captured files. Review every proposed file before saving to a new folder. Supported literal includes are rewritten to point to their copies in load order. [Native folder export](docs/legacy-source-editor.md#export-the-configuration-folder)

Use **Trace This Setting…** in the native settings panel to see the last captured assignment and the files and lines that set it earlier. The trace follows includes at the point they occur and marks incomplete source evidence. Open a linked assignment directly in its editor. [Native setting trace](docs/legacy-source-editor.md#trace-a-setting-across-files)

The native trace expands supported shared variables and simple arithmetic across captured files. It shows the original expression, the resolved value and the definitions it used. **Linked File Snapshots…** can also suggest paths built from source-defined variables. [Shared variables across files](docs/legacy-source-editor.md#resolve-shared-variables-across-files)

## Not available yet

Complete Lua interpretation/include graphs, general multi-file source-field insertion/deletion, complete editable multi-file source graphs and reconciliation, event-based live refresh, multi-instance selection, complete rule semantics/builders, complete animation and gesture semantics/builders and other structured editors, complete workspace/layout/workflow codecs, complete binding selectors/workflows and live behavior, complete device/monitor source editing and hardware inspection, plugins, live apply, display recovery, sandboxed compositor preview, distribution packages and release certification. Unknown defaults stay visibly unresolved. Bounds are literal source metadata, not a guarantee that combinations are valid on your system. Hardware behavior has not been tested.

Saved workspaces contain the full imported Lua source and path/ownership evidence; keep them private when sharing reproductions. Saving a draft never targets `hyprland.conf` or `hyprland.lua`. The application has no config publication API. If your own configuration explicitly watches the app's independent state directory, choose a separate state root before running it. Draft export contains only overrides and must not replace your full configuration. Source-copy export contains preserved imported text, including opaque statements, and needs separate review before any manual integration.

## Build and run

Linux (pidfd support for inspection, close_range/seccomp support for workers), Rust 1.90, GTK >= 4.12 libadwaita >= 1.5 libxkbcommon, RE2 and a C++17 compiler are required. Importing or comparing an explicitly selected Lua/legacy file additionally requires enabled Landlock ABI 3 or newer; unavailable isolation produces an error. Draft editing and reopening private saved workspaces remain available. No web server, browser runtime, background daemon or root access is required.

On Ubuntu 24.04:

```sh
sudo apt install build-essential pkg-config libgtk-4-dev libadwaita-1-dev libxkbcommon-dev libre2-dev liblua5.4-dev
```

On Arch Linux:

```sh
sudo pacman -S --needed rust pkgconf gtk4 libadwaita libxkbcommon re2 lua54 gcc
```

From the repository, using a working Rust toolchain:

```sh
cargo build --locked --release
./target/release/hyprland-editor
```

The repository pins Rust through `rust-toolchain.toml` for rustup users. Existing system Rust installations must meet the stated compiler requirement. GTK development packages are needed at build time; GTK and libadwaita runtime libraries are needed to run the resulting binary. It can open as a draft workspace on any graphical Linux desktop; Hyprland itself is not required for this slice.

The app draws its icons from your icon theme. A minimal Hyprland install may have none, and then icons show as empty boxes: install `adwaita-icon-theme` (Ubuntu and Arch name it the same; on NixOS add `pkgs.adwaita-icon-theme` to `environment.systemPackages`).

The development branch links Lua 5.4 for compilation-only validation in the restricted worker, with 64-bit integers and IEEE double precision. It never invokes the compiled source. Install the [Lua 5.4 package](https://archlinux.org/packages/extra/x86_64/lua54/) alongside newer Lua versions; the build explicitly probes `lua5.4`.

Both audited Hyprland source snapshots request C++26 and search Lua 5.5 aliases followed by generic alternatives. That search does not enforce a combined Lua version range. The application’s Lua 5.4 model is not verified compatible with the selected compositor. Source analysis displays this limitation; [the compatibility plan and workspace reference matrix](docs/native-runtime-compatibility.md) describe the separate profiles and required worker integration.

An [optional separate Lua 5.5 compiler worker](docs/lua55-compiler-worker.md) now builds and passes isolated process tests against official 5.5.0/5.5.1 libraries. It provides compile-only and primitive C-API operations without GTK or Lua 5.4. The menu’s [Check Optional Compiler](docs/compiler-worker-launcher.md) action checks a root-packaged self-contained image through a sealed executable and bounded parent protocol. Source-profile selection and Lua 5.5 ordered evaluation remain unfinished; saved graphs still reconstruct with Lua 5.4.

The [numeric compiler observation](docs/lua-numeric-codegen.md) distinguishes the linked compiler’s zero-subtraction optimization, including reviewed backports. A fixed compile/dump probe never runs Lua; unknown modes leave affected expressions unresolved. Source comparisons and private save/reopen/undo retain zero sign bits. Older saved graphs require explicit review before the compiler observation is renewed.

The [native release guard](docs/native-release-admission.md) refuses mismatched header/library releases before creating states. This does not certify all ABI/build combinations or select a Lua 5.5 source model.

The development worker reports its compiler/library profile; the reference matrix checks Lua 5.4.6–5.4.9. See [ordered evaluation and limits](docs/ordered-module-evaluation.md). For explicitly selected private fixtures, `hyprland-editor --probe-source-folder FOLDER CANDIDATE` reports bounded metadata without reading source bytes; [the capture contract](docs/dependency-capture.md) explains the distinct missing/blocked outcomes. This diagnostic does not import or verify an effective dependency graph.

A saved workspace can be checked without opening the GUI:

```sh
./target/release/hyprland-editor --check-workspace /absolute/path/to/workspace.hye
```

A changed Lua source can also be compared without a GUI:

```sh
./target/release/hyprland-editor --check-source-comparison /absolute/path/workspace.hye /explicitly/selected/config.lua
```

This reports required choices and projection limits; it does not accept the revision or write either input. The results describe draft/static-source checks and explicitly report that runtime behavior is unverified. Schema mismatches require migration; this command does not update the file.

## Development

```sh
cargo fmt --all --check
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
python3 scripts/check_catalogue.py
python3 scripts/generate_actions.py --check
python3 scripts/workspace_source_probe.py
python3 scripts/implementation_report.py --check
```

Pure editing/storage tests need no display. Native UI smoke testing is separate. See [CONTRIBUTING](CONTRIBUTING.md), [SECURITY](SECURITY.md), [coverage and roadmap](docs/roadmap.md), [next implementation gates](docs/implementation-status.md), [full completion register](docs/completion-register.md), and [engineering blueprint](docs/engineering-blueprint.md).

## Architecture and memory

`editor-core` owns validation, static source projection, span-based copy preparation, Lua encoding and private draft storage. `editor-discovery` owns the fixed read-only IPC interface. `editor-app` owns the native interface and launches its own inode through `/proc/self/exe` for isolated parser, [selected-file capture](docs/source-capture.md), and approved-folder metadata/capture roles. The parser has no filesystem access; capture access is bound to held file/directory descriptors. There is no compositor mutation interface. Background results are discarded when the draft generation changes.

Old JSON drafts contain values only. New `.hye` workspaces retain immutable source bytes and file identity evidence, with an exact catalogue fingerprint. Parser reports remain in memory and are recomputed on reopen, including retained legacy source. An analyzed Lua graph can retain up to 32 load views and their historical resolution inputs. Reopening reconstructs its model from private saved bytes. Single-root operations refuse to discard attached graph inputs; private source revisions persist separately from captured bytes; complete graph reconciliation and persistent operation history remain unfinished. Importing or reopening never reads referenced files automatically; dependency analysis requires explicit allowed folders and an Analyze action. Live observations are point-in-time reads, kept separate from draft values; they can become stale. File source projections do not establish effective runtime values.

The setting list uses GTK's recycled list items; only the selected setting builds its form. Feature contracts load on demand. Undo stores inverse field changes and shares immutable source snapshots. Its rolling history drops oldest operations within the operation/data budgets; checkpoints and persistent history remain outstanding. The retained-data estimate is not a bound on allocator overhead or whole-process memory. No background daemon or resident helper is installed. The 100 MiB proportional-memory budget from the blueprint is a target, not a measured promise; see [validation](docs/validation.md) for actual checks.

## Provenance and license

[Catalogue provenance](data/provenance.json) pins the audited Hyprland and wiki commits. `audited-main` is not automatically the latest version. Generated metadata records link each setting to its source. [Third-party notices](THIRD_PARTY_NOTICES.md) explain the distinction between source-derived facts and executable dependencies. Original project code is MIT licensed. Contributions should preserve upstream provenance and never treat the audit catalogue as runtime-certified.


The source-graph development branch now includes **Review Dependency Files → Analyze File**. It analyzes a selected root snapshot and dependencies from explicitly allowed folders, showing source files, modeled calls and partial-result reasons without running source code or changing the draft/desktop. Captured graphs can be retained in the draft and saved/reopened privately. Primitive source changes can be compared, kept privately and saved/reopened with within-session undo. Complete multi-file feature editing, persistent history and reconciliation remain unfinished. See [scope and limits](docs/ordered-module-evaluation.md).

For private fixtures: `hyprland-editor --check-source-graph FOLDER ROOT VERSION [CWD]` uses the same protected capture/model path. Supply an audited version and only a working directory you intend to model; no active compositor context is inferred.

The dependency review’s **Analysis Context** dialog supplies home/working-directory folder hypotheses and inherited Lua search templates. Unknown context stays unknown, and these selections do not grant file access or identify the active compositor’s context.

Current [resource observations](docs/resource-observations.md) record three 60-second empty-workspace trials at 92.3–93.3 MiB PSS, with zero recorded CPU ticks. Imported configurations, reviews, history, workers and other rendering profiles still require resource verification.

Preview engineering status: [resource preparation and backend feasibility](docs/preview-supervision.md). This is an internal foundation; rendered preview remains unfinished.

## UI review in CI

Every push runs a `ui-review` job. It builds the app, drives the real windows headlessly (`hyprland-editor --ui-tour <dir>`), and renders every animation preview scenario for the default, Smooth and Bouncy presets (`--preview-frames <dir>`). Screenshots, GIFs and contact sheets are uploaded as the **ui-review** artifact. Run it locally with `xvfb-run -a scripts/ui_review.sh target/release/hyprland-editor ui-review`.
