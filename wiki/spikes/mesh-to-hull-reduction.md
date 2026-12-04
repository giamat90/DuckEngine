# From a mesh to a physics hull: which reduction, measured on 153 real models

Design note and spike of card 9-15 (Class 1: a note and a measurement; no engine or tool code is changed, nothing from the model pack is committed), run on 2026-11-30. It follows card 9-2 (`spikes/assets-dmesh-or-importer`), which found that the physics hull takes at most 64 input points and keeps at most 32 corners, and that only 27 of the 153 models of a real CC0 pack build as they come. The owner chose to go on with the step that closes that gap ("Go on with open choice 3"). This note compares the ways to make the step and recommends one; the tool itself is a later card.

```mermaid
flowchart TD
  F["model file (OBJ, later others): the points of the mesh"] --> Q["exact convex hull of the points (own code in the tool)"]
  Q --> C{"corners of the hull at most 32?"}
  C -->|"yes, 55 of 153"| E["write those corners (Hull::new builds all 55)"]
  C -->|"no, 98 of 153"| R["reduce to at most 32 corners"]
  R --> I["inner: keep the best 32 corners (inside the model)"]
  R --> O["outer: drop the cheapest faces (outside the model)"]
  R --> B["boxes and fixed-direction slabs (baselines)"]
  E --> H["hull points for BodyDesc / Shape3::Hull"]
  I --> H
  O --> H
  B --> H
```

## 1. What was tried

The 153 OBJ models of the Kenney Platformer Kit 4.1 (CC0; the pack stays outside the repository). For each model: the exact convex hull of its distinct points (SciPy, Qhull, as the reference), then five ways to get a hull of at most 32 corners from it. The methods ran in a throwaway script in the author's scratch folder, and each result was given to the real `Hull::new` in a throwaway test (deleted before the commit).

| method | what it is | encloses the model |
|---|---|---|
| exact | the corners of the exact hull, when there are at most 32 | yes (it is the hull) |
| inner | greedy: start from the extreme corners and add, one at a time, the hull corner that adds the most volume, until 32 | no: inside, volume lost |
| outer | start from the faces of the exact hull and drop, one at a time, the face (among the 12 smallest) whose removal adds the least volume, until at most 32 corners remain | yes, volume gained |
| 14-slab | the 6 axis and 8 corner directions, a slab on each | yes |
| 18-slab | the 6 axis and 12 edge directions | yes |
| box | the oriented box along the principal axes of the points | yes |

## 2. What was found

The volume ratio is the volume of the reduced hull divided by the volume of the exact hull of the same points; below 1 is volume lost, above 1 volume gained.

| item | result |
|---|---|
| exact hull of at most 32 corners | 55 of 153 models; 27 of these have more than 64 points (the same number as the 27 models of card 9-2 that build as they come, by coincidence: they are different sets), so the exact hull alone makes them buildable. `Hull::new` built all 55, including `platform-overhang`, which it refuses when given its 48 points (card 9-38) |
| exact hull of more than 32 corners | 98 of 153: 33 at least, median 48, up to 137 (the characters) |
| inner, on those 98 | all build in `Hull::new` (all 153 files of the method). Volume lost: median 0.0076, 90th percentile 0.0376, worst 0.0823; 38 models lose more than 0.01 and 5 more than 0.05 |
| outer, on those 98 | 149 of 153 files build; four valid results are refused as `InvalidShape` (31 or 32 corners: `block-grass-overhang-large-slope-narrow`, `block-snow-corner-overhang-low`, `block-snow-corner-overhang`, `flowers-tall`). Volume gained: median 0.0122, 90th percentile 0.0606, worst 0.1405; 59 models gain more than 0.01 and 12 more than 0.05. Every point of the model lies inside the result to within one billionth of the model's size |
| 14-slab, 18-slab, box | 152, 153 and 153 of 153 files build (the 14-slab of `platform-overhang`, 22 corners, is refused). Volume ratio over the 98: 14-slab median 1.25, worst 1.94; 18-slab median 1.14, worst 1.71; box median 1.62, worst 3.94: far looser than the two reductions above |
| thinness | the thinnest model (`ladder-long`) is 0.05 as thick as it is wide (its principal-axis widths), about a thousand times the thickness the hull builder refuses (compared by the constants, not by running a thin hull); the thin-hull limit did not matter for any reduced hull of this pack |
| time | the script took 498 seconds for all 153 models and all methods together (27 seconds for the slowest model); the plane-removal search is probably the larger part, but the cost of each method alone was not measured, and a Python script says little about a Rust tool |

