# Demolition game, version 0: design note `[P]` (card 9-142)

Status: proposal. The owner picked a 3D demolition game as the first game to show what the engine can do (2026-12-11). Nothing in sections 4 to 7 is built, and no card of section 6 is created, before the owner approves this note.

## 1. The game

The player has a few shots to knock down a structure of boxes. Aim a cannon, fire, watch it fall, and replay the shot. Later levels add a swinging wrecking ball. Similar games `[K]` (from memory, not checked): Boom Blox (3D), Angry Birds and Crush the Castle (2D), Besiege (building the siege engine).

What it is meant to show: many 3D rigid bodies, fast hits, joints, replays that are exact because the engine is deterministic, and one build running on OpenGL and Vulkan.

The working title "Wrecking Crew" used in the session is the name of a Nintendo game of 1985, so it is not used here (choice C1).

## 2. What the engine has

| Need | Today | Gap |
|---|---|---|
| Boxes, spheres, hulls, joints | `physics::d3` | none known for the shapes |
| Fast cannonball | time of impact in `physics::d3` | behaviour of a hit tower is not measured (section 3) |
| Lit, textured scene, orbit camera | `app_sandbox3d`, `render` | the sample is capped at 128 pieces and 160 objects; one directional light, no shadows |
| Aiming | `input` actions, keys and pointer | none needed: yaw, pitch and power, no ray cast (the engine has none) |
| Replay | `World::state_hash`, determinism D0 and D1 | recording the shots is new, small code |
| Impact sound | `sync_audio` cues, `adapter_audio_miniaudio` | no game loop sends sound to the device (card 9-19); pan follows world x only, so it is wrong after the camera orbits |
| Score and text on screen | none | no text drawing (card 9-20) |

## 3. The main risk

Card 9-88 measured a column of eight boxes hit **from above** by a heavy body: from 30 to 200 m/s the lowest box centre fell from 0.5 m to between 0.149 and 0.208 m with the default solver, that is, boxes sank into the floor. No solver setting fixed every case. A **sideways** hit on a wide tower, which is this game, has not been measured. Other open points of the same area: a heavy body on light ones behaves badly, and a loaded joint stretches more than expected (a wrecking ball is a heavy load on a joint).

Step time: the large pyramid of 1,015 boxes took a median of 11.6 ms per step on 4 workers ([budget 8-14](../../docs/budgets/physics-benchmark-8-14.md), laptop, resting scene, older code). A scene of about 300 boxes should fit a 60 Hz frame, but this is an inference: a collapsing tower and the drawing of 300 objects are not measured.

So the first card is a measurement with a go or no-go, before any game code.

## 4. First card: feasibility of the shot

A tower of about 300 boxes on a static floor, hit from the side by a sphere of density 5 at 10, 20, 30 and 40 m/s, from several start points. Proposed pass values (for the owner, not a gate):

| Measure | Pass |
|---|---|
| Deepest sink of a box into the floor | at most 0.1 of the box edge |
| Refused steps | none |
| Physics step, 4 workers, laptop | median at most 8 ms |
| After the shot | the pile is asleep within 20 s |
| Replay | same hash twice, and with 1 and 4 workers |

The same card records the stretch of one distance joint that carries a wrecking ball, as a number for the later card.

If it fails, the owner chooses: design around it (slower shots, lower and wider structures) or fix the solver first (card 9-88, Class 2, size unknown).

## 5. Shape of the code (proposal)

One new layer 4 crate, `engine/app_demolition`, with the same split as `app_sandbox3d`: plain tested code over a render device passed as a trait object, and a thin part that owns the window. No change to the architecture gate (`app_*` is already layer 4) and no new third-party dependency.

```mermaid
flowchart TB
    subgraph L4["app_demolition (new, layer 4)"]
        CTL["aim and fire controls"] --> RULES["rules: shots, level, score"]
        RULES --> REC["shot record and replay"]
        LVL["level: boxes and joints"] --> RULES
    end
    RULES --> ECS["ecs and scene"]
    ECS --> SP["sync_physics"] --> PH["physics::d3"]
    ECS --> SR["sync_render"] --> RD["render port"]
    ECS --> SA["sync_audio"] --> AU["audio"]
    RD --> GL["OpenGL"]
    RD --> VK["Vulkan"]
    AU --> MA["miniaudio"]
```

A replay stores the level, the seed and, for each shot, the step number, yaw, pitch and power. It does not store body states. It is exact on one machine; across Windows and Linux only with the `cross-platform-determinism` feature.

## 6. Proposed cards

Ids are given when the cards are created, after approval. Classes are expected ones; the classifier decides.

| Step | Card | Done when | Class |
|---|---|---|---|
| W1 | Feasibility of the shot (section 4) | the table of section 4 is filled and the owner has said go or no-go | 1 |
| W2 | Playable core: tower, aim, fire, reset, orbit camera, OpenGL and Vulkan | a shot can be played on both; no allocation per warm frame | 2 |
| W3 | Record and replay a game | a replay ends with the same state hash as the game | 2 |
| W4 | Impact sounds on the speakers (card 9-19) | a hit is heard in the game | 2 |
| W5 | Text on screen: shots left and score (card 9-20) | both are readable | 2 |
| W6 | Three levels, scoring, win and lose | the three levels can be finished | 1 |
| W7 | Wrecking ball on a chain or rod | a level that uses it passes the section 4 measures | 2 |

Not in version 0: shadows, dust particles, gamepad, menus, a level editor, a game starter shared with other games (card 9-18).

## 7. Choices for the owner

| # | Choice | Options | Recommendation |
|---|---|---|---|
| C1 | Name | (a) keep the neutral name "demolition" until later · (b) pick a title now | (a) |
| C2 | Where the game lives | (a) a crate in this repository · (b) its own repository | (a): the gates apply and no packaging work is needed; the game is then public under Apache-2.0 |
| C3 | First weapon | (a) cannon · (b) wrecking ball | (a): no joint, so less risk |
| C4 | Art | (a) plain textured boxes · (b) Kenney CC0 models with hulls | (a) first |
| C5 | Pass values of section 4 | (a) as proposed · (b) other values | (a) |
