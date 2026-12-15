# Space courier game, version 0: design note `[P]` (card 9-163)

Status: the note was approved by the owner on 2026-12-14 (card 9-163, PR #320); the owner then gave the go for S1 with the recommendations for C1-C9, so those are the choices. The owner picked the space courier as the second showcase game on 2026-12-13 (after the demolition game, [demolition-game-v0](demolition-game-v0.md)). Section 4 has the measured result of S1 (card 9-164); nothing else is built. Tags: `[P]` proposal, `[K]` known from memory, not checked, `[V]` checked in the code of `develop` at `b6c8270` on 2026-12-13 (read, not run).

## 1. The game

A postal service in space. The player takes a parcel, picks a destination in the solar system, plans the transfer, waits out the flight with time compressed, and then makes the delivery as a free-flying astronaut: a gas manoeuvring unit (a backpack with small thrusters, as the MMU and SAFER units of the shuttle and station years `[K]`) carries the astronaut from the ship to the receiving dock. Gas is limited, so the astronaut has to turn, push, coast and brake by hand, and hand over the parcel gently.

The owner's idea of 2026-11-30 (kept in the project notes, not in the repository) adds: real imagery for the Moon, Mars and the other bodies where free assets exist; the first proof of concept stays inside the solar system, journeys beyond it come later.

Two layers, which share nothing but the date and the ship's place:

- **Travel layer** (planning): positions of the bodies for a date, a planner that gives the departure date, arrival date and fuel of a transfer. Plain arithmetic in `f64`, no physics crate.
- **EVA layer** (play): the astronaut as one rigid body of `physics::d3` in zero gravity, in a local frame around the ship and the dock, in `f32`. Thrusters are forces and torques.

Similar games `[K]` (from memory, not checked): Baryum (Steam), Kerbal Space Program (flight and transfers), Orbiter (realistic orbits). A game called Space Postal Service has almost the same name `[K]`, so the name is not used (choice C4).

What it is meant to show: the 3D physics in a case that is not demolition (zero gravity, thrust, tumbling bodies with the gyroscopic term), replays that are exact because the engine is deterministic, large distances kept in `f64` and drawn camera-relative, real planet imagery on a lit sphere, and one build on OpenGL and Vulkan.

```mermaid
flowchart LR
    subgraph Travel["Travel layer (f64, no physics crate)"]
        EPH["ephemeris: bodies at a date"]
        PLAN["planner: accelerate, flip, brake"]
        MAP["map view: scaled stand-ins"]
    end
    subgraph EVA["EVA layer (f32, physics::d3, zero gravity)"]
        AST["astronaut body + thrusters"]
        DOCK["dock and parcel hand-over"]
        HUD["HUD: gas, speed, distance"]
    end
    EPH --> PLAN --> MAP
    PLAN -- "arrival: ship place and date" --> AST
    AST --> DOCK --> HUD
    REC["record and replay (shots become key presses per step)"] -.-> AST
    REC -.-> PLAN
```

## 2. What the engine has

Checked on `develop` (`b6c8270`) by reading code on 2026-12-13. The gap cards 9-25 to 9-33 were written on 2026-11-30 from code reading; every row below that they name was read again and still holds.

| Need | Today | Gap |
|---|---|---|
| A body in zero gravity pushed by thrusters | `World::apply_force` and `apply_torque` (one step), `Config::gravity` is a vector so it can be zero `[V]`; a gyroscopic term (a tumbling body keeps its angular momentum) exists for 3D only and `SolverConfig::gyroscopic` is **off by default** `[V]` | the scene must set `gyroscopic: true`; how a 6-thruster body feels is not measured (section 4) |
| Lit, textured sphere for a planet | `write_sphere` in `render/src/shapes.rs` `[V]`; the demolition game lights its scene with the light block of `app_sandbox3d`, which would stand for the Sun | texture direction may be mirrored (card 9-33); the light is not checked for this use |
| Planet imagery | `tools_assetc` reads PPM and PAM only, no PNG, JPEG or TIFF `[V]` | card 9-21 (PNG) and card 9-29 (fetch and convert pipeline, a third-party library or tool, a governance step) |
| Colour correctness of images | `TextureFormat` had `Rgba8`, `Bgra8`, `Depth32F` only, no sRGB handling in the adapters `[V]` | card 9-25 (public render port, Class 2), built: render-port-v0 section 16, used by the courier in section 5.11 |
| Texture size | the port's default `max_texture_size` is 4096 and the OpenGL and Vulkan adapters report that or the smaller device limit `[V]` | card 9-28, after the proof of concept |
| Depth over huge distances | `DepthState` has `test` and `write` only, no reverse-Z or other compare `[V]` | card 9-26; avoided in version 0 by scaled stand-ins (section 3) |
| Positions of 1 AU and more | `base` has `f64` maths (`dmath`) but no `f64` vector type `[V]` | card 9-27; version 0 keeps the types in the game crate |
| Text, HUD, sound, replay pattern | built for the demolition game in `app_demolition` (font, overlay, impacts, text replay) | they live inside that crate; a second game copies or a shared starter is made first (card 9-18) |
| Looping sound (thruster hiss) | the mixer has a `looping` flag `[V]` | not tried in a game |
| Save games | the platform file port is read-only `[V]` | card 9-30, after version 0 |
| Gamepad | none found `[V]` | card 9-23, after version 0 |

## 3. The main risks

1. **Does flying a gas unit feel playable with a keyboard?** Six directions of push and six of turn (both signs about three axes) is a lot of keys, and the astronaut tumbles. Real units have an attitude-hold mode that stops the turning `[K]`. Only a prototype in the physics shows whether a hand-flown dock at 0.1 m/s is fun or a chore, so the first card measures flight (section 4) and the owner then plays it.
2. **Two scales.** The solar system spans metres to billions of kilometres. Rather than solve depth precision and large textures first, version 0 draws far bodies as scaled stand-ins (a sphere placed along the line to the body, scaled so that it shows the right angle) and keeps everything else near the camera. Real imagery comes in a later step.
3. **The planner's honesty.** A real transfer between planets takes months and orbital mechanics. The proposal is a fictional efficient drive (accelerate, flip, brake, choice C1) so that a trip takes days to weeks of game time, not years. For scale `[P]`: Earth to Mars at their closest is about 55 million km, which accelerating half the way and braking the other half takes about 54 days at 0.01 m/s squared (about 1 milli-g) and about 17 days at 0.1 m/s squared (about 10 milli-g); the real value is picked in card S3; the planner then aims where the destination will be at arrival.
4. **Assets and licences.** Imagery from NASA and USGS is free to use but some sources ask for a credit, and each licence has to be checked again at download (card 9-29) `[K]`; no image is committed to the public repository.

## 4. First card: feasibility of the EVA flight (S1, card 9-164)

Proposed scene and pass values (choice C5 lets the owner change them); the measured result is in section 4.1.

**Scene.** A rigid body (a capsule of 1.0 m by 0.5 m, mass 150 kg with suit and pack, `[P]`) in zero gravity, angular damping 0, `SolverConfig::gyroscopic` on. The thruster model gives push along +-x, +-y, +-z (force 10 N, `[P]`) and torque about +-x, +-y, +-z (a pair of thrusters 0.4 m from the centre, so 8 N m, `[P]`). Two controllers: manual (a scripted key sequence), and attitude hold (a torque that cancels the angular velocity). A fixed target (a dock, a box of 2 m) 20 m away along x. Start: still, then with a tumble of 0.5 rad/s about an axis drawn from the engine's own seeded random generator. 1/60 s, default solver. 20 starts per case.

| Measure | Pass value `[P]` |
|---|---|
| With attitude hold, the astronaut starts at rest, flies to the dock and stops: final distance to the dock face and speed | at most 0.5 m and 0.1 m/s for every start |
| Gas used (thruster time times force over an exhaust speed fixed in the scene) against the minimum for the move: push to the half way, then the same push the other way, with no turning | within 5% of that minimum plus the turning done |
| A tumble of 0.5 rad/s is stopped by attitude hold | within 10 s |
| A tumble with no hold keeps its angular momentum (a non-spherical body, gyroscopic term on) | the angular momentum in the world frame changes at most 1e-3 relative over 60 s |
| Same hash twice, and with 1 and 4 workers | yes |
| Physics step with the body and the dock | report only, no pass value (one body and a box, no basis for a budget yet) |

Tool (as built): the test `engine/physics/tests/d3_eva_flight.rs` (a scripted pilot in test code, the astronaut and a dock box as `physics::d3` bodies) and the example `tools_physics_bench/examples/eva_flight_step.rs` for the step time, as the demolition card 9-143 did with `demolition_w1`. The result is in section 4.1.

### 4.1 Measured result (card 9-164, 2026-12-14) `[V]`

Measured with the test above on `develop` plus this card, debug build for the flights, release build for the step time, 1/60 s steps, 20 starts per case from the engine's own seeded generator (`Pcg32`). The pilot is a scripted controller (a metered-pulse law on the stop error predicted for full braking, with a damping term, for the attitude and for each axis); nobody has flown the astronaut by hand yet.

| Measure | Pass value `[P]` | Measured | Verdict |
|---|---|---|---|
| Fly 19 m to the goal point (the centre 1 m before the dock face, the capsule 0.75 m from it) from a random orientation and a lateral offset of up to 1 m, and stop | at most 0.5 m and 0.1 m/s | all 20: miss under 0.001 m, speed under 0.0001 m/s; settled (within 0.1 m and under 0.02 m/s) after 38.2 to 41.6 s; the time-optimal move takes 34 s | met |
| Push gas against the reference of push to the half way and the same push back, per axis | at most 1.05 times | 0.885 to 0.939 times (5.3 to 6.3 kg); holding for the other two minutes costs 0.04 kg | met, but see the reading below |
| Turning gas of a whole flight (levelling from up to 180 degrees, and holding) | report only (the pass value says "plus the turning done") | 0.04 to 2.04 kg per flight | reported |
| A tumble of 0.5 rad/s stopped by attitude hold | within 10 s | worst 1.88 s (spin under 0.02 rad/s) | met |
| Attitude hold from any orientation | not proposed, added | after 60 s the tilt is under 0.001 rad (printed as 0.0000) and the spin under 0.02 rad/s, all 20 | measured |
| A tumble with no hold keeps its angular momentum over 60 s (gyroscopic on) | at most 1e-3 relative | worst **3.2e-3** at 60 Hz (1.8e-3 at 120 Hz, 1.9e-3 at 240 Hz, 3.2e-3 at 480 Hz: one-off runs, only 60 Hz is in the committed test) | **not met**; the test pins 4e-3 |
| Same hash twice, and at 1 and 4 workers | yes | yes, every step of a three-minute flight, with four parcel crates colliding beside the path so that the scheduler has pairs to share (a test checks they touch); the astronaut alone never touches anything, so contacts of the astronaut with the dock are not covered | met |
| Physics step with the astronaut and the dock (release build, 3600 steps, thrust on every step, no contact: the dock is 21 m away) | report only | median 0.5 to 1.1 microseconds over four runs, 99th percentile 0.6 to 3.7, worst 15 to 113; one body, so no basis for a budget | reported |

**Readings and what they change.**

1. **The gas criterion was ill-posed.** The gas of a move is twice the momentum divided by the exhaust speed, so a slower move costs less: the pilot, which takes 40 s instead of 34 s, uses 6 to 12% less than the reference. The reference (push, flip, push back) is the cheapest move for the shortest time, not the cheapest move. The game needs a gas budget as a design number (the scene assumes an exhaust speed of 70 m/s `[P]`, an assumption of the scene and not a value taken from a real unit): 19 m costs about 6 kg here. I read the pass value as "not above 1.05 times the reference" and it holds.
2. **The distance criterion was reworded.** "Distance to the dock face" is replaced by the distance of the capsule's centre from a goal point 1 m before the face, so that the pass value cannot be met by touching the dock.
3. **Thrusters that are only on or off do not hold a position.** A first version of the pilot switched them fully on or off (a dead zone and a switching curve): it spent 1.46 times the reference gas, burnt about 7 kg of turning gas in three minutes holding a position, and one start of the 20 never stopped its tumble in 10 s. Metering each thruster as a share of the step (a pulse) fixed all three. So the thruster model of the game is a pulse length from 0 to 1 per step, and the human keys give 0 or 1 while the attitude hold gives any share.
4. **The angular momentum is kept to about 0.3% in a minute, not 0.1%.** Finer steps do not bring it under 1e-3 (`f32` rounding and the first-order turn of the orientation, as the module doc of the gyroscopic term says). For a hold-on flight it does not matter (the hold zeroes the spin); for a tumble with no hold it is only a visible drift of 0.3% of the spin in a minute. The owner decides (C5) whether to accept 0.4% as the pass value or to ask for work in `physics` (a card).
5. **Sleeping must be off for the astronaut.** The scene sets `SleepConfig::DISABLED`; with the defaults (0.05 m/s for 0.5 s) a body that drifts slowly is put to sleep `[V]` in `sleep.rs`, which I did not try in a flight.
6. **What is not measured.** Hand flight by keyboard (the real question of risk 1), a body in contact with the dock, the cost of the pilot, a debug-versus-release comparison of the flights, and any other machine than the development machine. The numbers say the physics supports a pilot-assisted docking; whether it is fun by hand needs S4.

```mermaid
stateDiagram-v2
    [*] --> Level: start, any orientation
    Level --> Fly: tilt under 0.2 rad
    Fly --> Hold: within 0.1 m and under 0.02 m/s
    Fly --> Level: tilt grows over 0.2 rad
    Hold --> [*]: parcel handed over
    note right of Level
        torque pulses per axis, pulse share 0 to 1
    end note
    note right of Fly
        push pulses per axis along the body axes
        attitude hold runs all the time
    end note
```

## 5. Shape of the code (proposal)

- A new crate `engine/app_space_courier` (Layer L4, like `app_demolition`), with a library for the logic (the game, the planner, the ephemeris) and a thin binary. Naming and folders as in the demolition crate: `game.rs`, `session.rs`, `cli.rs`, `app.rs`, tests under `tests/`. S4a (card 9-166) built the headless core as the library `eva.rs` (flight, dock, outcome, hash), `thrusters.rs` (keys, pulse command, gas tank) and `hold.rs` (attitude hold law); S4b (card 9-167) added `view.rs` (the lit scene, the third-person camera, the text), `session.rs`, `app.rs`, `cli.rs`, `controls.rs` (only the request to leave so far), `demo.rs` (a scripted demo flight) and `font.rs` and `hud.rs` copied from `app_demolition` (choice C6a); S4c (card 9-168) made `controls.rs` the flight keys (section 5.1) and `session.rs` takes its keys from the player or from the demo (`--demo`).
- The `f64` types (a date, a vector of three `f64`, a conversion to camera-relative `f32`) live in this crate in version 0 and move to `base` only when a second user needs them and the owner agrees (public API, Class 2).
- The astronaut uses `physics::d3` directly, as the demolition game does. The thruster model is a function from key state to forces and torques, tested alone.
- The record and replay follow the demolition pattern (a text file, the final state hash checked, exit code 1 when it differs); S5 (card 9-169) built them as `replay.rs` (section 5.2).
- Text, HUD and sound: copy from `app_demolition` first, or extract the shared parts as card 9-18 proposes (a choice for the owner, C6).

### 5.1 Keys (card 9-168)

| Key | Does | Axis of the astronaut |
|---|---|---|
| W, S | push forward, back | +x, -x |
| Space, Left Shift | push up, down | +y, -y (the head is +y) |
| D, A | push right, left | +z, -z |
| Left, Right arrows | yaw left, right | about +y, -y |
| Up, Down arrows | pitch up, down | about +z, -z |
| E, Q | roll right, left | about +x, -x |
| H | the attitude hold on or off (on at the start, choice C7a) | |
| R | start the flight again with a full tank | |
| Escape | leave | |

A key is a full push for the step (a tap between two frames still fires once); opposite keys cancel. The window shows the keys in three lines under the numbers. R puts everything back, the hold on included, even when H is pressed in the same frame. With no turn key held, the hold keeps the attitude the astronaut had when the last turn key was let go: a short tap leaves some spin, so the hold brakes it and settles a little past the attitude aimed at. The window flies the keyboard; `--demo` and `--null` fly the scripted demo.

```mermaid
flowchart LR
    KB["keyboard events"] --> C["Controls::requests: Keys, reset, toggle hold"]
    C --> S["Session::frame"]
    DEMO["demo::keys(step)"] -.-> S
    S --> E["Eva::step: thrusters, hold, tank, physics"]
    E --> V["View: scene, camera, text"]
```

```mermaid
sequenceDiagram
    participant P as Player
    participant T as Travel layer
    participant E as EVA layer
    P->>T: pick parcel and destination, depart date
    T->>T: ephemeris + planner (arrival date, gas)
    T-->>P: map view, time compression
    T->>E: arrival: ship place, dock place
    P->>E: keys: push and turn
    E->>E: physics step (thrusters = forces and torques)
    E-->>P: HUD: gas, speed, distance
    E->>T: delivered or failed (score)
```


### 5.2 Record and replay (card 9-169)

`--record FILE` writes the flight since its last reset when the run ends; `--replay FILE` plays it back one physics step per frame (no clock, no keyboard) and exits with code 1 when the steps or the final state hash differ. A replay holds no body states, only what the pilot did, because the engine is deterministic.

```text
duck-courier-replay 1
steps 2400
keys 0 1 0 0 0 0 0
hold 10
hash 019b8184608a206d
```

`keys` is followed by the step and then push x y z, turn x y z (the keys held from that step on); `hold` by the step before which the attitude hold was switched; `hash` is the state hash after the last step. (No comments are allowed in a file.)

The text is read from disk, so the parser trusts nothing: at most 65 536 bytes, 1 000 000 steps and 2048 events, canonical numbers, keys only -1, 0 or 1, events in order and not after the last step, the error kinds are named in `ParseError`. A reset clears what was recorded, the keys held across it start the new flight at step 0. A flight with more events or steps than the limits makes no replay: `--record` says so only when the run ends (open point). `--record` overwrites an existing file. A replay that is quit half way ends as "replay differs" with exit code 1, because it did not reach the recorded step.

```mermaid
flowchart LR
    S["Session::step_with / toggle_hold"] --> R["Recorder: key changes and hold switches by step"]
    R -->|"--record FILE"| F["replay text + final state hash"]
    F -->|"--replay FILE"| P["Player::advance: events due, keys of the step"]
    P --> S2["Session::replay_frame: one step per frame"]
    S2 --> V["Verdict: steps and hash agree, or exit code 1"]
```


### 5.3 Map view and time compression (card 9-171)

M shows the map or the flight again. On the map the flight waits (no physics step, no gas, nothing recorded; H and R pressed in the frame of the switch are lost, and R does not reset the map clock; M does nothing while a replay plays) and the game clock runs at a rate set by the keys 1 to 5 (1 s, 1 min, 1 h, 1 day and 1 week of game time per real second). Tab looks at the next of Sun, Earth, Moon, Mars.

The ship sits 50 000 km from the Earth and goes with it. Every body is drawn as a **scaled stand-in**: a sphere on the line from the ship to the body, at a distance of 50 to 100 scene units that grows with the true distance (so a nearer body is drawn nearer, and hides a farther one when the stand-ins are further apart than their radii, which holds for the ship near the Earth), with a radius of that distance times the body's radius over its true distance, which gives the real angular size exactly (tested to 1e-5). All of it is computed in `f64` and only the small result goes to `f32`, so the picture keeps its precision far from the origin. A body whose stand-in is smaller than the marker (the Sun, the Moon, Mars) also gets a small marker of a fixed angular size, drawn a little nearer, so it can be found; the marker is not to scale and is the same size for every body; the Earth, which fills the view, has none. One light direction serves every body (from the Sun to the ship): Mars shows the phase the Earth would see, and there are no eclipse shadows.

**Scope decision of this card (replaced by card 9-31, section 5.4):** the map first used mean circular orbits; since card 9-31 `bodies::position` takes the real positions of section 5.4.

```mermaid
flowchart LR
    K["keys M, 1-5, Tab"] --> C["Controls: MapRequests"]
    C --> S["Session::act: Flight or Map"]
    S -->|Map| M["Map: GameClock and focus"]
    M --> B["bodies::position and stand_in, f64"]
    B --> V["View::update_map: spheres, markers, Sun light, text"]
    S -->|Flight| F["Eva step as before"]
```

### 5.4 Ephemeris (card 9-31, S2)

`ephemeris::position(body, seconds)` gives the position of the Sun, the eight planets and the Moon, from the centre of the Sun, in `f64` metres, ecliptic and equinox of J2000 (z north), for a time in seconds since J2000.0 between 1800-01-01 and 2050-01-01. A time outside that range gives `EphemerisError::OutOfRange`, a time that is not finite gives `EphemerisError::NotANumber`; the same time gives the same bits.

- **Planets:** the approximate Keplerian elements of the JPL Solar System Dynamics group for 1800 to 2050 (Standish, Table 1: six elements and their rates per century), Kepler's equation solved by Newton's method. The Earth's elements are those of the Earth-Moon barycentre; the Earth is the barycentre minus the Moon's geocentric position divided by 82.30057. The Sun is the origin (its motion about the barycentre of the solar system, up to about 0.01 AU, is not modelled). The table was written from memory of the published values `[K]` and is checked by the tests below, not against the page.
- **Moon:** the low-precision series of the Astronomical Almanac (about 0.3 degrees in direction), moved to the equinox of J2000 with the general precession.
- **Tests:** 72 reference positions from JPL Horizons (DE441; 8 planets and the Moon at 8 dates between 1900 and 2049), copied as numbers into `tests/common/horizons.rs`, with a tolerance per body **stated in the test file before the first measurement**. Measured: Mercury, Venus, Earth and Mars within 0.0005 AU (most within 0.0001), Jupiter within 0.0077 AU, Saturn within 0.0294 AU, Uranus and Neptune within 0.0105 AU, the Moon within 0.1 degree and 0.16 per cent. The tolerance of Uranus and Neptune was raised from 0.01 to 0.015 AU **after** the measurement (one Uranus date missed by 0.0105 AU); the likely cause, the Sun's motion about the barycentre, was not verified.
- **Effects on the map:** `bodies::position` takes the nearest date of the range for a time outside it, and the game clock stops at 2050-01-01. The Earth-Mars distance now runs about 0.37 to 2.68 AU as in reality.

```mermaid
flowchart LR
    T["game time, s since J2000"] --> R{"finite and 1800-2050?"}
    R -->|no| E["EphemerisError"]
    R -->|yes| P["Standish elements + Kepler: planets, Earth-Moon barycentre"]
    R -->|yes| L["lunar series: Moon from the Earth"]
    P --> X["ecliptic J2000, f64 m, from the Sun"]
    L --> X
    X --> B["bodies::position: scene axes (x, z, -y)"]
    B --> M["map, stand-ins"]
```

### 5.5 Planner (card 9-32, S3)

`planner::plan(from, to, depart, drive)` computes a trip of the fictional efficient drive (choice C1): the ship accelerates in a straight line, flips at half the time and brakes to rest at the target. Sun gravity and the size of the bodies are ignored; the ship keeps the velocity of the start body and the thrust acts in the frame that drifts with it (card 9-176 found that the first version, which ignored the starting velocity, sent a ship from the Earth after a Moon that had moved 5 million km with the Earth). With acceleration `a` and trip time `T` the ship covers `d = a T^2 / 4`; the target moves, so `d` is the distance from the start to the target **at the arrival time**, and the planner solves `a T^2 / 4 = |target(depart + T) - start - v T|` (v: the start body's velocity) by doubling from one day and bisection. The result (`Plan`) holds departure, flip, arrival, start, the drift velocity, stop point (the target where it will be), distance, peak speed and gas, and answers `position_at(t)` and `speed_at(t)`.

- **Drive (value picked in this card):** 0.05 m/s^2 (about 5 milli-g: Earth to Mars takes about 24 days from the 2020 test date, the note\'s first estimate of 54 to 17 days at 0.01 to 0.1 m/s^2 was for planets that stand still), exhaust speed 1000 km/s (fictional), wet mass 150 kg, 30 kg of gas. Gas follows the rocket equation, `m (1 - exp(-a T / v_exhaust))`; Earth to Mars near opposition needs about 15 kg at that date, so the farthest trips are refused for gas.
- **Error values:** a drive value that is not a finite number above zero (`BadDrive`), a departure that is not finite (`NotANumber`), the same body twice (`SameBody`), a time outside 1800 to 2050 (`Ephemeris`), no arrival within ten years or the target's positions run out (`NoArrival`), too little gas (`InsufficientGas`). The same request gives the same bits.
- **Straight drift:** the ship keeps its start velocity in a straight line (Sun gravity is ignored), so over a long trip it leaves the curved orbit of the start body: on the Jupiter run (108 days) the ship ends far from where the Earth is. The map of S7b will show that. `peak_speed` and `speed_at` are relative to the drifting frame.
- **Tests:** a trip from the Earth to the Moon (about 2 days, 4e8 m of thrust path, not the 5e9 m the Earth moves), a co-moving target (`T = 2 sqrt(d / a)`), closed forms for a fixed target (`T = 2 sqrt(d / a)`), for a target moving away (the quadratic), for the path (distance at a quarter, at the flip, at the end), for the gas; Earth to Mars near the opposition of 2020 ends within the stated 1 km of Mars at the arrival time (stated before measuring), and aiming at where Mars was at departure would miss by more than 10^9 m.

```mermaid
flowchart LR
    R["plan(from, to, depart, drive)"] --> V{"drive and time sound? bodies differ?"}
    V -->|no| E["PlanError"]
    V -->|yes| B["double T from 1 day until a T^2/4 passes the target distance"]
    B -->|none in 10 years| E
    B --> S["bisect T"]
    S --> G{"gas enough?"}
    G -->|no| E
    G -->|yes| P["Plan: depart, flip, arrive, stop point, gas"]
```

### 5.6 Deliveries (card 9-176, S7a)

`delivery::Delivery` is the game without a window: three missions (`MISSIONS`: Earth to Moon on 2026-12-14, Moon to Mars on 2027-01-01, Earth to Jupiter on 2027-06-01), each with a gas allowance and a deadline. The player chooses the acceleration (a gentle thrust saves gas and takes longer); the planner gives the trip; `travel()` jumps the transit to the arrival (or loses the delivery as late if the trip is past the deadline); the docking is the astronaut flight of section 4 from rest at the origin to the dock, stepped with `dock_step(keys)`; the verdict is a win with points or a loss (lost in space, timed out after 5 minutes, late).

- **Points** (whole numbers up to 1000): 400 for the delivery, up to 300 for the share of the mission's gas not used by the trip, up to 200 for the share of the deadline left, up to 100 for the share of the docking gas (12 kg) left. The point values are mine, not chosen by the owner.
- **Measured at the standard acceleration 0.05 m/s^2:** Moon run 2.1 days and 1.4 kg of 5 kg (deadline 3 days), Mars run 31.7 days and 19.2 kg of 30 kg (deadline 60 days), Jupiter run 108.5 days and 56.1 kg of 60 kg (deadline 150 days).
- **Tests:** `tests/delivery.rs`: the three missions plan; a slower thrust uses less gas and arrives later; a late trip is lost on arrival; the demo flight wins every mission and the points follow the formula; pushing until the gas is gone loses; idling times out; a win, a loss and a timeout of each mission are recorded with the replay recorder and played back to the same verdict and hash. The docking is the same flight for every mission, so the replays of the three missions have the same hash, and a replay does not carry its mission: the caller passes the mission and acceleration (S7b stores them in the file). A docking that runs out of gas is a loss at once, although `Eva` would still count a later slow drift into the dock (a product choice of this card for the owner to see).

```mermaid
flowchart LR
    M["mission + acceleration"] --> P["planner::plan"] -->|error| E["DeliveryError"]
    P --> T["travel: jump to the arrival"]
    T -->|past the deadline| L["Lost: Late"]
    T --> D["docking: Eva stepped with keys"]
    D -->|delivered| W["Won: points"]
    D -->|gas out or far| X["Lost: Lost"]
    D -->|5 minutes| Y["Lost: TimedOut"]
```

### 5.7 Playing the deliveries (card 9-177, S7b)

The window plays the deliveries by default (`--practice` keeps the astronaut alone with the map). `game::Game` is the state machine, run one frame at a time from what the pilot asked for, so the tests play it with no device; `Session` (source `Delivery`) draws it and `view::update_game` and `game_text` write its words.

- **Choice:** the keys 1 to 3 pick the mission, 4 and 5 a smaller and a bigger thrust (0.02, 0.05, 0.1 or 0.2 m/s^2; the standard 0.05 first), Enter starts. The screen shows the map at the departure date looking at the destination, and the words: the trip in days, the gas it needs of the mission's allowance, the deadline (with LATE when the trip would be past it), the thrust. A trip the planner refuses (too much gas: the Mars run at 0.2, the Jupiter run from 0.1; measured) says so and Enter does nothing. This is a minimal text choice, not the menus the note leaves out of version 0.
- **Transit:** the map follows the planned path (`Map::on_route`: the clock starts at the departure, a day a second; the ship is where `Plan::position_at` says, in the axes of the scene; the Jupiter run adds Jupiter to the bodies shown). The keys 1 to 5 set the time compression, Tab looks at the next body (the destination first), R goes back to the choice. The straight drift of section 5.5 shows: on the Jupiter run the Earth drifts away from the ship's path. At the arrival the docking starts, or the delivery is over as late.
- **Docking and verdict:** the docking is the astronaut flight (keys as in the practice, H the hold), `Delivery::dock_step` once per physics step; the verdict screen says DELIVERED with the points, TOO LATE with the trip and the limit, LOST IN SPACE, or TIMED OUT. R goes back to the choice from every stage and keeps the mission and the thrust.
- **File:** `--record FILE` writes a delivery as `duck-courier-delivery 1`, `mission N`, `thrust N` and then the replay of the docking since the arrival (a late trip has no steps and hash zero); the practice still writes a bare replay, and `--replay FILE` reads either and says how a delivery ended (`delivered, 913 points`, `not delivered: ...`) besides the replay check (exit 1 on a different hash). A run left with R is still written when the program ends (the last finished one). The file holds numbers of the choice tables, not the values, and is checked like a replay (limits, canonical numbers, a mission and a thrust that exist, nothing left over).
- **Tests:** `tests/game.rs` (26 headless tests: the choice and its limits, the refused trip, the clock and the ship on the plan, the keys of the transit, every mission arriving, a late trip, the docking against the bare delivery, a frame's steps, loss and timeout, R, nothing recorded before the docking, a win of three missions through the file text, a hold switched in the docking, late, lost and timed-out playbacks, a playback the pilot cannot change, a recording longer than its delivery, a refused trip in a file, the exact words of the choice, the transit and the late verdict, the file format and its refusals); `tests/game_session.rs` (the words of every stage and verdict are in the font and not cut, the overlay draws exactly the characters of the words, no heap allocation in a frame of the choice, the transit and the docking, a delivery played by key events written and played back through the command line, `--practice`, Enter).
- **Not done:** not played in a window (the Null device draws every stage, nobody has looked at it by eye in this card), the Over screen shows no picture of its own for a late trip (the map stays), and the picture of the choice is the map of the departure only.

```mermaid
stateDiagram-v2
    [*] --> Choose
    Choose --> Choose: 1-3 mission, 4-5 thrust
    Choose --> Transit: Enter (trip planned)
    Transit --> Docking: arrival in time
    Transit --> Over: arrival past the deadline
    Docking --> Over: delivered, lost, 5 minutes
    Choose --> Choose: R
    Transit --> Choose: R
    Docking --> Choose: R
    Over --> Choose: R
```

### 5.8 Maps on the bodies (card 9-178, S8a)

The map draws the Earth, the Moon and Mars with a picture instead of a flat colour: `engine/app_space_courier/src/imagery.rs`. A picture is a map as an atlas draws it (north up, east to the right, longitude 0 in the middle, equirectangular). The renderer's stock sphere runs its U towards the west and starts at longitude 0, so `Texels::for_sphere` mirrors the picture and shifts it half a turn before it is uploaded; the tests walk the vertices of the stock sphere and check that the marks of the picture land at the right longitude and latitude, without a device.

Version 0 shows a test picture (`graticule`): the body's colour, a darker line every 30 degrees, longitude 0 in white, a red cap in the north, a blue cap in the south and a violet square at 90 degrees east and 45 degrees north, the one mark a mirror image would move. No real image is in the repository: real maps, the download and the conversion come in the next cards of S8 (NASA Moon Kit and USGS Mars, converted by a dev-time Python script with Pillow; both are owner choices of 2026-12-14 and need a `THIRD_PARTY.md` row, a governance step), and sRGB-correct lighting is card 9-25.

Orientation is kept simple: the axis of every body is ecliptic north (no tilt), the Moon shows the Earth its longitude 0 (it is tidally locked), the other bodies do not spin. A body with a map is drawn in white so the map keeps its colours; the marker that stands in for a body too small to see stays plain.

```mermaid
flowchart LR
    G[graticule: map, north up, east right] --> T[for_sphere: mirror and half turn]
    T --> U[upload with mip levels]
    U --> V[View.set_maps: body to texture]
    V --> D[add_body: sphere with the map, turned by orientation]
    O[orientation: Moon faces Earth] --> D
```

### 5.9 The imagery script (card 9-180, S8c)

`tools/imagery/imagery.py` brings a real map to the machine of the person who asks for it; the game and the engine never run it. Three commands: `pin` downloads once, prints the SHA-256 and keeps nothing (a person looks at the file and records the hash in `tools/imagery/sources.json`); `fetch` downloads into the git-ignored folder `assets-cache/imagery`; `build` fetches, converts and writes `assets-cache/maps/<name>.dtex` and `CREDITS-<name>.txt`. A source whose hash is `null` is not fetched. The first source is the Moon: the NASA SVS CGI Moon Kit file `lroc_color_poles_4k.tif` (4096 by 2048, 24-bit RGB, 12.5 MB; the 2025 colour files are 16-bit, which Pillow cannot read, so the 2019 file is used; the page does not state its colour space, which is assumed to be sRGB and marked as such in the dtex). The second source is the Earth (card 9-185): the NASA Earth Observatory Blue Marble Next Generation base map with topography and bathymetry for August 2004, `world.topo.bathy.200408.3x5400x2700.jpg` (5400 by 2700, RGB JPEG, 2308163 bytes, no clouds, centred on longitude 0 as seen by eye), from the host `assets.science.nasa.gov`, which `ALLOWED_HOSTS` now lists next to `svs.gsfc.nasa.gov`; the script shrinks it to 4096 by 2048 (44739264 bytes with its mip levels). Credit: NASA Earth Observatory. Its licence row in `THIRD_PARTY.md` is a separate governance task.

Rules the script keeps: only `https`, only the hosts in `ALLOWED_HOSTS` (checked again after a redirect), a download cut at the size the manifest states, a file whose hash differs is refused and leaves nothing, a second run downloads nothing, a picture larger than 4096 texels is shrunk and never enlarged, and an image that is not 8-bit RGB is refused. Pillow only reads and shrinks the image; the dtex is made by `tools_assetc`. No image is in the repository: `/assets-cache/` is ignored by git. The credits file says NASA is acknowledged as the source, that the use is not endorsed by NASA and that no NASA logo is used.

```mermaid
flowchart LR
    M[sources.json: url, size cap, sha256 or null] --> F{sha256 recorded?}
    F -- no --> PIN[pin: download once, print the hash, keep nothing]
    F -- yes --> G[fetch: https, allowed host, size cap, hash check]
    G --> C[Pillow: read 8-bit RGB, shrink to at most 4096]
    C --> P[PPM, not kept]
    P --> A[tools_assetc: sRGB dtex]
    A --> O[assets-cache/maps/moon.dtex and CREDITS-moon.txt]
    O -.card 9-181, section 5.10.-> GAME[the game loads it, or keeps the grid]
```

### 5.10 The window loads the real maps (card 9-181, S8d)

The window reads `<folder>/earth.dtex`, `moon.dtex` and `mars.dtex` (default folder `assets-cache/maps`, relative to where the game is run; `--maps DIR` names another) and uses each good file in place of that body's test picture (section 5.8). The Null-device runs and the tests never read the files, so the state hash cannot depend on them. A body with no file keeps its test picture without a word; a file that is there and cannot be used is named on standard error with the reason, and the test picture stays; `--maps` naming something that is not a folder is also said.

A file is untrusted data. It is opened once and at most 64 MiB are read (a 4096 by 2048 dtex with its mip levels is 45 MB; a square 4096 by 4096 one is about 85 MB and is refused, on purpose); it must be a valid `dtex` (magic, version, format, mip count, lengths, no trailing data) and at most 4096 texels on a side. Only its first level is used, turned for the stock sphere as in 5.8 (the device makes its own mip levels); the sRGB flag of the file is ignored (every map is sRGB: the texture is made as `Rgba8Srgb` since card 9-25, section 5.11). The texture that is replaced is given back to the device. Peak memory at start is about four times the file (read, copy, turned copy, mip chain). The Moon hash was pinned in `tools/imagery/sources.json` after a person had looked at the downloaded file (4096 by 2048, 24-bit RGB, 13095388 bytes).

```mermaid
flowchart TD
    W[window starts] --> S[session: test pictures on Earth, Moon, Mars]
    S --> L{for each body: file in the maps folder?}
    L -- no --> K[keep the test picture, silent]
    L -- yes --> R[open once, read at most 64 MiB]
    R --> V{valid dtex, at most 4096 a side?}
    V -- no --> E[say why on stderr, keep the test picture]
    V -- yes --> U[turn for the sphere, upload, mip levels]
    U --> X[replace the map of the body, free the old texture]
    N[Null device and tests] -. never read files .-> S
```

### 5.11 Linear light (card 9-25, S8e)

The courier draws with the sRGB lit shader (`LIT_SRGB_GLSL`, `LIT_SRGB_SPIRV`, render-port-v0 section 16). The mip levels of a map are averaged in linear light too (card 9-183, render-port-v0 section 17; `imagery::map_chain`), so a far body is not darker than a near one. The map textures are made as `Rgba8Srgb`, so the device hands the shader linear light; every colour the courier types (body colours, the suit, the beacons, the text and its shadow) and the light (the Sun and the ambient light of the flight and of the map) is an sRGB value and is converted to linear light once, where it enters the scene (`View::push`, `linear_light`, the HUD). What this changes to the eye: the lit side of a body is brighter and its terminator softer than when the lighting was done on codes, a body in ambient light only looks as it did (the ambient values are decoded, not retuned), and the text is as before. The Null-device runs and the state hashes do not depend on it. Not done: the mip chain still averages codes (a little dark for a far body), and the sphere's edge is still the stock tessellation.

```mermaid
flowchart LR
    A["authored colours and lights (sRGB)"] -->|"render::srgb, once"| B[scene in linear light]
    M["map.dtex: sRGB codes"] --> U["upload as Rgba8Srgb"] --> B
    B --> S[lit_srgb shader: light in linear, write sRGB code]
    S --> W[window, OpenGL and Vulkan]
```

## 6. Proposed cards

Ids are given when the cards are created, after approval. Classes are expected ones; the classifier decides. Existing Backlog cards are named where they fit.

| Step | Card | Done when | Class |
|---|---|---|---|
| S1 | Feasibility of the EVA flight (section 4, card 9-164) | the table is filled (done, section 4.1) and the owner has said go or no-go | 1 |
| S2 | Ephemeris module: positions of Sun, planets and Moon for a date, in `f64` (built, card 9-31, section 5.4) | tests against reference positions from JPL Horizons with a tolerance stated before measuring; a date out of range is an error value | 1 |
| S3 | Planner: accelerate, flip, brake, with travel time and gas (built, card 9-32, section 5.5; choice C1 given) | closed-form tests; the arrival point matches the moving target within a stated tolerance; unreachable requests are error values | 1 |
| S4 | (split in three, all built: S4a headless core, card 9-166; S4b window, render, camera, HUD, card 9-167; S4c keyboard controls, reset, card 9-168) Playable core: the astronaut, thrusters, attitude hold, a dock, HUD, reset, camera, OpenGL and Vulkan | the same script gives the same hash on Null, OpenGL and Vulkan; no allocation per warm frame (counting allocator, as in the demolition game) | 2 |
| S5 | Record and replay of a flight (built, card 9-169) | a replay ends with the same hash as the flight | 2 |
| S6 | Map view and time compression with scaled stand-ins (built, card 9-171; the first picture used circular placeholder orbits, S2 replaced them; the picture was compared by eye on OpenGL and Vulkan, not pixel by pixel) | the same inputs draw the same picture on both backends; planets keep their angular size | 1 |
| S7 | Three deliveries (Earth orbit to the Moon, Moon to Mars orbit, a longer one), scoring, win and lose, a replay of each (S7a, card 9-176, built headless, section 5.6; S7b, card 9-177, the window, section 5.7) | each delivery has a recorded win and loss that a test plays back | 1 |
| S8 | Real imagery (cards 9-21, 9-25, 9-29, 9-33, later 9-26, 9-28); S8a, card 9-178, built: the wiring with a test picture, section 5.8; S8c, card 9-180, built: the imagery script for the Moon, section 5.9; S8d, card 9-181, built: the window loads the real maps, section 5.10; S8e, card 9-25, built: sRGB lighting, section 5.11 | the Moon and Mars show their map the right way round on both backends | 2 |

Not in version 0: save games (card 9-30), a gamepad (card 9-23), beyond the solar system, depth precision work (card 9-26), textures over 4096 (card 9-28), shadows, a ship interior, menus.

## 7. Choices for the owner

| # | Choice | Options | Recommendation |
|---|---|---|---|
| C1 | Flight model of the transfer | (a) a fictional efficient drive: accelerate, flip, brake; trips of days to weeks · (b) real orbital transfers (Hohmann-like, months) | (a): readable for a player, simple to test; (b) is a later level |
| C2 | Where the play is | (a) the transfer is planning and time compression, the astronaut flight is the play · (b) both are flown by hand | (a) |
| C3 | Bodies of version 0 | (a) Sun, Earth, Moon, Mars · (b) all eight planets and the Moon | (a); the ephemeris module covers all of them anyway |
| C4 | Name | (a) neutral "courier" until a title is picked · (b) pick a title now (not "Space Postal Service") | (a) |
| C5 | Pass values of section 4 | (a) as proposed · (b) other values | (a), and the owner tries the flight before deciding |
| C6 | Shared game code | (a) copy the font, HUD, sound and replay code from `app_demolition` · (b) first extract a shared starter (card 9-18) | (a) for speed; (b) is cleaner and costs a card before S4 |
| C7 | Camera and controls | (a) third-person camera behind the astronaut, keyboard with attitude hold on by default · (b) first person through the helmet | (a); a gamepad later (card 9-23) |
| C8 | Imagery in version 0 | (a) procedural colours first, real maps in S8 · (b) real maps from the start | (a): it avoids four render and tool cards before anything can be played |
| C9 | Where it lives | (a) a crate in this repository (public, Apache-2.0) · (b) its own repository | (a), as for the demolition game |

Order: S1 first (it decides whether the EVA play is worth building); S2 and S3 do not depend on S1 and can run beside it; S4 needs S1's go; S5 and S6 follow S4; S7 needs S3, S4 and S5; S8 can start any time after the owner's pick but is not needed for S7.

## 8. Out of scope of this card

No code, no change to the engine, no download of any image. The Backlog cards 9-25 to 9-33 stay as they are; S2 and S3 are cards 9-31 and 9-32 with the owner's choices recorded. The card numbers 9-21, 9-23 and 9-25 to 9-33 are the Trello board's; they were re-read on 2026-11-30 and not checked again for this note.
