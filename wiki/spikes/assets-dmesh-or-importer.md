# Assets: the own `dmesh` format or an importer, tried on one real model pack

Spike of card 9-2 (Class 1: a design note and a spike; no engine code is changed, nothing from the model pack is committed), run on 2026-11-30. It follows card 8-16, which built the `dmesh` format and an OBJ converter (`assetc`) and tried them on generated and hand-written files only. The question of the card: for the first real 3D content, keep the own format or take an importer, with the limit on hulls built from file points in view (F-HULL of the phase 8 milestone review). The owner chooses at the end; section 5 lists the choices.

```mermaid
flowchart TD
  M["real model pack: Kenney Platformer Kit 4.1, CC0, 153 models, each as OBJ, GLB and FBX"] --> A["option A: own path (8-16)<br/>OBJ -> assetc -> dmesh (bytes in, bytes out)"]
  M --> B["option B: an importer crate in assetc<br/>glTF or OBJ -> own dmesh writer"]
  A --> R["render: dmesh vertices (nothing draws a dmesh yet, card 8-138)"]
  B --> R
  M --> P["points of the mesh"]
  P --> H["physics Hull::new: at most 64 input points, at most 32 corners"]
  H --> X["27 of 153 models build; 126 are refused or too big, whichever format brought the points"]
  A -.-> P
  B -.-> P
```

## 1. What was tried

**The model pack.** The Kenney Platformer Kit 4.1 (kenney.nl), downloaded by the owner and unpacked outside the repository (the licence file in the pack reads Creative Commons Zero, CC0; it asks for no attribution). 153 models of a 3D platformer (grass and snow blocks, ramps, fences, a tree, a character) as OBJ with a material file, GLB and FBX. The files are not committed: the note needs the numbers, and a CC0 pack can be fetched again; what a later test needs from it is one small file, chosen when that card is picked.

**What was run.** (1) The existing converter `assetc` (OBJ to `dmesh`) on every OBJ of the pack. (2) The physics hull `Hull::new` on the points of every model, in a throwaway test that was deleted before the commit. (3) A convex hull from SciPy (Qhull) as an independent reference for the corner counts. (4) The facts about two candidate importers, read from crates.io (section 3). The throwaway sources and the one-line patch of section 2 are in the author's scratch folder, not in the repository.

## 2. What the own path did

| item | result |
|---|---|
| first run, unchanged converter | refused every model at line 7: `malformed OBJ statement` |
| cause | the pack writes a colour after each position, `v x y z r g b`; the reader takes three or four numbers. All 15,329 vertex lines of the pack have six numbers |
| what else the pack uses | all 44,083 faces are triangles, corners are `v/vt/vn`, 10,181 normals, 2,572 uvs, 312 `g` and 312 `usemtl` statements (two to four per file in 148 files, one in five), no smoothing groups, no negative indices: all already supported, and the repeated groups are merged into one mesh without an error (whether the merged result is right was not seen, nothing was drawn) |
| with one throwaway change (accept up to six numbers on a `v` line, ignore the colour) | all 153 models convert, no other error; 12.3 s for the 153 runs on this laptop, mostly the start of 153 processes |
| size, all 153 | OBJ 2,168,937 bytes (without the material files) become 1,075,074 bytes of `dmesh`; the 153 GLB files total 3,210,960 bytes (they carry more than the geometry; not inspected) |
| the output against its source (card 8-139) | checked for all 153 models with an independent script (not in the repository): every output triangle has the corners of its OBJ face in order, every vertex equals the values of its OBJ corner (position, normal, and the uv with its v flipped), the vertex count equals the number of distinct corners, every normal has unit length, every uv is inside the unit square; no triangle has its three vertex normals on the other side of its winding, so the winding of the file agrees with its normals. The files hold 94 triangles with no area (ten models, 56 of them in `trap-spikes-large`); the converter keeps them as the file has them |
| a second pack, nine models of another origin (card 9-42) | nine OBJ files from the public repository `common-3d-test-models` (described by that repository as meshes of several origins, among them the Blender head Suzanne and the Utah teapot; licences differ and none is copied into this repository), all convert without an error to 53,583 triangles. An independent script (not in the repository) found every vertex equal to its source (position, the normal of the file or, for a corner without one, the flat normal of its triangle, the uv with its v flipped or zero when absent), the vertex counts equal to the distinct corners plus the corners without a normal, and no triangle without area. What the first pack never had occurred here: 468 quads (one model), a smoothing-group line and an object line together with a material line (one model), corners with a normal and no uv, with a uv and no normal, and with neither. Not seen yet in a real file: a polygon of more than four corners, a third uv, a non-UTF-8 comment, a negative index (the converter now handles the first and the third of these by hand-made tests, card 9-42: a concave polygon is cut by ear clipping, a comment may hold any bytes). Finding: five triangles of Suzanne, each born from a different quad by the fan cut, are wound against their vertex normals; two of the five quads are among the six most bent quads of the model (the normals of their two halves are almost at a right angle), three are flat or nearly flat; cutting every quad along its other diagonal gives no such triangle (fixed in card 9-43: such a quad is now cut along the other diagonal, the output of the 153 Kenney models is byte for byte the same, in the second pack only Suzanne changed, and its five triangles are gone). The 25 triangles of the beetle wound against their normals are triangles of the file itself, not of a cut |
| three models | `character-oopi` (506 vertex lines): OBJ 73,014, `dmesh` 22,348, GLB 211,344 bytes; `tree-pine-small` (115): 20,495, 7,648, 22,440; `platform-ramp` (56): 6,860, 6,400, 10,092 |

