"""
Multi-format film scanner, printable parts (CadQuery).

Run:  pip install cadquery   then   python film_scanner_parts.py
Writes STEP (editable in Fusion / FreeCAD / Onshape) and STL (ready to slice)
for every part, plus assembly_35mm.step and assembly_120.step.

How it is split
  deck            universal base: motor wall, servo wall, roller support, guides
  leg             x2, the deck stands on them, the light slides in underneath
  insert_<film>   the film bed for one film width (35mm or 120). Slides into the deck.
  frame_<format>  pressure frame for one frame size. Its window is also the mask.
  roller_<film>   sprocket for 35mm, O-ring roller for 120 (2 O-rings, 10 mm inner diameter, 2 or 2.5 mm thick)
  leaf_120_oring<thickness>
                  x2, a bowed spring that lies in the 120 insert under each O-ring and
                  presses the film up against it. One for each O-ring thickness

Axes: X = film travel (left to right), Y = across the film (+Y is the back),
Z = up. Z = 0 is the top of the deck. The film lies INSERT_T above it.
All sizes in mm. Change the parameters below and re-run.
"""
import math
import os
import cadquery as cq

# ---------------------------------------------------------------- parameters
# Your light (measure your CineStill light and change these)
LIGHT_HEIGHT = 20.0      # thickness of the light lying flat
LIGHT_GAP = 12.0         # gap between light surface and film (keeps dust out of focus)

# Deck
DECK_X0, DECK_X1 = -120.0, 120.0     # 240 mm long: 220 mm clear between the legs for the light
DECK_Y0, DECK_Y1 = -46.0, 80.0       # 126 mm deep
DECK_T = 4.0
OPEN_X, OPEN_Y = 50.0, 31.0          # half sizes of the light opening (fits the 6x9 window)

# Inserts (film beds)
INSERT_T = 2.0
BRIDGE = 8.0                         # solid strip kept at the ends and beside the window
RELIEF_MARGIN = 1.25                 # the relief cut-outs stop this far inside the picture height
BAND_XS = ((-93.0, -75.0),)          # full-width band on narrow inserts, it runs in the deck guides
SHIELD_X0, SHIELD_X1 = -52.0, 58.0   # thin full-width skirt on narrow inserts: covers the deck's light opening
SHIELD_T = 0.8                       # print the inserts in a dark filament so this skirt blocks the light
INSERT_HALF_W = 35.5
FILM_GAP_X0, FILM_GAP_X1, FILM_GAP_Y = 97.0, 108.0, 33.0   # openings in the deck past each end of the insert
GUIDE_X0, GUIDE_X1 = -90.0, -50.0    # the deck's two left guides, one each side of the insert
GUIDE_W, GUIDE_H, GUIDE_GAP = 2.5, 2.0, 0.25   # their width and height, and their play to the insert
LOCK_FLOOR = 1.0                     # plastic left under the locking pin holes in the deck
# The insert must not slide back out. On 35mm two locking pins (1.75 mm filament) go through
# the insert into the deck's blind holes at y = +/-LOCK_Y. 120 film is wider than those holes
# are apart: a pin there stands in its path. So the 120 insert has an ear on each side instead:
# a flat tab, as thick as the insert and as the deck's guides are high, that sits on the deck
# right past the end of the guide. Sliding in, the ears ride on top of the guides and lift the
# insert's left end; home, they drop behind the guides' ends. Lift that end to take it out.
LOCK_X, LOCK_Y, LOCK_D = -80.0, 29.0, 2.2
LOCK_PLAY = 0.3                      # room between an ear and the end of its guide, with the insert home
EAR_LEN, EAR_RAMP = 6.0, 1.5         # ears: length along the film, and the slope under their leading edge that climbs the guide
INSERT_X0, INSERT_X1 = -95.0, 93.3
RAIL_W, RAIL_H = 2.5, 1.0
FILM_T = 0.13
PIN_HOLE = 2.0                       # hinge pin = a piece of 1.75 mm filament; tight in the insert so it stays put
PIN_FREE = 2.4                       # looser hole in the pressure frame so it swings freely
HINGE_Z = 5.0                        # hinge axis above the film
BARREL_R = 2.4                       # hinge barrel radius: its underside clears the film by about 2.5 mm
RAIL_CLEAR = 1.0                     # the rails are this much further apart than the film is wide
FLARE_LEN, FLARE = 8.0, 1.2          # rail ends open out like a funnel so the film finds its way in

