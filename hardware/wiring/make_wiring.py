"""Draw the scanner's wiring diagrams as SVG (standard library only).

Run:  python3 hardware/wiring/make_wiring.py
Writes, next to this script:
  wiring.svg          everything, the three push buttons too
  wiring-minimal.svg  what a scan needs: the stepper and the servo, no buttons
For the PNGs the docs show:
      rsvg-convert -w 2800 hardware/wiring/wiring.svg -o hardware/images/wiring.png
      rsvg-convert -w 2800 hardware/wiring/wiring-minimal.svg -o hardware/images/wiring-minimal.png

Pin assignments match firmware/film_scanner/film_scanner.ino. The buttons are optional:
the app moves the film itself, and an unwired button reads as not pressed.
"""
from pathlib import Path

W, H = 1400, 860
out: list[str] = []


def add(s: str) -> None:
    out.append(s)


def text(x, y, s, size=14, color="#1d2433", weight="normal", anchor="start", rotate=None,
         family="DejaVu Sans, Helvetica, Arial, sans-serif"):
    rot = f' transform="rotate({rotate} {x} {y})"' if rotate is not None else ""
    add(f'<text x="{x}" y="{y}" font-family="{family}" font-size="{size}" fill="{color}" '
        f'font-weight="{weight}" text-anchor="{anchor}"{rot}>{s}</text>')


def rect(x, y, w, h, fill, rx=0, stroke="none", sw=0):
    add(f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{rx}" fill="{fill}" '
        f'stroke="{stroke}" stroke-width="{sw}"/>')


def pin(x, y):
    rect(x - 5, y - 5, 10, 10, "#1b1b1b")
    rect(x - 2, y - 2, 4, 4, "#c9a227")


def wire(points, color, label=None, label_at=None):
    d = "M " + " L ".join(f"{x} {y}" for x, y in points)
    add(f'<path d="{d}" fill="none" stroke="#ffffff" stroke-width="9" '
        f'stroke-linecap="round" stroke-linejoin="round"/>')
    add(f'<path d="{d}" fill="none" stroke="{color}" stroke-width="5" '
        f'stroke-linecap="round" stroke-linejoin="round"/>')
    for x, y in (points[0], points[-1]):
        add(f'<circle cx="{x}" cy="{y}" r="4.5" fill="{color}" stroke="#ffffff" stroke-width="1.5"/>')
    if label:
        lx, ly = label_at
        text(lx, ly, label, 12, color, "bold")


# ------------------------------------------------------------------ colours
C = dict(gnd="#1d1d1d", v5="#d62828", in1="#e76f51", in2="#e9c46a", in3="#2a9d8f",
         in4="#3a86ff", servo="#f77f00", back="#8338ec", fwd="#06aed5", frame="#ff006e")

TOP_Y, BOT_Y = 345, 615
top = {"SCL": 450, "SDA": 470, "AREF": 490, "GND": 510, "13": 530, "12": 550, "11": 570,
       "10": 590, "9": 610, "8": 630, "7": 660, "6": 680, "5": 700, "4": 720, "3": 740,
       "2": 760, "1": 780, "0": 800}
bot = {"IOREF": 470, "RESET": 490, "3.3V": 510, "5V": 530, "GND ": 550, "GND  ": 570,
       "VIN": 590, "A0": 630, "A1": 650, "A2": 670, "A3": 690, "A4": 710, "A5": 730}
SX0, SX1, RAIL_GND, RAIL_5V = 300, 1380, 705, 745
IN = {"IN4": 960, "IN3": 980, "IN2": 1000, "IN1": 1020}
PWR = {"−": 1060, "+": 1080}
HDR_Y = 240


