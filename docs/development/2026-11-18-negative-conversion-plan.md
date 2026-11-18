# Negative conversion and adjustments - implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace the density-and-print conversion of negatives with a reciprocal one
measured to give the look the maintainer wants, then add six adjustments on the
positive, frame by frame.

**Architecture:** `src/negative.rs` holds the whole calculation and stays free of the
app. `src/darkroom.rs` turns what the page sends (a `Recipe`) into `negative::Options`,
for a small preview and for the full file. `src/cli.rs` does the same for
`rollscan convert`. The page (`ui/index.html`, `ui/app.js`) only holds values and sends
them.

**Tech stack:** Rust 2024, rawler 0.8, clap, serde; plain HTML and JavaScript. No new
dependency.

**Spec:** `docs/development/2026-11-18-negative-conversion-design.md`

## Global constraints

- No other software is named anywhere: code, comments, page, documentation, commit
  messages, pull requests.
- Never the em-dash character. A plain hyphen.
- Conventional Commits, scope `app`. No AI attribution in commits or pull requests.
- The RAW file is never changed.
- `cargo test` passes after every task, with no hardware.
- Constants, verbatim from the spec: `GAIN = 1.04`, scale `0.01`, encoding
  `1.075 * sqrt(lin) - 0.075` above `lin = 0.01947` and `3.8521 * lin` below, targets
  `0.02` and `0.98`, decoding exponent `1.8`, clipping defaults `0.1` (shadows) and
  `0.001` (highlights), levels measured on the picture shrunk `4` times.
- Part 1 is committed on `feat/15-negative-conversion`. Part 2 on
  `feat/25-negative-adjustments`, created from it once Part 1's pull request is open.
- Pull requests follow the repository's `CLAUDE.md` (title, body sections, labels).
  Part 1: `Part of #15`. Part 2: `Closes #25`, and says in bold that it sits on Part 1.
  Open the pull request, then stop. Pushing needs the maintainer's go-ahead.

## Review focus

1. A sensor value of zero or below (noise under the black level): no division by zero,
   no NaN; it reads as the brightest positive. Test in Task 1.
2. A frame area smaller than 4 pixels on a side, or a clipping so small it leaves out
   less than one pixel: levels are still found, from the pixels there are. Test in Task 2.
3. A frame where a channel is the same everywhere (`hi == lo`), such as a fully clipped
   one: an error or the minimum span, never a division by zero. Test in Task 2.
4. The preview and the saved file must get the same levels, though one is 4 times
   smaller than the other. Test in Task 4.
5. A slider value that is not a number, or far out of range, sent by the page: held to
   the slider's range, the conversion still runs. Test in Task 6.

---

# Part 1 - the conversion (`feat/15-negative-conversion`, issue #15)

### Task 1: the reciprocal, the encoding and the decoding

**Files:**
- Modify: `src/negative.rs` (replace `density`, `EPSILON`, `MAX_DENSITY`, `OPAQUE`, `Look`)

**Interfaces - produces:**
- `pub const GAIN: f32 = 1.04;`
- `pub fn white_balance(base: [f32; 3]) -> [f32; 3]` - `base[1] / base[c]`
- `pub fn positive(v: f32, wb: f32, n_sat: f32) -> f32` - `GAIN * 0.01 * (1/n - 1/n_sat)`
  with `n = wb * max(v, 1/65535)`, floored at 0, **not** capped at 1 (the holder test
  needs what is above)
- `pub fn encode(lin: f32) -> f32` - caps `lin` at 1 first
- `pub fn decode(w: f32) -> f32` - `clamp(w, 0, 1) ^ 1.8`
- `pub fn level(rgb: [f32; 3], base: [f32; 3]) -> [f32; 3]` - `encode(positive(..))` of
  one colour, for points picked on the negative

- [ ] **Step 1: write the failing tests** in `negative::tests`