# Along the film, each window shows this much beyond both sides of a centered picture:
# the software finds the frame from the unexposed gaps, so the mask must not hide them.
# It is the whole gap plus 1.5 mm of the neighbouring frames, so each gap has an edge on
# both sides: on thin negatives the picture next to a gap can be as clear as the gap, and
# a whole gap is what the film's base is measured in. 35mm gaps are 2 mm. 120 gaps depend
# on the camera: the pitches in src/formats.rs count on 4.5 to 6 mm.
GAP_SHOW = {"35mm": 3.5, "120": 7.5}

FRAMES = {
    # name: (film, window W along the film, window H across)
    "35mm_standard": ("35mm", 36.0 + 2 * GAP_SHOW["35mm"], 24.5),     # 24x36
    "35mm_panoramic": ("35mm", 65.0 + 2 * GAP_SHOW["35mm"], 24.5),    # 24x65 (XPan)
    "120_6x45": ("120", 41.5 + 2 * GAP_SHOW["120"], 56.5),
    "120_6x6": ("120", 56.0 + 2 * GAP_SHOW["120"], 56.5),
    "120_6x7": ("120", 69.5 + 2 * GAP_SHOW["120"], 56.5),
    "120_6x9": ("120", 84.0 + 2 * GAP_SHOW["120"], 56.5),
}
FILMS = {
    # film width, largest window (W along film, H across), hinge position, perforated?
    # Each hinge sits far enough left that the film's widest window stops short of the
    # frame's hinge ramp.
    "35mm": dict(film_w=35.0, win=(FRAMES["35mm_panoramic"][1], 24.5), hinge_x=-46.0, perforated=True),
    "120": dict(film_w=61.7, win=(FRAMES["120_6x9"][1], 56.5), hinge_x=-58.0, perforated=False),
}

# Pressure frame
FRAME_T = 2.0
FRAME_SIDE_GAP = 0.4                 # gap between the frame and each rail
TAB_X0, TAB_X1 = 18.0, 27.0          # lift arm position (fixed, the servo is on the deck)
TAB_Y1 = 44.0
TAB_Z0 = 4.0                         # underside of the lift arm above the frame bottom
TAB_T = 2.0

# Servo SG90 (shaft along -X, lying on the deck behind the film)
SERVO_WALL_X0, SERVO_WALL_X1 = 29.6, 32.6
SERVO_SHAFT_Y, SERVO_SHAFT_Z = 52.0, 6.1
SERVO_BODY_L, SERVO_BODY_W = 23.0, 12.5   # real servo is 22.5 x 12.2
SERVO_SHAFT_FROM_END = 5.9
SERVO_TOP_GAP = 1.0                  # room above the servo: the top of the cut-out is a printed bridge and may sag a little
SERVO_EAR_HOLE_OFFSET = 2.4
SERVO_SCREW = 2.0                    # pilot hole for the screws that come with the servo

