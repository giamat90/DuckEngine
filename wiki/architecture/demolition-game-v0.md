# Demolition game, version 0: design note `[P]` (card 9-142)

Status: approved by the owner on 2026-12-11 (card 9-142); the owner's choices are recorded in section 7. Card 9-143 (W1) measured the shot on 2026-12-12: **the pass value for the sink is not met, the other values are met** (section 4). The owner decided go on 2026-12-12 with a looser sink value (section 4).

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
| Impact sound | `sync_audio` cues, `adapter_audio_miniaudio` | the game plays impacts on the default device (card 9-19, section 5c); the sandbox 2D still sends nothing to a device |
| Score and text on screen | none | no text drawing (card 9-20) |

## 3. The main risk

Card 9-88 measured a column of eight boxes hit **from above** by a heavy body: from 30 to 200 m/s the lowest box centre fell from 0.5 m to between 0.149 and 0.208 m with the default solver, that is, boxes sank into the floor. No solver setting fixed every case. A **sideways** hit on a wide tower, which is this game, has not been measured. Other open points of the same area: a heavy body on light ones behaves badly, and a loaded joint stretches more than expected (a wrecking ball is a heavy load on a joint).

Step time: the large pyramid of 1,015 boxes took a median of 11.6 ms per step on 4 workers ([budget 8-14](../../docs/budgets/physics-benchmark-8-14.md), laptop, resting scene, older code). A scene of about 300 boxes should fit a 60 Hz frame, but this is an inference: a collapsing tower and the drawing of 300 objects are not measured.

So the first card is a measurement with a go or no-go, before any game code.

## 4. First card: feasibility of the shot (measured, card 9-143)

**Scene.** A static floor of 60 m by 60 m. A tower of 300 boxes (edge 0.5 m, density 1, 6 wide, 5 deep, 10 high, touching, resting on the floor). A sphere of radius 0.4 m and density 5, angular damping 2 per second, starts 3 m from the tower's face and flies along +x at 10, 20, 30 or 40 m/s with no aim correction for gravity: it falls about 0.44 m on the way at 10 m/s, so the five heights are start heights and the impact height is lower (a start at 0.5 m hits at the foot of the tower at 10 m/s). 20 starts per speed: 5 heights (0.5, 1.25, 2, 2.75, 3.5 m) times 4 side offsets (0, 0.1, 0.2, 0.3 m). Default solver configuration, scalar contact path on a pool of 4 workers, 1/60 s, sleeping on, bodies below -2 m destroyed. Tool: `cargo run --release -p tools_physics_bench --example demolition_w1` (control without a hit: add `rest`).

**Results** (Windows laptop, 4 workers, release, code of `develop` at `7a4e833`; 80 shots; each shot run three times: 4 workers twice and 1 worker):

| Measure | Pass | 10 m/s | 20 m/s | 30 m/s | 40 m/s | Verdict |
|---|---|---|---|---|---|---|
| Deepest sink of the lowest box corner during the shot (m) | at most 0.05 | 0.008 to 0.132 (12 of 20 over) | 0.009 to 0.157 (16 of 20 over) | 0.056 to 0.153 (20 of 20 over) | 0.085 to 0.152 (20 of 20 over) | **not met** |
| Sink at the end of the run (m) | not a pass value | at most 0.0040 | 0.0056 | 0.0035 | 0.0038 | every pile settles back |
| Refused steps | none | 0 | 0 | 0 | 0 | met |
| Pair and manifold lists complete every step | yes | yes | yes | yes | yes | met |
| Physics step, 300 steps from the moment the sphere reaches the tower's face: worst median (ms), worst p95 (ms) | 8 and 13 | 3.49, 4.06 | 2.15, 2.62 | 1.70, 2.08 | 1.45, 1.90 | met, with room |
| Pile asleep within 20 s | all 20 | 19 of 20 | 19 of 20 | 20 of 20 | 19 of 20 | **not met** in 3 shots (10 m/s, 3.5 m high, 0.2 m side: 279 boxes awake; 20 m/s, 0.5 m, 0.1 m: 280 awake; 40 m/s, 2.75 m, 0 m: 225 awake and the sphere awake) |
| Same hash twice, and with 1 and 4 workers | yes | yes | yes | yes | yes | met (0 of 80 differ) |