```rust
#[test]
fn the_base_gives_a_white_balance_that_keeps_green() {
    let wb = white_balance([0.60, 0.30, 0.15]);
    assert_eq!(wb, [0.5, 1.0, 2.0]);
}

#[test]
fn the_positive_is_the_reciprocal_of_the_light_and_never_infinite() {
    // n = 0.1, n_sat = 2: 1.04 * 0.01 * (10 - 0.5)
    assert!((positive(0.1, 1.0, 2.0) - 0.0988).abs() < 1e-6);
    assert_eq!(positive(2.0, 1.0, 2.0), 0.0); // a clipped photosite is black
    assert_eq!(positive(5.0, 1.0, 2.0), 0.0); // brighter still: never negative
    for v in [0.0, -0.01] {
        let lin = positive(v, 1.0, 2.0); // noise under the black level
        assert!(lin.is_finite() && lin > 100.0);
    }
}

#[test]
fn the_encoding_is_a_square_root_with_a_straight_toe() {
    assert_eq!(encode(0.0), 0.0);
    assert!((encode(0.01) - 0.038521).abs() < 1e-6);
    assert!((encode(0.25) - 0.4625).abs() < 1e-6);
    assert!((encode(1.0) - 1.0).abs() < 1e-6);
    assert_eq!(encode(7.0), encode(1.0)); // capped
    assert!((encode(0.01947) - 3.8521 * 0.01947).abs() < 1e-4); // the two parts meet
    assert!((decode(0.5) - 0.5f32.powf(1.8)).abs() < 1e-6);
    assert_eq!(decode(1.5), 1.0);
    assert_eq!(decode(-0.2), 0.0);
}
```

- [ ] **Step 2:** `cargo test negative` fails to compile (`white_balance` not found).
- [ ] **Step 3:** write the six items above. Leave the old `density`, `Look` and their
  tests in place for now so the crate still builds; Task 3 removes them.
- [ ] **Step 4:** `cargo test negative` passes.
- [ ] **Step 5:** commit `feat(app): invert a negative as the reciprocal of the light`.

### Task 2: levels, channel by channel

**Files:**
- Modify: `src/negative.rs` (`Levels`, `auto_levels`, `is_holder`, constants)

**Interfaces - consumes:** Task 1. **Produces:**
- `pub const TARGET: (f32, f32) = (0.02, 0.98);`
- `pub const MIN_SPAN: f32 = 0.05;` (encoded units)
- `const HOLDER: f32 = 10.0;` - a pixel whose `positive` is at least this in any
  channel is the film holder
- `pub struct Levels { pub lo: [f32; 3], pub hi: [f32; 3] }` - now encoded values, 0..1
- `pub fn auto_levels(img: &Linear, base: [f32; 3], frame: Area, clip_shadows: f32,
  clip_highlights: f32, shrink: usize) -> Result<Levels>` - shrinks the frame area
  `shrink` times (mean of `shrink` x `shrink`, as `Linear::shrunk`), then per channel
  `lo` = the encoded value `clip_shadows` percent lie below, `hi` = the one
  `clip_highlights` percent lie above. Both percentages in `0.0..50.0`, else
  `Error::Invalid`. A `shrink` larger than the frame is lowered until at least one
  pixel is left.
- `pub fn stretch(e: f32, lo: f32, hi: f32) -> f32` -
  `clamp(0.02 + (e - lo) / (hi - lo) * 0.96, 0, 1)`

- [ ] **Step 1: write the failing tests.** Rewrite the test helpers for the new
  method: `film(log_h)` stays (base times `10^(-gamma * log_h)`), `wedge()`, `GAP`,
  `STEPS` stay.