# Rollers + 28BYJ-48 stepper
ROLLER_X = 70.0
PERF_PITCH = 4.75
PERF_ROW_Y = 14.1                    # 35mm perforation row centre, from film centre
TEETH = 10                           # 10 teeth = 47.5 mm per turn
HUB_R = TEETH * PERF_PITCH / (2 * math.pi) - 0.07
SHAFT_H = HUB_R + FILM_T             # roller axis above the film
SHAFT_Z = INSERT_T + SHAFT_H         # roller axis above the deck
TOOTH_T, TOOTH_A, TOOTH_H = 1.1, 1.6, 0.9   # along the film, across it, height. Film holes are 1.98 x 2.79
TOOTH_TAPER = 0.4                    # each tooth narrows towards its tip so it lets go of the film
LIP_RISE = 0.6          # the lip underside rises this much from the rail to its tip
LIP_TOP = 2.5           # top of the lips above the film bed (must pass under the roller core)
LIP_LEAD = 3.0          # length of the lead-in ramp at each end of a lip
LIP, LIP_GAP, LIP_LEN = 2.0, 1.1, 12.0   # hold-down lips beside the sprocket: they stop the film following the teeth
DISC_HALF_W = 3.0
DISC_OUTER = 1.3        # disc width on the outer side of the tooth row (keeps clear of the insert lips)
DISC_DROP = 0.5         # disc radius reduction: clearance between disc and film bed
CORE_R = 4.5
ROLLER_Y0, ROLLER_Y1 = -31.0, 35.5   # roller body, back end takes the motor shaft
STUB_R, STUB_Y0 = 2.5, -46.0         # front axle stub, runs in the front support
ORING_ID, ORING_CS = 10.0, 2.5       # O-rings the 120 roller's grooves are sized for: 10 mm inner diameter x 2.5 mm thick
ORING_SQUEEZE = 0.2                  # how far such an O-ring reaches into a film lying flat on the bed
GROOVE_DEPTH = 1.0                   # how deep the O-ring sits in its wheel
GROOVE_R = SHAFT_H - FILM_T + ORING_SQUEEZE - ORING_CS   # radius at the bottom of each groove
WHEEL_Y = 29.4                       # 120 O-rings ride on the film margins only
# Leaf springs of the 120 insert, one under each O-ring. The roller's height above the bed
# is fixed, and no printed part holds it to a fraction of a millimetre: pressed against
# the bare bed, an O-ring grips on one scanner and slips on the next. So the bed is cut
# away under each O-ring and a bowed leaf pushes the film up instead, and gives way by as
# much as the parts are out. The leaf is thin, so it is soft and has a long travel: the
# roller's play (its front stub can rise STUB_GAP) changes its push by a fraction only.
# A thinner O-ring stands higher above the bed, so each O-ring thickness gets its own leaf,
# with a crown high enough that its O-ring presses it down by LEAF_PRESS.
LEAF_L, LEAF_W = 34.0, 3.0           # length along the film, width across it (the margin under the O-ring)
LEAF_T = 0.8                         # thickness: about 0.5 N per mm it is pressed down, and it goes with the cube of this.
                                     # Keep it under INSERT_T - LEDGE_T, or the leaf's ends stand proud of the bed
LEAF_PRESS = 1.3                     # how far its O-ring presses the crown of a free leaf down (film included)
LEAF_ORINGS = (2.0, 2.5)             # O-ring thicknesses a leaf is made for. Inner diameter ORING_ID; 9 mm needs no other leaf
LEAF_GAP = 0.2                       # play of the leaf in its pocket, on each side
LEAF_END_GAP = 0.5                   # and at each end: a leaf gets longer as it is pressed flat
LEDGE_T, LEDGE_LEN = 0.4, 3.5        # ledges left at the ends of each pocket: the leaf's feet stand on them
MOTOR_WALL_Y0, MOTOR_WALL_Y1 = 36.0, 39.0
MOTOR_EAR_SPACING = 35.0
MOTOR_EAR_HOLE = 4.2
MOTOR_CENTRE_ABOVE_SHAFT = 8.0
MOTOR_BOSS_HOLE = 10.0
SHAFT_D, SHAFT_FLAT = 5.35, 3.35     # D-shaped hole; real shaft is 5.0 with 3.0 across the flats (push fit)
SHAFT_ROUND_IN = 2.0                 # the hole starts round: the shaft's flats stop before its base
SHAFT_DEPTH = 8.0
POST_Y0, POST_Y1 = -45.0, -41.0      # front roller support
STUB_GAP = 0.3                       # radial play of the roller stub in its support hole

# Legs
LEG_W = 10.0
PEG_D, PEG_H = 5.0, 3.5
PEG_GAP = 0.15                       # radial gap of the leg pegs in the deck: a firm push fit
LEG_H = LIGHT_HEIGHT + LIGHT_GAP


def box(x0, x1, y0, y1, z0, z1):
    return cq.Workplane("XY").box(x1 - x0, y1 - y0, z1 - z0, centered=False).translate((x0, y0, z0))


def cyl_y(x, z, r, y0, y1):
    """Cylinder along Y."""
    return cq.Workplane("XZ").center(x, z).circle(r).extrude(-(y1 - y0)).translate((0, y0, 0))


def cyl_z(x, y, r, z0, z1):
    return cq.Workplane("XY").center(x, y).circle(r).extrude(z1 - z0).translate((0, 0, z0))


leg_peg_xs = (DECK_X0 + LEG_W / 2, DECK_X1 - LEG_W / 2)
leg_peg_ys = (DECK_Y0 + 15, DECK_Y1 - 15)