Why the outer method refuses four of its own results and the slab method one is not known; they are valid convex solids of 22 to 32 corners, the same kind of refusal as the overhang of card 9-38, so card 9-38 now holds six refused inputs instead of one. (Card 9-38 then fixed the overhang and three of the four plane-removal results; the 14-slab hull and one plane-removal result are still refused, card 9-39.)

## 3. What this means for the tool

1. **Always compute the exact hull of the file's points first.** For 55 models that is the whole job and it loses nothing. It needs a convex hull routine that takes any number of points; `Hull::new` cannot do it (at most 64 points in), so the tool needs its own, and its size was not estimated here.
2. **For the other 98 an approximation is unavoidable** (the physics core keeps 32 corners), and the choice is between a hull inside the model and a hull outside it. The inner hull loses volume (the model is a little smaller than it looks, bodies overlap the picture by a small amount), the outer hull gains it (bodies rest a little above the surface). The measured sizes are similar (median under 0.013 either way, worst 0.08 inside and 0.14 outside); the inner hull built in every case and the outer hull did not in four. That advantage is conditional: the four refusals look like a defect of `Hull::new` (the family of card 9-38), not a property of the method, so if card 9-38 is fixed the outer hull builds too. What remains is the choice between a hull inside the model (it builds, but is smaller than the picture, so bodies sink into the visible surface a little and a fast body can pass through a thin part: tunnelling was not measured) and one outside it (nothing sinks, bodies rest a little above the surface).
3. **One hull per model.** A concave model (the tree, a character, a ladder) gets one convex hull that fills its hollows. The physics core has no compound shape (a body has one shape), so splitting a model into several hulls (convex decomposition, for example V-HACD in other engines: general knowledge, not measured here) is not a tool step but a feature of the physics API. It is out of scope here and was not measured.

## 4. Recommendation and choices for the owner

**Recommendation:** the exact hull when it has at most 32 corners, and the inner greedy selection otherwise, as a new `assetc` command that writes the hull points; the output builds in the physics core in every case measured. Plane removal (outer) is better where "never look like it overlaps" matters more than "always builds", and can be added behind the same command.

| # | Choice | Options | Recommendation |
|---|---|---|---|
| H1 | The reduction for models over 32 corners | inner greedy; outer plane removal; box only | inner greedy now; revisit now that card 9-39 is done (9-38 cleared three of the four outer refusals, 9-39 the last one), since the outer hull builds too |
| H2 | A limit on the volume change | report the change per model; refuse a model whose change passes a value the owner sets; none | report it, no refusal |
| H3 | Where the hull routine lives | own convex hull in the tool (no dependency); a crate | own, as the format code is |
| H4 | A hull made by hand for a model | the tool reads a second file (a hand-made hull) when it exists; or never | not now |

Cards: the tool is a new card after the choice (the follow-up of this note); card 9-38 held the refused valid inputs and fixed four of the six; card 9-39 fixed the other two, so all 153 models build in every reduction.

## 5. Not verified

- **The figures of sections 1 to 3 come from a Python script (SciPy) run once;** the tool of card 9-44 (section 6) reproduces the inner method in Rust and was checked against those figures, but the plane-removal and slab methods were not implemented, and the greedy parameters were not tuned or varied.
- **Volume is the only quality measure.** How the reduced hulls behave in a physics scene (resting height, rolling, stacking) was not simulated; a hull with 0.08 less volume can still be wrong in a corner that matters.
- **One pack.** Static platformer pieces from one exporter, no hulls made by hand, none named as a collision shape; other content (round props, terrain) may reduce differently.
- **The refusals** of `Hull::new` on the four outer results and the 22-corner slab hull are reported, not explained.
- **Concave models** are represented by one hull and the volume ratio is against the hull of the points, so the real volume of the model, and how much empty space the hull adds, is not measured.
- One machine, Windows x86-64. Mermaid read by the author, not rendered.

## 6. The tool (card 9-44)

The owner took the recommendations H1 to H4 (2026-12-01). `assetc model.obj model.hull` writes the hull points of a model as text: a `#` report line (points used, corners of the exact hull, corners kept, volume ratio) and one `v x y z` line per corner. No flag is accepted with a `.hull` output, as with `.dmesh`.

```mermaid
flowchart TD
  OBJ["model.obj"] --> P["obj::parse: the distinct points that a face uses"]
  P --> H["convex_hull: incremental, one cone per point that a face sees"]
  H --> K["corners: vertices on at least 3 different planes (within the reach)"]
  K --> Q{"at most 32 corners?"}
  Q -->|yes| W["write them, ratio 1"]
  Q -->|no| G["greedy: 6 axis extremes, then the corner that adds most volume, until 32"]
  G --> W2["write them, ratio = volume kept / volume of the exact hull"]
  H -->|"no volume (all points flat)"| E["refused: the points of the mesh have no volume"]
```