```rust
#[test]
fn levels_are_the_ends_of_each_channel_of_the_frame() {
    let img = wedge();
    let levels = auto_levels(&img, BASE, STEPS, 0.0, 0.0, 1).unwrap();
    let wb = white_balance(BASE);
    for c in 0..3 {
        let at = |log_h| encode(positive(film(log_h)[c], wb[c], 2.0)); // n_sat = max(wb)
        assert!((levels.lo[c] - at(0.2)).abs() < 2e-3, "{levels:?}");
        assert!((levels.hi[c] - at(2.2)).abs() < 2e-3, "{levels:?}");
    }
    assert!(auto_levels(&img, BASE, STEPS, 50.0, 0.0, 1).is_err());
    assert!(auto_levels(&img, BASE, STEPS, 0.0, 50.0, 1).is_err());
}

#[test]
fn dust_smaller_than_the_clipping_does_not_move_the_levels() { /* as today, with
    auto_levels(&img, BASE, STEPS, 0.5, 0.5, 1) before and after the specks */ }

#[test]
fn levels_are_found_in_a_frame_too_small_to_shrink() {
    let img = wedge();
    let tiny = (100, 103, 10, 12); // 3 x 2 pixels, shrink asked: 4
    let levels = auto_levels(&img, BASE, tiny, 0.1, 0.001, 4).unwrap();
    assert!(levels.lo.iter().chain(&levels.hi).all(|v| v.is_finite()));
}

#[test]
fn the_holder_is_left_out_of_the_levels() {
    let film_only = auto_levels(&wedge(), BASE, (10, 200, 0, 40), 0.0, 0.0, 1).unwrap();
    let mut img = wedge();
    for y in 0..40 { for x in 200..220 { img.px[y * img.w + x] = [1e-5; 3]; } } // holder
    let with_holder = auto_levels(&img, BASE, STEPS, 0.0, 0.0, 1).unwrap();
    for c in 0..3 { assert!((with_holder.hi[c] - film_only.hi[c]).abs() < 2e-3); }
}

#[test]
fn stretching_puts_the_ends_on_the_targets() {
    assert!((stretch(0.2, 0.2, 0.7) - 0.02).abs() < 1e-6);
    assert!((stretch(0.7, 0.2, 0.7) - 0.98).abs() < 1e-6);
    assert_eq!(stretch(5.0, 0.2, 0.7), 1.0);
    assert_eq!(stretch(-5.0, 0.2, 0.7), 0.0);
}
```

`BASE` stays `[0.60, 0.30, 0.15]`, so the white balance is `[0.5, 1, 2]` and `n_sat` is 2.

- [ ] **Step 2:** `cargo test negative` fails.
- [ ] **Step 3:** implement. Bins of `0.0005` over `0..=1` are enough; values on a
  bin's edge are counted as today.
- [ ] **Step 4:** `cargo test negative` passes.
- [ ] **Step 5:** commit `feat(app): set each channel's black and white points on the positive`.

### Task 3: `convert`, its options and its warnings

**Files:**
- Modify: `src/negative.rs` (`Options`, `Report`, `convert`, module comment; delete
  `density`, `Look`, `EPSILON`, `MAX_DENSITY`, `OPAQUE` and their tests)

**Interfaces - produces:**

```rust
pub struct Options {
    pub base: Option<[f32; 3]>,
    pub base_area: Option<Area>,
    pub frame: Option<Area>,
    pub clip_shadows: f32,      // default 0.1
    pub clip_highlights: f32,   // default 0.001
    /// how many times the picture is shrunk before the levels are measured; 4 for a
    /// RAW file as it is, 1 for a copy already 4 times smaller
    pub shrink: usize,          // default 4
    pub black: Option<[f32; 3]>, // encoded levels, 0..1
    pub white: Option<[f32; 3]>,
}
pub struct Report { pub base: [f32; 3], pub wb: [f32; 3], pub levels: Levels, pub warnings: Vec<String> }
pub fn convert(img: &Linear, options: &Options) -> Result<(Positive, Report)>
```

Per pixel and channel: `srgb(decode(stretch(encode(positive(v, wb, n_sat)), lo, hi)))`
on 16 bits. Three lookup tables or a direct computation, the builder's call.

Warnings, one sentence each, same intent as today:
- base not pointed at (unchanged wording);
- holder in more than `HOLDER_SHARE` of the frame (unchanged wording);
- `"The {name} channel is clipped in the scan: ..."` (unchanged rule and wording);
- new: `"The brightest tones are lost in the {name} channel: the film lets too little
  light through there. Shoot the negative with more exposure."` when more than 0.1 %
  of the frame, holder left out, has `positive >= 1`;
