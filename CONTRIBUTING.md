# Contributing

Thanks for your interest! This is a hobby project shared early, and the most useful
contributions right now are **reports from real builds**:

- Did you print the **120 parts**? They haven't been tested yet. Tell us how they fit.
- Did detection fail on your negatives? Open an issue with the `preview.png` that
  `film-scanner preview` saved, and say what film it is.
- Does it work with **your camera**? Say which model, and whether `film-scanner
  calibrate` and `scan` worked.

## Development

```bash
uv sync
uv run pytest
```

The tests don't need any hardware: they run against a simulated scanner
([`tests/rig.py`](tests/rig.py)). New behavior comes with a test, ideally written first
and seen failing.

## Changing the printed parts

Edit [`hardware/cad/film_scanner_parts.py`](hardware/cad/film_scanner_parts.py), not the
STL or STEP files: they are generated from it. Regenerate them (see
[hardware/README.md](hardware/README.md#changing-the-design)) and commit the script and
the regenerated files together.

## Pull requests

Keep them focused on one change, describe what you tested and on which hardware, and
make sure `uv run pytest` passes.
