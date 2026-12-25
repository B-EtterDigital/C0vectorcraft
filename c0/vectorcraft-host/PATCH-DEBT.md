# Patch debt: lines of ours inside upstream files

Baseline: `main` at `54c4f82638f0dc55120becb41264b11af73e765d` (upstream, merged into `c0/main` by
`f8acfc68` on 2026-10-28). The previous ledger was measured at `5b77e422ab3529b4239abcebedd377c4c706b95a`
(VectorCraft 0.14.0) and listed 57 lines; see "Corrections" below.
All commits belong on `c0/main`; this executor never pushes. Counts include replacement and
formatting lines, not just net growth. New files are excluded by `--diff-filter=M`.

| File | Lines | What | Why | Offered upstream |
|---|---:|---|---|---|
| `Cargo.lock` | 1 | js-sys edge for vectorcraft-doc | Lock the wasm clock dependency without upgrading packages | yes, as is |
| `apps/vectorcraft-web/Cargo.toml` | 4 | Feature flag and native serde_json dependency | K-41 native feature tests use the same parser | no, host feature |
| `apps/vectorcraft-web/src/main.rs` | 2 | Feature-gated page_control module | Keep upstream browser build unchanged without the feature | no, host seam |
| `apps/vectorcraft-web/src/web.rs` | 4 | Retain runner; attach wrapper after app construction | Wrap the existing browser API and lend an unpainted pass | no, host seam |
| `crates/doc/Cargo.toml` | 3 | wasm-only js-sys dependency | Browser UTC clock for export metadata | yes, as is |
| `crates/doc/src/lib.rs` | 1 | Declare `photo` | Shared by the PDF and SVG writers | Yes, as is (a fault of upstream, not a host need) |
| `crates/doc/src/metadata.rs` | 3 | Finite, bounded browser Unix time and corrected comment | Wasm exports previously omitted dates | yes, as is |
| `crates/engine/src/cmd/fileio.rs` | 2 | Declare `tests_photo_data` | Holds the four kinds of file to it | Yes, as is (a fault of upstream, not a host need) |
| `crates/engine/src/cmd/fileio/access.rs` | 7 | `for_others`: the editable copy's document, with clean photos | A PDF, AI, EPS or SVG that can be edited again carries the drawing a second time, with the photo's place in it | Yes, as is (a fault of upstream, not a host need) |
| `crates/engine/src/cmd/fileio/eps.rs` | 2 | The copy is `for_others` (2 replaced) | Same | Yes, as is (a fault of upstream, not a host need) |
| `crates/engine/src/cmd/fileio/native.rs` | 2 | Same, for AI (2 replaced) | Same | Yes, as is (a fault of upstream, not a host need) |
| `crates/engine/src/cmd/fileio/pdf.rs` | 1 | Same (1 replaced) | Same | Yes, as is (a fault of upstream, not a host need) |
| `crates/engine/src/cmd/fileio/svg.rs` | 3 | Same (2 replaced) | Same | Yes, as is (a fault of upstream, not a host need) |
| `crates/pdf/src/export/images.rs` | 3 | A JPEG goes in through `photo::jpeg_picture_only` (2 replaced) | Placed photos carried their place, names and small picture into the PDF | Yes, as is (a fault of upstream, not a host need) |
| `crates/pdf/src/images.rs` | 6 | Same for `jpeg_data` (3 replaced) | Same | Yes, as is (a fault of upstream, not a host need) |
| `crates/svg/src/export/paint.rs` | 13 | Embedded pictures pass `ImageBlob::without_data`; one that cannot be read is left out with a warning (6 replaced) | Same, in SVG | Yes, as is (a fault of upstream, not a host need) |
| `crates/svg/tests/it/colorized_images.rs` | 2 | Unknown bytes are left out and said, no longer written as a picture nobody can show (2 replaced) | Follows `paint.rs` | Yes, as is (a fault of upstream, not a host need) |
| `crates/ui-egui/src/app.rs` | 5 | Host state in `new`; host tick after `drain_control`; App bar switch | Moved from lib.rs by upstream 54c4f826 (`App::new`, `tick_frame`, `frame` bars) | no, host seams |
| `crates/ui-egui/src/app/commands.rs` | 1 | Host `allow` check first in `run_now` | Moved from lib.rs by upstream 54c4f826; refused commands never run from any route | no, host seam |
| `crates/ui-egui/src/canvas/home.rs` | 3 | Guard Home's Community heading | Moved from canvas.rs by upstream 54c4f826; no empty promotional section when links are hidden | no, host switch |
| `crates/ui-egui/src/chrome.rs` | 2 | Guard Home button and header Discord | Host owns Home and community navigation | no, host switches |
| `crates/ui-egui/src/community.rs` | 3 | Guard shared link list | Cover Home and About together | no, host switch |
| `crates/ui-egui/src/control.rs` | 2 | Single c0. dispatch arm and descriptor filter | Share the control queue; hidden promotions do not leak into host command palettes | no, host seams |
| `crates/ui-egui/src/credits.rs` | 3 | Render contributor names without profile links | Keep credits while suppressing GitHub navigation | no, host switch |
| `crates/ui-egui/src/dialogs/about.rs` | 5 | Non-promotional attribution text | Retain app, authors and licence while hiding ArtCraft promotion | no, host switch |
| `crates/ui-egui/src/dialogs/save_options.rs` | 3 | The masked-photo line for .ai and .ait | A photo behind a mask goes into the file whole; the person is told and can flatten it | Not yet |
| `crates/ui-egui/src/dialogs/save_pdf.rs` | 1 | The masked-photo line | Same | Not yet |
| `crates/ui-egui/src/i18n/*.tsv` (26 files) | 52 | The line and its button in 26 languages | Same | Not yet |
| `crates/ui-egui/src/dialogs/svg_options.rs` | 1 | The masked-photo line | Same | Not yet |
| `crates/ui-egui/src/i18n/tests.rs` | 1 | Skip `c0_*` files in the status-message scan | Host control replies are English protocol data like control.rs, not status-bar text | no, host seam |
| `crates/ui-egui/src/lib.rs` | 3 | Host module declarations (`c0_host`, `c0_masked_photos`) and `VectorcraftApp.c0` field | Host state lives on the app; the module is declared at the crate root | no, host seams |
| `crates/ui-egui/src/menus/bar.rs` | 1 | Home predicate honours the host start-screen switch | Moved from menus.rs by upstream 54c4f826; Home lit only when the Home screen is allowed | no, host switch |
| `crates/ui-egui/src/menus/state.rs` | 3 | Filter hidden commands in `shown_state` | Moved from menus.rs by upstream 54c4f826; native/in-window menus obey session switches | no, host switch |
| `crates/ui-egui/src/palette.rs` | 1 | Host-aware palette match | Promotional commands also disappear from search | no, host switch |
| `crates/ui-egui/src/prefs_dialog.rs` | 1 | Remember native canvas-colour preference in the host adapter | Host palette reapplication must not erase a saved custom canvas colour | no, host seam |
| `crates/ui-egui/src/theme.rs` | 3 | Module, token-read overlay, visuals overlay | Survive theme reapplication and colour egui widgets consistently | no, host seams |