The sweep was run three times while the card was open. The first two ran on `develop` at `b342f2a` and agreed on the sink, sleep and hash columns (worst sink 0.161 m; 2 piles not asleep); the figures above are from the last run, on the merged `develop` at `7a4e833`, after the physics cards 9-136 to 9-139 had landed, and they differ a little (worst sink 0.157 m, 3 piles not asleep), so the 0.05 pass value is missed in every run and which shots stay awake is not stable. Times differ by a few tenths of a millisecond between runs. Control without a hit (the sphere placed to the side, not moving): sink 0.0047 m, the tower asleep after 173 steps in the earlier run. So the dip is caused by the hit and is not the tower settling.

**Rod.** One rigid distance joint of 4 m, released horizontally with a sphere of density 20 and radius 0.4 m: the longest rod over 600 steps is 4.0007 m (stretch 0.0007 m). The rod hits nothing in this run, so a wrecking ball striking a tower is not covered. A free swing of this load does not stretch the joint; a heavier load or a chain is not measured.

**Reading.** Time and determinism are not a problem: the step is two to five times faster than the budget. The boxes of a collapsing tower dip into the floor by up to 0.16 m (up to a third of the edge; 51 of 80 shots are over 0.1 m) while they land (a box that falls 5 m reaches about 10 m/s; landing speeds were not recorded), and come back out: at the end of every shot no box is more than 6 mm below the floor top. Not measured here: whether the dip is visible on screen; whether a lower pass value is needed for a game that is only watched. A slow pile that is still awake after 20 s happens in 3 of 80 shots.

**Decision of the owner (2026-12-12): go, option (1).** Pass value of the sink from now on: no more than 0.35 of the edge (0.17 m) during the shot and 0.01 m at the end; the sleep value stays as a report (3 of 80), watched in W2. Options as offered:

**Options for the owner.** (1) Go, and accept the dip: it is a transient and the end state is clean; whether it can be seen is not measured, W2 shows it on screen. Change the pass value to "no more than 0.35 of the edge (0.17 m) during the shot and 0.01 m at the end" (the maximum measured is 0.157 m, 0.31 of the edge). (2) Go, and design the first levels lower and wider so boxes fall less far. (3) Fix the solver first (card 9-88, Class 2, size unknown). Recommendation: (1), then see the shots on screen in W2 before spending effort on the solver.

```mermaid
flowchart LR
    S["80 shots: 4 speeds x 20 starts"] --> M["step time"] --> P1["met"]
    S --> D["hash, 1 and 4 workers"] --> P1
    S --> K["sink during the shot"] --> F1["not met: 0.008 to 0.157 m"]
    S --> E["sink at the end"] --> P1
    S --> A["asleep within 20 s"] --> F2["not met: 3 of 80"]
    F1 --> O["owner: go, design around, or fix the solver"]
    F2 --> O
    P1 --> O
```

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

### 5a. What W2 built (card 9-144)

The crate `engine/app_demolition` exists (layer 4, no new dependency, no architecture gate change). It reuses the renderer, the orbit camera and the mesh numbers of `app_sandbox3d`; two small changes were made there: the renderer takes the number of objects as a parameter (`Renderer::with_capacity`; the sandbox keeps its 160) and it writes an object's uniform buffer only when the block changed.

```mermaid
flowchart LR
    subgraph app_demolition
        CTL["controls: arrows, Q E, Space, R"] --> REQ["Requests"]
        SCR["script: three fixed shots"] --> REQ
        REQ --> GAME["Game: aim, fire, reset, frame"]
        LVL["level: floor and 300 boxes"] --> GAME
        AIM["Aim: yaw, pitch, power"] --> GAME
        GAME --> SES["Session: game, renderer, controls"]
    end
    SES --> REN["app_sandbox3d Renderer (capacity 309)"]
    GAME --> SYNC["sync_physics, scene, sync_render"]
    REN --> NUL["Null"]
    REN --> GL["OpenGL"]
    REN --> VK["Vulkan"]
```

Play: arrows turn and lift the cannon, Q and E take power off and add it (10 to 40 m/s), Space or the primary button fires (8 balls a level), R starts again, the secondary button drags the camera, the wheel zooms. `--script` fires three fixed shots at frames 30, 330 and 630 and takes one physics step per frame whatever the clock says; `--null` runs with no window.

