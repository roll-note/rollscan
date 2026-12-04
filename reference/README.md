# Reference implementation (Python)

The app was first written in Python, then ported to Rust (`src/`). These are the Python
files that find and center the frame, kept as they were when the port was made. They are
**not the app** and are not installed, and the Rust has changed a lot since: where the
two differ, `src/` is what the app does.

[`docs/images/frame-detection/make_figures.py`](../docs/images/frame-detection/make_figures.py)
uses them to draw the figures of [docs/frame-detection.md](../docs/frame-detection.md). It
needs Python; [uv](https://docs.astral.sh/uv/) fetches what it imports:

```bash
uv run --no-project --with matplotlib --with numpy --with pillow --with pyserial \
    python docs/images/frame-detection/make_figures.py
```