Total: 153 added lines in 61 modified upstream files.

Ratchet: 153 (2026-12-25: +100, of them 52 translations: a photo in an exported file brings none of its data, also in the copy the file carries to be edited again, and the three save windows say when a masked photo goes in whole; 53 before)

Measurement uses exactly (`main` is upstream; `c0/main` is this branch):

```sh
git diff --numstat --diff-filter=M main c0/main -- . ':!c0'
```

## Corrections (upstream 54c4f826 merge, 2026-10-28)

- Removed `crates/engine/src/store.rs` (1 line). Our `bb8557fa` put `#[cfg(not(target_arch = "wasm32"))]`
  on `store_profile`; upstream 54c4f826 carries the same guard and the file is identical to upstream, so
  no debt remains.
- Removed the "three native-only font-poll guards" from the `lib.rs` row. No such lines exist in any
  `c0/main` diff against upstream `bccf4de7` or `54c4f826`; the previous count of 11 for `lib.rs`
  could not be reproduced.
- Re-homed hooks that upstream 54c4f826 moved out of `lib.rs`, `canvas.rs` and `menus.rs` (see rows above).
  Counts are unchanged except the removals above; the total fell from 57 to 53.

## New files: no upstream patch debt

- `crates/doc/src/photo.rs`, `crates/engine/src/cmd/fileio/tests_photo_data.rs` and `crates/ui-egui/src/c0_masked_photos.rs`.
- `c0/vectorcraft-host/`: page, Trunk config, build/verification scripts and delivery docs.
- `apps/vectorcraft-web/src/page_control.rs`, `page_control/{bridge,files}.rs`: parser,
  existing-API wrapper, unpainted runner pass and bounded cancellable chooser.