def title(buttons: bool) -> None:
    rect(0, 0, W, H, "#f7f8fa")
    if buttons:
        text(40, 52, "film-scanner — wiring", 26, weight="bold")
        text(40, 78, "Arduino Uno · 28BYJ-48 stepper + ULN2003 · SG90 servo · 3 push buttons",
             14, "#5a6275")
    else:
        text(40, 52, "film-scanner — wiring, minimal", 26, weight="bold")
        text(40, 78, "Arduino Uno · 28BYJ-48 stepper + ULN2003 · SG90 servo: all a scan needs",
             14, "#5a6275")


def arduino() -> None:
    UX0, UX1, UY0, UY1 = 360, 840, 330, 630
    rect(UX0 - 32, 360, 60, 62, "#b8bec8", 4)                     # USB-B
    rect(UX0 - 22, 540, 46, 52, "#2b2b2b", 6)                     # DC jack
    rect(UX0, UY0, UX1 - UX0, UY1 - UY0, "#00979c", 16, "#00777b", 3)
    rect(560, 440, 190, 56, "#1f2a2e", 4)                         # ATmega
    text(655, 474, "ATmega328P", 13, "#cfd8dc", anchor="middle")
    text(600, 545, "ARDUINO UNO", 26, "#ffffff", "bold", "middle")
    rect(440, TOP_Y - 8, 200, 16, "#111111", 2)
    rect(650, TOP_Y - 8, 160, 16, "#111111", 2)
    rect(460, BOT_Y - 8, 140, 16, "#111111", 2)
    rect(620, BOT_Y - 8, 120, 16, "#111111", 2)
    for name, x in top.items():
        pin(x, TOP_Y)
        text(x + 4, TOP_Y + 14, name.strip(), 10, "#ffffff", anchor="end", rotate=-90)
    for name, x in bot.items():
        pin(x, BOT_Y)
        text(x + 4, BOT_Y - 13, name.strip(), 10, "#ffffff", anchor="start", rotate=-90)


def power_rails() -> None:
    rect(SX0, 680, SX1 - SX0, 90, "#ffffff", 8, "#cfd4dc", 2)
    add(f'<line x1="{SX0 + 14}" y1="{RAIL_GND - 14}" x2="{SX1 - 14}" y2="{RAIL_GND - 14}" stroke="#1d4ed8" stroke-width="2"/>')
    add(f'<line x1="{SX0 + 14}" y1="{RAIL_5V + 14}" x2="{SX1 - 14}" y2="{RAIL_5V + 14}" stroke="#d62828" stroke-width="2"/>')
    for x in range(SX0 + 20, SX1 - 10, 20):
        for y in (RAIL_GND, RAIL_5V):
            rect(x - 3, y - 3, 6, 6, "#9aa3b2", 1)
    text(SX0 + 4, 672, "− GND rail", 12, "#1d4ed8", "bold")
    text(SX0 + 4, 790, "+ 5V rail", 12, "#d62828", "bold")
    text(SX0 + 76, 790, "· breadboard power rails, or any other way of joining the wires", 12, "#5a6275")
    wire([(bot["5V"], BOT_Y), (bot["5V"], RAIL_5V)], C["v5"], "5V", (bot["5V"] - 26, 668))
    wire([(bot["GND "], BOT_Y), (bot["GND "], RAIL_GND)], C["gnd"], "GND", (bot["GND "] + 8, 668))


