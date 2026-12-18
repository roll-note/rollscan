# A grid over Convert's picture: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Convert can lay a composition grid over the picture: the classic 3 x 3 thirds and the other usual ones (golden ratio, golden spiral, golden triangles, diagonals, a fine grid to straighten by), in a colour picked, over the frame or the whole picture.

**Architecture:** A new `src/app/convert/grid.rs` holds what the grid is (`Grid`: shown, kind, colour, orientation, fit to the frame) and its geometry as pure functions returning polylines in a rectangle's pixels. `ConvertView` keeps one `Grid`, saved in `window.json` through `prefs`. `paint_scene` strokes the polylines over the picture with one `PathBuilder`. The toolbar gets a **Grid** button and a menu beside it; keys toggle it, cycle the kinds and the orientation.

**Tech Stack:** Rust, GPUI through `gpui-kit` 0.11 (`gpui-component` 0.11 for the button and the menu), serde.

**Spec:** this document (the design is short and lives in the next section).

## Design (decided)

- **Kinds**, in this order (the order `O` cycles through and the menu lists):
  1. **Thirds**: 2 vertical and 2 horizontal lines at 1/3 and 2/3. The default.
  2. **Golden ratio**: the same, at 1/phi^2 and 1/phi (0.382 and 0.618).
  3. **Golden spiral**: the golden subdivision of the rectangle and the spiral through it (see Task 1 for the construction). Takes **Clockwise** and **Mirrored**.
  4. **Golden triangles**: one corner-to-corner diagonal and, from each of the two other corners, the line perpendicular to it (perpendicular on the screen, so in pixels, not in 0..1). Takes **Mirrored** (which diagonal).
  5. **Diagonals**: from each of the four corners, a line at 45 degrees on the screen until it meets an edge.
  6. **Fine grid**: to straighten by. 6 sections along the short side, `round(6 * long / short)` along the long one, evenly spaced (cells nearly square, edges exact).
- **Colour**: White (default), Black, Red, Yellow, Magenta, Cyan. Lines 1 px, at 0.8 opacity.
- **Fit the frame** (default on): in the whole picture, the grid covers the frame when the negative has one, and the frame being drawn while it is dragged (the grid follows the drag). Off, or with no frame, it covers the whole picture. With **Crop** on, what is shown is the frame already, so the grid covers it either way.
- The grid is drawn in screen axes over the picture as placed (it zooms and pans with it), under the drawn rectangles, over the clipping overlay and both sides of Before / after. It shows on a negative as shot too. Nothing of it is saved in the picture.
- **Keys** (`g` is already Pick a grey):
  - Ctrl + `G` (Cmd + `G` on a Mac): show or hide the grid.
  - `O`: the next kind; shows the grid if hidden; the app says the kind's name (`Say::Info`, e.g. "Grid: Golden spiral").
  - Shift + `O`: the next orientation (Clockwise / Mirrored through their four pairs), for the kinds that take one; says nothing for the others.
- **Toolbar** (`render_toolbar` in `picture.rs`), right after **Clipping**: a ghost small button, icon `Grid3x3`, label "Grid", `.picked(grid.shown)`, tooltip with Ctrl + G; then a ghost small `ChevronDown` button opening the grid's menu above it, right-aligned. Menu: the six kinds (checked: the current one; picking one shows the grid), separator, Clockwise, Mirrored (checked; disabled for kinds that don't take them), separator, a **Colour** submenu with the six colours (checked), separator, Fit the frame (checked).
- **Kept** from one run to the next: everything in `Grid`, under the key `"grid"` of `window.json` (`prefs::get`/`prefs::set`). Anything unreadable is as if never set (`#[serde(default)]`).
- Never name another photo editor anywhere: code, comments, docs, commits, pull request.

## Global Constraints

- No new dependency (serde, serde_json, gpui-kit are already there).
- `cargo test`, `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` clean.
- No em-dash anywhere; plain hyphen.
- Comments and docs in the project's voice: plain words, what is true now (read `src/app/convert/picture.rs` for the tone).
- Branch `feat/convert-grid` (already created from `main`, empty). Scope `app` for code commits, `docs` scope-less or `app` for the docs commit as the history does; then a separate `chore(release): 1.0.0-rc.12` commit (check `git describe --tags --abbrev=0` first: the last tag was `v1.0.0-rc.11`).