- `crates/ui-egui/src/c0_host.rs`, `c0_host/c0_*.rs`: host state, inspection/navigation,
  settings and file lifecycle.
- `crates/ui-egui/src/theme/host.rs`: complete context-local Color32 registry/overrides.
- `crates/ui-egui/tests/c0_*.rs`: native contract, chrome, palette, rendering, queue, theme and tool-mode tests.
- Tool modes and `right_dock_collapsed` live in `c0_host/c0_panels.rs`: they set the app's own `toolbar_double`, `toolbar_pos` and `dock_collapsed` (via `dock::set_collapsed`), so they add no upstream line (Ratchet stays 53).

## Couplings to recheck on upstream pulls

| Our code | Upstream coupling | Verification |
|---|---|---|
| `page_control/bridge.rs` | `window.vectorcraft.request` promises, API reply polling, WebRunner event-listener loan | Native feature tests, wasm feature check, Chromium frozen-frame calls |
| `page_control/files.rs` | Services.open_async/inbox and rfd Blob access | Atomic cancellation test and wasm build |
| `c0_files` | Close owns Save Changes; document uids identify the replaced active document; `read_for_open`/`open_read` split validation from activation | Save/Discard/Cancel, background-tab retention, invalid input retention and snapshot round trips |
| `c0_state` | DocState revision/history, layer hierarchy, View.artboard and navigation commands | Inspect and navigation contract tests |
| `Chrome` | Menu shown_state, palette matching, shared community list, credits profile link, Home predicate | Default behaviour and rendered link-suppression tests |
| Hook sites moved by 54c4f826: `canvas/home.rs` (Community), `app.rs` (`new`, `tick_frame`, app bar), `app/commands.rs` (`run_now`), `menus/state.rs` (`shown_state`), `menus/bar.rs` (`home_showing`) | Upstream split of `lib.rs`, `canvas.rs` and `menus.rs` into modules | `c0_host_contract.rs`, `c0_chrome.rs`, native menu and palette tests |
| `c0_panels.rs` tool modes | `UiState.toolbar_double`, `toolbar_pos` (Some = floating palette, `toolbar::show`), `dock::set_collapsed`, `floating::TOOLS_AT` (copied as `FLOAT_AT`) | `c0_tool_modes.rs` |
| `theme/host.rs` | Every scalar Color32 field, token access and egui visuals application | Field registry, clearing and light/dark persistence tests |
| Browser clock | `metadata::now_unix` returns bounded Unix seconds; SOURCE_DATE_EPOCH remains upstream | Native metadata suite and wasm checks/build |

"Offered upstream: yes, as is" marks the standalone wasm bug fix ready to offer. This lane
creates no external PRs and makes no upstream feature-parity or roadmap score changes.