Own code on this path, counted with `wc -l` and tests excluded: `dmesh.rs` 389 lines, the OBJ reader 132, the mesh builder 119, in all 640. No new dependency; the library crate takes bytes and returns bytes, only the `assetc` command reads and writes files.

The colour is dropped, as the change was written: `dmesh` has no colour attribute and nothing draws one yet. Whether to keep it is a choice in section 5.

## 3. What an importer would be

Read from the crates.io pages by a helper agent on 2026-11-30, partly unreliable (the helper said some page summaries were wrong and used the version entries instead); not built, not run, not read in source.

| | `tobj` (OBJ only) | `gltf` (glTF and GLB) |
|---|---|---|
| version read | 4.0.5, released 2026-08-02 | 1.4.1, released 2024-05-10 |
| licence read | MIT | MIT OR Apache-2.0 |
| normal dependencies listed | all optional; default feature pulls one (`ahash`) | `byteorder`, `gltf-json`, `lazy_static`, `serde_json` always; `base64`, `image`, `urlencoding` with the default feature `import`; the dependencies of `gltf-json` (among them `serde`) were not read |
| what it would replace | the 132-line OBJ reader, nothing else | a glTF reader that does not exist yet (the own path has no glTF input) |

An importer in `assetc` is a dev-time tool dependency, tier T2 in `THIRD_PARTY.md`, with a row (tier, licence, version, port `none`, exit plan: the own reader). It is a new dependency, so Class 2 for the card that adds it. Sandbox: the own library takes bytes; `gltf`'s default `import` feature suggests that it reads files and URIs for external buffers and images (it pulls `urlencoding` and `image`), which is not checked in the source here.

## 4. A hull from the points of a model

This part does not depend on the format: both options hand over the same vertices.

| item | result |
|---|---|
| limits of `Hull::new` | at most 64 input points and at most 32 corners (`MAX_INPUT_POINTS`, `MAX_HULL_VERTICES`) |
| models with at most 64 distinct points | 60 of 153; the other 93 are too big to pass in |
| of those 60 | 27 build (60 minus the 33 refused; the run printed the refusals, not the count); 33 are refused as `InvalidShape` |
| why 32 of the 33 | their hull has 33 to 38 corners (SciPy, same points), over the corner limit; for example the grass block (60 points, 36 corners) |
| the 33rd, `platform-overhang` | 48 points, only 16 corners by SciPy, still refused. The 16 corners alone build. Adding one point back (-0.2905, 0.12, -0.5), which lies on the hull surface (SciPy: distance 0, same 16 corners, same volume) makes `Hull::new` return `InvalidShape`. A cube with a point on an edge, on a face or inside builds, so it is not every surface point. Cause not found |
| three printed from the same run | `jewel` 8 points, 8 corners; `fence-low-straight` 48 points, 20 corners; `platform-ramp` 56 points, 18 corners: all build |

