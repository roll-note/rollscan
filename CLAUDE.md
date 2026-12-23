# Rollscan

Open-source film scanner: 3D-printed parts, an Arduino that advances the film, and a
Rust app, drawn with GPUI, that centers and shoots every frame. See `README.md` and
`CONTRIBUTING.md` for how to build and test (`cargo test` needs no hardware).

The repository lives on Forgejo at `forgejo.eliottbidault.fr/RollNote/rollscan`. Use the
`fj` command for issues, pull requests and releases.

Forgejo pushes every branch and tag to the GitHub mirror, `github.com/roll-note/rollscan`,
which runs the CI: `.github/workflows/checks.yml` checks each branch and sets the
`github/checks` status of its commit on Forgejo, and `.github/workflows/release.yml`
builds the packages of each release. The mirror is overwritten by every push: never push
or merge there (its rules refuse it anyway). A pull request opened on GitHub is brought
to Forgejo with its author kept, and merged there. `.forgejo/workflows/` holds the same
checks, run by hand only, for when GitHub can't.

## The website

`site/` is the website, [scan.roll-note.com](https://scan.roll-note.com) (SvelteKit,
built to static files, see `site/README.md`). It shows the repository's own files: the
docs, the hardware files, `README.md`'s status table, `src/formats.rs`, `brand/tokens.css`.
So:

- Docs are written in `docs/` as plain Markdown that reads well on Forgejo; never copy
  them into `site/`. A new `docs/*.md` goes into `site/src/lib/docs-map.ts`, or the
  site's build fails.
- After changing the docs, the tables the site reads, or anything in `site/`, run
  `pnpm install && pnpm build` in `site/`: it fails on a broken link or picture.
- After changing `hardware/cad/film_scanner_parts.py`, regenerate the 3D models
  (`site/README.md` says how).
- Scope for its commits: `site`.

## Branches

- Everything goes through a pull request into `main`. There is no `develop` branch.
  Never commit or push to `main` directly.
- Name: `<type>/<issue>-<short-description>`, lowercase, words separated by hyphens.
  - `feat/12-live-view`, `fix/15-inverted-negatives`, `docs/11-printing-guide`
  - Without an issue, leave the number out: `fix/roller-clearance`.
- `<type>` is one of the commit types below.

## Commits

Conventional Commits: `<type>(<scope>): <summary>`.

- Types: `feat`, `fix`, `docs`, `refactor`, `test`, `chore`, `revert`.
- Scope is the part touched, optional when the change is repo-wide: `app`, `detect`,
  `calibrate`, `camera`, `hardware`, `firmware`, `install`, `site`.
- The summary says what is now true, in plain words, lowercase first letter, no full
  stop: `fix(camera): delete each shot from the camera after downloading it`.
- A breaking change gets a `!` after the type or scope (`feat(app)!: ...`) and a
  `BREAKING CHANGE:` footer saying what people have to do.

The types decide the next version number, so pick them honestly: a `feat` is something
a person using the scanner can now do that they couldn't before.

## Pull requests

**Title**: `#<issue> - <What changes, as a plain sentence>`.

- `#12 - Live view in the app, with the detector's findings drawn on it`
- No issue: the sentence alone. No Conventional Commit prefix in the title.
- Not ready to merge: prefix with `WIP: ` (Forgejo treats it as a draft):
  `WIP: #12 - Live view in the app`.

**Body**, in this order. Leave a section out when it has nothing to say, except
`Tested` and `Not tested`.

```markdown
One or two paragraphs: what changes for someone using the scanner, in plain words.

Closes #12

## How it works

- The decisions a reviewer needs, not a tour of the diff.

## Tested

- `cargo test`: <n> passed.
- What was run on real hardware, and on which camera and film.

## Not tested

- What was not run: hardware, operating systems, cases.

## Changes in behaviour

- Anything that now works differently for someone who already uses it.
```

- `Closes #N` only when the pull request finishes the issue; otherwise `Part of #N`.
- Be exact about what was and wasn't run on the real scanner. "Not tested" is
  information, not an admission.
- One change per pull request. A pull request that sits on top of another says so in
  bold at the top, and names the one to merge first.

