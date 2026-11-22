# Contributing

Thanks for your interest! This is a hobby project shared early, and the most useful
contributions right now are **reports from real builds**:

- Did you print the **120 parts**? They haven't been tested yet. Tell us how they fit.
- Did detection fail on your negatives? Open an issue with the `preview.png` that
  `rollscan preview` saved, and say what film it is.
- Does it work with **your camera**? Say which model, and whether `rollscan
  calibrate` and `scan` worked.

[New issue](https://forgejo.eliottbidault.fr/RollNote/rollscan/issues/new/choose) offers
four forms: how it went with your camera, something that doesn't work, a printed part
that's wrong, and something you'd like to do. They ask for what is needed to understand
the problem: your system, camera, lens, film, printer and filament.

## Development

The app is written in Rust; [building it yourself](docs/installation.md#building-it-yourself)
says what to install first.

```bash
cargo test
cargo fmt                    # the formatting the pull request checks expect
cargo clippy --all-targets   # must come out without a warning
cargo run -- --no-window     # the app's page on http://127.0.0.1:8765/, without a window
```

The tests don't need any hardware: they run against a simulated scanner
([`src/testing/rig.rs`](src/testing/rig.rs)). New behavior comes with a test, ideally
written first and seen failing.

After changing how frames are found or how pictures are read (`src/detect.rs`,
`src/centering.rs`, `src/image.rs`), also run the comparison with the
[Python it was ported from](reference/README.md).

Every pull request into `main` is checked on Forgejo
([`.forgejo/workflows/`](.forgejo/workflows/)): the formatting, Clippy and the tests on
Linux, Clippy on the code that only builds for Windows and, when what they cover
changed, the comparison with the Python, the firmware's compilation and the website's
build.

## Changing the printed parts

Edit [`hardware/cad/film_scanner_parts.py`](hardware/cad/film_scanner_parts.py), not the
STL or STEP files: they are generated from it. Regenerate them (see
[hardware/README.md](hardware/README.md#changing-the-design)), and the 3D models of the
website ([site/README.md](site/README.md#the-3d-model-of-the-assembled-scanner)), and
commit the script and the regenerated files together.

## The website

The website ([`site/`](site/)) is built from the docs and the hardware files: there is
nothing to copy over when you change them. [site/README.md](site/README.md) says how to
run it.

## Pull requests

Keep them focused on one change, describe what you tested and on which hardware, and
make sure the checks above pass. A new pull request starts from a template
([`.forgejo/PULL_REQUEST_TEMPLATE.md`](.forgejo/PULL_REQUEST_TEMPLATE.md)): a few words
on what changes for someone using the scanner, the issue it closes, and what was and
wasn't tested. Its title is the issue number and what changes, as a plain sentence:
`#12 - Live view in the app, with the detector's findings drawn on it`.