def stepper() -> None:
    BX0, BX1, BY0, BY1 = 920, 1110, 120, 250
    rect(BX0, BY0, BX1 - BX0, BY1 - BY0, "#1f7a4d", 10, "#145c39", 3)
    rect(945, 150, 100, 40, "#1b1b1b", 3)
    text(995, 175, "ULN2003", 13, "#e5e7eb", anchor="middle")
    for lx in (1046, 1061, 1076, 1091):                           # LEDs A-D
        add(f'<circle cx="{lx}" cy="140" r="5" fill="#ff4d4d" stroke="#7f1d1d" stroke-width="1"/>')
    text(995, 210, "driver board", 11, "#d1fae5", anchor="middle")
    for name, x in {**IN, **PWR}.items():
        pin(x, HDR_Y)
        text(x, HDR_Y - 12, name, 10, "#ffffff", anchor="middle")
    rect(1040, 194, 60, 16, "#facc15", 3)                         # power jumper
    text(1070, 207, "jumper ON", 8, "#1d2433", "bold", "middle")
    # motor connector (white) on the right edge
    rect(BX1 - 6, 152, 16, 70, "#f3f4f6", 2, "#9ca3af", 1)

    # 28BYJ-48 motor
    MX, MY = 1250, 186
    for i, col in enumerate(("#3a86ff", "#ff70a6", "#ffd60a", "#f77f00", "#d62828")):
        y = 160 + i * 13
        add(f'<path d="M {BX1 + 10} {y} C {BX1 + 40} {y}, {MX - 90} {MY - 26 + i * 13}, {MX - 66} {MY - 26 + i * 13}" '
            f'fill="none" stroke="{col}" stroke-width="3"/>')
    rect(MX - 92, MY - 8, 184, 16, "#9ca3af", 8)                  # mounting ears
    add(f'<circle cx="{MX - 80}" cy="{MY}" r="4" fill="#f7f8fa"/><circle cx="{MX + 80}" cy="{MY}" r="4" fill="#f7f8fa"/>')
    add(f'<circle cx="{MX}" cy="{MY}" r="62" fill="#c3c8d0" stroke="#7b8494" stroke-width="3"/>')
    add(f'<circle cx="{MX}" cy="{MY - 22}" r="12" fill="#e5e7eb" stroke="#7b8494" stroke-width="2"/>')
    text(MX, MY + 30, "28BYJ-48", 13, "#1d2433", "bold", "middle")

    # stepper signal wires: rightmost pin turns lowest, so nothing crosses
    for (pin_name, in_name, color, turn_y) in (("4", "IN1", C["in1"], 318), ("5", "IN2", C["in2"], 303),
                                               ("6", "IN3", C["in3"], 288), ("7", "IN4", C["in4"], 273)):
        x0, x1 = top[pin_name], IN[in_name]
        wire([(x0, TOP_Y), (x0, turn_y), (x1, turn_y), (x1, HDR_Y)], color)
    text(650, 236, "D4→IN1 · D5→IN2 · D6→IN3 · D7→IN4", 12, "#1d2433", "bold")

    # driver power to the rails
    wire([(PWR["−"], HDR_Y), (PWR["−"], RAIL_GND)], C["gnd"])
    wire([(PWR["+"], HDR_Y), (PWR["+"], RAIL_5V)], C["v5"])


def servo() -> None:
    SV_X0, SV_Y0 = 1160, 470
    rect(SV_X0, SV_Y0, 120, 62, "#1e5aa8", 6, "#163f75", 3)
    rect(SV_X0 - 16, SV_Y0 + 22, 152, 10, "#1e5aa8", 3)            # ears
    add(f'<circle cx="{SV_X0 + 30}" cy="{SV_Y0 + 31}" r="14" fill="#f3f4f6" stroke="#9ca3af" stroke-width="2"/>')
    rect(SV_X0 + 26, SV_Y0 + 4, 8, 54, "#f9fafb", 4, "#9ca3af", 1)   # horn
    text(SV_X0 + 82, SV_Y0 + 38, "SG90", 15, "#ffffff", "bold", "middle")
    CON_X, CON_Y = 1320, 570
    rect(CON_X - 8, CON_Y - 6, 46, 14, "#1b1b1b", 2)                # servo connector
    for i, col in enumerate(("#6b3e26", "#d62828", "#f77f00")):
        cx = CON_X + i * 15
        add(f'<path d="M {SV_X0 + 120} {SV_Y0 + 44 + i * 6} C {CON_X - 10} {SV_Y0 + 44 + i * 6}, {cx} {CON_Y - 50}, {cx} {CON_Y - 6}" '
            f'fill="none" stroke="{col}" stroke-width="3"/>')
    text(1140, SV_Y0 - 14, "brown GND · red 5V · orange signal", 11, "#5a6275")

    wire([(CON_X, CON_Y + 8), (CON_X, RAIL_GND)], C["gnd"])
    wire([(CON_X + 15, CON_Y + 8), (CON_X + 15, RAIL_5V)], C["v5"])
    # D9 goes over the top of everything to the servo's signal wire
    wire([(top["9"], TOP_Y), (top["9"], 104), (1360, 104), (1360, 440), (CON_X + 30, 440), (CON_X + 30, CON_Y - 6)],
         C["servo"], "D9 → servo signal", (1180, 98))