What was measured (Windows, release build, the same 153 models of the Kenney kit and the nine of card 9-42; the pack is not in the repository):

| item | result |
|---|---|
| builds in `Hull::new` | 153 of 153 outputs (a throwaway test, not kept), exact hulls and reduced ones alike |
| models reduced | 97 have more than 32 corners and are cut to 32; 56 are written whole (the SciPy run had 98 and 55: a point within the reach of a face is not a corner here) |
| volume ratio of the 97 | median 0.992, 10th percentile 0.967, worst 0.921 (section 2, SciPy: 0.9924, 0.9624 and 0.9177 as 1 minus the loss); against SciPy per model the ratio differs by at most 0.0087 |
| corner counts | the exact hull has a different number of corners than in the SciPy run for 29 models: fewer for 28 (by 1 to 20: near-coplanar points are merged, within a hundred-thousandth of the model's size), more for one (`platform-overhang`, 18 against 16: two points that are on the surface within rounding were kept; card 9-46 made it 16); one model that SciPy had at more than 32 is written whole here |
| time | 153 models, one process each, 35 s together (about 0.2 s each); the second pack: 0.3 to 0.6 s for 500 to 3,000 points, 1.7 s for 6,000 (`homer`), 3.1 to 3.7 s for `teapot` and `cheburashka` (878 and 849 corners of the exact hull) |
| refused | `alligator` and `woody` of the second pack: flat meshes (every z is 0), "the points of the mesh have no volume" |
| not finite | a `nan` or `inf` coordinate of a point that a face uses is refused ("a coordinate of the mesh is not a finite number"); before the review it was accepted and the point was dropped |

Limits found on the way, all fixed in the code and pinned by tests: the first form kept points that lay on a face or an edge as corners (a plain crate came out with 25), and on a surface that is flat to within rounding the incremental hull could leave a gap (a point that saw two patches, a hole, a pinch), which made the reported volume wrong by up to 15%.

Card 9-46 (after the first version): a point that sees a region of a noisy surface is skipped when its cone would hold less volume than the faces it replaces (the artificial cube with noise of 1.5 reaches, seed 397, gave a volume 11% too small and now gives the cube's), and a corner that the corners next to it enclose to within the reach is no corner (`platform-overhang` has 16 corners, as SciPy found, and `character-oodi` 135 instead of 137; the other 151 outputs of the Kenney kit are byte-identical). Not verified for the tool: the plane-removal reduction (it would add volume instead of losing it) is not implemented; the cost grows with the corners of the exact hull (card 9-45 made the build of the hull about 50 times faster: 5,000 corners of a generated sphere 0.13 s instead of 7 s, a whole run 4 s instead of 16 s; 19,490 corners 17 s in the release build, the greedy selection being most of it, where the first builder gave no result in 300 s), with no limit or warning; a noise beyond what 400 seeds of that one cube show was not searched; how a reduced hull behaves in a physics scene was checked by card 9-50 (159 hull files of both packs load in the sandbox, run 600 frames and rest on a floor from four orientations: the 103 reduced hulls rest at the floor, median 1 mm inside, one model (`teapot`) 9 cm inside because the reduction cut its volume to 91%; six exact hulls of the Kenney kit come to rest 9 to 33 cm inside a static box when dropped from 5 m, a defect of the physics core, card 9-51); one machine.

Card 9-64: `tools_assetc` is optimised in dev builds too (`[profile.dev.package.tools_assetc] opt-level = 2` in the workspace `Cargo.toml`, as card 8-84 did for physics; overflow checks and debug assertions stay on). Its time test of a 2,000-corner sphere took 37 to 49 s alone in a debug build and 69 and 71 s with other test runs on the machine (limit 60 s); optimised it takes 0.05 s for the hull and 1.7 s for the reduction on the laptop, against 1.1 and 5.0 s for the slow builder before card 9-45 built the same way. The limits went down with it, from 3 and 60 s (the 60 s of card 9-53) to 1.5 and 12 s (with coverage instrumentation, as in the `metrics` job, the laptop takes 0.26 and 4.4 s): the hull limit still fails a builder as slow as the old one on a runner 1.4 times as slow as the laptop or slower, and the reduction limit keeps "seconds, not minutes" with room for an instrumented run on a slow runner under load.