# ---------------------------------------------------------------- deck (universal)
def deck():
    p = box(DECK_X0, DECK_X1, DECK_Y0, DECK_Y1, -DECK_T, 0)
    p = p.cut(box(-OPEN_X, OPEN_X, -OPEN_Y, OPEN_Y, -DECK_T - 1, 1))

    # guide lips the insert slides between, and an end stop on the right
    g = INSERT_HALF_W + GUIDE_GAP
    p = p.union(box(GUIDE_X0, GUIDE_X1, g, g + GUIDE_W, 0, GUIDE_H))
    p = p.union(box(GUIDE_X0, GUIDE_X1, -g - GUIDE_W, -g, 0, GUIDE_H))
    p = p.union(box(25, 55, -g - GUIDE_W, -g, 0, GUIDE_H))
    p = p.union(box(INSERT_X1 + 0.2, INSERT_X1 + 1.7, -12, 12, 0, INSERT_T - 0.2))   # just below the film bed
    # beyond the insert the deck is opened up and lowered under the film, so the film never drags on it
    for sx in (1, -1):
        xa, xb = sorted((sx * FILM_GAP_X0, sx * FILM_GAP_X1))
        p = p.cut(box(xa, xb, -FILM_GAP_Y, FILM_GAP_Y, -DECK_T - 1, 1))
        xa, xb = sorted((sx * (FILM_GAP_X1 - 0.01), sx * (DECK_X1 + 1)))
        p = p.cut(box(xa, xb, -FILM_GAP_Y, FILM_GAP_Y, -1.5, 1))

    # servo wall with U cut-out for the body and two screw holes
    body_y0 = SERVO_SHAFT_Y - SERVO_SHAFT_FROM_END
    body_y1 = body_y0 + SERVO_BODY_L
    p = p.union(box(SERVO_WALL_X0, SERVO_WALL_X1, body_y0 - 8, body_y1 + 8, 0, 20))
    p = p.cut(box(SERVO_WALL_X0 - 1, SERVO_WALL_X1 + 1, body_y0, body_y1, 0, SERVO_BODY_W + SERVO_TOP_GAP))
    for y in (body_y0 - SERVO_EAR_HOLE_OFFSET, body_y1 + SERVO_EAR_HOLE_OFFSET):
        p = p.cut(cq.Workplane("YZ").center(y, SERVO_SHAFT_Z).circle(SERVO_SCREW / 2)
                  .extrude(10).translate((SERVO_WALL_X0 - 2, 0, 0)))
    p = p.union(cq.Workplane("XZ").polyline([(SERVO_WALL_X0 - 8, 0), (SERVO_WALL_X0, 0), (SERVO_WALL_X0, 18)]).close()
                .extrude(-3).translate((0, body_y1 + 5, 0)))

    # stepper wall: motor bolts to the back face, shaft comes through to the front
    motor_cz = SHAFT_Z + MOTOR_CENTRE_ABOVE_SHAFT
    p = p.union(box(ROLLER_X - 25, ROLLER_X + 25, MOTOR_WALL_Y0, MOTOR_WALL_Y1, 0, motor_cz + 8))
    for x, depth in ((ROLLER_X - 25, 6), (ROLLER_X + 22, 10)):
        p = p.union(cq.Workplane("YZ").polyline([(MOTOR_WALL_Y1, 0), (MOTOR_WALL_Y1 + depth, 0), (MOTOR_WALL_Y1, motor_cz)])
                    .close().extrude(3).translate((x, 0, 0)))
    p = p.cut(cyl_y(ROLLER_X, SHAFT_Z, MOTOR_BOSS_HOLE / 2, MOTOR_WALL_Y0 - 1, MOTOR_WALL_Y1 + 1))
    for dx in (-MOTOR_EAR_SPACING / 2, MOTOR_EAR_SPACING / 2):
        p = p.cut(cyl_y(ROLLER_X + dx, motor_cz, MOTOR_EAR_HOLE / 2, MOTOR_WALL_Y0 - 1, MOTOR_WALL_Y1 + 1))

    # front roller support: the roller's stub runs in this hole
    p = p.union(box(ROLLER_X - 7, ROLLER_X + 7, POST_Y0, POST_Y1, 0, SHAFT_Z + 6))
    p = p.cut(cyl_y(ROLLER_X, SHAFT_Z, STUB_R + STUB_GAP, POST_Y0 - 1, POST_Y1 + 1))

    # locking pin holes: blind, a 1 mm floor stops the pin dropping through
    for s in (1, -1):
        p = p.cut(cyl_z(LOCK_X, s * LOCK_Y, LOCK_D / 2, -DECK_T + LOCK_FLOOR, 0.1))

    # leg peg holes
    for x in leg_peg_xs:
        for y in leg_peg_ys:
            p = p.cut(cyl_z(x, y, PEG_D / 2 + PEG_GAP, -DECK_T - 1, 0.1))
    return p


