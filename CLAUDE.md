# Rollscan

Open-source film scanner: 3D-printed parts, an Arduino that advances the film, and a
Rust + Tauri app that centers and shoots every frame. See `README.md` and
`CONTRIBUTING.md` for how to build and test (`cargo test` needs no hardware).

The repository lives on Forgejo at `forgejo.eliottbidault.fr/RollNote/rollscan`. Use the
`fj` command for issues, pull requests and releases.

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
  `calibrate`, `camera`, `hardware`, `firmware`, `install`.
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

The version is `version` in `Cargo.toml`. It is bumped in a pull request, before the
release: in the last pull request of what ships, or in one of its own
(`chore(release): X.Y.Z`). Run `cargo check` after changing it so `Cargo.lock`
follows, and commit both. `tauri.conf.json` has no version of its own.

The next version follows the commits since the last tag (`git describe --tags
--abbrev=0`), not what `Cargo.toml` said before: a breaking change bumps the major
(the minor while below 1.0), a `feat` the minor, anything else the patch.

The release itself is made once that pull request is merged and the maintainer asks
for it:

```bash
git fetch origin --tags
version=$(git show origin/main:Cargo.toml | sed -n 's/^version = "\(.*\)"/\1/p' | head -1)
git tag -l "v$version"   # must print nothing: that version is not released yet
fj release create "v$version" --create-tag --branch main --body "$(cat notes.md)"
```

There is no release workflow: the release is made with `fj`, from `main`, and only
when the maintainer asks for it. Never release because a pull request was merged,
never release a version that already has a tag, and never bump the version outside a
pull request. Write the notes first (`notes.md` above, not committed) and show them
to the maintainer before creating the release.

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
