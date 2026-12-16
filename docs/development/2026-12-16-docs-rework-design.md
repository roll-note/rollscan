# Documentation rework: design

## Why

The docs are hard to follow. Steps are written twice with different wording, pages mix
how to use something with how it works inside, and the command line is spread across
three pages. Eliott asked for a full rework if needed, so that someone can read their way
from an empty table to a converted roll without jumping around.

**Who reads it:** people building and using a scanner, who aren't technical. They build
the scanner themselves from the guide, then use it through the app. Developers have
CONTRIBUTING, how-it-works and frame-detection.

## Goals

- **One path:** build, install, first roll, convert. Each page ends with a link to the next.
- **Each fact in one place.** Other pages link to it instead of repeating it.
- **Doing comes first, explaining after.** Guides give the steps. Why it works that way
  goes in how-it-works.
- **App first, command line separate:** every `rollscan` command and option on one new
  page.
- Plain, short sentences in the house voice, numbered steps for anything done in order.
- **No jargon in the guides:** a technical word (serial port, gphoto2, live view, the
  film's base) is either explained in a few words the first time or left to
  how-it-works. Terminal commands appear in the guides only where nothing else does the
  job (flashing the Arduino).

## Non-goals

- No new facts, no change to what is claimed as tested. Wording changes; claims don't.
- No new screenshots or renders. The existing pictures are reused.
- No change to the code, the firmware or the site's look.
- `frame-detection.md` (the deep dive for developers) only gets a light pass: its intro
  and links. A full rewrite of its 600 lines isn't worth it for the reader this rework
  is for.
- The design and plan files in `docs/development/` are left alone.

## Anti-goals

- Losing a fact on the way: every fact in the old pages ends up somewhere in the new ones,
  or is cut knowingly as a duplicate.
- Breaking the site: a link, a table it reads, or a page it lists.

## Constraints (the site reads these files)

- `README.md`: `## Status` heading and its 2-column table stay. The first cell of each row
  must keep the prefixes `site/src/pages/index.astro` matches, and the status cells must
  keep their "not / never / untested" wording, which sorts rows by proof. **The Status
  table is left exactly as it is**: other branches (`feat/80`) edit it too.
- `hardware/README.md`: the `**Always`, `**For 35mm`, `**For 120` lines and the
  3-column tables after them stay, listing every STL in `hardware/stl/`.
- `docs/installation.md`: the table starting `| Platform` (3 columns) stays.
- `site/scripts/docs-map.mjs`: every `docs/*.md` listed. The new command-line page goes
  in it.
- Links into the docs from the site's own pages: `index.astro` (`#4-wire-the-electronics`,
  `#9-calibrate`, `#send-to-rollnote`), `download.astro` (`#5-flash-the-arduino`, the
  installation anchors), `content/docs/docs/index.mdx` (`#from-the-command-line`). The
  site's build doesn't check anchors, so these are checked by hand.

## Approaches

- **A. Same pages, better text inside.** Smallest change, but calibration and scanning
  stay split across the build guide and the app guide, and there's still no single path.
- **B. Pages in the order a builder goes through them, each fact once.** Picked: it fixes
  the order and the duplicates, and keeps the site's sidebar and most URLs.
- **C. One long guide from parts to converted roll.** Reads well top to bottom, but would
  be about 1,500 lines: hard to use on Forgejo, and the site's sidebar isn't built for it.

Eliott left the how to me. B is my call.

## The new layout

Headings lose their step numbers (`## Calibrate`, not `## 8. Calibrate`), so anchors
don't change when a step is added. The list at the top of each guide keeps the order.
*My call.*