# ---------------------------------------------------------------- inserts
# modelled with the film surface at z = 0 (bottom at -INSERT_T)
def insert(film):
    f = FILMS[film]
    rail_in = (f["film_w"] + RAIL_CLEAR) / 2
    k0 = rail_in + 0.3
    k1 = min(k0 + 5, INSERT_HALF_W)
    w, h = f["win"]
    # body only as wide as the film path needs; two cross bands reach the deck guides
    body = min(INSERT_HALF_W, k1 + 1)
    p = box(INSERT_X0, INSERT_X1, -body, body, -INSERT_T, 0)
    if body < INSERT_HALF_W:
        for x0, x1 in BAND_XS:
            p = p.union(box(x0, x1, -INSERT_HALF_W, INSERT_HALF_W, -INSERT_T, 0))
        p = p.union(box(SHIELD_X0, SHIELD_X1, -INSERT_HALF_W, INSERT_HALF_W, -INSERT_T, -INSERT_T + SHIELD_T))
    # edge rails, interrupted under the roller
    for x0, x1 in ((INSERT_X0, ROLLER_X - 10), (ROLLER_X + 10, INSERT_X1)):
        for s in (1, -1):
            a, b = s * rail_in, s * (rail_in + RAIL_W)
            pts = [(x0, a + s * FLARE), (x0 + FLARE_LEN, a), (x1 - FLARE_LEN, a), (x1, a + s * FLARE), (x1, b), (x0, b)]
            p = p.union(cq.Workplane("XY").polyline(pts).close().extrude(RAIL_H))
    # hold-down lips before and after the sprocket: a small roof over each film edge
    if f["perforated"]:
        for xa, xb in ((ROLLER_X - 10 - LIP_LEN, ROLLER_X - 10), (ROLLER_X + 10, ROLLER_X + 10 + LIP_LEN)):
            for s in (1, -1):
                y0, y1 = sorted((s * (rail_in + FLARE), s * (rail_in + RAIL_W)))
                p = p.union(box(xa, xb, y0, y1, 0, LIP_TOP))
                # roof: underside rises from LIP_GAP at the rail to LIP_GAP + LIP_RISE at its tip
                prof = [(s * rail_in, LIP_GAP), (s * (rail_in - LIP), LIP_GAP + LIP_RISE), (s * (rail_in - LIP), LIP_TOP),
                        (s * (rail_in + RAIL_W), LIP_TOP), (s * (rail_in + RAIL_W), LIP_GAP)]
                roof = cq.Workplane("YZ").polyline(prof).close().extrude(xb - xa).translate((xa, 0, 0))
                # lead-in at both ends so the film's leading edge is guided under instead of hitting a wall
                y0, y1 = sorted((s * (rail_in - LIP - 1), s * (rail_in + FLARE)))
                for xe, d in ((xa, 1), (xb, -1)):
                    wedge = [(xe - d, LIP_GAP - 0.1), (xe + d * LIP_LEAD, LIP_GAP - 0.1), (xe - d, LIP_TOP - 0.3)]
                    roof = roof.cut(cq.Workplane("XZ").polyline(wedge).close().extrude(-(y1 - y0)).translate((0, y0, 0)))
                p = p.union(roof)
    # hinge knuckles
    for s in (1, -1):
        y0, y1 = sorted((s * k0, s * k1))
        p = p.union(box(f["hinge_x"] - 4, f["hinge_x"] + 4, y0, y1, 0, HINGE_Z + 3))
    p = p.cut(cyl_y(f["hinge_x"], HINGE_Z, PIN_HOLE / 2, -40, 40))
    # window
    p = p.cut(box(-w / 2, w / 2, -h / 2, h / 2, -INSERT_T - 1, 1))
    # relief cut-outs: the film rides on its margins only, so the picture area never
    # touches plastic. They sit over solid deck, so no light comes through them.
    # The right end of each cut-out is a ramp so the film's leading edge cannot catch.
    relief = h / 2 - RELIEF_MARGIN
    edge = max(w / 2 + BRIDGE, OPEN_X + 1)   # stay clear of the deck's light opening
    for x0, x1 in ((INSERT_X0 + BRIDGE, -edge), (edge, ROLLER_X - 12)):
        if x1 - x0 < 6:
            continue
        prof = [(x0, -INSERT_T - 1), (x1 - 3, -INSERT_T - 1), (x1 - 3, -INSERT_T + 0.6), (x1, 0), (x1, 0.1), (x0, 0.1)]
        p = p.cut(cq.Workplane("XZ").polyline(prof).close().extrude(-2 * relief).translate((0, -relief, 0)))
    if f["perforated"]:
        # slots for the sprocket teeth, open to the right so the insert can slide in under the sprocket
        for s in (1, -1):
            p = p.cut(box(ROLLER_X - 12, INSERT_X1 + 1, s * PERF_ROW_Y - 1.6, s * PERF_ROW_Y + 1.6, -INSERT_T - 1, 0.1))
    else:
        # a pocket under each O-ring for its leaf spring: cut through, but for a ledge at each
        # end that the leaf's feet stand on. Under the O-ring there is the leaf and nothing else.
        x0, x1 = ROLLER_X - LEAF_L / 2 - LEAF_END_GAP, ROLLER_X + LEAF_L / 2 + LEAF_END_GAP
        for s in (1, -1):
            y0, y1 = sorted((s * (WHEEL_Y - LEAF_W / 2 - LEAF_GAP), s * (WHEEL_Y + LEAF_W / 2 + LEAF_GAP)))
            p = p.cut(box(x0, x1, y0, y1, -INSERT_T + LEDGE_T, 0.1))
            p = p.cut(box(x0 + LEDGE_LEN, x1 - LEDGE_LEN, y0, y1, -INSERT_T - 1, 0.1))
    if rail_in + RAIL_W < LOCK_Y - LOCK_D / 2:
        # locking pin holes, they line up with the ones in the deck when the insert is against its end stop
        for s in (1, -1):
            p = p.cut(cyl_z(LOCK_X, s * LOCK_Y, LOCK_D / 2, -INSERT_T - 1, 3))
    else:
        # locking ears, resting against the ends of the deck's guides
        xa, xb = GUIDE_X1 + LOCK_PLAY, GUIDE_X1 + LOCK_PLAY + EAR_LEN
        prof = [(xa, -INSERT_T), (xb - EAR_RAMP, -INSERT_T), (xb, -INSERT_T + EAR_RAMP), (xb, 0), (xa, 0)]
        for s in (1, -1):
            y0, y1 = sorted((s * INSERT_HALF_W, s * (INSERT_HALF_W + GUIDE_GAP + GUIDE_W)))
            p = p.union(cq.Workplane("XZ").polyline(prof).close().extrude(-(y1 - y0)).translate((0, y0, 0)))
    return p