**Measured** (laptop, release, serial solver, 900 scripted frames, `develop` at `fba5bf5` plus this card; the machine was not idle and this is not the benchmark protocol; the frame time is the game, physics and drawing work of a frame without the wait between frames):

| Measure | Done when | Null | OpenGL | Vulkan | Verdict |
|---|---|---|---|---|---|
| State hash after 900 frames | the same on all three | `a2fa5e12f3fcb51d` | `a2fa5e12f3fcb51d` | `a2fa5e12f3fcb51d` | met |
| Allocator calls per frame | none in a warm frame | 0 in every frame of the 700-frame script (three shots and their collapses) on the game and the renderer | not measured | not measured | met on the Null device, serial solver, calling thread only |
| Mean CPU frame, 300 boxes | at most 16.7 ms, report only | 2.6 to 3.1 ms | 5.1 to 6.1 ms | 52 to 58 ms | met on OpenGL; **not met on Vulkan** |

The same hash on the three devices shows that the game logic and the physics do not depend on the device (the physics never reads it); it does not show that the three pictures agree, and nobody compared them. The Vulkan figure: a timed run (temporary probe, not kept) split the Vulkan frame into 68 ms for the buffer writes (208 writes a frame on average, about 0.3 ms each), 12 ms for the submit and 1.4 ms for the end of the frame, 86 ms in all on a busier machine; on OpenGL the writes took 1.4 ms of 9 ms. The Vulkan device waits on a fence after every buffer write (read in the code, `upload.rs`), and the renderer writes one buffer per object. Card 9-152 (Backlog) batches the writes. A reset frame allocates (it builds the worlds again), and so do the first frames of a level. Not measured: the pool solver, how the picture looks (nobody has looked at it on a screen yet; the floor texture is one stretched checker), whether the dip of section 4 is visible. Not done: a ball that leaves the floor is not removed, there is no score or text (W5), no sound (W4), no replay (W3).

### 5b. What W3 built (card 9-145)

A replay is the shots of a game and nothing else. The engine is deterministic, so the same shots fired at the same physics steps give the same state hash; no body state is stored. The file is a few lines of text (about 400 bytes for three shots): the version, the level, the steps run, one `shot` line per shot (the step it was fired at and the three aim values as the exact bits of the numbers, so the text round-trip loses nothing) and the hash at the end. `Game` records each shot as it is fired and `Game::replay()` gives the replay of the game since its last reset. A `Player` feeds a replay to a game: a frame of no time that fires the shot when its step comes, otherwise a frame of exactly one physics step, so the replay is the same however the original frames were cut up (a played game has frames of any length).

```mermaid
flowchart LR
    P["played game: frames of any length"] -->|"Game records each shot: step and aim"| R["Replay: steps, shots, hash"]
    R -->|"--record FILE: text"| F[("file")]
    F -->|"--replay FILE: read, parse, check"| PL["Player: one step per frame"]
    PL --> G["a new Game"]
    G --> V{"hash equal?"}
    R -.->|"recorded hash"| V
    V -->|"yes: exit 0"| OK["replay ok"]
    V -->|"no: exit 1"| BAD["replay differs"]
```

Command line: `--record FILE` writes the game when the run ends (with `--script`, the scripted game); `--replay FILE` plays a file on the chosen device (Null needs no `--frames`), prints `replay ok` or `replay differs` with both hashes and exits with code 1 when they differ; it cannot be combined with `--script`, `--record` or `--frames`. The file is read as untrusted input: at most 4096 bytes are read, the step count is limited to 1 000 000, at most 8 shots, in order, none after the last step, every aim number must be a number inside the limits of the cannon, every number must be written as this code writes it (digits only, no sign, no leading zero, hashes of 16 digits), anything else is an error that names the problem and the file.