| Page | Was | Becomes |
|---|---|---|
| `README.md` | Pitch, status, app tour, install table, CLI, requirements, layout | A landing page: the pitch and picture, a short feature list, **Status (unchanged)**, how a scan works (the diagram), "Get started" pointing at the three guides in order, what you need in five lines (linking the build guide's parts list), repository layout, license. The install table, the app tour and the CLI examples go; their pages have them |
| `docs/build-guide.md` | Steps 1–10, from parts to scanning | Parts, print, assemble, wire, flash, test the transport. Ends with "Next: install the app". Steps 7–10 go: install to installation, camera setup and calibration and scanning to using-the-app, the CLI to the command-line page, the calibration internals (200/600/200 steps) to how-it-works |
| `hardware/README.md` | Reference for the printed parts | Same role. Printing notes that also sit in the build guide end up here only, and the build guide links to them |
| `docs/installation.md` | Install, update, CLI install, build from source | Short for the common case: pick your system, download, open. Graphics drivers, the install script's details and building from source go lower on the page, after the plain install steps. "From the command line" moves to the command-line page |
| `docs/using-the-app.md` | Tour plus first roll, plus a Convert section | A first roll in order: the window, set up the camera (absorbs build guide step 8: mounting, camera settings, X-T5 menus), connect, choose the film, test, move, check framing, name the roll (and RollNote), calibrate (the one full explanation), scan, pauses, next strip. Convert becomes a short pointer to the convert page. Shortcuts stay at the end |
| `docs/negative-conversion.md` | Using Convert, CLI, the maths | Using Convert (gets anything from using-the-app's Convert section it lacks), then how it works. Its CLI part moves to the command-line page. Slug and sidebar label unchanged |
| **`docs/command-line.md`** (new) | Spread over build guide, installation, negative conversion | Every command (`calibrate`, `preview`, `scan`, conversion), the global options (`--polarity`, `--port`), what the CLI can't do (the film's base is measured in the app only). In `docs-map.mjs`, group *Under the hood*, before how-it-works: it's for the technical reader |
| `docs/troubleshooting.md` | Transport, Camera, Detection, The app, Software | Grouped by when it happens: the scanner (transport, serial port), the camera, calibrating (the calibration messages now under Camera), scanning (detection, existing files), the app (opening, window, not found). The two "Port busy" entries become one |
| `docs/how-it-works.md` | Mostly fine | Takes in the internals moved out of the guides. Its link to `build-guide.md#9-calibrate` points at using-the-app |
| `docs/frame-detection.md` | Deep dive | Intro and links only |
| `CONTRIBUTING.md` | Fine | Links updated, otherwise left alone |

Changes to what I said in chat: camera setup goes into **using-the-app**, not
installation. It's needed right when you connect the camera, and installation is also
read by people who are only updating. *My call.*

### On the site

- `docs-map.mjs`: add `docs/command-line.md` (slug `command-line`).
- Overview (`content/docs/docs/index.mdx`): same order of sections, but "Build it"
  becomes **"Build the scanner"** and "Use it" **"Use the app"**, so neither reads as
  building the software. The installation card moves to "Use the app" (its first card)
  and stops saying "or from source". The command-line card moves to "Under the hood" and
  points at `/docs/command-line/`.
- Sidebar groups (`GROUPS`) stay as they are: none of them reads as building the app.
- `index.astro`: `#4-wire-the-electronics` → `#wire-the-electronics`,
  `/docs/build-guide/#9-calibrate` → `/docs/using-the-app/#calibrate`. `#send-to-rollnote`
  stays if that heading stays.
- `download.astro`: `#5-flash-the-arduino` → `#flash-the-arduino`; installation anchors
  kept by keeping those headings.
- `index.mdx`: `/docs/installation/#from-the-command-line` → `/docs/command-line/`.

## Delivery

One branch, `docs/rework-documentation`, one pull request (`Kind/Documentation`). Commits
per page or a few pages together (`docs: ...`), site link changes in their own commit
(`docs(site): ...`), then the version bump (`chore(release): X.Y.Z`, a patch).

## Checking it

- `pnpm install && pnpm build` in `site/`: broken links and pictures, the tables the
  site reads, `docs-map.mjs`.
- Anchors: a throwaway script lists every `#anchor` link in the repository's Markdown and
  in `site/src`, and checks each against the headings of the target page. Not committed.
- Facts: before deleting a section, its facts are found in the new place. The old and new
  pages are compared section by section in the diff.

## Risks

- `feat/80-35mm-locking-ears` edits `hardware/README.md` and the README. Whichever merges
  second gets a conflict there. The Status table is left unchanged so that conflict stays
  small.
- External links to old anchors (`#9-calibrate`, etc.) from forums or issues will land at
  the top of the page instead. Accepted.

## Left to the builder

- The exact wording, and how sections are split inside each page.
- Whether a fact sits better in a guide or in how-it-works, when the table above doesn't
  say.