# ---------------------------------------------------------------- pressure frames
# modelled with the bottom at z = 0 (printing orientation)
def pressure_frame(name):
    film, w, h = FRAMES[name]
    f = FILMS[film]
    fw = f["film_w"] + RAIL_CLEAR - 2 * FRAME_SIDE_GAP
    hx = f["hinge_x"]
    x1 = max(f["win"][0] / 2 + 6, TAB_X1 + 1)
    hz = HINGE_Z - FILM_T
    # The hinge barrel sits high above the film and joins the flat frame through a 45 degree
    # ramp, so the film's leading edge slides in under the frame instead of butting against it.
    k = BARREL_R * 0.7071
    prof = [(hx + k + (hz - k), 0), (x1, 0), (x1, FRAME_T), (hx + k + (hz + k - FRAME_T) * 1.3, FRAME_T),
            (hx + k, hz + k), (hx, hz), (hx + k, hz - k)]
    p = cq.Workplane("XZ").polyline(prof).close().extrude(-fw).translate((0, -fw / 2, 0))
    p = p.union(cyl_y(hx, hz, BARREL_R, -fw / 2, fw / 2))
    p = p.cut(cyl_y(hx, hz, PIN_FREE / 2, -40, 40))
    # lift arm: a post on the back border, an arm reaching back over the servo horn
    post_y0 = max(h, f["win"][1]) / 2 + 0.5
    p = p.union(box(TAB_X0, TAB_X1, post_y0, fw / 2, FRAME_T, TAB_Z0 + TAB_T))
    p = p.union(box(TAB_X0, TAB_X1, post_y0, TAB_Y1, TAB_Z0, TAB_Z0 + TAB_T))
    p = p.cut(box(-w / 2, w / 2, -h / 2, h / 2, -1, FRAME_T + 1))
    return p


