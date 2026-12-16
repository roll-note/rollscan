# Documentation rework: plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:executing-plans. Steps use
> checkbox (`- [ ]`) syntax for tracking.

**Goal:** the docs read as one path for a non-technical builder (build, install, first
roll, convert), each fact in one place, the command line on a page of its own.

**Architecture:** Markdown in `docs/`, `README.md`, `hardware/README.md`,
`CONTRIBUTING.md`; the site (`site/`) reads them at build time.

**Spec:** [2026-12-16-docs-rework-design.md](2026-12-16-docs-rework-design.md)

## Global constraints

- No fact added, none lost, no change to what is claimed as tested.
- README `## Status` table untouched, byte for byte.
- `hardware/README.md`: `**Always` / `**For 35mm` / `**For 120` lines and their
  3-column tables kept. `docs/installation.md`: the `| Platform` 3-column table kept.
- Headings without step numbers.
- Anchors kept because something outside `docs/` links to them:
  `installation#windows`, `#macos`, `#debian-and-ubuntu`, `#other-linux-appimage`,
  `#building-it-yourself`, `#updating`; `using-the-app#send-to-rollnote`;
  `troubleshooting` page itself.
- Commits: `docs: ...`; site changes `docs(site): ...`; last `chore(release): X.Y.Z`.

## Review focus

1. A section anchor linked from elsewhere disappears: the anchor check (Task 7) catches it.
2. A fact dropped while merging duplicates (build guide steps 8–10 vs using-the-app,
   using-the-app Convert vs negative-conversion): compare section by section before
   deleting.
3. The site's parsed tables change shape: `pnpm build` fails on it.
4. Jargon left in the guides (serial port, gphoto2, live view, the film's base) without a
   few words of explanation the first time.
5. Command-line content left in a guide instead of `command-line.md`.

---

### Task 1: The command-line page

**Files:** Create `docs/command-line.md`. Modify `site/scripts/docs-map.mjs`.

- [ ] Gather every command and option from build guide (step 9's `calibrate`/`preview`,
  step 10's `scan` and options, the global options table incl. `--reverse-motor`),
  installation ("From the command line": where the command is per system, `--port`,
  `gphoto2 --auto-detect`), negative-conversion ("From the command line"),
  troubleshooting (`--listen-port`, `--polarity`).
- [ ] Add `{ source: 'docs/command-line.md', slug: 'command-line', group: 'Under the hood' }`
  before how-it-works in `DOC_PAGES`.

### Task 2: Build guide and printed parts

**Files:** Modify `docs/build-guide.md`, `hardware/README.md` (only if a duplicate needs
removing; it also changes on `feat/80`).

- [ ] Keep: what you need, print, assemble, wire, flash, test the transport. Drop the
  step numbers from headings. Drop steps 7–10 (their content lives in Tasks 1, 3, 4, 6).
- [ ] End with "Next: install the app" linking `installation.md`.

### Task 3: Installation

**Files:** Modify `docs/installation.md`.

- [ ] Order: what you need (short), the `| Platform` table, per system (anchors kept),
  updating, then technical: graphics driver, the install command's details, building it
  yourself. "From the command line" moves to Task 1. End with "Next: your first roll".

### Task 4: Using the app

**Files:** Modify `docs/using-the-app.md`.

- [ ] Add "Set up the camera" (from build guide step 8: mounting, settings table, X-T5
  menus) before connecting.
- [ ] Calibrate: merge build guide step 9's user-facing facts (when to calibrate, keep
  manual exposure, blank frame at a roll's end, the window's height).
- [ ] Scan: merge build guide step 10's user-facing facts.
- [ ] Convert section: down to a pointer plus what only it says (Picture alone,
  Before/after, Clipping, Presets, copy/paste, Send to RollNote), moved into
  negative-conversion (Task 5).
- [ ] Explain jargon at first use; headings unnumbered.

### Task 5: Negative conversion

**Files:** Modify `docs/negative-conversion.md`.

- [ ] Using Convert first, with what came from using-the-app; the CLI part to Task 1;
  then the method sections unchanged.

### Task 6: Troubleshooting, how it works, frame detection, README, contributing

**Files:** Modify `docs/troubleshooting.md`, `docs/how-it-works.md`,
`docs/frame-detection.md`, `README.md`, `CONTRIBUTING.md`.

- [ ] Troubleshooting regrouped: the scanner, the camera, calibrating, scanning, the app;
  one "Port busy" entry.
- [ ] How it works: takes calibrate's 200/600/200 moves and what `preview` saves.
- [ ] Frame detection: intro and links only.
- [ ] README: landing page per the design; Status untouched.
- [ ] CONTRIBUTING: links only.

### Task 7: Site and checks

**Files:** Modify `site/src/content/docs/docs/index.mdx`, `site/src/pages/index.astro`,
`site/src/pages/download.astro`.

- [ ] Overview sections renamed, cards moved per the design; anchors updated.
- [ ] Anchor check (throwaway script, not committed): every `file.md#anchor` in repo
  Markdown and every `/docs/<slug>/#anchor` in `site/src` and `packaging/` resolves to a
  heading. Expected: no misses.
- [ ] `cd site && pnpm install && pnpm build`. Expected: build succeeds.
- [ ] Version bump commit (patch), `cargo check` so `Cargo.lock` follows.