def button(cx, cy, name, color):
    rect(cx - 20, cy - 20, 40, 40, "#374151", 5)
    add(f'<circle cx="{cx}" cy="{cy}" r="11" fill="{color}" stroke="#111827" stroke-width="2"/>')
    text(cx - 30, cy + 5, name, 13, color, "bold", "end")


def buttons() -> None:
    BTN_Y = 190
    row = (("BACK", "10", 210, C["back"], 112), ("FWD", "11", 340, C["fwd"], 131),
           ("FRAME", "12", 470, C["frame"], 150))
    for name, d, bx, color, hy in row:
        button(bx, BTN_Y, name, color)
        wire([(top[d], TOP_Y), (top[d], hy), (bx, hy), (bx, BTN_Y - 20)], color)
        text(bx + 26, BTN_Y - 26, f"D{d}", 11, color, "bold")
    # shared ground for the buttons, to the GND pin next to D13
    GND_Y = 262
    for _, _, bx, _, _ in row:
        wire([(bx, BTN_Y + 20), (bx, GND_Y)], C["gnd"])
    wire([(210, GND_Y), (top["GND"], GND_Y), (top["GND"], TOP_Y)], C["gnd"], "GND", (top["GND"] - 50, GND_Y + 18))
    text(120, 296, "No resistors needed:", 12, "#5a6275")
    text(120, 312, "the firmware enables the Uno's pull-ups.", 12, "#5a6275")

    # inset: 4-leg button
    IX, IY = 40, 420
    rect(IX, IY, 270, 230, "#ffffff", 10, "#cfd4dc", 2)
    text(IX + 16, IY + 28, "4-leg push buttons", 15, weight="bold")
    bx, by = IX + 90, IY + 120
    rect(bx - 42, by - 42, 84, 84, "#374151", 8)
    add(f'<circle cx="{bx}" cy="{by}" r="22" fill="#9ca3af" stroke="#111827" stroke-width="2"/>')
    legs = {"a": (bx - 52, by - 34), "b": (bx + 52, by - 34), "c": (bx - 52, by + 34), "d": (bx + 52, by + 34)}
    for lx, ly in legs.values():
        rect(lx - 9, ly - 4, 18, 8, "#c0c4cc", 2)
    for leg in ("a", "d"):
        lx, ly = legs[leg]
        add(f'<circle cx="{lx}" cy="{ly}" r="9" fill="none" stroke="#16a34a" stroke-width="3"/>')
    text(IX + 16, IY + 182, "Two pairs of legs are joined inside.", 12, "#5a6275")
    text(IX + 16, IY + 200, "Diagonal legs (green) always go", 12, "#16a34a", "bold")
    text(IX + 16, IY + 216, "through the switch: use those.", 12, "#16a34a", "bold")


def draw(with_buttons: bool) -> str:
    out.clear()
    title(with_buttons)
    arduino()
    power_rails()
    stepper()
    servo()
    if with_buttons:
        buttons()
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" viewBox="0 0 {W} {H}">\n'
            + "\n".join(out) + "\n</svg>\n")


for name, with_buttons in (("wiring.svg", True), ("wiring-minimal.svg", False)):
    path = Path(__file__).with_name(name)
    path.write_text(draw(with_buttons))
    print("wrote", path)