Results (this laptop): the scripted game of 900 frames recorded and replayed on the Null device, in the OpenGL window and in the Vulkan window ends on `a2fa5e12f3fcb51d` every time, the hash W2 reported (the window runs were done by hand with the binary; the tests cover the Null device). A game with a reset in the middle replays from the reset to the same hash (a test). The same replay on 1 and on 4 solver workers ends on the recorded hash (a test). A replay with one shot left out ends on another hash, so the check can fail. Not covered: a replay made on another machine (the hash is the same across machines only with the `cross-platform-determinism` feature, and no replay file has been moved between Windows and Linux); a game with a reset in the middle records only what came after the reset; a game of more than 1 000 000 steps (4.6 hours) writes a file that `--replay` refuses; a replay of 1 000 000 steps takes minutes to run (the file is small, the work is not bounded by its size); the aim keys, the camera and the clock are not recorded (they do not touch the physics).

### 5c. What W4 built (card 9-19)

The game now makes the sound of a hit. After each physics step the game compares the velocity of every moving body (the tower's 300 boxes and the balls) with the one it had after the step before; a change of at least 2 m/s is an impact (gravity changes it by 0.16 m/s a step, so only a contact reaches that). This only reads the physics world, so listening changes nothing in the simulation: the scripted game still ends on `a2fa5e12f3fcb51d` with the sound on or off (a test). A collapsing tower has hundreds of boxes hitting at once, so a frame keeps only its six loudest impacts. Each becomes a voice of the audio engine: the gain follows how hard the hit was (0.2 at the threshold, 1 from 12 m/s), the pan follows where the body is seen from the camera (distance to the side of the view axis, 8 m to hard left or right), so it follows the camera when it is orbited (the sandbox panned by world x only). One click (a 50 ms decaying tone) is the only sound. Everything the voices add up to goes through a soft limiter that keeps every sample inside -1 and 1, so a pile of hits does not clip on the device.

```mermaid
flowchart LR
    PH["physics step"] -->|"velocity change per body"| IM["Impacts: 6 loudest of the frame"]
    IM -->|"gain by jolt, pan by camera"| EN["AudioEngine: 24 voices"]
    EN --> PR["AudioProcessor"] --> LI["soft limiter"]
    LI -->|"window runs"| DV["default sound device, its own thread"]
    LI -->|"--null runs"| MX["mixed in the program: loudest sample reported"]
```

Command line: sound is on by default. In a window it is played on the default sound device (miniaudio) and the run ends with `sound on the device, N callbacks, M underruns`; with no usable sound device (none, or one that will not open or start) the game runs silent and says `sound off: no usable sound device`; the report also counts the impacts the engine refused (no free voice, a full queue: lost, not retried). With `--null` the sound is mixed in the program (one 1/60 s block a frame, nothing is heard) and the run reports the loudest sample, which is how a test or a headless run knows a hit was heard. `--no-sound` turns it off.

Results (this laptop): in the scripted game of 900 frames nothing is heard before the first shot (frame 30), the first hit is heard on frame 42, 12 frames (0.2 s) after it, and the loudest sample is 0.75 (inside the limit). No allocator call in any of 700 script frames with the renderer and the sound on (Null device, the game's thread; the device's own thread is not counted, but its callback is a command drain, a mix and the limiter, and allocates nothing by reading). On the real device the OpenGL and the Vulkan window runs counted 2481 and 6509 callbacks with 0 underruns, and ended on the same hash. **Not done: nobody has listened to it.** The tests prove that the engine is given the hit, with the right gain and side, and that the device pulls the mixed sound; whether it sounds good, is the right loudness or has the right side on the owner's speakers is for the owner to judge. Not covered: a body that rolls with a velocity noise above 2 m/s a step would sound every step (the tower at rest and about 150 frames of a collapse were listened for, not a long roll); a body the world no longer has is still looked up every step. The click is a plain tone; a ball and a box sound the same; sounds are not recorded in a replay (they follow from the physics).

### 5d. What W5 built (card 9-20)

The game now writes two lines in the top left corner of the picture: `SHOTS 5/8` (shots left of the 8 a level allows) and `DOWN 123/300` (the score: boxes of the tower knocked down, that is moved at least one box edge, 0.5 m, from where they started). The score only reads the physics world, so the scripted game still ends on `a2fa5e12f3fcb51d` (a test), and a reset sets it to 0.

How the text gets to the screen: `app_demolition::font` holds a 5 by 7 bitmap font (digits, A to Z, `: / - .`) and turns each character into a mesh, one flat square for each lit cell. `Hud` places two instances of those meshes for each character, a dark one a little down and to the right and the text colour over it, in a scene of its own whose camera sits at the origin and looks down -z (so the view is 2 units high, and the text keeps its size in pixels per window height, not per width). The shared `Renderer` of the sandbox crate got an optional overlay (`enable_overlay`, `set_overlay`): its own pipeline with the depth test and write off, its own light (all ambient, so a colour is drawn as it is), its own white texel, its own object buffers with the same write cache, and its own draw queue that is recorded after the scene queue in the same render pass (a second pass was not used: reloading a pass is a risk on the Vulkan adapter). `Draw::overlay` has a default that does nothing, so the sandbox and the sprite sample are not touched. Text that did not change is not written again.

```mermaid
flowchart LR
    PH["physics world"] -->|"boxes moved >= 0.5 m"| SC["score: down"]
    GM["shots left"] --> TX["lines of text"]
    SC --> TX
    TX -->|"Hud: shadow + text per character"| OV["overlay scene: own camera, flat light"]
    FT["font: 5x7 cells -> glyph meshes"] --> OV
    OV -->|"Draw::overlay"| RN["Renderer overlay: no depth test, same pass, after the scene"]
    SN["scene"] -->|"Draw::draw"| RN
```

Results (this laptop): the scripted game ends on the same hash on Null, OpenGL and Vulkan (`a2fa5e12f3fcb51d`); no allocator call in any script frame with the renderer, the sound and the text on (Null device); a CPU rasteriser in the tests projects the text quads through the overlay camera and compares the cells with the font (not mirrored, not upside down, in the top left corner, at least 30 pixels high at 720p). The mean CPU frame is unchanged (OpenGL 14.6 ms, Vulkan 60 ms, which is card 9-152). **Not done: nobody has looked at the picture.** The tests prove the geometry and the numbers, and the window runs on OpenGL and Vulkan ran to the end, but whether the text is readable on a real screen (size, colour over the sky and the tower) is for the owner to judge. Not covered: characters other than the ones listed are left out (no lower case); no font file, no menus, no text over the width of 20 characters (that is the general text layer, an option left for later); the glyph meshes are 1 to 20 squares each and the screen holds at most 120 instances.

### 5e. What W6 built (card 9-146)

The game has three levels, played in turn: TOWER (the old one: 6 by 5 by 10 boxes, 8 shots, 270 of 300 boxes must be down), WALL (2 by 14 by 8, 6 shots, 210 of 224) and BUNKER (6 by 8 by 6, 7 shots, 260 of 288). A box counts as down when it has moved at least one box edge (0.5 m) from where it started (section 5d). The numbers were chosen by measurement, not by guess: a first try (a tall thin pillar, targets at 60 percent) fell to one shot, because one full-power ball knocks down 242 of the 300 boxes of the tower and all of the pillar. The targets now sit where a good player needs about three or four shots (the recorded wins use 4, 3 and 3).

The game is **won** the moment the target is down, and **lost** when no shot is left and the last one was fired 300 physics steps (5 s) ago, time for the boxes it hit to fall, and the target is still not down. Once decided it stays so, the count stops, and the cannon refuses to fire, until the level is started again (R, the same level) or, after a win, N goes on to the next level (the last level has no next). The text says what to do: `LEVEL 1 TOWER / SHOTS 8/8 / DOWN 0/270` while playing, `LEVEL 1 WON / N NEXT LEVEL / DOWN 271/270` after a win (`ALL LEVELS DONE` on the last), `LEVEL 1 LOST / R TRY AGAIN` after a loss. A new level builds a new world and puts the camera on its tower, like a reset; that allocates, a frame of play does not. The judging only reads the physics world and the count of shots, so the physics hash does not change: the scripted game of 900 frames on level 1 still ends on `a2fa5e12f3fcb51d` on Null, OpenGL and Vulkan.

A replay carries the number of its level (the file format is unchanged, the field was there since W3): playing it selects that level, and the parser refuses a level there is not and more shots than that level has. The report of a run gains a line, for example `level 2 WALL: won, 211/210 boxes down`. The recorded games are in `engine/app_demolition/replays/`: `levelN-win.txt` and `levelN-lose.txt` for N = 1 to 3, made with the real game (a search for aims at full power, then the shots recorded as a player would fire them); `--replay` plays any of them in a window, which is the way to see level 2 and 3 without winning the ones before. The losing games fire every ball sideways at power 10 and knock down nothing.

```mermaid
stateDiagram-v2
    [*] --> Playing: level starts
    Playing --> Won: boxes down >= target
    Playing --> Lost: no shot left, 300 steps after the last, target not reached
    Won --> Playing: N (next level) or R (same level)
    Lost --> Playing: R (same level)
    Won --> Won: last level, N does nothing
```

Results (this laptop): `cargo test --release -p app_demolition` plays every recorded win and loss back through the game (winning, losing, the number of shots, time for the last ball, the same hash twice; the stored hash is compared only on Windows x86-64, where it was recorded) and the three replay files also end on their recorded hash in windows on OpenGL and Vulkan. **Limits:** a recorded win reaches its target exactly (270 of 270 on level 1, 260 of 260 on level 3, 211 of 210 on level 2), so a change in the physics that moves one box changes the outcome of the recorded game and the test fails, which is the point of recording, but it means the targets are not a margin of safety; nobody has played the levels by hand, so whether they are fun, fair or too easy for a human aiming with the keys is not known (the search used the best aim of a grid, and a human is not as exact). No `--level` flag; no menu; no saved progress; the camera of a level is set by hand, not tuned by looking.

### 5f. What card 9-156 built: the aim guide

The cannon cannot be seen, so the player could not tell where a ball would go without spending one. While a shot can be fired (the level is being played and a shot is left) the game now draws the path of the next ball as a dense row of small yellow dots, one every two physics steps (30 a second) up to 4 s, the last on the spot where the ball first touches the floor or the tower. A first version also had a red marker; on a screenshot it was too much and the owner asked for denser dots only. The dots follow the aim keys at once and go when the shots are used up or the level is decided.

The path is worked out with the same arithmetic as the physics: from the muzzle with the velocity of the aim, gravity first and then the move, 1/60 s a step, no air drag (a ball has none). Every step is looked at in 16 points, so a ball that would clip the top corner of the tower is not missed, and the first touching point is found by halving. It checks the floor and the box the standing tower fills, widened by the radius of the ball. The dots are put into the scene as plain drawn spheres: no entity and no body, so the physics does not know them and the scripted game still ends on `a2fa5e12f3fcb51d`.

```mermaid
flowchart LR
    AIM["aim: yaw, pitch, power"] --> PRED["predict: steps of the physics, looked at 16 times each"]
    LV["level: size of the tower"] --> PRED
    PRED -->|"a dot every 2 steps, the last at the first touch"| SC["scene: small spheres"]
    SC --> RN["renderer"]
```

Tests: the dots are compared with the real ball, fired in the real game, step by step, and are within 1 cm of it; the last dot is within 0.8 m along the flight, 0.5 m up and 0.3 m across of the place the real ball is when its first hit is heard (that step is the one after the touch); a straight shot hits the front face, a weak one the floor, a turned cannon moves the hit to the matching side. **Limits:** it assumes the tower stands as it began, so with a half fallen tower the last dot says where the ball would meet the tower as it was, not the boxes that are left; the corners of the box are squared, so a graze of an edge is marked a little early; and on a screenshot (OpenGL, level 1) the dots read as the path, ending on the tower face when aimed at it and passing beside it when the cannon is turned; Vulkan was not looked at.

### 5g. What card 9-147 built: the wrecking ball (W7)

Level 4, **WRECKER**, is a tower of 6 by 5 by 8 boxes (240) that is hit with a wrecking ball instead of the cannon. A post 9.5 m high stands 6 m from the middle of the tower; a ball of density 20 (about 21 kg, against 5 for a cannon ball) hangs from its top on a rigid rod (the distance joint of `physics::d3`, no spring) whose length the player sets, **from 4.5 to 8.5 m, with the lift keys (up and down)**: a short rod meets the tower high, above its top at the shortest, and a long one low. The first version had a fixed rod of 7.5 m and the owner found it impossible to win, so the length was made a choice. The player chooses where it is let go from: **Q/E (power) set the angle of the rod, from 0.35 to 1.48 rad from the vertical (20 to 85 degrees)**, the turn keys swing the rod to the side as they turn the cannon on the other levels, Space lets it go, and it swings down into the tower. One go a level; the level is won at 120 boxes down and lost if the ball is let go and fewer than 120 have fallen 300 steps after (the same rule as the other levels).

The aim guide of 9-156 is reused: the dots show the arc the ball will take, on the circle of the rod, from the let-go point to the first touch of the floor or the tower, and the ball is drawn held at the let-go point until it is let go. The rod is drawn as a line of grey dots from the top of the post to the ball and the post as a thin box. All of these are drawn spheres and boxes in the scene (no entity, no body), and a body and a joint exist only after the let-go, so the scripted game on level 1 still ends on `a2fa5e12f3fcb51d`.

```mermaid
flowchart LR
    Q["Q/E: angle of the rod"] --> REL["let-go point on the circle"]
    T["turn keys: side"] --> REL
    REL --> ARC["swing: dots along the circle to the first touch"]
    REL -->|"Space"| BALL["ball at rest + distance joint to the post"]
    BALL --> PH["physics"]
    ARC --> SC["scene (drawn only)"]
```

**Measured before building** (a probe on the tower of level 1, rod 7.5 m, 600 steps, 300 boxes): the rod stretched 0.0005 to 0.0007 m, never more; the boxes sank 0.06 to 0.095 m (under the 0.17 m pass value of section 4); the boxes knocked 0.5 m or more were 91 to 222 depending on density and angle, so the ball is heavy (density 20) and let go high. On the level itself with the rod of 7.5 m, one go each (300 steps): 66 boxes down at power 20, 133 at 30 and 134 at 40 straight at the tower. With the length as a choice (straight at the tower, one go each): lifts 0 to 0.3 (rods of 4.5 to 6.5 m) pass over the tower, 0 down; lift 0.45 (rod 7.5 m) 106 down at power 25 and 120 (won) at 32 and 40; lift 0.6 (rod 8.5 m) 108 at 25, 120 at 32 and 122 at 40. The target of 120 is reached by a long rod let go high and missed by a short one or a low let-go. The recorded win is lift 0.45, power 40, straight at the tower (120 down, judged as soon as the target is reached); the recorded loss is the shortest rod.

**Not measured:** a rod longer than 7.5 m, a chain, the sleep time of the pile after this hit, a level of more than one go, play by hand, and Vulkan on screen (the hash of the scripted game was compared on Vulkan). **Tests:** the dots of the swing are compared with the real ball on the joint in the game (every dot within 0.15 m of the ball's path, the rod within 5 mm of its length over 240 steps), and the let-go and the swing make no allocator call. **Limits:** the post and its place are fixed for the one level (a second wrecking-ball level would need fields in `Level`); the post is drawn 1.5 m behind the swing and joined to the top by an arm, and the physics knows only a static sphere of 0.1 m at the top, so a ball turned far to one side can pass through the drawn post.

### 5h. What card 9-157 built: `--level`, a visible cannon, a clean title

Three small changes the owner asked for after playing the game.

- **`--level N`** starts the game on level N (1 to 4; the number is counted from 1 as on the screen). Not with `--replay` (a replay brings its own level) and a number that is not a level is refused with the range. It was tested with `--null --frames` and `--record` (the file says `level 3` for `--level 4`); the window takes the same path. The shots of `--script` are those written for level 1, so on another level they are not a meaningful game. It selects the level through the same call a replay and the N key use.
- **A visible cannon.** On a level that is shot with the cannon the game draws a dark barrel that turns and lifts with the aim keys, its far end at the muzzle where the ball leaves, on a base that stands on the floor. Two drawn boxes in the scene, no body and no entity: the physics does not know them and the scripted game still ends on `a2fa5e12f3fcb51d`. The wrecking-ball level draws its post instead.
- **The window title** is "DuckEngine demolition (OpenGL)" or "(Vulkan)", without the card number the first version carried.

```mermaid
flowchart LR
    CLI["--level N"] --> JOB["Job.level"] --> SEL["Session::select_level"]
    AIM["aim: yaw, pitch"] --> BAR["barrel: turned box ending at the muzzle"]
    BAR --> SC["scene (drawn only)"]
    BASE["base: box on the floor"] --> SC
```

Tests: the arguments (a level from 1 to the number of levels, the bad ones refused, not with a replay), a run that starts on level 4 and one that asks for a level there is not, the barrel's length lies along the direction of the aim and ends at the muzzle for three aims, the base stands on the floor under the barrel, and the instance counts of the glue tests include the two pieces. **Seen** on OpenGL screenshots (level 1 with the cannon level and turned, level 4 started with `--level 4`); Vulkan by hash only. **Limits:** the barrel turns about its muzzle end, so at the highest lift its rear end sinks into the base (the base is a plain box); the cannon is two plain boxes, with no wheels or muzzle; the ball is not drawn leaving the barrel's mouth any differently from before.

### 5i. What card 9-158 built: floor and visuals

On screenshots the game looked dark: the yellow and brown checker texture of the sandbox, multiplied by the colours of the objects, made the floor olive and black and the tower and the cannon look checkered, on a night-blue background. Three changes, all in colour and no change to the physics:

- **Plain colours.** The things of the scene are drawn with the one white texel the overlay already has, so a colour is the colour: a light grey-green floor, the wood-brown boxes, a dark ball and a dark metal cannon, lit by the sun with a little more ambient light.
- **A sky.** `Renderer::set_clear_colour` (new, in `app_sandbox3d`; the default stays the dark blue the other apps use) lets the demolition game clear to a light blue.
- **Nothing else moves:** no new object is drawn, so instance counts are unchanged, and the scripted game still ends on `a2fa5e12f3fcb51d` on Null, OpenGL and Vulkan.

```mermaid
flowchart LR
    S["Session"] -->|"white texel"| G["Game: plain colours"]
    S -->|"set_clear_colour(sky)"| R["Renderer"]
    G --> R
```

Tests: the renderer clears to the colour set and to the old dark blue before one is set (new test in `app_sandbox3d`); the game tests are unchanged and pass. **Seen** on OpenGL (level 1, a collapse, level 4) and Vulkan (level 1) screenshots. **Limits:** the floor is one flat colour, so there is no grid to read distance or speed from; the horizon shows the edge of the 60 m floor against the sky; the colours were chosen by eye on one screen.

## 6. Proposed cards

Ids are given when the cards are created, after approval. Classes are expected ones; the classifier decides.

| Step | Card | Done when | Class |
|---|---|---|---|
| W1 | Feasibility of the shot (section 4) | the table of section 4 is filled and the owner has said go or no-go | 1 |
| W2 | Playable core: tower, aim, fire, reset, orbit camera, OpenGL and Vulkan (card 9-144, built: section 5a) | the same script gives the same hash on Null, OpenGL and Vulkan; no allocation per warm frame; mean CPU frame with 300 boxes at most 16.7 ms (report only) | 2 |
| W3 | Record and replay a game (card 9-145, built: section 5b) | a replay ends with the same state hash as the game | 2 |
| W4 | Impact sounds on the speakers (card 9-19, built: section 5c) | a hit is heard in the game | 2 |
| W5 | Text on screen: shots left and score (card 9-20, built: section 5d) | both are readable | 2 |
| W6 | Three levels, scoring, win and lose (card 9-146, built: section 5e) | each level has a recorded winning and losing replay that a test plays back | 1 |
| W7 | Wrecking ball on a chain or rod (built, card 9-147, section 5g) | a level that uses it passes the section 4 measures | 2 |

Not in version 0: shadows, dust particles, gamepad, menus, a level editor, a game starter shared with other games (card 9-18).

## 7. Choices for the owner (decided on 2026-12-11)

| # | Choice | Options | Recommendation | Decision |
|---|---|---|---|---|
| C1 | Name | (a) keep the neutral name "demolition" until later · (b) pick a title now | (a) | (a), as recommended |
| C2 | Where the game lives | (a) a crate in this repository · (b) its own repository | (a): the gates apply and no packaging work is needed; the game is then public under Apache-2.0 | (a), as recommended |
| C3 | First weapon | (a) cannon · (b) wrecking ball | (a): no joint, so less risk | (a), as recommended |
| C4 | Art | (a) plain textured boxes · (b) Kenney CC0 models with hulls | (a) first | (a), as recommended |
| C5 | Pass values of section 4 | (a) as proposed · (b) other values | (a) | (a), as recommended |