- thin or flat: a measured span under `MIN_SPAN` is widened around its middle to
  `MIN_SPAN`, with the present sentence reworded without "densities".

Errors: `hi <= lo` in a channel after `--black` / `--white` by hand.

- [ ] **Step 1: write the failing tests**, replacing the old ones:
  - `a_grey_wedge_comes_out_grey`: `convert(&wedge(), &options())`, for each of the 21
    steps the three channels differ by less than 600 of 65535; the least exposed step
    is the darkest; step values rise monotonically.
  - `the_ends_of_the_frame_land_on_the_targets`: with `clip` 0 and `shrink` 1, the
    darkest step's green is within 300 of `srgb(decode(0.02)) * 65535` and the
    brightest within 300 of `srgb(decode(0.98)) * 65535`.
  - `a_flat_negative_is_told_and_not_stretched_to_grain` (span equals `MIN_SPAN`).
  - `a_clipped_channel_and_a_base_nobody_pointed_at_are_told` (as today).
  - `tones_brighter_than_the_ceiling_are_told`: a wedge whose last steps are
    multiplied by `0.001` warns with "brightest tones are lost".
  - `a_channel_that_is_the_same_everywhere_is_widened_not_divided_by_zero`: a frame
    of one colour converts without NaN and warns "thin or flat".
  - `black_and_white_points_given_by_hand_replace_the_measured_ones`, values
    `[0.2; 3]` and `[0.6, 0.7, 0.8]`; an upside-down pair is an error.
  - keep `the_base_is_its_median...`, `the_clearest_film_is_taken...`,
    `the_tiff_holds_the_picture_on_16_bits` unchanged.
- [ ] **Step 2:** `cargo test negative` fails.
- [ ] **Step 3:** implement, and rewrite the module comment at the top of the file for
  the six new steps.
- [ ] **Step 4:** `cargo test negative` passes; `cargo build` fails in `darkroom.rs`
  and `cli.rs` (they still name `Look` and `clip`): expected, Task 4 fixes them.
- [ ] **Step 5:** no commit yet: the crate does not build. Go on to Task 4.

### Task 4: the app's side, the command line and the page

**Files:**
- Modify: `src/darkroom.rs` (`Recipe`, `Recipe::options`, `report_json`, tests)
- Modify: `src/cli.rs` (`Command::Convert`, `convert_file`, its tests)
- Modify: `ui/index.html` (section `g-look`), `ui/app.js` (`recipeFor`, the report panel)

**Interfaces - produces:**
- `Recipe { base, base_area, frame, clip_shadows: Option<f32>, clip_highlights: Option<f32>, crop }`
- `Recipe::options(scale, within)` sets `shrink: (4 / scale).max(1)`
- `report_json` adds `"wb"`; `"black"` and `"white"` are now encoded levels
- `rollscan convert`: `--clip-shadows` (default 0.1), `--clip-highlights` (default
  0.001), `--black r,g,b` / `--white r,g,b` as levels 0..1, `--black-at` / `--white-at`
  through `negative::level`; `--look` and `--clip` are gone. It prints
  `Film base: r g b`, `White balance: r g b`, `Black at r g b, white at r g b`.
- Page: the "Rendering" choice is removed; the clipping field becomes two, ids
  `clip-shadows` (max 10, step 0.05, value 0.1) and `clip-highlights` (max 1, step
  0.001, value 0.001), labelled "Shadows clipped, % of the frame" and "Highlights
  clipped, % of the frame"; the panel shows the white balance and the two points.

- [ ] **Step 1: write the failing tests**
  - `darkroom`: `the_preview_and_the_saved_file_get_the_same_levels`: with the test
    loader's 400 x 200 picture made 4 times larger and `PREVIEW_SIDE` forcing a scale
    of 4, `preview(..).1["black"]` and `save(..)["report"]["black"]` agree within
    `0.01` per channel, same for `"white"`.
  - `cli`: the present convert test updated; `convert_takes_two_clippings_and_no_look`
    (`--look print` is refused by the parser, `--clip-shadows 0.2 --clip-highlights
    0.01` is accepted).
