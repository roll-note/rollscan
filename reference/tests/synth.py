"""Synthetic film-strip previews for tests."""
import numpy as np

BASE = {"negative": 0.9, "positive": 0.05}


def strip(width=1024, height=768, gaps=(), polarity="negative", noise=0.008, seed=0,
          frame_rows=(0.15, 0.85)):
    """A backlit strip as the camera sees it: frames with textured content, gaps and
    sprocket margins at the bare film-base level. `gaps` are (x0, x1) column ranges."""
    rng = np.random.default_rng(seed)
    base = BASE[polarity]
    # blobby content: coarse random grid scaled up, values 0.2..0.7
    coarse = rng.uniform(0.2, 0.7, size=(height // 32 + 2, width // 32 + 2))
    content = np.kron(coarse, np.ones((32, 32)))[:height, :width]
    img = np.full((height, width), base, dtype=np.float32)
    r0, r1 = int(frame_rows[0] * height), int(frame_rows[1] * height)
    img[r0:r1, :] = content[r0:r1, :]
    for x0, x1 in gaps:
        img[:, max(0, x0):min(width, x1)] = base
    img += rng.normal(0, noise, img.shape).astype(np.float32)
    return np.clip(img, 0, 1)
