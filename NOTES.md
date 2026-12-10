# Session notes

Read this first in every session; update it at the end. The full design record (decisions
D1–D16, risks, phases) lives in Jorge's "Unified editor — architecture decision record" doc.

## Rules

- **Branches:** one branch per session (`phase-N/<topic>`), merged into `main` only when the
  Windows build and tests pass. Jorge downloads builds from `main`.
- **Pull before work, push when done**, on both sides.
- Build and test on Windows through GitHub Actions; the cloud sandbox only checks small things.
- A session ends with the branch building and committed.

## Where we are (10 Dec 2026)

**Phase 0 closed.** Baseline on Jorge's laptop (6D Mark II CR2s, medians): LightCraft 2048 px
render 0.95 s CPU / 2.1 s GPU (GPU number includes device start-up per process); full-size
render 4.0 s CPU / 5.1 s GPU at about 1.9 GB peak; PhotoCraft opens a CR2 in 3.8 s / 0.9 GB.

**Phase 1 (one workspace, cleanup) closed:** PR #2 merged into `main` on 10 Dec 2026 after
Windows CI run 41616878352 went green (build and test, both apps). Record:

- [x] One Cargo workspace at the root; dependency versions and features unchanged per app
      (checked with `cargo tree`), except four patch-level bumps listed in the commit.
- [x] Windows CI builds and tests each app from the shared workspace.
- [x] Removed non-Windows packaging (macOS, Linux, FreeBSD), Nix and Docker files, and the
      upstream workflows in each app folder (GitHub only runs the root ones).
- [ ] Remaining D8 dead code, deferred to the cleanup Jorge postponed: macOS/Linux `cfg` code
      paths in Rust, `lightcraft-sysmem` (a macOS memory call), the cut candidates.
- [x] LightCraft Windows test failures: 21 → 14 (round 1) → 3 (round 3) → 1 (round 4). Not
      fixture problems: on case-insensitive volumes (Windows, and Jorge's Samba share seen from
      Windows) `a.xmp` also opens `a.XMP`. Fixed: `RealFs::same_file` is symmetric; moves and
      saves use the spelling the folder lists (`MoveFs::spelled_exactly`, `existing_sidecar`),
      so a sidecar is never queued twice or silently re-cased. Round 5 targets the last one (a
      save rewrote `Trip.XMP` as `Trip.xmp`). No tests skipped. Green since round 5 (3 Nov).
- [x] PhotoCraft Windows test failures: 0 since round 3 (CLI warned twice on `run <file>`; the
      rotation test now checks visible edges against the rotation geometry).
- Risk for phase 3: Lightroom-imported paths keep Lightroom's `/` (`C:/Photos/a.CR2`) while the
      app writes `\`. Lookups that matter (re-import duplicates, rename collisions) already
      normalise; check with Jorge's imported catalog when the library is ported.
- [x] LightCraft couldn't read a 144 MB 16-bit single-strip TIFF ("decoder limits exceeded"):
      fixed, with a regression test of the same layout (4000 × 6000, RGB16, one strip).
- [x] Renders unchanged (2 Nov, on Jorge's laptop): old and new builds, same settings, gave
      byte-identical output for all 5 CR2s, the PSD and the TIFF. Speed within run-to-run noise.
      Note: with `LIGHTCRAFT_LENSFUN_DIR` set, LightCraft's CLI applies lens correction on its own
      (about +15 % full-size CPU time); check in phase 2 when it should apply.
- Gate met: Windows CI green, renders unchanged.

**Cut list (approved 3 Nov), done 10 Dec on `phase-1/cuts`:** merged into `main` only once Windows CI is green.
Keep geocoding, WASM plug-ins (frozen) and both MCP servers. AI crates (faces, segmentation,
model fetch): decide later.

- Web apps: `lightcraft-web`, `photocraft-web`, both `packaging/web`, `cargo xtask web` and
  `cargo xtask wasm` (and their `ci` step), the `web`/`wasm-release` profiles, the web-only
  workspace deps (wasm-bindgen, js-sys, web-sys), `docs/web.md`. Save for Web (`web_cmds`) is
  an export feature and stays. Leftover `cfg(target_arch = "wasm32")` code: deferred cleanup.
- Affinity: `photocraft-affinity` (and its fuzz crate), the io importer and its hooks, the
  `.af*` extensions in Open/batch/CLI, its tests, corpus pins and book page. The generic
  `source_read_only`/`preview_only` flags stay (Paint.NET and Krita use the first).
- Pen tablet: `photocraft-tablet` and the app's `tablet.rs`. Windows pen pressure is unaffected
  (winit forwards `WM_POINTER` pressure as touch force; tilt and rotation were already 0 on
  Windows). The Linux-only `DisplayKind` moved to `linux_libs.rs`; the pen-driven Xwayland
  switch is gone.
- Upstream docs (READMEs, book, roadmaps) still mention these in places; tidy in the cleanup.

**Next: phase 2 (raw file as an editable layer).**

## Logged for later phases

- Phase 2 (raw layer): standalone `.dcp` loading (his X-Rite profiles are matrix-only, one per
  session, in `%APPDATA%\Adobe\CameraRaw\CameraProfiles`) with batch apply; lens profile looked
  up at render time or re-detectable, with a manual camera/lens choice and the Lensfun data
  version recorded per edit; auto-crop after lens correction for each crop variant; dehaze is a
  port of PhotoCraft's.
- Merged UI: a visible Selection Brush (Quick Mask painting); edits always pre-empt background
  preview work, with a busy indicator.
- After the MVP: large-object removal (tune PatchMatch first; LaMa only if Jorge decides AI may
  fill pixels); lens calibration module writing Lensfun XML.

## Test files

- `C:\UE\photos` on Jorge's laptop: baseline set (5 CR2, 1 PSD, 1 TIFF).
- `C:\UE\Profiles`: colour acceptance test: `2026-09-19 12-04-58 - 1675` CR2, its DNG and
  Lightroom JPG (profile 19-09-2026, 5200 K / +17, EF 50mm f/1.8 STM profile).
- Test files never go into this public repo.