So the physics hull takes 27 of the 153 real models as they come. For the others a step between the file and the hull is needed that reduces the points (a hull of at most 32 corners that encloses the model, or a few hulls). That step is the same for A and B, so it does not decide between them, but it is the larger part of "a real model in the physics world". The thin-hull limit did not show up as a cause on these models, but that is inferred: `Hull::new` returns `InvalidShape` for every cause and does not name it, so only the corner counts above explain 32 of the 33 refusals; the one unexplained refusal is the overhang, whose extent (1 by 0.43 by 0.46 m) is not thin.

## 5. Recommendation and choices for the owner

**Recommendation: keep the own path (A) for now.** One small rule (colour on a `v` line) takes the whole pack through it, it has no dependency, and the format already exists and is pinned. An importer pays when the content brings what OBJ cannot hold (a scene graph, skeletons, animation, embedded materials); the first content, static blocks and props, does not. A glTF importer can be added later as a T2 tool with the own writer behind it, so choosing A closes nothing (a judgement: no importer was tried).

| # | Choice | Options | Recommendation |
|---|---|---|---|
| C1 | Format of the first real content | A: own OBJ path, one rule added; B: a glTF importer now | A |
| C2 | The vertex colour of an OBJ `v` line | drop it (the change measured here); keep it as a new `dmesh` attribute (a format change, Class 2) | drop now, a card for the attribute when a sample needs it |
| C3 | The step from a mesh to a physics hull | a new tool step that reduces points to a hull of at most 32 corners; or accept only hand-made hull points | the tool step, as a design card |
| C4 | `Hull::new` refusing the 48-point overhang | find the cause and fix, or document | find the cause (a card with the repro) |

Board cards for the follow-ups: 9-37 (the vertex colour, C2), 9-15 (the step from a mesh to a hull, C3), 9-38 (the overhang, C4).

**Owner decision (2026-12-01):** all four recommendations were taken: C1 A (the own OBJ path), C2 drop the colour (done in 9-37), C3 the tool step (card 9-44, with the choices H1 to H4 of [mesh-to-hull-reduction](mesh-to-hull-reduction.md) taken as recommended), C4 find the cause (done in 9-38, 9-39 and 9-40).

## 6. Not verified

- **No importer was built or run.** Section 3 is crates.io metadata read through a helper, partly unreliable; the code size and the behaviour on this pack of either crate are unknown, and the size of an own glTF reader was not estimated.
- **Little was drawn.** At the time of this spike no `dmesh` of the pack was loaded into a sample. Since card 8-138 two converted models (`platform-overhang` and `arrow`) were drawn by the mesh sample on OpenGL and the owner found them good (said in chat on 2026-11-30, not recorded elsewhere); the other 151 were not drawn. The winding and the normals of all 153 were checked as numbers (card 8-139, section 2), not seen.
- **The throwaway change** (six numbers on a `v` line) was not tested beyond the 153 conversions: it takes a fourth number as `w` and a fifth and sixth as colour without telling them apart, which a real change must do properly, with tests.
- **One pack, one exporter.** Static platformer pieces from one tool. Smoothing groups, concave or non-planar polygons, a third uv coordinate and non-UTF-8 comments (open points of card 8-139) did not occur in this pack; card 9-42 tried a second pack of nine models, which had quads, a smoothing group and an object line (section 2) but still no polygon above four corners, no third uv, no non-UTF-8 comment and no negative index, so those four are tried by hand-made inputs only, not on real exports; the converter was made robust to two of them without real files (a comment that is not UTF-8 is skipped, a concave polygon of five corners or more is cut by ear clipping). Several objects in one file did occur (see section 2) and were merged without an error, but the merged mesh was not looked at.
- **The corner counts** of section 4 come from SciPy on the exact points; `Hull::new` drops near-coplanar points on its own terms (for `platform-ramp` it keeps 18 corners where SciPy counts 27), so a model near the limit can fall either side.
- **The overhang refusal** is reproduced, not explained; whether it is a bug of the hull builder or an honest tolerance is not known. One machine, Windows x86-64, release build of the converter and a debug build of the throwaway test.
- Mermaid read by the author, not rendered.