- [ ] **Step 2:** `cargo test` fails.
- [ ] **Step 3:** implement the three sides.
- [ ] **Step 4:** `cargo test` passes whole. `cargo clippy` is clean.
- [ ] **Step 5:** run the app (`cargo run -- app`), add a RAW file, pick the base and
  the frame, convert, save; check the saved TIFF opens and matches the screen.
- [ ] **Step 6:** commit Tasks 3 and 4 together:
  `feat(app): convert negatives with the reciprocal method, two clippings and no rendering choice`.

### Task 5: documentation and pull request

**Files:**
- Rewrite: `docs/negative-conversion.md`

- [ ] **Step 1:** rewrite the document for the new method: the "In the app" and
  command-line parts updated for the two clippings and the removed options; the steps
  as in the spec's Part 1, each with its plain reason (why a reciprocal, why the base
  sets the white balance and still matters after the levels, why the levels are
  measured on a shrunk picture, why the white clipping is so small); the table of what
  goes wrong; what is not done (no camera colour profile, hence less saturated
  colours). It says the constants were measured on a Fujifilm X-T5 and may differ on
  other cameras. It names no other software.
- [ ] **Step 2:** search `src`, `ui`, `README.md`, `CONTRIBUTING.md` and the rewritten
  document for the name of any other photo software: nothing is found.