# ---------------------------------------------------------------- rollers
# modelled with the axis along Y through the origin
def roller(film):
    s = cyl_y(0, 0, CORE_R, ROLLER_Y0, ROLLER_Y1)
    s = s.union(cyl_y(0, 0, CORE_R + 1.5, ROLLER_Y1 - SHAFT_DEPTH - 4, ROLLER_Y1))   # thicker around the shaft
    s = s.union(cyl_y(0, 0, STUB_R, STUB_Y0, ROLLER_Y0))
    if FILMS[film]["perforated"]:
        for row in (PERF_ROW_Y, -PERF_ROW_Y):
            # The disc stops short of the insert's hold-down lips on its outer side and sits
            # DISC_DROP above the film, so the insert slides under it without rubbing.
            out = 1 if row > 0 else -1
            ya, yb = sorted((row - out * DISC_HALF_W, row + out * DISC_OUTER))
            s = s.union(cyl_y(0, 0, HUB_R - DISC_DROP, ya, yb))
            for i in range(TEETH):
                th = TOOTH_H + DISC_DROP + 0.5
                t = (cq.Workplane("XY").box(TOOTH_T, TOOTH_A, th)
                     .edges("|Y and >Z").chamfer(TOOTH_TAPER)
                     .translate((0, row, HUB_R + TOOTH_H - th / 2))
                     .rotate((0, 0, 0), (0, 1, 0), 360.0 / TEETH * i))
                s = s.union(t)
    else:
        # two grooved wheels on the film margins, one O-ring in each groove
        groove_w = ORING_CS + 0.2
        for y in (WHEEL_Y, -WHEEL_Y):
            s = s.union(cyl_y(0, 0, GROOVE_R + GROOVE_DEPTH, y - groove_w / 2 - 1.2, y + groove_w / 2 + 1.2))
            s = s.cut(cyl_y(0, 0, GROOVE_R + GROOVE_DEPTH + 1, y - groove_w / 2, y + groove_w / 2)
                      .cut(cyl_y(0, 0, GROOVE_R, y - groove_w, y + groove_w)))
    d = (cq.Workplane("XZ").circle(SHAFT_D / 2).extrude(-SHAFT_DEPTH - 1)
         .intersect(cq.Workplane("XZ").rect(SHAFT_D + 1, SHAFT_FLAT).extrude(-SHAFT_DEPTH - 1))
         .translate((0, ROLLER_Y1 - SHAFT_DEPTH, 0)))
    s = s.cut(d)
    return s.cut(cyl_y(0, 0, SHAFT_D / 2 + 0.2, ROLLER_Y1 - SHAFT_ROUND_IN, ROLLER_Y1 + 1))


# ---------------------------------------------------------------- leaf springs (120)
def oring_low(cs):
    """How far the lowest point of an O-ring ORING_ID x cs on the roller stands above the bed.
    Stretched onto its groove the O-ring gets thinner, and keeps its volume."""
    assert 2 * GROOVE_R >= ORING_ID, "the O-rings must be stretched onto their grooves, or they slip on the roller"
    v, c = cs * cs * (ORING_ID + cs), cs
    for _ in range(50):
        c = math.sqrt(v / (2 * GROOVE_R + c))
    return SHAFT_H - GROOVE_R - c


def leaf_name(cs):
    return "leaf_120_oring" + f"{cs:g}".replace(".", "_")


