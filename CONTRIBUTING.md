# Contributing

Thanks for your interest! This hobby project is shared early, and the most useful
contributions now are **reports from real builds**:

- Printed the **120 parts**? They are tested with 10×2 mm O-rings only: tell us how they
  go with yours, and with the leaf springs for 2.5 mm O-rings.
- Detection failed on your negatives? Open an issue with the `preview.png` that
  `rollscan preview` saved, and the film it is.
- Tried **your camera**? Say which model, and whether `rollscan calibrate` and `scan`
  worked.

[New issue](https://forgejo.eliottbidault.fr/RollNote/rollscan/issues/new/choose) offers
four forms: how it went with your camera, something that doesn't work, a printed part
that's wrong, and something you'd like to do. They ask for what is needed to understand
the problem: your system, camera, lens, film, printer and filament.

## Development

The app is written in Rust; [building it yourself](docs/installing-in-depth.md#building-it-yourself)
says what to install first.

```bash
cargo test
cargo fmt                    # the formatting the pull request checks expect
cargo clippy --all-targets   # must come out without a warning
cargo run --features simulated -- --simulated    # the app, against a simulated scanner
```

The tests need no hardware: they run against a simulated scanner
([`src/testing/rig.rs`](src/testing/rig.rs)). New behavior comes with a test, ideally
written first and seen failing.

To check the tests themselves, [cargo-mutants](https://mutants.rs)
(`cargo install cargo-mutants`) breaks the code one small change at a time and reports
each change no test noticed, in `mutants.out/missed.txt`. It only covers the files listed
in [`.cargo/mutants.toml`](.cargo/mutants.toml) for now. Some of its changes make a test
fill the memory in seconds (a loop that never ends, adding to a list): run without a
limit, that takes the whole computer down. On Linux, run it like this, with
`MemoryMax` at about half your memory:

```bash
mkdir -p ~/.cache/rollscan-mutants
TMPDIR=~/.cache/rollscan-mutants systemd-run --user --scope -p MemoryMax=16G \
    -p MemorySwapMax=0 -p OOMPolicy=continue cargo mutants -j 3
```

A test that runs out of memory is then stopped alone, and counts as having noticed the
change; `TMPDIR` keeps the copies of the code it builds in on the disk, not in memory.
It takes hours.

Every pull request into `main` is checked on Forgejo
([`.forgejo/workflows/`](.forgejo/workflows/)): formatting, Clippy and tests on Linux,
Clippy on the Windows-only code and, when what they cover changed, the firmware's
compilation and the website's build.

## Changing the printed parts

Edit [`hardware/cad/film_scanner_parts.py`](hardware/cad/film_scanner_parts.py), not the
STL or STEP files generated from it. Regenerate them
([hardware/README.md](hardware/README.md#changing-the-design)) and the website's 3D models
([site/README.md](site/README.md#the-3d-model-of-the-assembled-scanner)), then commit the
script and the regenerated files together.

## The website

The website ([`site/`](site/)) is built from the docs and the hardware files: nothing to
copy over when you change them. [site/README.md](site/README.md) says how to run it.

## Pull requests

Keep each to one change, say what you tested and on which hardware, and make sure the
checks above pass. A new pull request starts from a template
([`.forgejo/PULL_REQUEST_TEMPLATE.md`](.forgejo/PULL_REQUEST_TEMPLATE.md)): a few words
on what changes for someone using the scanner, the issue it closes, and what was and
wasn't tested. Its title is the issue number and what changes, as a plain sentence:
`#12 - Live view in the app, with the detector's findings drawn on it`.