- [ ] **Step 3:** on the maintainer's files, outside the repository: convert the six
  reference RAW files with the crop as `--frame` and compare with the reference TIFFs
  (the maintainer's comparison script, kept outside the repository). Report the numbers in the pull request's "Tested".
- [ ] **Step 4:** commit `docs(app): how a negative is converted, with the new method`.
  Commit the spec and this plan: `docs: design and plan for the negative conversion`.
- [ ] **Step 5:** ask the maintainer before pushing; then open the pull request into
  `main`, title `#15 - Negatives converted with a reciprocal and per-channel levels`,
  label `Kind/Feature` and `Priority/Low`. Stop.

---

# Part 2 - the adjustments (`feat/25-negative-adjustments`, issue #25)

### Task 6: the six adjustments in the calculation

**Files:**
- Modify: `src/negative.rs`

**Interfaces - produces:**

```rust
/// What a person changes on the positive. Every field is 0 for "no change" and is
/// held between -1 and 1; a value that is not a number counts as 0.
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Adjust { pub black: f32, pub white: f32, pub warmth: f32, pub tint: f32,
                    pub saturation: f32, pub brightness: f32 }
impl Adjust {
    pub fn held(self) -> Adjust;                       // clamps, NaN to 0
    pub fn levels(&self, levels: Levels) -> Levels;    // black and white
    pub fn apply(&self, w: [f32; 3]) -> [f32; 3];      // warmth, tint, saturation, brightness
}
```

and `pub adjust: Adjust` in `Options`. `convert` calls `levels` after the measuring
and the minimum span, and `apply` between `stretch` and `decode`. `Report.levels`
stays the measured ones, before `Adjust::levels`.

The numbers:
- black: `lo += black * 0.25 * (hi - lo)`; white: `hi -= white * 0.25 * (hi - lo)`
  (both from the span before either moves), all channels alike. Positive black is a
  deeper black, positive white a brighter white.
- warmth `t`, tint `g`: `w_c = w_c ^ k_c` with `k = (2^(-0.5t - 0.25g), 2^(0.5g),
  2^(0.5t - 0.25g))`. Positive warmth is warmer, positive tint is more magenta.
- saturation `s`: `w = Y + (1 + s) * (w - Y)`, `Y = 0.299 r + 0.587 g + 0.114 b`,
  held in `0..=1`.
- brightness `p`: `w = w ^ (2^(-p))`.

- [ ] **Step 1: write the failing tests**
  - `no_adjustment_changes_nothing`: `Adjust::default().apply(w) == w` for a few `w`,
    and `convert` gives the same pixels with and without the field.
  - `each_adjustment_moves_the_picture_its_own_way`, on `w = [0.4, 0.5, 0.6]`:
    brightness 0.5 raises all three; warmth 0.5 raises red and lowers blue, green
    unchanged; tint 0.5 lowers green and raises red and blue; saturation -1 gives
    three equal values; saturation 0.5 widens `max - min`.
  - `black_and_white_stay_where_they_are`: `apply` of any adjustment maps
    `[0.0; 3]` to `[0.0; 3]` and `[1.0; 3]` to `[1.0; 3]`.
  - `the_black_and_white_points_move_with_their_sliders`: with levels `lo = 0.2`,
    `hi = 0.6`, black 1 gives `lo = 0.3`, white 1 gives `hi = 0.5`.
  - `a_value_out_of_range_or_not_a_number_is_held`: `Adjust { brightness: f32::NAN,
    saturation: 40.0, ..Default::default() }.held()` has brightness 0 and saturation
    1, and `convert` with the unheld value yields no NaN (it holds them itself).
- [ ] **Step 2:** `cargo test negative` fails.
- [ ] **Step 3:** implement.
- [ ] **Step 4:** `cargo test` passes.
- [ ] **Step 5:** commit `feat(app): black, white, warmth, tint, saturation and brightness on a positive`.

### Task 7: the adjustments in the app and on the command line

**Files:**
- Modify: `src/darkroom.rs` (`Recipe` gets `#[serde(default)] pub adjust: negative::Adjust`)
- Modify: `src/cli.rs` (six options)
- Modify: `ui/index.html`, `ui/app.js`, `ui/style.css` if a slider style is missing

**Interfaces:**
- `rollscan convert --black-point --white-point --warmth --tint --saturation
  --brightness`, each a number from -1 to 1, default 0. (`--black` and `--white` keep
  their meaning from Part 1.)
- Page: a section "Adjustments" after "Conversion", with six `input type="range"`
  (`min="-1" max="1" step="0.01" value="0"`), ids `adj-black`, `adj-white`,
  `adj-warmth`, `adj-tint`, `adj-saturation`, `adj-brightness`, labelled "Black
  point", "White point", "Warmth", "Tint", "Saturation", "Brightness", and a button
  `adj-reset` "Reset adjustments". Disabled while the negative shown is not converted.
- `room.adjust`: a `Map` from a negative's id to its six values. Selecting a negative
  shows its values; moving a slider stores them and asks for a new preview through the
  timer the clipping fields already use; removing a negative forgets them;
  `recipeFor(id)` adds `adjust: room.adjust.get(id)` when there is one.

- [ ] **Step 1: write the failing tests**
  - `darkroom`: `a_recipe_carries_its_adjustments_to_the_preview_and_the_file`: a
    recipe with `"adjust": {"brightness": 0.5}` gives a brighter preview (mean of the
    JPEG's pixels) than without, and a recipe with no `adjust` still parses.
  - `cli`: `convert_takes_the_six_adjustments` (accepted by the parser; `--brightness
    3` is refused).
- [ ] **Step 2:** `cargo test` fails.
- [ ] **Step 3:** implement.
- [ ] **Step 4:** `cargo test` passes; `cargo clippy` clean.
- [ ] **Step 5:** run the app with two RAW files: adjust the first, select the second
  (sliders at zero), come back (sliders where they were left), reset, save both and
  check each TIFF matches what the screen showed.
- [ ] **Step 6:** add an "Adjusting the positive" part to `docs/negative-conversion.md`
  (what each slider does, that they are kept frame by frame and forgotten when the app
  is quit) and the six options to its command-line part.
- [ ] **Step 7:** commit `feat(app): adjust each converted negative on its own in the Convert tab`.
- [ ] **Step 8:** ask the maintainer before pushing; open the pull request, title
  `#25 - Basic adjustments on a converted negative`, body starting with a bold line
  naming the Part 1 pull request to merge first, labels `Kind/Feature` and
  `Priority/Low`. Stop.