# modelled lying along X, crown up, feet at z = 0: an arc of constant thickness
def leaf(cs=ORING_CS, press=LEAF_PRESS):
    """The leaf for O-rings cs thick: its O-ring presses its crown down by `press`."""
    assert cs <= ORING_CS, "the roller's grooves are sized for ORING_CS: a thicker O-ring needs a new roller"
    a = LEAF_L / 2
    # how much a free leaf is bowed: feet on the pocket's ledges, and the film on its crown
    # reaching `press` into the O-ring
    crown = oring_low(cs) - FILM_T + press               # top of the crown above the bed
    bow = crown + INSERT_T - LEDGE_T - LEAF_T
    r = (a * a + bow * bow) / (2 * bow)                      # radius of the underside
    top = math.sqrt((r + LEAF_T) ** 2 - a * a) - (r - bow)   # height of the upper corners
    prof = (cq.Workplane("XZ").moveTo(-a, 0).threePointArc((0, bow), (a, 0)).lineTo(a, top)
            .threePointArc((0, bow + LEAF_T), (-a, top)).close())
    return prof.extrude(-LEAF_W).translate((0, -LEAF_W / 2, 0))


# ---------------------------------------------------------------- legs
def leg():
    l = box(-LEG_W / 2, LEG_W / 2, DECK_Y0, DECK_Y1, 0, LEG_H)
    l = l.cut(box(-LEG_W, LEG_W, DECK_Y0 + 25, DECK_Y1 - 25, -1, LEG_H - 8))
    for y in leg_peg_ys:
        l = l.union(cyl_z(0, y, PEG_D / 2, LEG_H, LEG_H + PEG_H).faces(">Z").chamfer(0.6))
    return l


def assembly(film, frame_name):
    """Parts in their working positions, as (name, shape) pairs."""
    out = [("deck", deck())]
    out += [(f"leg_{i}", leg().translate((x, 0, -DECK_T - LEG_H))) for i, x in enumerate(leg_peg_xs)]
    out.append(("insert", insert(film).translate((0, 0, INSERT_T))))
    out.append(("frame", pressure_frame(frame_name).translate((0, 0, INSERT_T + FILM_T))))
    out.append(("roller", roller(film).translate((ROLLER_X, 0, SHAFT_Z))))
    if not FILMS[film]["perforated"]:
        # the leaves for the O-rings the roller is sized for, shown free: the O-rings, which are
        # not modelled, press them down
        out += [(f"leaf_{i}", leaf().translate((ROLLER_X, y, LEDGE_T))) for i, y in enumerate((WHEEL_Y, -WHEEL_Y))]
    return out


# ---------------------------------------------------------------- export
if __name__ == "__main__":
    out = os.path.dirname(os.path.abspath(__file__))

    def save(name, shape, print_shape=None):
        cq.exporters.export(shape, os.path.join(out, f"{name}.step"))
        cq.exporters.export(print_shape or shape, os.path.join(out, f"{name}.stl"), tolerance=0.02, angularTolerance=0.1)

    save("deck", deck(), deck().translate((0, 0, DECK_T)))
    save("leg", leg())
    for film in FILMS:
        ins = insert(film)
        save(f"insert_{film}", ins, ins.translate((0, 0, INSERT_T)))
        r = roller(film)
        # print standing on the back face (shaft hole down)
        save(f"roller_{film}", r, r.rotate((0, 0, 0), (1, 0, 0), -90).translate((0, 0, ROLLER_Y1)))
    for name in FRAMES:
        save(f"frame_{name}", pressure_frame(name))
    # print on its side: the layers then run along the spring, and its thickness is exact
    for cs in LEAF_ORINGS:
        lf = leaf(cs)
        save(leaf_name(cs), lf, lf.rotate((0, 0, 0), (1, 0, 0), 90).translate((0, 0, LEAF_W / 2)))

    for film, frame_name in (("35mm", "35mm_standard"), ("120", "120_6x6")):
        asm = cq.Assembly()
        for n, s in assembly(film, frame_name):
            asm.add(s, name=n)
        asm.export(os.path.join(out, f"assembly_{film}.step"))
    print("roller axis %.2f above film, leg height %.1f" % (SHAFT_H, LEG_H))
    for cs in LEAF_ORINGS:
        print("%s: O-ring %.2f above the bed, free crown %.2f" % (leaf_name(cs), oring_low(cs), oring_low(cs) - FILM_T + LEAF_PRESS))
