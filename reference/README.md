# Reference implementation (Python)

The app was first written in Python, then ported to Rust (`src/`). These are the Python
files that find and center the frame, kept as they were when the port was made. They are
**not the app** and are not installed: two developer tools use them.

- [`tools/parity.py`](../tools/parity.py) runs this code and the app's Rust on the same
  pictures and compares what they find. Run it after changing `src/detect.rs`,
  `src/centering.rs` or `src/image.rs`.
- [`docs/images/frame-detection/make_figures.py`](../docs/images/frame-detection/make_figures.py)
  draws the figures of [docs/frame-detection.md](../docs/frame-detection.md) with it.

Both need Python; [uv](https://docs.astral.sh/uv/) fetches what they import:

```bash
uv run --no-project --with numpy --with pillow --with pyserial python tools/parity.py
```

A change to the detection goes into the Rust first. Make the same change here if you
want the parity check and the figures to keep following it.