## Review Focus

1. Portrait pictures (turned a quarter, or shot upright): the spiral's first cut must be along the long side, and Clockwise must still wind clockwise. Test: `spiral_on_a_portrait_cuts_the_long_side_first`.
2. A frame very thin or nearly empty (drawn as a click, 1 px wide): no NaN, no panic, no lines outside the rectangle. Test: `every_kind_stays_inside_a_tiny_rectangle`.
3. Zoomed in and panned: the grid moves with the picture and is clipped to the picture's place (it is painted inside the existing `with_content_mask`). Checked by hand.
4. `window.json` from before this change, or with `"grid": "nonsense"`: the app starts with the default grid, hidden. Test: `an_unreadable_grid_is_the_default`.
5. Keys while typing in a number field: `O` and Ctrl + G must not fire (they are bound with the `KEYS` context, `"Convert && !Input"`, like the others). Checked by hand.

---

### Task 1: The grid and its geometry (`src/app/convert/grid.rs`)

**Files:**
- Create: `src/app/convert/grid.rs`
- Modify: `src/app/convert/mod.rs` (add `mod grid;` with the other `mod` lines, 5-14)

**Produces:**

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind { #[default] Thirds, GoldenRatio, Spiral, Triangles, Diagonals, Fine }
impl Kind {
    pub const ALL: [Kind; 6];
    pub fn name(self) -> &'static str;      // "Thirds", "Golden ratio", "Golden spiral", "Golden triangles", "Diagonals", "Fine grid"
    pub fn next(self) -> Kind;              // wraps
    pub fn turns(self) -> bool;             // takes Clockwise: Spiral only
    pub fn mirrors(self) -> bool;           // takes Mirrored: Spiral, Triangles
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Colour { #[default] White, Black, Red, Yellow, Magenta, Cyan }
impl Colour {
    pub const ALL: [Colour; 6];
    pub fn name(self) -> &'static str;
    pub fn hsla(self) -> Hsla;              // the colour at 0.8 opacity
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Grid { pub shown: bool, pub kind: Kind, pub colour: Colour, pub clockwise: bool, pub mirrored: bool, pub fit_frame: bool }
// Default: shown false, Thirds, White, clockwise true, mirrored false, fit_frame true
impl Grid {
    pub fn kept() -> Grid;                  // prefs::get("grid") -> serde_json::from_value, default when absent or unreadable
    pub fn keep(&self);                     // prefs::set("grid", serde_json::to_value(self))
    pub fn next_orientation(&mut self);     // (cw,!m) -> (cw,m) -> (!cw,m) -> (!cw,!m) -> back
}

/// The grid's lines in a rectangle `w` by `h` pixels, from its top left corner: each a
/// polyline of at least two points.
pub fn lines(grid: &Grid, w: f32, h: f32) -> Vec<Vec<[f32; 2]>>;
```

- [ ] **Step 1: Write the failing tests** (in a `#[cfg(test)] mod tests` at the end of `grid.rs`; compare floats within `1e-3`)

  - `thirds_cut_each_side_in_three`: `lines(&Grid::default(), 300., 200.)` is 4 lines; the vertical ones at x 100 and 200 from y 0 to 200, the horizontal ones at y 66.667 and 133.333 from x 0 to 300.
  - `golden_ratio_lines_sit_at_0_382_and_0_618`: on 1000 x 1000, x and y at 381.966 and 618.034.
  - `fine_grid_has_nearly_square_cells`: on 300 x 200: 6 sections down (5 inner horizontal lines), 9 across (8 inner vertical lines); on 200 x 300 the reverse.
  - `diagonals_leave_each_corner_at_45_degrees`: on 300 x 200 the line from (0, 0) ends at (200, 200); from (300, 0) at (100, 200); 4 lines.
  - `golden_triangles_meet_the_diagonal_at_a_right_angle`: on 300 x 200, not mirrored: one line (0, 200)-(300, 0); for each of the two other lines, the dot product of its direction with the diagonal's is 0 and its end lies on the diagonal. Mirrored: the diagonal is (0, 0)-(300, 200).
  - `the_spiral_is_one_continuous_line_from_a_corner`: on 300 x 200, default orientation: consecutive arcs share their end and start points (within 1e-3), the first arc starts at (0, 200) and every point lies inside the rectangle.
  - `spiral_on_a_portrait_cuts_the_long_side_first`: on 200 x 300, the first subdivision line is horizontal at y = 300 / phi (185.410).
  - `mirrored_and_anticlockwise_flip_the_spiral`: with `mirrored`, every point is `(w - x, y)` of the default's; with `clockwise: false`, `(x, h - y)`.
  - `every_kind_stays_inside_a_tiny_rectangle`: for every `Kind::ALL` and both rectangles 1 x 1 and 0.5 x 300: every coordinate is finite and inside `[0, w] x [0, h]`.
  - `an_unreadable_grid_is_the_default`: `serde_json::from_value::<Grid>(json!("nonsense"))` fails and `Grid::from_kept(None)` / `from_kept(Some(json!("nonsense")))` is `Grid::default()`; `json!({"kind": "spiral"})` gives Spiral with every other field default. (Split `kept()` into `fn from_kept(Option<Value>) -> Grid` so it is testable without the file.)
  - `o_goes_through_every_kind_and_back`: `Kind::next` from Thirds, six times, visits each once and comes back.

- [ ] **Step 2: Run them and see them fail**

  Run: `cargo test --lib grid`
  Expected: compile errors (nothing defined yet).

- [ ] **Step 3: Implement `grid.rs`**

  Straight kinds are plain arithmetic on `w`, `h`. The spiral is built in the unit square, then mapped:

  ```text
  r = [x0, x1, y0, y1] = [0, 1, 0, 1]; phi = 1.618034
  for i in 0..12 (stop early once a side is under 1e-4):
    side = i % 4: Left, Top, Right, Bottom
    Left:   xc = x0 + (x1-x0)/phi; cut line x = xc from y0 to y1
            arc A=(x0,y1) -> B=(xc,y0), centre C=(xc,y1);  r = [xc, x1, y0, y1]
    Top:    yc = y0 + (y1-y0)/phi; cut line y = yc from x0 to x1
            arc A=(x0,y0) -> B=(x1,yc), centre C=(x0,yc);  r = [x0, x1, yc, y1]
    Right:  xr = x1 - (x1-x0)/phi; cut line x = xr from y0 to y1
            arc A=(x1,y0) -> B=(xr,y1), centre C=(xr,y0);  r = [x0, xr, y0, y1]
    Bottom: yb = y1 - (y1-y0)/phi; cut line y = yb from x0 to x1
            arc A=(x1,y1) -> B=(x0,yb), centre C=(x1,yb);  r = [x0, x1, y0, yb]
    arc points: P(t) = C + (A-C) cos t + (B-C) sin t, t in 0..=pi/2, 16 steps
  ```

  Each arc ends where the next one starts (the corners above were checked by hand; the continuity test guards them). The cuts alternate direction, so the spiral is the golden one stretched to the rectangle, whatever its shape. Then each unit point `(u, v)`:
  - portrait (`h > w`): `(u, v) -> (1 - v, u)` (a quarter turn, which keeps the winding);
  - `clockwise == false`: `v -> 1 - v`;
  - `mirrored`: `u -> 1 - u`;
  - finally `(u * w, v * h)`.

  Triangles and diagonals are computed in pixels (perpendicular foot of a corner P on line AB: `A + AB * dot(P-A, AB) / |AB|^2`). Clamp nothing: the tests prove the points stay inside.

- [ ] **Step 4: Run the tests and see them pass**

  Run: `cargo test --lib grid`
  Expected: all pass.

- [ ] **Step 5: Commit** `feat(app): Convert knows the composition grids and how to draw them`

### Task 2: The state, the keys and the drawing (`mod.rs`, `picture.rs`)

**Files:**
- Modify: `src/app/convert/mod.rs`: actions (47-80), `init` key bindings (98-146), `SHORTCUTS` (150-217), `ConvertView` fields (308-390), `new` (622-683), `on_action` chain in `render` (around 2526).
- Modify: `src/app/convert/picture.rs`: `Scene` (75-87), `scene()` (374-418), `paint_scene` (920-1009).

**Consumes:** Task 1's `Grid`, `Kind`, `lines`.

**Produces:** on `ConvertView`: `grid: grid::Grid` and

```rust
fn set_grid(&mut self, change: impl FnOnce(&mut grid::Grid), cx: &mut Context<Self>); // applies, keeps (Grid::keep), cx.notify()
```

and the actions `ToggleGrid`, `NextGrid`, `TurnGrid` (in `actions!`), plus three with a payload, defined next to `actions!`:

```rust
#[derive(Clone, PartialEq, Action)]
#[action(namespace = convert, no_json)]
pub struct PickGrid(pub grid::Kind);       // the kind; shows the grid
#[derive(Clone, PartialEq, Action)]
#[action(namespace = convert, no_json)]
pub struct GridColour(pub grid::Colour);
```

and `GridClockwise`, `GridMirrored`, `GridFitFrame` (plain, in `actions!`). The derive emits `gpui::` paths, which resolve through `use gpui_kit::*` (gpui-kit has `pub use crate as gpui;`); `no_json` means no serde or JSON schema is needed (see `gpui-fast-macros-0.1.19/src/derive_action.rs`). Nothing binds the payload actions to keys: only the menu dispatches them.

- [ ] **Step 1: Bindings**, with the `keys` context: `KeyBinding::new(command("cmd-g", "ctrl-g"), ToggleGrid, keys)`, `KeyBinding::new("o", NextGrid, keys)`, `KeyBinding::new("shift-o", TurnGrid, keys)`. Add to `SHORTCUTS`, after the `J` line:
  - `("Ctrl + G", "Show or hide the grid over the picture")`
  - `("O", "Show the next grid: thirds, golden ratio, golden spiral, golden triangles, diagonals, fine grid")`
  - `("Shift + O", "Turn or mirror the golden spiral or triangles")`
- [ ] **Step 2: State.** Field `grid: grid::Grid` (doc comment: the grid over the picture, kept for the next run), set to `grid::Grid::kept()` in `new`. Handlers in the `on_action` chain: `ToggleGrid` flips `shown`; `NextGrid` sets `kind = kind.next()`, `shown = true` and `self.say(format!("Grid: {}", kind.name()), Say::Info, cx)`; `TurnGrid` calls `next_orientation()` only when `kind.turns() || kind.mirrors()`; `PickGrid(k)` sets kind and shows; `GridColour(c)`, `GridClockwise`, `GridMirrored`, `GridFitFrame` set or flip theirs. All go through `set_grid`. None needs `changed()`: nothing is remade.
- [ ] **Step 3: The scene.** `Scene` gets `grid: Option<(grid::Grid, Option<geometry::Area>)>`: `None` when hidden; else the grid and the area of the RAW file to cover: when `!cropped && grid.fit_frame`, the frame being drawn (`self.drawing` of `Kind::Frame` with an `area`) or else `self.room.frame_of(id)`; `None` otherwise (the whole picture as shown).
- [ ] **Step 4: Paint.** In `paint_scene`, after the `before` image and before the outlines: the bounds are `in_placed(scene.shown.area_in_view(area))` for an area, else `placed` (the part shown, cropped or not). Build one `PathBuilder::stroke(px(1.))`; for each polyline of `grid::lines(&grid, width, height)` of those bounds: `move_to` the first point offset by the bounds' origin, `line_to` the rest; `if let Ok(path) = builder.build() { window.paint_path(path, grid.colour.hsla()) }` (as `curves.rs:226-230` does). It is painted inside the existing `with_content_mask`, so a zoomed grid is cut at the picture's place.
- [ ] **Step 5: Run** `cargo build` then `cargo run`, Convert, a RAW from `reference/` or any `.RAF`/`.NEF` at hand: Ctrl + G shows thirds over the frame; `O` cycles and says the name; Shift + `O` flips the spiral; C (crop) keeps the grid on the frame; zoom and pan move it; a frame being dragged carries the grid; typing `o` in a number field does nothing. Quit and reopen: the grid is as left.
- [ ] **Step 6: Commit** `feat(app): a grid over Convert's picture, shown with Ctrl + G, the next one with O`

### Task 3: The toolbar's Grid button and menu (`picture.rs`, `assets.rs`)

**Files:**
- Modify: `src/app/assets.rs` (add `Grid3x3` to the `icon_assets!` list, alphabetical, between `FolderOpen` and `Hand`; an icon not listed shows blank).
- Modify: `src/app/convert/picture.rs`: `render_toolbar` (615-724), its imports (5-20), the module doc (1-4, mention the grid).

**Consumes:** Task 2's actions and `self.grid`.

- [ ] **Step 1: The button.** After the `show-clipping` button: `Button::new("show-grid").ghost().small().icon(IconName::Grid3x3).label("Grid").picked(self.grid.shown, cx).tip_keys("A grid over the picture, to compose and straighten by: over the frame, or the whole picture. O shows the next one.", &ToggleGrid, CONTEXT)`, on click `this.set_grid(|g| g.shown = !g.shown, cx)`.
- [ ] **Step 2: The menu.** `Button::new("grid-options").ghost().small().icon(IconName::ChevronDown).accessibility_label("The grid's kind, colour and orientation")` then, from `gpui_kit::component::menu::DropdownMenu`, `.dropdown_menu_with_anchor(Anchor::BottomRight, move |menu, window, cx| ...)` (`BottomRight` names the menu's own corner: it opens above the button, right-aligned; the toolbar is at the window's bottom). Copy `self.grid` and `self.focus_handle.clone()` into the closure (it is rebuilt each time the menu opens, from the last render). Inside: `menu.action_context(focus)`; for each `Kind::ALL`: `.menu_with_check(kind.name(), shown && grid.kind == kind, Box::new(PickGrid(kind)))`; `.separator()`; `.menu_with_check_and_disabled("Clockwise", grid.clockwise, Box::new(GridClockwise), !grid.kind.turns())`, the same for "Mirrored" with `mirrors()`; `.separator()`; `.submenu("Colour", window, cx, move |menu, _, _| ...)` with `menu_with_check(colour.name(), grid.colour == colour, Box::new(GridColour(colour)))` for each `Colour::ALL`; `.separator()`; `.menu_with_check("Fit the frame", grid.fit_frame, Box::new(GridFitFrame))`. Use the action items, not `PopupMenuItem::new().on_click`: only those get the check column, so the rows line up.
- [ ] **Step 3: Run** `cargo run`: the button lights when the grid shows; the menu opens upward, its checks follow what is set, Clockwise is greyed on Thirds, a colour picked shows at once; keys still work after the menu closed (focus back on Convert).
- [ ] **Step 4: Commit** `feat(app): Convert's toolbar shows and sets the grid`

### Task 4: Docs, version, pull request

**Files:**
- Modify: `docs/app-in-depth.md`: the toolbar row of the Convert layout table (line 325: add **Grid** after **Clipping**); a **Grid** paragraph in "Looking closer" after **Clipping** (around 492-497): what it does, the six kinds in a sentence each, colour, Fit the frame, Clockwise and Mirrored, kept for next time; the three keys in "In Convert" (after the `J` row, around 569).
- Modify: `docs/using-the-app.md` only if it lists the toolbar's buttons (check with `grep -n Clipping docs/using-the-app.md`).
- Modify: `Cargo.toml` `version`, then `cargo check` so `Cargo.lock` follows.

- [ ] **Step 1:** Write the docs. A screenshot (`docs/images/app-convert-grid.png`) is welcome but optional; if added, reference it like the clipping one.
- [ ] **Step 2:** `cd site && pnpm install && pnpm build`: passes (it fails on a broken link or picture).
- [ ] **Step 3:** `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`: clean. Note the number of tests passed for the pull request.
- [ ] **Step 4: Commit** `docs: the grid over Convert's picture` (check `git log --oneline -- docs/app-in-depth.md` for the scope the history uses).
- [ ] **Step 5: Commit** `chore(release): 1.0.0-rc.12` (`Cargo.toml` and `Cargo.lock` only).
- [ ] **Step 6:** Ask before pushing (`git push -u origin feat/convert-grid`), then open the pull request: title `A grid over Convert's picture: thirds, golden ratio, golden spiral and more`, body per `CLAUDE.md` (no issue: no `Closes`), label `Kind/Feature`. Stop there: merging, then the release, are the maintainer's.
