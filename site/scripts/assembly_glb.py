"""
The scanner's two assemblies as glTF, for the 3D views on the website.

Run from the repository root after changing hardware/cad/film_scanner_parts.py:

    uv run --no-project --python 3.12 --with cadquery python site/scripts/assembly_glb.py

Writes site/static/models/assembly_35mm.glb and assembly_120.glb. The parts are the
same as in hardware/step/assembly_*.step, coloured like the renders in hardware/images/:
grey for the universal base, teal for the insert, blue for the frame, the roller and the
120 leaf springs.
"""
import os
import sys

import cadquery as cq

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(ROOT, "hardware", "cad"))
import film_scanner_parts as parts  # noqa: E402

COLOURS = {
    "deck": (0.47, 0.49, 0.55),
    "leg": (0.47, 0.49, 0.55),
    "insert": (0.13, 0.55, 0.55),
    "frame": (0.20, 0.33, 0.70),
    "roller": (0.20, 0.33, 0.70),
    "leaf": (0.20, 0.33, 0.70),
}

out = os.path.join(ROOT, "site", "static", "models")
os.makedirs(out, exist_ok=True)
for film, frame_name in (("35mm", "35mm_standard"), ("120", "120_6x6")):
    asm = cq.Assembly()
    for name, shape in parts.assembly(film, frame_name):
        r, g, b = COLOURS[name.split("_")[0]]
        asm.add(shape, name=name, color=cq.Color(r, g, b))
    path = os.path.join(out, f"assembly_{film}.glb")
    asm.export(path, "GLTF", tolerance=0.05, angularTolerance=0.2)
    print(path, os.path.getsize(path) // 1024, "KB")