**Labels**: every pull request gets exactly one `Kind/*` label, chosen from what the
change is, not from the branch name:

| The change                                                        | Label                |
| ----------------------------------------------------------------- | -------------------- |
| `feat`: something that couldn't be done before                    | `Kind/Feature`       |
| `feat`: something that already existed, made better               | `Kind/Enhancement`   |
| `fix`                                                             | `Kind/Bug`           |
| `fix` for a vulnerability, or anything that hardens security      | `Kind/Security`      |
| `docs`                                                            | `Kind/Documentation` |
| `test`                                                            | `Kind/Testing`       |
| `refactor`, `chore`, `revert` and the rest                        | `Kind/Enhancement`   |

Then:

- the `Priority/*` label of the issue it closes, if that issue has one;
- `Compat/Breaking` when a commit carries `!` or a `BREAKING CHANGE:` footer.

Set them when opening the pull request (`fj pr edit <number> labels --add "Kind/Bug"`),
and say in the final message which ones were set. The labels belong to the RollNote
organization: use the existing ones, never create a new label for a pull request.

Open the pull request, then stop: merging is the maintainer's call.

## Releases

The version is `version` in `Cargo.toml`. Every pull request into `main` bumps it, in
a commit of its own (`chore(release): X.Y.Z`): run `cargo check` after changing it so
`Cargo.lock` follows, and commit both.

The next version follows the commits since the last tag (`git describe --tags
--abbrev=0`), not what `Cargo.toml` said before: a breaking change bumps the major
(the minor while below 1.0), a `feat` the minor, anything else the patch.

Every pull request merged into `main` is released, right after the merge, whoever
merged it, without waiting to be asked:

```bash
git fetch origin --tags
version=$(git show origin/main:Cargo.toml | sed -n 's/^version = "\(.*\)"/\1/p' | head -1)
git tag -l "v$version"   # must print nothing: that version is not released yet
fj release create "v$version" --create-tag --branch main --body "$(cat notes.md)"
```

- A version with a hyphen (`1.0.0-rc.1`) also takes `--prerelease`. The install command
  and the download page skip those: they give the newest stable release that has files.
- The tag reaches the GitHub mirror, whose release workflow builds the `.deb`, the
  AppImage, the Windows installer and the Mac `.dmg`, attaches them and `SHA256SUMS` to
  the Forgejo release, and copies the release to GitHub. It takes about half an hour:
  follow it at `github.com/roll-note/rollscan/actions`. If it fails, say so, and fix it;
  run it again by hand with the tag (`workflow_dispatch`), which replaces the files.
  The Linux and Windows files go out without waiting for the Mac: when GitHub has no Mac
  free, the Mac job is dropped after about fifteen minutes. Say so, and re-run the run's
  failed jobs later, which adds the `.dmg`.
  If it never starts, the mirror hasn't pushed the tag yet: **Synchronize now** in the
  Forgejo repository's mirror settings.
- `packaging/linux/release.sh` still builds the Linux packages on your computer, for when
  GitHub can't (`fj release asset create "v$version" <file>` attaches each).

The release is made with `fj`, from `main`; only its packages are built by a workflow.
Write the notes first (`notes.md` above, not committed), and give them in the message
that says the release was made. Never release a version that already has a tag: if
`git tag -l` prints it, the merged pull request did not bump the version; say so, and
open a pull request that bumps it rather than releasing. Never bump the version outside
a pull request.

The website's download page and changelog are read from Forgejo when it is built: once
the release has its packages, say that the website needs rebuilding (`docker compose up -d
--build` in `site/` on the server). The website itself has no version of its own.

Release notes are for people who built a scanner, not for people who read the code:

```markdown
One sentence on what this release is about.

## New

- What can be done now that couldn't before. (#12)

## Fixed

- What went wrong before, in terms of what the person saw. (#15)

## Hardware

- Parts that changed and whether they need reprinting.

## Breaking

- What stops working, and what to do about it.
```

Leave out empty sections, and commits nobody outside the project would notice
(`chore`, `test`, `refactor`, most `docs`). Link each line to its pull request or
issue number.
