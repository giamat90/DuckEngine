# Speed bounds scan: what 3D scenes reach, and which absurd states stay below `MAX_SPEED` and `MAX_SPIN`

Measurement of card 8-37 (Class 1: tests and a report; no constant of the engine is changed), run on 2026-11-19. It follows card 8-25, which gave `World::step` a refusal (`PhysicsError::Diverged`) for a step that would leave a body faster than `MAX_SPEED` or `MAX_SPIN`, both chosen at 1e5 and not measured, and card 8-36, which refuses such a speed at the call. The question: where do healthy scenes end, where do absurd ones start, and does the bound sit between them?

```mermaid
flowchart LR
  subgraph scenes["scenes run for 600 steps at 60 Hz"]
    D["drops 1 to 1000 m, spin 10 to 500 rad/s"]
    S["stacks, top x1 to x100"]
    B["bullets 50 to 1000 m/s"]
    C["ball and rod chains, end x1 and x100"]
    E["engine catalogue: tower, pyramid, heavy-on-light, piles, chain"]
    A["absurd: end x10000 and x1000000, stack top x10000, spin at the bound"]
  end
  scenes --> M["peak linear and angular speed of any body after any step"]
  M --> H["healthy: below 1100 m/s and 521 rad/s"]
  M --> X["absurd: from 2000 m/s and 8000 rad/s, step still Ok"]
  H --> P["proposal: MAX_SPIN 2000 rad/s, MAX_SPEED 10000 m/s (owner decides)"]
  X --> P
```

**Adopted by the owner on 2026-11-20 (card 8-41):** `MAX_SPIN` 2000 rad/s and `MAX_SPEED` 1e4 m/s. The proposal below is kept as it was written (including "a hundred times the catalogue", which is about four hundred times); the numbers measured here are the old behaviour (bounds of 1e5), which the tests of `d3_speed_scan.rs` now check the other way round (the absurd chains are refused).

## 1. Result in five lines

1. **The engine's own scenes are slow.** The six judged scenes of the catalogue peak at 24.2 m/s (the chain, fastest) and 42.1 rad/s; the piles at 7.5 m/s and 19.7 rad/s; the standing scenes below 0.4 m/s. Sleeping on or off changes nothing.
2. **Healthy scenes a game can make stay below 1100 m/s and 521 rad/s** (healthy here means: a speed given at the start of up to 500 rad/s and 1000 m/s, bodies otherwise at rest or falling; a game that starts bodies spinning at 1000 rad/s has a factor of two to the proposed bound, not four, and spins of 10 000 rad/s and bullets of 3000 m/s and more are counted as absurd starts, not healthy scenes), the largest being a 1000 m/s bullet (1004.6 m/s after the hit) and a rod chain of six links with a heavy end of density 100 (521 rad/s).
3. **Absurd but finite states exist and `step` returns `Ok` for them.** Ball and rod chains with an end 10 000 or a million times as dense as the links (far beyond the mass ratio the joint docs give) reach 1991 to 4262 m/s and **8058 to 27 778 rad/s** with no error: the bound of 1e5 does not see them. A stack of eight boxes with a top 10 000 times as dense flies apart (a body 385 m from the origin, 87 m/s): no speed bound sees that either.
4. **The spin separates healthy from absurd, the linear speed does not.** Healthy spins stop at 521 rad/s, absurd ones start at 8058: a spin bound between them (proposal 2000) has a factor of about four to each side, for the healthy scenes as defined in item 2. Healthy linear speeds reach 1005 m/s and absurd ones start at 1991 m/s: the gap is a factor of two, and a real bullet may be faster than 1000 m/s.
5. **A body given the largest allowed spin turns a 3 m fall into about 10 400 m/s** (the spin throws it off the floor), finite, allowed and absurd; a bound of 10 000 m/s refuses it.

## 2. Measurements

Peak of any dynamic body after any step, 600 steps, one thread, sleeping off, Windows x86-64. The 3D scenes are in `engine/physics/tests/d3_speed_scan.rs`; the catalogue peaks are `no_scene_blows_up` and `no_scene_spins_wildly` in `engine/tools_physics_bench/tests/scenes3d.rs`. **Which numbers are pinned by a committed test:** the healthy scenes (below half the proposed bounds), the absurd chains (before card 8-41: spin above the proposed bound and no refusal; now: refused as `Diverged`), the spin at the bound (before card 8-41: speed above half the proposed bound; now: below half the speed bound) and the catalogue spin below 100 rad/s; the other rows, the 385 m figure and the exact peaks come from a scratch version of the scan (600 steps; the committed catalogue test runs 400) and are not pinned. Numbers were identical with `cross-platform-determinism` on and off on this machine, and the catalogue with sleeping on and off (scratch); Linux x86-64 (Ubuntu under WSL2) ran the same tests green with the feature on and off. The exact numbers of the chaotic scenes were not compared across the two systems, which is why the tests use wide margins.

| scene | peak m/s | peak rad/s | step result |
|---|---|---|---|
| drop from 1, 10, 100, 1000 m | 3.1, 13.6, 44.1, 98.1 | 0.06 to 1.7 | Ok |
| drop with spin 10, 100, 1000 rad/s | 6.7, 14.0, 111 | 10, 100, 1000 | Ok |
| drop with spin 10 000 and 99 999 rad/s | 676, 10 409 | 10 000, 99 999 | Ok |
| stack of 8, top x1, x10, x100, x1000 | 2.5, 2.5, 11.3, 9.3 | 0.1, 0.3, 10.6, 12.1 | Ok |
| stack of 8, top x10 000 | 86.7 | 15.7 | Ok, a body reached 385 m from the origin |
| bullet 50, 300, 1000, 3000, 10 000 m/s | 50, 315, 1005, 3002, 10 000 | 13.7 at 50, else 0.01 | Ok |
| ball chain, 3 links, end x1, x100 | 9.7, 39.3 | 29.4, 86.5 | Ok |
| ball chain, 6 links, end x1, x100 | 15.7, 40.0 | 48.1, 107 | Ok |
| rod chain, 3 links, end x1, x100 | 10.6, 57.6 | 41.4, 251 | Ok |
| rod chain, 6 links, end x1, x100 | 17.3, 89.8 | 55.2, 521 | Ok |
| ball chain, end x10 000 and x1 000 000 (3 and 6 links) | 1991 to 4262 | 8058 to 11 535 | Ok |
| rod chain, end x10 000 and x1 000 000 (3 and 6 links) | 2360 to 3459 | 8245 to 27 778 | Ok |

Catalogue (scratch run, 600 steps): tower 0.24 m/s, pyramid 0.02, heavy-on-light (density ratio 20) 0.31, sphere pile 5.9, mixed pile 7.5, chain 24.2; spins 0.04, 0.02, 0.33, 17.6, 19.7, 42.1 rad/s. The large pyramid (not in the judged six) 0.16 m/s and 0.08 rad/s.

## 3. What the established engines use

From the search done for card 8-36 (their documentation, see that review): Jolt keeps a per-body maximum linear and angular velocity that its setters clamp (the default values were not in the search results and are **from memory, unconfirmed**: about 500 m/s and about 47 rad/s, which is an eighth of a turn per step at 60 Hz), PhysX defaults to a maximum angular velocity of 100 rad/s and an effectively unlimited linear one, Box2D and Unity 2D limit the translation per step. None of them refuses a step. Their spin limits are lower than the proposal below by a factor of twenty to forty, because they are meant to keep a game stable, while ours is meant to catch a blow-up; the data above would pass 100 rad/s for the catalogue and for chains with an end as dense as the links, but not for a chain with a heavy end of density 100, which reaches 107 to 521 (no end of density 10 was measured).

## 4. Proposal (the owner decides; nothing here changes the constants)

| constant | now | proposed | why |
|---|---|---|---|
| `MAX_SPIN` | 1e5 rad/s | **2000 rad/s** | four times the fastest healthy scene (521) and four times below the slowest absurd one (8058); 33 radians (five turns) per step at 60 Hz, which is already meaningless for a body without continuous rotation |
| `MAX_SPEED` | 1e5 m/s | **1e4 m/s** | ten times a fast bullet and a hundred times the catalogue; catches the spin-throws-the-body case (about 10 400 m/s); does not separate the chains (the linear speed is not the discriminator) |

Alternatives: keep 1e5 (catches only a blow-up that is already total), or a lower linear bound near 1500 m/s that catches every absurd chain measured but leaves a factor of 1.5 above a 1000 m/s bullet and 1.3 below the slowest absurd chain. Neither is proposed.

A change of the constants is Class 2 (public constants of a physics crate) and an ordinary card, with the tests of `d3_speed_scan.rs` then flipping: the chain scenes become `Diverged` (the second test says so), the healthy scenes stay `Ok`. Tighter bounds also refuse a body created or set above them (card 8-36), so any sample or test that sets a speed above the new bounds must change. The workspace was run with the adopted constants by card 8-41 (all tests green).

## 5. What this does not show

- **A blow-up that is not fast.** The stack with a top 10 000 times as dense ends at 87 m/s with a body 385 m away: no bound on speed sees it; a position or energy check would (card 8-39; section 12 measures where stacks fail and why a check is not recommended).
- **2D.** The core is shared and the bounds are the same; the scenes were first run in 3D only, and card 8-40 ran them in 2D (section 6).
- **Other platforms.** The 3D scan ran on one Windows machine and one Ubuntu on the same machine; the chaotic scenes differ in detail between machines, so the tests assert margins, not values. Card 8-40 added a hosted ARM64 run (section 6).
- **Contact-only blow-ups at healthy mass ratios were not found** in the scenes tried (bullets, drops, piles), and a stack with a heavy top is **not** a healthy scene beyond a small ratio: it topples from a ratio of about 20 to 50 (section 12, which corrects the earlier reading of stacks up to x100 as healthy). That is the absence of a finding in these scenes, not a proof.
- **The scenes were chosen, not drawn from a game**; a game with another scale (a flying wheel, a spinning propeller at 3000 rad/s) may need a bound above 2000, which is why the bound is a proposal.

## 6. The same scenes in 2D, and on ARM64 (card 8-40)

Measured on 2026-11-20 with `engine/physics/tests/d2_speed_scan.rs` (the scenes of section 2 in the 2D instance, 600 steps, the bounds of card 8-41), Windows x86-64. Peaks of any dynamic body; "reach" is the farthest a body got from the origin.

```mermaid
flowchart LR
  S["same scenes, 2D instance"] --> H["healthy scenes: below the bounds, as in 3D"]
  S --> A["absurd chains: refused as Diverged, as in 3D"]
  S --> D["a stack with a heavy top: flies apart from a ratio of about 200 in 2D, about 10 000 in 3D"]
  S --> B["a body created at exactly the speed bound: refused after 24 steps by gravity alone, in 2D and 3D"]
  T["tests: Windows, Ubuntu (WSL), hosted ARM64"] --> H
  T --> A
```

- **Healthy scenes agree.** Drops, spins up to 500 rad/s, bullets up to 1000 m/s and chains with a heavy end of 1 or 100 times stay below half of each bound, and are never refused; the largest 2D values are the bullet at 1004.6 m/s (the speed it was given) and a rod chain with six links and a heavy end of 100 at 288 rad/s (3D: 521). A body spun at the bound (2000 rad/s) ends at 353 m/s.
- **The absurd chains are refused, as in 3D.** All eight (hinge or rod, three or six links, heavy end 10 000 or a million times) end `Diverged` after 96 to 177 steps; the peaks seen before the refusal are 1174 to 1800 rad/s.
- **A difference: the stack with a heavy top.** In 2D a stack of eight squares with a top 100 times as dense falls over (a reach of 7.8 m is about the height of the stack; I first wrote that it stays together, which section 12 corrects) and at every ratio tried from 200 to 5000 it came apart or tumbled: reach 29 m at 200, 81 m at 500, 80 m at 1000, 233 m at 2000, 23 m at 5000, not growing with the ratio (a stack is 8 m high; the speed peaks stay below 45 m/s, so no speed bound sees it). In 3D the same scene stays within 18 m up to a top of 5000 times and flies apart only at 10 000 (385 m, section 2). Results at single ratios are chaotic, so the threshold is "between 100 and 200 in 2D", not a value. This belongs to card 8-39 (section 12).
- **A body created at exactly the bound is refused soon after, with no contact.** A bullet given exactly `MAX_SPEED` is accepted by `create_body`, flies past the stack without touching it, and the step is refused (`Diverged`) after 24 steps, in 2D and in 3D. The cause, found by the independent review of this card: the check compares the squared speed with the squared bound, gravity adds a small vertical speed, and in single precision the sum passes the bound by one representable step; a bullet at 9900 m/s or less is not refused. (I first wrote that the contact result was above the bound; that was wrong, there is no contact.) Resolved by card 8-46 (owner choice, 2026-11-20): `create_body` and the setters now accept at most half of each bound (`MAX_GIVEN_SPEED`, `MAX_GIVEN_SPIN`), so every speed that can be given can be stepped; the step bounds did not change.
- **ARM64.** The 2D and 3D speed scan tests ran on the hosted `ubuntu-24.04-arm` job of a hand-started `ci` run of the card's branch and passed. The tests assert margins, so this says the scenes stay inside them there, not that the values equal those of x86-64; the numbers above are from Windows. The same two test files also passed on Ubuntu x86-64 under WSL. The 2D test also asserts the reach of the healthy stacks (within 30 m); the 3D test has no such assertion.

## 7. A collision can still pass the bound, and that is kept (card 8-47)

Found by the independent review of card 8-46 and checked here in 2D and 3D by `engine/physics/tests/collision_speed_edge.rs`. The room that card 8-46 leaves between the given limits (`MAX_GIVEN_SPEED`, `MAX_GIVEN_SPIN`) and the step bounds covers gravity, damping and forces. It does not cover every collision.

```mermaid
flowchart LR
  G["two elastic bodies, each given the largest speed"] --> C["head-on contact in the first step"]
  C -->|"equal masses"| OK["speeds swap, step is Ok"]
  C -->|"one far heavier"| X["light body leaves at about 3 times its speed"]
  X --> R["above MAX_SPEED: World::step returns Diverged, world unchanged"]
  R --> W["way out: set a speed down"]
```

- **What happens.** Two elastic balls (restitution 1) overlapping a little, going at each other, each at the largest given speed: with equal masses the step is `Ok`; with one body 10, 1000 or a million times denser the step returns `Diverged`, in 2D and in 3D, and the world is left unchanged (state hash and step count). The same collision at 1000 m/s is `Ok` and the light body leaves at almost three times its speed (2.996 times with a 1000 times heavier partner, 2.64 with a 10 times heavier one), which is the physics of an elastic bounce off a body that hardly moves, so the refusal is the bound doing its job and not a solver fault.
- **Owner decision (2026-11-20): keep the bound as a ceiling and document it.** Rejected: a quarter instead of a half (my reasons, not the owner's: the accepted range would shrink a second time, and a chain of collisions might pass any fixed fraction, which card 8-48 then tried and did not find for spheres: see section 8) and clamping what a contact gives (it would hide the blow-up the refusal exists to show, and it changes the solver).
- **What a game does.** Keep given speeds well below the limit when bodies of very different mass can meet head-on, or keep the mass ratio moderate; when the step answers `Diverged`, set a speed down (`set_linear_velocity`, tested) or destroy a body (the rule of `PhysicsError::Diverged`, not tested here) and step again. The rustdoc of `MAX_GIVEN_SPEED` states the edge and that of `PhysicsError::Diverged` gives the way out.
- **What the tests do not show.** Only head-on spheres and circles were tried (bodies of other shapes, chains of three bodies and contacts with spin were not; the 3 times of the refused case is inferred from the lower-speed case, not observed, because the refused step leaves the world unchanged); and the scene needs the bodies to overlap at the start, because at these speeds the engine has no continuous collision detection and a body skips a contact that starts further than one step away (an effect of speed, not new, not part of this card).

## 8. Chains, boxes and spin at the top of the given range (card 8-48)

Measured on 2026-11-20 with `engine/physics/tests/collision_scenes_edge.rs` (and one more test in `collision_speed_edge.rs`), in 2D and 3D, on rows of overlapping bodies in contact from the first step. These are observations of a solver that resolves the contacts of a step together, not promises.

```mermaid
flowchart TD
  S["row of overlapping bodies, first one moving"] --> R{"shape"}
  R -->|"spheres, 3 or 4 links, ratio 3 or 10, largest given speed"| A["peak stays below twice the speed: no amplification"]
  R -->|"boxes at a fast ordinary speed"| B["step Ok"]
  R -->|"3 boxes, ratio 3, largest given speed"| C["refused as Diverged at the second step"]
  R -->|"heavy box at the largest given spin hits a light one at rest"| D["refused at 1000 m/s, ratio 1000; Ok at half that spin; a light spinner into a heavy one is Ok"]
  C --> W["way out: destroy a body of the offending contact"]
  D --> W
```

- **The chain hypothesis of section 7 is not supported for spheres.** Chains of three and four spheres, ratios 3 and 10 between neighbours, the heaviest at the largest given speed: the largest speed seen is up to about 1.8 times the starting speed (ratio 10; about 1.4 for ratio 3), asserted only as below twice it, and no step is refused. The second hit does not add to the first because all contacts of a step are solved together. A quarter of headroom was therefore not needed for these scenes; the owner's decision of section 7 stands (section 7's own list of what was not tried is the state before this card).
- **Boxes are the fragile case, and only at the top of the range.** Chains of three and four boxes at 1250 m/s step (ratios 3 and 10). At the largest given speed a chain of three boxes of ratio 3 is refused at the second step in 2D and in 3D, with the peak before it still inside the bound (so the refused step is where a contact threw a speed over); in the scan a chain of three boxes at half that speed (2500 m/s) was also refused in 2D, not pinned.
- **Spin makes it worse.** Pinned: a box 1000 times heavier than its target, spinning at the largest given spin (1000 rad/s) and moving at 1000 m/s into a light box at rest, is refused in 2D and 3D; at half that spin it steps (ratios 100 and 1000); and a light box spinning at the largest given spin into a heavy one at rest steps at 500, 1000 and 2500 m/s. **Scan only, not pinned** (a different scene: two boxes moving at each other, spinning in opposite directions, the light one at the given speed): with a partner 100 or 1000 times heavier it was refused at 1000 m/s in 2D and 3D, and at 500 m/s in 3D (2D stepped); with spin 500 or less none of the cases tried was refused. Spheres at the largest given spin do not gain spin from a hit (peak within 1% of the given spin).
- **The three times holds close to the refused speed.** At 3300 m/s with a partner 1000 times heavier the light sphere leaves at more than 2.9 times its speed and below the bound, in 2D and 3D (the 15 000 m/s of the same hit at the largest given speed cannot be seen, because the refused step leaves the world unchanged).
- **The way out needs the right body.** `Diverged` names no body. In the refused chain of three boxes, destroying the fast first body does not help (the other two already carry the speed and meet, and the step is refused again); destroying the middle or the last body does (tested, 2D and 3D). The rustdoc of `Diverged` now says so.
- **Not tried.** Hulls and capsules; a box thrown at an angle; rows with more than four links; contacts with friction set away from the default; the 2D value of the half-speed box chain is a scan result and not a test.

## 9. An opt-in clamp, and what other engines do (card 8-50)

```mermaid
flowchart TD
  S["World::step: solver result on the copies"] --> F{"finite?"}
  F -->|"no"| N["NotFinite, step refused"]
  F -->|"yes"| P{"speed policy"}
  P -->|"Refuse (default)"| B{"inside MAX_SPEED / MAX_SPIN?"}
  B -->|"no"| D["Diverged, step refused, world unchanged"]
  B -->|"yes"| C["commit"]
  P -->|"Clamp {linear, angular}"| K["scale each dynamic body above a limit down to it, direction kept"]
  K --> C
  C --> Q["clamped_bodies() = how many were scaled"]
```

- **What other engines do** (read from their documentation on 2026-11-20; Bullet not confirmed): [Jolt](https://jrouwe.github.io/JoltPhysics/class_body_creation_settings.html) gives every body a maximum linear and angular velocity and clamps to it; [PhysX](https://nvidia-omniverse.github.io/PhysX/physx/5.4.1/_api_build/classPxRigidBody.html) clamps to a maximum linear and angular velocity before the solver, so the limit can be briefly exceeded; [Box2D](https://docs.rs/crate/box2d_sys/0.2.1/source/box2d/src/types.c) v3 has a maximum linear speed in the world definition. None of their documents says a step is refused. Their defaults are far below our bounds where they are stated (the angular defaults are tens to a hundred radians per second, against our bound of two thousand).
- **What is built.** The default stays the owner's rule of 8-25, 8-36 and 8-47: refuse. `SpeedPolicy::Clamp` is the opt-in for a game that prefers the other engines' behaviour, with limits it chooses (at most the given limits). It is chosen with a world method and not a config field, so no existing config changes, and a refusing world hashes as before (a clamping world adds its limits to the hash).
- **Limits of the clamp.** It acts on the result of the step: the contacts of the step that crossed the limit were solved with the higher speed and the bodies moved with it for that step (other engines clamp before the solver; doing that here would mean a change in each of the two solvers). Direction is kept, so the energy that was above the limit is dropped, and a clamped scene is not physically exact; the count says it happened.
- **What the tests show** (`engine/physics/tests/speed_clamp.rs`, 2D and 3D): the head-on collision of 8-47 (a light and a heavy ball at the largest given speed, refused by default) steps under the clamp in 2D and 3D; direction is kept; a body within its limits is untouched and not counted; invalid limits are `InvalidSpeedLimit` and change nothing; a value that is not finite is still refused; two runs give the same hash. a scene of twenty-four circles thrown at a floor, where the clamp fires on every body, gives the same state after every step serially and with 1, 2, 4 and 6 workers. **Not shown by a test:** the box scenes of 8-48 under the clamp, Linux and ARM64 (the hosted run), and a clamp that fires during resting contact (the independent review tried a joint chain and a stack by hand: both stepped, and a stack that never reaches the limit matched the refusing world bit for bit).

## 10. Which body crossed the bound, and how much spin room there is (card 8-49)

```mermaid
flowchart TD
  R["World::step refused as Diverged"] --> N["diverged_bodies(): handles of the bodies past the bound, slot order"]
  N --> A["destroy them (enough in the chains tested), or set a speed down (may not be enough)"]
  R --> C["or choose SpeedPolicy::Clamp so the step does not refuse (8-50)"]
  S["boxes that spin and move"] --> G["refused where speed and spin are both high"]
  G --> K["a spin cap alone does not remove it"]
```

- **The query.** `World::diverged_bodies()` returns the bodies whose speed passed `MAX_SPEED` or `MAX_SPIN` in the last step when that step was refused as `Diverged`, in slot order; it is empty after any other step and unchanged by a call with a time step that is not valid. It is read-only, adds nothing to `PhysicsError` and allocates nothing (its capacity is reserved with the world). The list is a snapshot: it can name a body destroyed since, and a changed policy does not clear it. Two light and two heavy balls in two pairs name exactly the two light ones in slot order, and in the refused chain of three boxes of 8-48 destroying the body it names let the world step again, in 2D and 3D (tested). It named bodies of a `Diverged` refusal only; since card 8-38 a `NotFinite` refusal names its bodies too (those whose new state is not finite or cannot be held), see [phase8-3d-v0](../architecture/phase8-3d-v0.md).
- **The spin scan** (`engine/physics/tests/spin_room_edge.rs`, boxes, 2D and 3D, two scenes: a heavy box thrown spinning into a light one at rest, and two boxes going at each other spinning the opposite ways; mass ratio 10 and 1000; 30 steps; spins in steps of 25 rad/s). The first spin that was refused, as measured:

| speed (m/s) | first refused spin (rad/s), the range over the scenes, ratios and dimensions |
|---|---|
| 200 | none up to the largest given spin (tested at 200; a scratch scan also at 0) |
| 1000 | 850 to 925 (none for a ratio of 10) |
| 2500 | 675 to 950 (none in one case) |
| 3500 | 575 to 875 |
| 5000 | 300 to 575 |

- **What it says.** The refusals sit where speed and spin are both high: the corner of a spinning box moves faster than its centre, and a contact can throw that speed past the bound. No scene was refused at a spin of 250 or less at any speed, nor at 650 up to 1000 m/s, nor at any spin up to 1000 at 200 m/s (all tested at one point: 250, 650 at 1000 m/s, and 200 m/s; the scratch scan stepped the spin by 25); every scene was refused at the largest given speed with a spin of 600 (tested). In this scan (boxes, these two scenes) a cap on the given spin alone would have to be about 250 to remove every refusal, below the spin of the drop in the 8-37 scan; it would say nothing about other shapes, and it does not touch the refusals of 8-47, which happen with no spin at all. The default angular limits of Jolt and PhysX (tens of radians per second) are below it.
- **Decision (owner, 2026-11-20, in the owner's words "keep it documented"): the region stays as documented**, so the joint limit and the lower given spin below are not taken; a game that wants no refusal uses the clamp of 8-50.
- **Options that were put to the owner:** keep the bounds and the documented region (a game that wants no refusal chooses the clamp of 8-50 or keeps speed and spin moderate); or add a joint limit on speed and spin together at create and set; or lower the largest given spin. The first needs nothing; the other two change a public rule and move the values of 8-46.
- **Not shown here:** hulls, capsules, hits off the line of centres, longer rows, friction and other spin axes; section 11 (card 8-51) tries them.

## 11. Capsules, hulls, off-centre hits, longer rows, friction, other axes, and the clamp in a stack (card 8-51)

```mermaid
flowchart TD
  H["a hit off the line of centres"] --> L["the light body gets a spin: impulse x lever arm / small inertia"]
  L --> B["the spin bound is reached before the speed bound"]
  B --> R["refused from about 1000 m/s (far off) to about 5000 (near the line) for boxes, capsules, hulls; spheres hardly ever"]
  R --> C["SpeedPolicy::Clamp steps every refused throw and row tried"]
```

Measured on 2026-11-20 in 3D only (2D has circles and boxes, which sections 7 to 10 cover), steps of 50 m/s and 50 rad/s, a heavy body thrown at a light one at rest (30 steps), the bodies starting 0.9 apart so the contact is in the first step. Pinned at a few points in `engine/physics/tests/collision_shapes_edge.rs` (12 tests); the rest is the scratch scan, not pinned.

| scene | first refused (no spin unless said) |
|---|---|
| light body 0.2 off the line of centres, ratio 1000 | box 4200, capsule 4750, hull 4900, sphere never |
| 0.4 off | box 2550, capsule 2650, hull 2000, sphere 3450 |
| 0.6 off | box 1350, capsule 1500, hull 1050, sphere never |
| head-on, spin about z, 5000 m/s | box 300, capsule 0 (refused without spin), sphere 100, hull never |
| box, ratio 1000, 5000 m/s, spin about x or y | never (the hit runs along x; only the spin about z, across the hit and the offset, refused) |
| box, friction 0 to 3, 2500 m/s | the first refused spin does not move (750 in the scan; 700 steps and 800 is refused in the test) |

- **New finding.** Off the line of centres the light body leaves spinning, and that spin crosses the bound at speeds from about 1000 m/s, far below the head-on edge of section 7. Boxes, capsules and hulls are alike within a factor of two; the hull of eight corners is refused first at 0.4 and 0.6 off and last at 0.2 off. A ratio of 1 is refused too; at 0.6 off at a higher speed (box: 2100 against 1350 for a ratio of 1000), at 0.2 off at a lower one (3650 against 4200). The hull at 0.6 off is first refused at 1050, so the test that nothing is refused at 900 m/s keeps a margin of 150, and the pinned contrast of hull and box is at 1200.
- **Rows.** Rows of five, six and eight spheres never refused (up to 5000 m/s, ratio 3 and 10). Boxes, capsules and hulls are refused in some rows and not in others (about 20 of 72 in a re-scan), with no simple rule in length or speed that I found (a capsule row of five at 2500 is refused and at 5000 steps; hull rows of ratio 10 are refused at nearly every length and speed), so the four refused rows pinned are examples, not an edge. With the clamp, every row tried (4 forms, 3 lengths, 2 ratios, 3 speeds; 72 rows) steps and no body is above the limit afterwards; so do the three off-centre throws that are refused by default (box, capsule, hull at 0.6 off, 2500 m/s).
- **The clamp in a stack.** Eight boxes on a floor with a ball of density five dropped on top at 10 to 5000 m/s: with the default policy the world never refused in this scene at any speed tried (10, 100, 400, 1000, 3000, 5000), so the stack shows only that the clamp keeps a world finite, not that it rescues a refused one; the clamp changed nothing below the limit (positions equal bit for bit at 10 m/s, tested). The ball scatters the stack from 100 m/s (bodies end up to 8 m to the side), at 400 m/s some bodies end below the floor, at 1000 m/s they are thrown upward, and at 3000 and 5000 m/s they end far below it, with or without the clamp; the engine has no continuous collision detection (section 7). So the clamp keeps the world finite and stepping, and does not make a fast hit physical.
- **Not shown.** 2D (nothing new to try there), angled hits between two moving bodies, hulls with many vertices, friction with spin on hulls and capsules, stacks hit by a box, and the box scenes of 8-48 under the clamp beyond the rows above.

## 12. How tall a stack can be under a heavy top (card 8-39)

```mermaid
flowchart TD
  S["column of boxes, the top x times as dense, resting"] --> R{"ratio and height"}
  R -->|"small ratio or short column"| OK["settles"]
  R -->|"ratio 20 to 100, 5 or more boxes"| T["topples: falls over, bodies end 5 to 7 m away (8 m column)"]
  R -->|"ratio 100 on 8 boxes (3D), ratio 1000 on 4 or more"| F["flung in some runs: bodies more than 10 m away, under 100 m/s"]
  K["more sub-steps and relax passes"] -.->|"slower flung bodies, same toppling"| T
  C["speed clamp (8-50)"] -.->|"does not see it, speeds are low"| F
```

Measured on 2026-11-20 with `engine/physics/tests/stack_mass_ratio.rs` (2D and 3D, default solver, sleeping off, 600 steps, the top box resting on the stack and shifted sideways by 0, 0.001, 0.01, 0.05 or 0.2 m; the result at one offset is chaotic, so each cell is five runs). Settled means no body was ever more than 1 m from the axis. The table gives the runs that settled out of five, 2D then 3D. Five offsets are few for the cells on the edge: a finer scan (41 offsets from 0 to 0.3 m) settled x100 on two boxes, x10 on three to five boxes, x5 on six and eight boxes and x1 on eight at every offset in both dimensions, but only 32 to 41 of 41 for x20 on four or five boxes, x10 on six, x50 on three and 2D x20 on three; those are the cells that read 4 or 5 of 5 above, and the tests pin only the first group.

| boxes (top included) | x5 | x10 | x20 | x50 | x100 | x1000 |
|---|---|---|---|---|---|---|
| 2 | 5, 5 | 5, 5 | 5, 5 | 5, 5 | 5, 5 | 0, 3 |
| 3 | 5, 5 | 5, 5 | 5, 5 | 5, 5 | 4, 5 | 2, 1 |
| 4 | 5, 5 | 5, 5 | 5, 5 | 4, 4 | 2, 4 | 0, 0 |
| 5 | 5, 5 | 5, 5 | 5, 5 | 1, 4 | 0, 0 | 0, 0 |
| 6 | 5, 5 | 5, 5 | 4, 4 | 0, 0 | 0, 0 | 0, 0 |
| 8 | 5, 5 | 4, 5 | 2, 3 | 0, 0 | 0, 0 | 0, 0 |

- **The safe region is small and shrinks with height.** At every offset of the finer scan: a top 100 times as dense on two boxes, 10 times on up to five, 5 times on up to eight. At most offsets (the five-offset table; 32 to 41 of 41 in the finer scan): 10 times on six, 20 times on up to five, 50 times on three. Never in either scan: 50 times on six or eight boxes, and 100 times on five or more. The tests pin the first group and, as cases that never settled, 50 and 100 times on six and eight boxes.
- **Failures are mostly toppling, not flinging.** A column of eight with a top 50 or 100 times as dense falls over (bodies end 5 to 7 m away, an 8 m column, at 11 to 12 m/s at most). Flinging (a body more than 10 m away) came in some runs at x100 on eight boxes in 3D (2 of 5) and at x1000 from five boxes in 2D and four in 3D (not monotone: 3D five boxes were never flung), in most runs at x1000 on eight. The fastest body was 98 m/s (3D, four boxes, x1000, one run of five flung), and a 3D column of five at x1000 reached 93 m/s with none flung, so speed and distance do not go together; in 2D the largest was 43 m/s. No bound on speed, and no clamp set at a few hundred m/s (8-50), sees it.
- **The existing tests are consistent with this.** The stability columns of card 4-17 are two or three boxes (ratio 10 and 100, the heavy box on top, below or in the middle) and settle; this scan covers only the heavy box on top, and shows what happens above that height. A scratch scan of the scenes of 8-37 and 8-40 that dropped the top from 0.3 m gave the same picture (a ratio of 20 left a body more than 2 m from the axis in four of five runs in 2D, and in three of five in 3D); the earlier reading of "stacks up to x100 are healthy" there looked only at speed and at a reach under 30 m, which a stack that has fallen over also meets.
- **The solver settings do not cure it for tall stacks.** With 8 sub-steps, 16 with 2 relax passes, or the largest setting (16 and 4), a stack of eight with a top 50 times as dense still never settled in 2D or 3D, and 100 times neither at the largest setting; the speed of the flung bodies fell (2D, eight boxes, x1000: 43 m/s with the default, 21 and 18 with the first two settings) and the toppling stayed. They help a shorter stack: five boxes under a top 50 times as dense settled in 4 of 5 runs at the largest setting (1 of 5 in 2D and 4 of 5 in 3D at the default), at the price of four times the sub-steps. So a world setting moves the edge a little for short stacks and does not close it.
- **Other engines.** The documentation pages of Box2D, Jolt, PhysX and Bullet that I could read gave no maximum mass ratio and no number for what happens beyond it (Bullet's manual could not be read); what they name as remedies is per-body solver iterations, scaling of the effective mass or inertia, and dominance groups, none tied to a ratio. That is "not confirmed", not "none exists".
- **The three options of the card, and why only the first is recommended.**
  1. **Document the observed region and keep it pinned** (recommended, done here): the table above and the tests; a solver change that shrinks the region is then seen.
  2. **A runtime check** (position, energy or penetration depth): not recommended. The worst bodies stay under 100 m/s, a game's world size is not known to the engine (a position bound would be a number the game must set), and a check can report a stack that came apart but not hold it together; the clamp of 8-50 and the query of 8-49 already cover the speed side. A report of the deepest contact overlap would see the squashed stack before it topples without any bound from the game; it was not tried, and it is the one check worth a card of its own if the owner wants a warning rather than a cure.
  3. **Enforcing a limit at `create_body`:** not possible as stated, because the ratio belongs to two bodies in contact, not to one body; a world-wide range of densities (a `WorldConfig` setting rejecting a body outside a density band) would be possible but rejects harmless worlds (a heavy ball and a light crate that never touch) and still says nothing about height, which matters as much as the ratio here.
  A real fix is solver work and was tried in card 8-54: the lever is the stiffness of the contact, and an opt-in preset widens the region (section 13).
- **Not shown.** Columns with the heavy box in the middle or the bottom (the 4-17 columns are the only ones), stacks of more than eight, a heavy top dropped from a height at these ratios beyond the 0.3 m of 8-37, other shapes than boxes, sleeping on (the tests run with sleeping off), and platforms other than Windows x86-64 and Ubuntu x86-64 (WSL; the table is Windows).

## 13. Stiffer contacts widen the region, as an opt-in preset (card 8-54)

```mermaid
flowchart TD
  P["a light box under a heavy one gives way by weight / stiffness"] --> L["lever: contact stiffness (Hz), capped at a quarter of the sub-step rate"]
  L --> D["default: 30 Hz, 4 sub-steps, 1 relax pass"]
  L --> S["SolverConfig::STIFF_CONTACTS: 120 Hz, 8 sub-steps, 2 relax passes"]
  D --> R1["eight boxes under x20 or x30: settle in 0 to 3 of 41 offsets"]
  S --> R2["the same: 41 of 41, in 2D and 3D"]
  S --> C["cost: about 2.3 times the step time of a calm pile; a 44-row pyramid is still moving at 300 steps"]
```

Measured on 2026-11-20 on Windows x86-64, the scene of section 12 (a column of boxes, the top box resting on it and shifted sideways; settled means no body ended more than 1 m from the axis at any step of 600). Counts at the edge change by one or two between scans of the same cell, so a cell is "about" its count.

- **The lever is the stiffness in hertz.** More sub-steps or relax passes at the default stiffness do not help (section 12, up to 16 and 4). A spike over 4, 8 and 16 sub-steps, a stiffness of one eighth or a quarter of the sub-step rate, damping 3, 10 and 30, push speed 0.5 and 3, and 1 or 4 relax passes (2D, five offsets; three hard cases: eight boxes under x50, six under x50, five under x100) gave: at 30 Hz at most 1 of 5 for the two taller cases and at most 3 of 5 for five under x100 in every setting; at 60 Hz (the cap at 4 sub-steps) none to five of five, mostly three to five with damping 10 or more (eight under x50 never settled with damping 3); at 120 Hz with 8 sub-steps all five in every setting except one (damping 3 and push speed 0.5: three of five for five under x100); at 240 Hz with 16 sub-steps all five. The stiffness cannot go above a quarter of the sub-step rate, so the sub-steps matter only because they raise that cap. Damping and push speed moved little.
- **The preset.** `SolverConfig::STIFF_CONTACTS` is the default with 8 sub-steps, 2 relax passes and a contact stiffness of 120 Hz (the cap at 8 sub-steps of 60 Hz steps). A public constant of the shared physics core, Class 2. **The default is unchanged**, so no hash, golden file or existing test moves.
- **Why two relax passes.** The first version had one: tall stacks settled, but a column with a heavy body on a light one kept creeping (heavy-on-light columns of two or three boxes, ratio 10 and 100: still moving at 0.02 to 0.24 m/s after 5 s to 40 s, drift growing to 0.22 m), which the default holds at rest. The independent review found it. With a second relax pass the same columns are at rest (speed 0, drift at most 0.007 m after 20 s). A cheaper setting with 90 Hz and one pass was also at rest but settled eight boxes under x50 in 32 of 41 offsets, against 41 and 39 with the preset.
- **The region under the preset** (settled out of five offsets, 2D then 3D; default in section 12):

| boxes (top included) | x20 | x50 | x100 | x300 | x1000 |
|---|---|---|---|---|---|
| 3 | 5, 5 | 5, 5 | 5, 5 | 5, 4 | 5, 3 |
| 5 | 5, 5 | 5, 5 | 5, 5 | 4, 3 | 1, 1 |
| 6 | 5, 5 | 5, 5 | 5, 5 | 4, 4 | 0, 0 |
| 8 | 5, 5 | 5, 5 | 5, 5 | 1, 1 | 0, 0 |

  Flinging (a body more than 10 m away) came only at x1000 on eight boxes (five of five in 2D, four in 3D), on six in 3D (four) and once at x300 on eight in 3D.
- **How firm.** A scan of 41 offsets (0 to 0.3 m, release build): at every offset in 2D and 3D, eight boxes under x20 and x30 and five under x50 and x70 (the default settled 0 to 3 of 41 on them, 10 of 41 for five under x50 in 3D); nearly always, eight under x50 (41 and 39), five under x100 (40 and 39), six under x100 (38 and 35), three under x300 (41 and 34). The tests pin only the first group.
- **Cost.** 512 boxes in 64 columns of eight, standing, 300 steps, release, best of three: 0.50 s at the default, 1.12 s with the preset (2.3 times), 0.82 s for the cheaper 90 Hz setting. A wall-clock look at one scene on one machine, not a gate; the instruction-count gate runs on the default. (A first reading of 1.7 times was for one relax pass.)
- **Ordinary scenes** (`engine/physics/tests/stability/stiff.rs`, 2D, and one pass of the whole stability suite with the default temporarily switched to the preset values):
  - Pyramids of 5, 10 and 20 rows stand, with a drift of 0.006, 0.011 and 0.029 m (the default moves 0.053 m at 20 rows, which is a finding of the catalogue), a final speed under 0.001 m/s and a penetration of at most 0.002 m; at 30 rows the drift is 0.045 m against 0.107 m.
  - **A 44-row pyramid (the shape of workload W1) settles later with the preset** (card 8-57, release scan, sleeping off): final speed 0.19 m/s at 300 steps against 0.037 at the default, 0.23 at 600, 0.05 at 1200 and 0 at 2400 (the default 0.035, 0.022 and 0.0015); with sleeping on it is asleep at step 1230 against 721. Drift 0.119 m against 0.247 and penetration 0.002 m against 0.019 at 300 steps. Pinned at 300 steps as a finding (final speed between 0.1 and 0.5 m/s). Since card 8-68 the preset has a contact damping ratio of 5 and this pyramid is at rest (section 20); the figures above are those of the preset before it.
  - Columns of ratio 10 and 100 (seven columns of two or three boxes) come to rest, and the two heavy-on-light ratio-100 columns do not creep over 40 s.
  - **Chains, whips and bridges** (card 8-57, pinned: the bodies of the catalogue's tests run with the preset, same bounds): the hanging chain of 20 links, whips of 20 and 30 links, a last link 10 and 100 times heavier, and the bridge under loads of 5 and 50 planks stay within their bounds (hinge error bounded by 0.05 m, 0.1 m for the heavy ones). The mixed scene with a chain hanging on the apex holds. Several documented findings of the catalogue do not hold any more because the preset does better (scratch pass): the column of 20 boxes no longer topples (drift 0.028 m), the four-high column 1:100:1:100 stays (0.025 m), the column of 11 and the 20-row pyramid stay within the drift bound, the load of the heavy bridge is at 0.015 m/s after 8 s instead of bouncing.
  - **Costs seen** (the 44-row pyramid above, and two more, both pinned as findings in card 8-57; neither cause was looked into): in the random bins of the property test one seed in 25 (1147) has a contact 0.030 m deep once calm, against the 0.02 m bound (0.010 m with the default; the other 24 are at most 0.0115 m); and the whip of the mixed scene: with the default it hits the pyramid on its second swing (a box first moves at step 184) and moves it 2.5 m; with the preset it never comes nearer than on its first swing (step 62, about 0.59 m centre to centre) and the pyramid moves 0.006 m, so that scene no longer shows a hit (cause not looked into; the whip itself swings down). A bouncing ball with restitution 0.8 rose to 1.71 m against 1.70 m (3D, one run, no change).
- **Switching the default.** With the default switched to the preset values, 40 tests failed in the first (one relax pass) pass, most of them pins of hashes and default values and the findings above that are now better. It is a decision of its own (golden files are governance, about 40 tests change their bounds) and is not taken here.
- **Other conditions** (pinned in card 8-57 unless said): with sleeping on, a pyramid of 10 rows, the columns 1:100 and 1:100:1 and eight boxes under a top 20 times as dense are asleep within 300 steps (measured: step 30 to 40) and moved under 0.05 m (measured: at most 0.015 m); scratch measurement, not pinned: the default puts the eight boxes to sleep at step 501 after they fell 4.4 m; at steps of 30 Hz, where the stiffness is capped at 60 Hz, the preset still settled eight boxes under x20, five under x50 and x70 and three under x100 at every one of five offsets in 2D, and the first and third in 3D (the default settled at most one in five of eight under x20 and five under x70, in both); also at 30 Hz, eight under x30 4 of 5 and eight under x50 4 of 5 in 2D, 3 of 5 in 3D, not pinned. The independent reviewer of 8-54 had seen the same in scratch runs.
- **Not tried.** The instruction-count benchmark (the gate is governance, card 8-61), other shapes than boxes and 3D joints (card 8-60), the hosted Linux and ARM64 runs (the pins ran on Windows x86-64; the release PR is the first hosted run), the causes of the three costs above (card 8-59), and a per-contact stiffness scaled by the mass ratio of the two bodies (the other idea of card 8-54, card 8-56), which would cost less than twice the sub-steps and change the hashes of any scene with a heavy contact.

## 14. Hits between two moving bodies, a hull of 24 corners, friction with spin, and a stack hit by a box (card 8-52)

```mermaid
flowchart TD
  A["both bodies move, one at an angle"] --> E["the edge moves by a factor of two to three, either way; never below 950 m/s per body in the scan"]
  H["hull of 24 corners"] --> E2["refused like the box and the capsule; the hull of 8 corners is not refused by spin, this one is from about 600 rad/s"]
  F["friction with spin"] --> E3["capsule: friction 0 refused at 250 rad/s, friction 0.5 to 3 at 950; hulls: friction does not move it"]
  S["stack hit by a box, capsule or hull"] --> E4["never refused; thrown through the floor from 100 m/s (box, capsule) or 400 (hull); the clamp bounds the fall to its speed times the time, about 2000 m in 4 s"]
```

Measured on 2026-11-20 in 3D only, release scan in steps of 50 m/s (given speed capped at 4900, the given limit being 5000) and 50 rad/s (capped at 1000, the given limit), bodies 0.9 m apart, 30 steps, the thrown body of density 1 or 1000 against one of density 1 (`engine/physics/tests/collision_angled_edge.rs`, 10 tests; the table is the scratch scan, pinned at a few points with a margin of one step or more).

- **Both bodies moving, one at an angle.** The thrown body at 0, 30 or 60 degrees from the x axis, the target moving against it at the same speed, offset 0 or 0.4, ratio 1 or 1000, five forms. First refused speed (per body): nothing below 950 m/s in 60 cells (the hull of 24 corners, ratio 1, 0.4 off, straight: 950). Two equal spheres with no offset are never refused at 0 and 30 degrees (up to 4900) and from 3150 at 60 degrees; with 0.4 off they are refused from 3450 at 0 degrees and never at 30 and 60; boxes, capsules and hulls from 1000 to about 1500 at 0.4 off, and from 3000 to 4700 with no offset (a tilt of 60 degrees moves a box at ratio 1000 from 3100 to 4250, a capsule from 3250 to 4700, a hull from 3100 to 4450; the sphere the other way, from 3350 to 1600). So the edge of section 7 (a head-on hit) is not a bound for a hit between moving bodies: the closing speed is the sum, the spin comes from the offset and the angle, and the refusal speed per body is lower than for a body at rest, by a factor of two to three.
- **A hull of 24 corners** (a 12-sided prism) against the hull of 8 corners (a box shape) of section 11, a heavy body at a light one at rest: at 0.2 off, ratio 1000, never against 4900; at 0.4 off 2600 against 2000; at 0.6 off 1550 against 1050; ratio 1: 4050, 1900, 1450 against 4250, 2000, 1550. The same range as boxes and capsules; no extra danger from the number of corners. The clamp steps the hull of 24 corners at 0.6 off, 2500 m/s (tested).
- **Friction with spin** (head-on, 2500 m/s, ratio 1000, spin about z, friction 0, 0.5, 1, 3): the capsule is refused from 250 rad/s with friction 0 and from 950 with any friction from 0.5; the hull of 8 corners is never refused (up to 1000); the hull of 24 corners from 550 (friction 0) or 600. Section 11 found that friction does not move the edge for a box (700 and 800 for every friction); the capsule is the exception, the only form tried where friction decides it.
- **A stack hit by a box, a capsule or a hull of 24 corners** (eight boxes on a floor, a body of density 5 dropped from 0.05 m to the side of the axis at 10 to 4900 m/s): the world is never refused at any speed in the scan, at any of the three forms. At 10 m/s the stack stays on the floor; at 100 m/s the box and the capsule end 12 m below it (the hull of 24 corners: not measured below 400, since the lowest body in the scan was the floor itself), at 400 m/s the box 179 m, the capsule 744 m, the hull 34 m, and at 3000 m/s all three end 6000 to 12000 m below the floor. With the clamp (500 m/s) the lowest body ends at about 2000 m below (2016 to 2033 at 3000 m/s): that is the clamp speed times the 4 s of the run, so the clamp bounds the fall, it does not stop it. The clamp keeps the world finite and does not make a fast hit physical, as in section 11; this section only adds the shapes.
- **Not shown.** 2D (circles and boxes only, nothing new to try), angles about the other axes and hits between bodies of different forms, hulls with more than 24 corners or irregular, spin about the other axes with friction, stacks of more than eight, and Linux and ARM64 runs of the pins (the scan is Windows x86-64; the pins sit one scan step or more from the first refused speed, but the two cells at 0.4 off are close: hull of 24 corners 950 against the pinned 800).

## 15. The heavy box in the middle or at the bottom, taller stacks, sleeping, and a heavy top dropped (card 8-55)

```mermaid
flowchart TD
  P["where the heavy box sits"] --> P1["bottom: settles with either solver; middle: the default never settles at ratio 100 on eight, the preset always; top: as section 12"]
  T["taller stacks, heavy top"] --> T1["default: 10 boxes settle to ratio 5, 12 mostly, 16 do not even at ratio 1 (2 of 5 in 2D, 3 of 5 in 3D); preset: 16 at ratio 5 settle, 12 and 16 at ratio 50 only in part"]
  S["sleeping on"] --> S1["a stack that settles is asleep to the last box; sleeping changes what is seen for a stack that did not settle"]
  D["heavy top dropped from 0.5 to 5 m"] --> D1["the preset is not better: three boxes, ratio 10, from 2 m in 3D: default 4 of 5 settle, preset 0 of 5"]
```

Measured on 2026-11-20, Windows x86-64 (the pinned file also passes on Ubuntu x86-64 under WSL2), release scan of 135 rows, 2D and 3D, five offsets each (0, 0.001, 0.01, 0.05, 0.2 m), 600 steps of 1/60 s, sleeping off unless said; "settled" is a drift under 1 m. The scan itself is not in the repository; `engine/physics/tests/stack_mass_ratio_more.rs` pins five points of it with margin.

- **The heavy box at the bottom** (five and eight boxes, ratios 10 and 100): settled at all five offsets with the default and with the preset, in 2D and 3D. The heavy box sits on the floor and carries the light ones.
- **The heavy box in the middle** (eight boxes, level 4, ratio 100): the default never settles (0 of 5 in 2D and in 3D; with five boxes, level 2: 4 of 5), the preset settles at all five offsets (also with ratio 10 and five boxes). Pinned: eight boxes, ratio 100.
- **Taller stacks with the heavy box on top** (default / preset):
  - 10 boxes: ratio 1 and 5 settle (5 of 5 each); ratio 50 never with the default (0 of 5), always with the preset.
  - 12 boxes: ratio 1 settles, ratio 5 in 3 to 4 of 5 with the default (one run flung), ratio 50 never (0 of 5); the preset settles ratio 1 and 5, and ratio 50 in 4 of 5 (one flung, peak 14.8 m/s).
  - 16 boxes: **the default does not settle a plain stack of 16** (ratio 1: 2 of 5 in 2D, 3 of 5 in 3D); ratio 5 never; the preset settles ratio 1 and 5 at all five offsets, ratio 50 in 3 of 5.
  - Pinned: 16 boxes, ratio 5: default 0 of 5, preset 5 of 5, in 2D and 3D.
- **Sleeping on** (five boxes ratio 10, eight boxes ratio 5 and 50): a stack that settles is asleep to the last box (25 of 25 and 40 of 40 bodies); with the preset all five offsets of eight boxes at ratio 50 settle and sleep. The default with ratio 50 settles 3 of 5 in 2D and 1 of 5 in 3D with sleeping on and 0 with it off, so **sleeping changes what is seen for a stack that did not settle** (a body can fall asleep in a tilted state; the offsets are chaotic). Pinned: eight boxes, ratio 5, default and preset, every body asleep.
- **A heavy top dropped from 0.5, 2 and 5 m** on 3 or 5 boxes (ratios 10 and 100): default and preset both topple some runs; **the preset is not better and in places worse** (peak speeds 6 to 13 m/s). Three boxes, ratio 10, dropped from 2 m, 3D: default 4 of 5 settle, preset 0 of 5 (from 5 m: default 1 of 5, preset 0 of 5; in 2D from 2 m: default 4, preset 2). Five boxes ratio 100 from 2 m: default 0 of 5 in 2D and 3D, preset 3 of 5 in both. Pinned: the three-box case in 3D (default at least 3, preset 0). The cause was not looked into (the impact of a heavy box against a soft, resting contact is the likely place); card 8-64.
- **Not shown.** Spheres, capsules and hulls in a column (a column of spheres does not stand, capsules and hulls were not tried; card 8-60 covers the preset on other shapes), a heavy box in the middle with a drop, stacks above 16, a drop at ratios below 10, 5 offsets only (the 41-offset check of section 12 was not repeated), the hosted Linux and the ARM64 runs (the Ubuntu run is WSL2 on the same machine), and the test file takes 15 s in the dev profile.

## 16. The stiff-contact preset on other tops, on a column of hulls, with the clamp, and on 3D joints (card 8-60)

```mermaid
flowchart TD
  T["heavy top on boxes"] --> T1["sphere and hull: the preset settles more (hull as the box does); an upright capsule rolls off with either solver"]
  H["column of 12-sided hull prisms"] --> H1["eight to a top of 5: both settle; top of 50: default 0 of 5, preset 4 of 5"]
  C2["2D circle on boxes"] --> C3["preset settles more; the circle on five boxes: 0 of 5 against 4 of 5 at ratio 10"]
  K["speed clamp 500 m/s and 50 rad/s on"] --> K1["eight boxes under a top of 50: default 0 of 5, preset 5 of 5"]
  J["3D joints with the preset"] --> J1["hanging chains and whips: gaps equal or smaller, one whip a little larger; door limit held"]
  J --> J2["bridge with a heavy load: six planks 0.39 against 0.58, ten planks 0.43 against 0.20 (worse)"]
```

Measured on 2026-11-21, Windows x86-64 (the pinned file also passes on Ubuntu x86-64 under WSL2), release scan, five offsets (0, 0.001, 0.01, 0.05, 0.2 m), 600 steps of 1/60 s, sleeping off, "settled" is a drift under 1 m. The scan rows were not kept; the ten tests of `engine/physics/tests/stiff_preset_shapes_joints.rs` and the rows quoted here are the record.

- **Heavy tops on a column of unit boxes** (3D, default / preset, settled of five):
  - sphere: three boxes ratio 10: 3 / 5; five boxes ratio 10: 1 / 5; five boxes ratio 100: 0 / 3; eight boxes ratio 50: 0 / 3 (the box top of section 12 settles 5 of 5 at the three cells that the preset carries);
  - hull (12-sided prism): behaves as the box: three and five boxes at ratio 10: 5 / 5; five at ratio 100 and eight at 50: 0 / 5;
  - upright capsule (half length 0.25, radius 0.5): **0 of 5 at every cell with either solver**, down to three boxes at ratio 10; an upright capsule meets a flat face at its cap, one point like a sphere, which is the likely reason it rolls off at any offset (not verified); the preset does not change it.
- **A column of hull prisms** (eight, the top shifted): with a top of ratio 5 both solvers settle at all five offsets; with a top of ratio 50 the default settles none (2 toppled, 3 flung) and the preset four (one flung). Columns of three and five prisms settle with both up to ratio 10. A column of spheres, and of capsules of half length 0.0001, does not stand with either solver (two or three of them: 1 of 5); upright capsules of half length 0.25 in a column were not tried.
- **2D, a circle on boxes** (default / preset): three boxes ratio 10: 2 / 5; five boxes ratio 10: 0 / 4; ratio 100: 0 / 2; eight boxes ratio 50: 0 / 2.
- **The speed clamp on** (`SpeedPolicy::Clamp`, 500 m/s and 50 rad/s): five boxes ratio 10 and eight boxes ratio 5 settle with both; eight boxes ratio 50: default 0 of 5, preset 5 of 5. The clamp does not interfere with the preset.
- **3D joints** (default / preset, the largest distance between the two anchors of any joint over 600 steps):
  - hanging chain of ten links, the end link 1, 10, 100 times as dense: 0.0017 / 0.0012, 0.0039 / 0.0027, 0.027 / 0.023 m; twenty links: 0.0041 / 0.0030, 0.030 / 0.026 m; the chain ends in the same place (a few millimetres), the peak speed is lower with the preset;
  - whip of eight links thrown sideways and spinning, ball joints, end link 1 / 100 times: 0.018 / 0.0105 and 0.080 / 0.063 m; hinges: 0.019 / 0.0096 and 0.086 / **0.092** m (a little larger with a heavy end); no link left the scene;
  - hinge door with limits of -1 and 0.5 rad: both reach the lower limit within 0.001 rad;
  - **bridge** of 1 m planks between two posts, hinged at the ends, a box 100 times as dense dropped on the middle plank: six planks 0.58 / 0.39 m, ten planks **0.20 / 0.43 m** (the preset has twice the gap with ten planks; empty bridges 0.007 / 0.006 and 0.010 / 0.009 m); with a load of 10: 0.059 / 0.044 m. The cause was not looked into (card 8-65).
  - The scan scene had no floor; the test world has one and a 20-link chain from 10 m reached it (gap 1.7 m in the first test run), so the pinned chains hang from 25 m.
- **Not shown.** Columns of upright capsules (shown only for a half length of 0.0001), spheres in 2D, hull columns with a ratio between 5 and 50, joints with sleeping on, a clamped chain, joints with heavy bodies in the middle, other joint kinds (distance rod and rope), the hosted Linux and ARM64 runs (Ubuntu is WSL2 on the same machine), five offsets only, the file takes 18 s in the dev profile.

## 17. Hits between different forms, hulls of 32 corners and of no symmetry, spin about x and y, friction, taller stacks, a non-monotone cell (card 8-58)

```mermaid
flowchart TD
  P["64 pairs of 8 forms, ratio 1 and 1000, on the line and 0.4 off"] --> P1["first refused speed 900 to 4900 m/s, many cells never; none below 900"]
  H["hull of 32 corners (16-sided prism)"] --> H1["refused head-on at ratio 1000 from 2050 with friction 0, 4100 with 0.5"]
  S["spin about x and y, head-on 2500, ratio 1000"] --> S1["capsule, box, prism of 24 corners: never; the 8 corners of a box about y: from 750; a turned square prism: never"]
  F["friction 0 against 0.5, 0.4 off the line"] --> F1["edge lower by 13 to 25%"]
  T["stacks of 12 and 16 hit by five forms"] --> T1["never refused; at 10 m/s they stay; at 4900 they fall thousands of metres, the clamp bounds it"]
```

Measured on 2026-11-21, Windows x86-64 (the pinned file also passes on Ubuntu x86-64 under WSL2), 3D release scan in steps of 50 m/s (to 4900) and 50 rad/s (to 1000), bodies 0.9 m apart, 30 steps, friction 0.5 unless said, restitution 1. The eight forms: sphere, box, capsule, the 8 corners of a unit box ("Hull8"), a square prism turned 45 degrees with circumradius 0.7 ("Diamond"), a 12-sided prism (24 corners), a 16-sided prism (32 corners, the most `Hull::new` takes) and an 11-point hull of no symmetry. The scan is not in the repository; `engine/physics/tests/collision_forms_edge.rs` (11 tests) pins points of it, each 100 m/s or 100 rad/s or more from the first refused value.

- **Different forms** (the thrown body at the target, first refused speed):
  - ratio 1, head-on: sphere, box and the 8-corner hulls are never refused by each other or by a sphere (to 4900); a capsule at a box or a box-corner hull 4050; larger hulls at each other 1250 to 4550; the irregular hull from 1400 (at itself) to 4400;
  - ratio 1000, head-on: capsule at capsule 4900, capsule at the 32-corner prism **900**, the irregular hull at the box, the box-corner hull or the turned prism 900 to 950, otherwise 1000 to 4850 or never;
  - 0.4 off the line: 950 (a sphere or the irregular hull at a 24- or 32-corner prism) to 4900, none below 950 in 64 pairs times two ratios.
  - Pinned: all 64 pairs at 700 m/s in four cells step (200 m/s below the lowest); four cells at 1100 (1400 for the irregular hull at itself) are refused.
- **Hulls beyond 24 corners.** The 32-corner prism at itself, ratio 1000, head-on: 2050 m/s with friction 0, 2800 with 0.1, 4100 with 0.5 to 3; at ratio 1 only friction 0 refuses it (3850). The 24-corner prism, the box and the box-corner hull are not refused head-on at any friction. With friction 0.5 the 32-corner prism is not refused by spin up to 1000 rad/s about any axis. Pinned at 2500 m/s: friction 0 refused, friction 0.5 steps (card 8-66).
- **Spin about x and y** (head-on, 2500 m/s, ratio 1000, friction 0, 0.5, 3): the capsule, the box and the 24-corner prism are not refused at 1000 rad/s about x or y; the box-corner hull is refused about y from **750** at every friction and not about x or z; section 14's 600 about z is the 24-corner prism, which this scan confirms (refused about z from 550 to 600, not about x or y), so section 14's "a hull of eight corners is never refused by spin" holds about z only; the turned prism is not refused about any axis. The irregular hull is refused at ratio 1000 even without spin (its edge is 1250), so spin cannot be read off it.
- **Friction off the line** (0.4 m, same form, ratio 1, friction 0 / 0.1 / 0.5 / 1 / 3): box 1850 / 2050 / 2450 / 2450 / 2450; capsule 2400 / 2600 / 2750 / 2750 / 2800; box-corner hull 1600 / 1750 / 2000 / 2000 / 2000; 24-corner prism 1500 / 1600 / 1900 / 1850 / 1850; 32-corner prism 1550 / 1700 / 2050 / 2050 / 2050. Friction 0 lowers the edge by 13 to 25%; above 0.5 it changes little. Pinned: box, 2150 m/s: friction 0 refused, 0.5 steps.
- **Stacks of 12 and 16 boxes** hit by a box, a capsule, a 24- or 32-corner prism or the irregular hull (density 5, from 10 to 4900 m/s): never refused; at 10 m/s every body stays above 0.4 m; at 4900 the 12-stack ends thousands of metres below the floor with box, 32-corner prism and irregular hull (free fall, below -5000), and the clamp bounds it above -2500. A stack of 16 hit by a box at 1000 m/s stayed at the floor (the prisms and the irregular hull fell 23 to 332 m, the capsule 1418 m): not examined.
- **A non-monotone cell**: capsule, ratio 1000, 30 degrees, 0.4 off, both moving: refused at 1350, steps from 1375 to 1425, refused from 1450; at ratio 1 refused from 1750 without a gap. The pins use only 1000 (steps) and 2000 (refused); the window of steps near 1400 is not pinned (no margin).
- **A pin that moves with the last digits.** The turned prism first written with circumradius 0.7071 and then with the exact 1/sqrt(2) gave different results in two cells (a hull at a box, ratio 1000, 0.4 off, 950 m/s; a spin of 650 about y with friction 0): cells close to an edge are chaotic at this resolution (card 8-67).
- **Not shown.** 2D, spin about x and y at ratios other than 1000, a hull of 32 corners at an angle, irregular hulls of other shapes, stacks of more than 16 or hit at an angle, the hosted Linux and ARM64 runs (Ubuntu is WSL2 on the same machine), the scan rows themselves.

- **Correction (card 8-66, `reviews/8-66.md`).** The head-on refusal of the 32-corner prism is not a property of its corner count: the scan used one angle of the prism about its axis (a corner facing the other body). With the prisms turned about y the 24-corner prism is refused too (friction 0, ratio 1000, first refused speed: 2500 at 3.75 degrees, 1650 at 7.5, 1300 at 11.25, 1700 at 15; none at 0), and the 32-corner prism is refused at 2050 (0 degrees), 3000 (2.81), not up to 4900 (5.62 and 8.44) and 4250 (11.25). So "the 24-corner prism, the box and the box-corner hull are not refused head-on at any friction" holds for the angle scanned. The refusal is read as the spin bound of the light body (angular speed norm 1980 rad/s at 2000 m/s for the 32-corner prism, bound 2000), not its linear speed; the pin in `collision_forms_edge.rs` stays an observation at 0 degrees. The angles above were measured in the frame that rounding chose and are not verified in a fixed frame. Card 8-94 then fixed the frame `Hull::new` gives a prism (the frame of its points when two moments are equal), which makes "0 degrees" a real corner-first hit.
- **After card 8-94 (`reviews/8-94.md`).** Head-on at ratio 1000 the 24-corner prism is refused from 1250 (friction 0) and 2650 (0.5), the 32-corner prism from 1600 and 3400, the box never; the pins were re-measured there (`reviews/8-94.md`).

## 18. The causes of three costs of the stiff-contact preset (card 8-59)

```mermaid
flowchart TD
  A["random bins, seed 1147: a contact 0.030 m deep once calm"] --> A1["not a calm contact: two links of the swinging whip folding onto each other, still approaching at 2.2 m/s after the solve (default 1.1 m/s); the bodies of the bin are shallower with the preset"]
  B["mixed whip no longer shoves the pyramid"] --> B1["a graze of a chaotic second swing: default touches at pin lifts 0 to 0.02 m only; a heavy last link hits on the first swing with either solver"]
  C["44-row pyramid settles later"] --> C1["the 120 Hz stiffness with the contact damping ratio of 10 keeps it ringing; a third relax pass (0.014 m/s, asleep at 79 against 1230) or a ratio of 5 (0.0001) calms it, each with a cost"]
  C1 --> D["owner decision: card 8-68"]
  A1 --> E["measuring error of a test: card 8-69"]
```

Measured on 2026-11-21 on Windows x86-64, 2D, release scratch scans (removed), pinned in `engine/physics/tests/stability/stiff.rs` (3 new tests, 14 in the file; the 44-row test runs four pyramids and takes 50 s in the dev profile, the file about 85 s). Nothing in the engine changed (a temporary change was tried twice and reverted); a change of the preset is card 8-68 (Class 2, the owner's pick).

- **1. Seed 1147 is not a soft contact.** The scene has a whip of four links that swings all the time; the calm test of the property looks at the nine bodies of the bin, but the depth is taken over the whole world. At step 169 with the preset links 14 and 16 fold onto each other and still approach at 2.2 m/s after the solve of that step (the speed before the hit was not measured): 0.0296 m deep for five steps. With the default the same pair meets at step 170 and approaches at 1.1 m/s, 0.0104 m deep, and stays in contact for 21 steps. Among the bodies of the bin, once calm, the preset is the shallower (0.0010 m against 0.0075 m). The two whips are the same until about step 160 and then differ by a few centimetres: it is a hit between moving bodies, not a resting contact, and the 0.02 m bound is for bodies at rest (card 8-69). With a third relax pass the whip of this seed does not fold at all (depth 0), so this seed's result follows the whip's path, not the contact softness.
- **2. The whip that no longer shoves the pyramid is a graze (the scan; the tests pin four lifts).** The whips of both solvers are close until step 180: at the steps printed (every 20) the tips differ by at most 0.04 m (at step 180 the tip speed is 8.2 against 8.3 m/s, the nearest link to the apex 0.70 m against 0.75 m). On its second swing the whip tip comes to within a few centimetres of the apex: the default's tip is 0.033 m lower at step 180 and touches the apex at step 181. Sweeping the height of the pin from 0 to 0.2 m in 21 steps of 0.01 m, the default touches in 3 of 21 (lifts 0, 0.01, 0.02: the shove is 2.51, 0.16 and 0.15 m, so even the default shoves hard at only one of them) and the preset in none. Heavy ends: a whip with a last link of density 8, 10 or 20 (the scene's is 5) hits the apex on its first swing at step 63 to 65 with either solver (the farthest box of the pyramid ends 0.42 m from its start with the default and 0.13 m with the preset at density 10, 6.08 m and 4.81 m at density 20: the preset's shove is smaller, so a softer hit is not excluded, but it hits and moves the pyramid); of the nine densities 1 to 20 tried the default touches the pyramid in 6 and the preset in 5 (density 4 at step 178 with both, density 6 at step 299 and 414, the lightest three never). So the mixed scene (a whip with a last link of density 5) is a marginal hit test; the heavy-end cases are the robust ones.
- **3. The 44-row pyramid.** Final speed at 300 steps (release):

| solver (sub-steps, relax passes, contact Hz) | 100 steps | 300 steps | 600 steps |
|---|---|---|---|
| default (4, 1, 30) | 0.076 | 0.037 | 0.035 |
| 8, 1, 30 | 0.013 | 0.009 | 0.000 |
| 8, 2, 30 | 0.008 | 0.003 | 0.000 |
| 4, 1, 60 | 0.154 | 0.173 | 0.073 |
| 8, 1, 120 | 0.338 | 0.289 | 0.263 |
| **preset (8, 2, 120)** | 0.210 | 0.194 | 0.228 |
| 8, 3, 120 | 0.007 | 0.014 | 0.012 |
| 8, 2, 60 | 0.002 | 0.000 | 0.000 |

  The fastest body is at a different height in each variant and step (1.7 to 21.7 m), so it is not one place. Two levers: the contact stiffness (60 Hz at the default 4 sub-steps already gives 0.17, and 30 or 60 Hz at 8 sub-steps calms it) and the contact damping ratio, which the preset takes from the default, 10 (the same ratio, 120 Hz, 8 sub-steps, 2 passes, 300 steps): 0.2 gives 0.013 m/s, 0.5 0.008, 1 0.003, 2 0.0004, **5 0.0001**, 10 (the preset) 0.194, 30 0.199, 100 0.379; the drift is 0.07 m at ratio 5 against 0.12 m at 10. The push speed of the contact (1 m/s) and the joint stiffness (30 Hz) changed nothing (no joint, no deep overlap). A first reading of "damping 10 changes nothing" was the preset itself: the ratio was already 10. A third relax pass at 120 Hz calms it: 0.014 m/s, asleep at step 79 against 1230 with the preset and 721 with the default (sleeping on, scratch), and keeps the eight cells of `stack_mass_ratio` (8 boxes x20 and x30, 5 boxes x50 and x70, 8 x50, 5 x100, 6 x100, 3 x300) at 5 of 5, which the 60 Hz setting does not (8 x50, 5 x100 and 6 x100 at 4 of 5); a damping ratio of 5 keeps all nine cells including 8 x100, ratio 3 and 2 lose 8 x100 (4 of 5), ratio 1 also 3 x300 (3 of 5). **The cost of the third pass** (300 steps of the 44-row pyramid, best of three): default 0.68 s, preset 1.26 s, three passes 1.54 s (23% over the preset). **What it breaks:** with a third pass in the engine (a temporary change, reverted), the tests of the repository that use the preset all pass except the two findings it fixes (seed 1147 and the 44-row pyramid: both fail as "finding fixed") and the end-of-run check of the 6-plank bridge under a heavy load (the middle plank at y 4.23 against the 4.5 bound; the gap of the worst joint is smaller, 0.356 against 0.389 m, and the 10-plank bridge is better: 0.410 against 0.425 m); that bridge swings, so the height is a snapshot. A fourth pass does about the same (gap 0.329, plank 4.21). **The cost of a damping ratio of 5** (a temporary change of the preset, reverted; no extra time): the tests of the repository that use the preset pass except the 44-row finding (it is fixed: 0.00005 m/s) and one run of the 30 Hz test: 5 boxes under a top 70 times as dense at steps of 30 Hz in 3D settles in 4 of 5 offsets (one topples). The seed 1147 and whip findings do not move with it. The decision is the owner's (card 8-68).
- **Pinned.** The seed's deep contact is a whip-whip hit with an approach above 1.5 m/s with the preset (below with the default) and the bin's calm depth is below 0.004 m with the preset (above with the default); the default touches the pyramid at pin lifts 0 and 0.01 on the second swing (step 150 to 220) and not at 0.1 and 0.2, the preset not at 0 and 0.1; the heavy last link (density 10 and 20) touches at step 50 to 80 with either solver and moves the pyramid above 0.05 and 1 m; the 44-row pyramid at 60 Hz and with a damping ratio of 5 is below 0.02 m/s, with a third pass below 0.05, and 4 sub-steps at 60 Hz above 0.1.
- **Not shown.** A mechanism for why the stiffer contact rings in a pyramid (the solver code was not read for it, only the sweep), 3D, a stiffness between 60 and 120 Hz at 8 sub-steps for the pyramid (90 Hz settles every mass-ratio cell: it was not run on the pyramid), why a ratio of 10 rings and 5 does not (the response is not monotone: 100 is worse), a ratio between 5 and 10, the instruction-count cost of a third pass, the hosted Linux and ARM64 runs, and the 41-offset scan, the creeping columns and the heavy tops with the third pass or the ratio of 5 beyond the repository tests that passed.

## 19. The calm-bin property measures the bin, not the whip (card 8-69)

Card 8-59 found that the contact 0.030 m deep of seed 1147 with the stiff-contact preset is two links of the swinging whip meeting, not a calm contact of the bin. The property "no contact is deep once the bin has been calm for half a second" decided calm from the bodies of the bin but took the deepest contact of the whole world, so it counted the whip; the preset test carried an exception for that seed. This card fixes the measure (tests only, no engine change, no bound lowered).

```mermaid
flowchart TD
  M["calm_contacts(seed, solver)"] --> B["bin: deepest contact among bodies that are no link, over the calm steps"]
  M --> W["whip: deepest contact between two links, and the speed at which they still approach after the step, over the whole run"]
  M --> T["touch: a link against a bin body or a static body, over the calm steps"]
  T --> P3["bound 0.02 m, both solvers"]
  B --> P1["bound 0.02 m, both solvers, all 25 seeds, no exception"]
  W --> P2["default: depth below 0.02 m and approach below 5 m/s; preset: depth below 0.05 m and approach below 5 m/s"]
```

Measured on 2026-11-23 (dev profile, 2D, 25 seeds, both solvers):

| measure | default | preset |
|---|---|---|
| deepest calm contact among the bodies of the bin | 0.0084 m (seed 1007) | 0.0025 m (seed 1014) |
| links of the whip hit each other | seeds 1063 and 1147 only | seeds 1063 and 1147 only |
| deepest whip-whip hit | 0.0104 m (1147) | 0.0296 m (1147) |
| fastest approach after the step | 1.07 m/s (1147) | 3.95 m/s (1063, 0.002 m deep) |

- **What changed in the tests.** `calm_depth` became `calm_contacts` (bin depth, calm steps, whip depth, whip approach). The 25-seed property and the preset test now have no exception for seed 1147 and use the bin only; contacts of a link with any body that is no link (`touch_depth`) are held to 0.02 m over the calm steps as the whole-world measure held them; two new tests hold the whip hit to a depth (the default 0.02 m as before, the preset 0.05 m) and to an approach of 5 m/s with both solvers. `deepest_where` moved from `stiff.rs` to `measure.rs`. The 8-59 cause test is unchanged.
- **Why a speed bound.** A hit of the whip can be shallow and fast (seed 1063 with the preset: 0.002 m at 3.95 m/s), so a depth bound alone does not say it is a gentle hit. The bound of 5 m/s sits above the 3.95 measured; it is not derived, it is the measurement with a margin.
- **Red check.** With the approach bound at 2 m/s the preset whip test fails naming seed 1063 (3.95 m/s); the default test does not fail, its fastest hit is 1.07 m/s.
- **Not shown.** 3D, other whip lengths, whether the 5 m/s bound would catch a regression of the solver (not tried with an engine change), the whip bounds on seeds outside the fixed list.

## 20. The stiff-contact preset takes a contact damping ratio of 5 (card 8-68)

Card 8-59 found that the 44-row pyramid rings with the preset because of the 120 Hz stiffness together with the contact damping ratio of 10 that the preset inherits. The owner chose the cure with no time cost: the ratio of 5. `SolverConfig::STIFF_CONTACTS` now differs from the default in four fields (8 sub-steps, 2 relax passes, 120 Hz, ratio 5). Class 2: one public constant. The default is unchanged, so no hash or golden file moves.

```mermaid
flowchart TD
  A["44-row pyramid rings: 0.19 m/s at 300 steps, asleep at step 1230"] --> B["owner decision, card 8-68: ratio 5"]
  B --> C["STIFF_CONTACTS.contact_damping_ratio = 5"]
  C --> D["pyramid at rest: 0.0001 m/s"]
  C --> E["cost: 5 boxes under x70 at 30 Hz steps in 3D settle 4 of 5"]
  F["third relax pass: not taken (+23% time, bridge ends lower)"] -.-> B
```

Measured on 2026-11-23 (dev profile, tests of the repository):

- **Pyramid of 44 rows:** 0.0001 m/s at 300 steps (the test bound is 0.02), drift 0.07 m, with the ratio of 10 it is above 0.1 m/s (a test pins this variant too). With the ratio of 10 a third relax pass (0.014 m/s) and 60 Hz still calm it, as before.
- **Mass-ratio cells:** every case of `stack_mass_ratio.rs` still settles all five offsets, in 2D and in 3D at 60 Hz steps; at steps of 30 Hz in 3D the case of 5 boxes under a top 70 times as dense settles four offsets and one topples; with the ratio of 10 all five settle (a test pins both). This is the cost the owner accepted.
- **Pins changed (no bound lowered):** the finding "the 44-row pyramid is still moving" became "is at rest"; the test that named the cause now runs the ratio-10 variant as the ringing one; the 30 Hz test says four and one for the lost case and five for the others. The tests of the bins, whips, chains, bridges and the speed edges pass unchanged.
- **Not shown:** a ratio between 5 and 10 (not scanned), the 41-offset scan, the creeping columns beyond the repository tests, the speed-edge cells of cards 8-51 to 8-58 beyond what the tests pin, the 512-box cost with the new ratio, 3D pyramids of 44 rows (the pyramid is 2D), Linux and ARM64.

## 21. Why friction moves the speed edge of a hit off the line (card 8-92)

```mermaid
flowchart TD
  H["box at box, ratio 1, 0.4 m off the line, restitution 1"] --> N["off-centre normal impulses at the four points of the patch: spin about z of both boxes"]
  N --> S["spin of the struck body = rate x speed (rate 1.085 per m/s with no friction)"]
  S --> B["refused when the spin passes MAX_SPIN (2000 rad/s): the edge is MAX_SPIN / rate = 1850"]
  F["friction impulses at the same points: torque opposite to the normal one"] --> R["rate 0.845 with friction 0.5 (-22%): edge 2450"]
  R --> B
  M["the hit and its mirror: rate 1.085 and 0.879 (card 8-91)"] -.-> S
```

Measured on 2026-11-30, Windows x86-64, release and dev profiles, 3D, `engine/physics/tests/collision_offline_friction.rs` (5 tests); the scene is the one of section 17 (box at box, ratio 1, 0.9 m apart so 0.1 m overlapped, 0.4 m off the line in y, restitution 1, default solver: 4 sub-steps, 1 relax pass).

- **Which bound.** The first refused speeds are 1850 m/s (friction 0) and 2450 (friction 0.5), and in both the step refused is the first (asserted), and the body the world names (`diverged_bodies`) is the struck one. Just under the edge (1800 and 2400) its spin after step 0 is 1951 and 1997 rad/s against the bound of 2000, while the linear speeds are 1473 and 2104 m/s of 10000 (21% at most; the test asserts under a quarter of it). So it is the spin bound of the struck body, as head-on in card 8-66.
- **The edge is the bound over a rate.** The spin of the struck body after step 0 is proportional to the speed (per m/s: 1.081, 1.084, 1.085, 1.085 at 200, 500, 1000, 1800 with friction 0; 0.834 to 0.846 with friction 0.5), so the edge is 2000 over the rate: 1844 and 2366 against the scanned 1850 and 2450 (the second is 3.4% lower than the scan: the spin is proportional only within about 1.5%).
- **What friction does.** Per m/s of the throw the spin rate falls with friction 0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.7, 1, 3: 1.085, 0.989, 0.896, 0.871, 0.850, 0.845, 0.843, 0.842, 0.840, and the first refused speed rises 1850, 2050, 2250, 2350, 2400, 2450, 2450, 2450, 2450. Friction removes about 22% of the spin and nothing more above about 0.4. The same removal in rad/s (about 250 at 1000 m/s) is found with restitution 0 (spin 500 to 245) and 1 (1085 to 845): the spin that friction does not remove is the larger part when the hit bounces. The torque of the friction impulses, at the points 0.45 m in front of the centres, opposes the torque of the normal impulses, whose arm is the 0.2 m between the centre of the patch and the centre of the box (a rough picture, not a computation of the solver: with those arms and friction 0.5 it would give 0.225 against 0.2 per unit of normal impulse, enough to cancel the spin, which the measured 22% does not show, so it overpredicts).
- **When friction acts.** With one sub-step and no relax pass the spin is the same bit for bit at friction 0, 0.5 and 3: the only friction solve comes before the first normal impulse, when the cone is zero (no normal impulse yet) and the points do not slide yet; which of the two matters was not separated. With one relax pass friction acts (rate 0.861 at friction 0.5); the rate is within 3% for 1, 4 or 8 sub-steps and 1 to 4 relax passes. So the more-or-less constant effect above friction 0.4 is not the number of sweeps and was not isolated further; the points still slide at the end of the step (about 450 m/s at friction 3, computed from the final velocities), so it is not a full stick either. The bounce (`restitute`) is applied per point after the last friction solve and is not followed by one; that it gives the part of the spin that friction does not remove is read from the code and from the two restitution runs, not shown.
- **Not an orientation effect, partly an order effect.** The boxes are aligned, the normal is x, so the tilt of section 17's prisms does not arise. But the scene and its mirror differ: with the box 0.4 off in y the struck body spins 1.085 per m/s and the thrown one 0.879; with it 0.4 off the other way the struck one spins 0.879 and the thrown 1.085 (the sign of the spin is mirrored, the magnitudes are exchanged); in z the first refused speed is 1850 one way and 1600 the other (friction 0.5: 2450 and 2000). That is consistent with the order of the points of a manifold (card 8-91); the order was not permuted here. The friction shift exists on both sides, so friction is not the order effect, but the absolute edge depends on it. The pin is `friction_moves_the_edge_of_a_box_hit_off_the_line...` in `collision_forms_edge.rs`, unchanged.
- **The size of the shift depends on the offset.** First refused speed with friction 0 and 0.5 (box, ratio 1): 0.1 m off 2850 and none to 4900; 0.2 m 1750 and 3650; 0.4 m 1850 and 2450; 0.6 m 1650 and 2100; 0.3 in y and 0.3 in z 1600 and 1950. The "13 to 25%" of section 17 is for the shapes at 0.4 m; for the box the edge without friction is 24% below the edge with it (1850 against 2450; friction raises it by 32%), and at 0.2 m it is 52%.
- **Not shown.** Other shapes than the box (the capsule and the prisms of section 17 were not decomposed), other ratios and restitutions in the edge itself, the rows of the scan, why the effect is flat above friction 0.4, the hosted Linux and ARM64 runs (the new file was run with and without `cross-platform-determinism` on Windows only), 2D.

## 22. Why a heavy top dropped on a stack settles worse with the stiff-contact preset (card 8-64)

```mermaid
flowchart TD
  D["heavy top (ratio 10) dropped 2 m on two light boxes"] --> I["impact at 6 m/s against a soft contact on a light box"]
  I --> R["the top rebounds: 1.6 m/s with the default, 3.6 with the preset (0.65 m high)"]
  R --> L["it lands again off the axis: the column slides or topples (preset 0 of 5, default 4 of 5)"]
  K["contact stiffness 30 / 60 / 90 / 120 Hz"] --> R2["rebound 0.2 / 1.6 / 3.0 / 3.6 m/s"]
  M["more relax passes or sub-steps"] --> R3["lower rebound, but each change breaks another pinned cell"]
```

Measured on 2026-11-30, Windows x86-64, 3D, release and dev profiles; `engine/physics/tests/stack_heavy_top_rebound.rs` (5 tests) pins the rebound; the scene is the one of section 15 (unit boxes on a floor, the top box ratio times as dense, dropped from 2 m, five offsets of 0, 0.001, 0.01, 0.05 and 0.2 m, 600 steps, settled is a drift under 1 m).

- **The finding stands with the current preset.** Three boxes, ratio 10, 2 m: default 4 of 5 settled (the offset 0.2 slides 3.9 m), preset 0 of 5 (drifts 1.2 to 3.2 m with the current preset, the 1.3 to 3.8 of the comment in `stack_mass_ratio_more.rs` is from before card 8-68; the top ends on the floor turned 90 or 180 degrees). The impact speed is the same (6.2 m/s peak either way).
- **The cause is a rebound of the heavy top.** At offset 0 the top leaves the stack after the impact at 1.6 m/s with the default (it settles within 0.1 m of its place) and at 3.6 m/s with the preset, rising 0.65 m before it comes down again; the two light boxes below are pushed up and down by 1 to 2 m/s meanwhile. With the default the column is still about 30 steps after the impact; with the preset the top keeps moving. The column then slides or topples at the second landing, which is chaotic in the offset.
- **What sets it.** One setting changed at a time from the default to the preset's value: relax 2 gives 5 of 5, 8 sub-steps 4 of 5, 120 Hz 4 of 5 (the stiffness is capped at a quarter of the sub-step rate, so 60 Hz at 4 sub-steps), damping 5 4 of 5; and from the preset back to the default's: 30 Hz gives 5 of 5, 4 sub-steps 4 of 5, one relax pass 0 of 5, damping 10 0 of 5. So the stiffness is the lever. Rebound by stiffness at 8 sub-steps, 2 relax passes, damping 5: 0.2, 1.6, 3.0, 3.6 m/s at 30, 60, 90, 120 Hz; by relax passes at 120 Hz: 4.2, 3.6, 2.6 m/s at 1, 2, 4; 16 sub-steps 2.2. The speed at which a contact may push two overlapping bodies apart is not it (0.5 to 6 m/s: same rebound for 2 and above).
- **It needs a heavy top on a light box.** A heavy box dropped on the floor alone does not rebound (0.01 m/s), on one light box it does (3.2 m/s with the preset). Two boxes of equal density rebound 0.9 m/s (default) and 0.8 (preset) at density 1 and at 10. A top 5 or 10 times as dense on one light box: default 1.8 and 0.9 m/s, preset 2.5 and 3.2; at 50 times 1.6 and 2.3; a top 2 times as dense 1.5 and 1.3. So the default has the property too, though small at ratio 10 on one box (0.9 m/s, as for equal densities) and uneven across the ratios, and the preset increases it where the top is 5 to 10 times as dense. That the heavy-on-light mass pair is the cause is inferred from these dependences.
- **The picture is mixed, not a general defect.** Settled offsets, default / preset: 3 boxes: ratio 1 and 2 5 / 5 both, ratio 5, 10 and 50 4 / 0, ratio 20 4 / 4; ratio 10 from 0 and 0.25 m 5 / 5, from 0.5 m 4 / 4, from 1 m 5 / 4, 2 and 3 m 4 / 0, 5 m 1 / 3; at ratio 10 from 2 m 2 boxes 4 / 4, 3 boxes 4 / 0, 4 boxes 4 / 1, 5 boxes 4 / 4. At ratio 10 from 2 m the one default failure is the offset 0.2. The preset is worse in the cells of three and four boxes at ratios 5, 10 and 50 from 1 to 3 m, equal in most others, better from 5 m.
- **No single change of the preset removes it for free.** Each tried by hand in `core/solver.rs` and run against the stiff-contact tests (`stack_mass_ratio`, `stack_mass_ratio_more`, `stiff_preset_shapes_joints`, `deepest_overlap`, `stability`): 90 Hz loses the 10-plank bridge test (the pin that the 44-row pyramid rings at 120 Hz also fails, which is about 120 Hz itself and says nothing); 60 Hz loses ten (the bridge, the dense top squashing a stack, a tall stack with a heavy top in 2D, a heavy box in the middle of eight, the heavy circle, sphere and hull, the clamp case, the dropped top, the ringing pin); 4 relax passes loses the whip and bin cells (3 of the stability tests), the lost offset at ratio 10 and the bridge; 16 sub-steps loses the 30 Hz tall stacks, the bridge, the dropped-top pin and the ringing pin. A change that keeps every cell was not found; one that raises the stiffness only where the load is is card 8-56, section 24.
- **The sandbox.** It builds its worlds with the default solver (no use of the preset in `app_sandbox3d` or `app_sandbox`), so pieces dropped on a pile are not affected today.
- **Not shown.** 2D (the pinned 4 against 2 of section 15 was not decomposed), other shapes, the 41-offset check, why the contact rebounds rather than damps at a damping ratio of 5 (the cause is read from the dependence on stiffness, relax passes and sub-steps, not from the solver equations), the hosted Linux and ARM64 runs, a joint or a clamp in the scene.

## 23. Why a bridge of ten planks under a heavy load stretches further with the stiff-contact preset (card 8-65)

```mermaid
flowchart TD
  B["box 100 times as dense resting on the middle plank of a hinged bridge"] --> V["the chain is pulled into a V; the joints open by the length the V needs"]
  V --> G["gap = the stretch of the chain, it grows with the sag"]
  P["preset: contacts at 120 Hz, joints still at 60 Hz"] --> W["from 7 planks: gap 0.43 against 0.20, sag 3.1 m against 2.2"]
  J["joints at 90 or 120 Hz"] --> F["gap 0.20 or 0.105: no worse than the default"]
  F --> C["but each moves a pinned whip or bin cell: left to the owner (card 8-134)"]
```

Measured on 2026-11-30, Windows x86-64, 3D, release and dev profiles; `engine/physics/tests/bridge_heavy_load_gap.rs` (6 tests) pins it; the scene is the one of section 16 (planks of 1 m between two static posts at the same height, hinged at both ends and to each other, a unit box that starts resting on the middle plank, 300 steps; the gap is the largest distance between the two anchors of any joint, the sag the lowest height of the middle plank, which starts at 5.4).

- **What the gap is.** The box (100 times as dense as planks of 0.2 kg) falls with the middle plank until the chain catches it, at about 5 m/s (5.5 with the default, 5.2 with the preset), and pulls the chain into a V: with ten planks the middle plank falls 2.2 m (default) to 3.1 m (preset) and the joints must open by the extra length of the V (a fall of 3 m over a half span of 5 m is 17% more length, about 0.8 m over eleven joints, an average of 0.08 m, while the worst joint peaks at 0.2 to 0.4 m: the stretch is concentrated). So the gap is read as the stretch of the chain, an inference from the traces; no joint comes apart; in both solvers the bridge holds (no joint comes apart) and the box ends on the floor within the 600 steps of card 8-60 (how it leaves the bridge was not examined). With the default the middle plank is thrown up at 26 m/s as the chain recoils at step 45.
- **The reversal depends on the length.** Peak gap, default / preset (100 times the density): 2 planks 0.56 / 0.24, 4 0.72 / 0.34, 6 0.58 / 0.39, 7 0.21 / 0.35, 8 0.23 / 0.40, 10 0.20 / 0.43, 12 0.22 / 0.44, 14 0.21 / 0.42. Up to six planks the preset stretches less; from seven it stretches 1.7 to 2.2 times as far, and its lowest middle-plank height falls with the length (lowest height of the middle plank, 10 planks 3.2 / 2.3 m, 14 planks 2.6 / 0.9 m). Ball joints give the same (10 planks 0.20 / 0.42). The smallest reproducing scene is 7 planks.
- **It depends on the load.** Ten planks, load 3, 10, 30, 100, 300, 1000: default 0.03, 0.07, 0.23, 0.20, 0.21, 0.22; preset 0.02, 0.05, 0.13, 0.43, 0.72, 0.58. The preset is better up to a load of 30 and worse from 100; the starting height of the box centre changes the numbers (at 6.5: 0.60 / 0.44) without removing the reversal (at 10: 0.25 / 0.58).
- **The lever is the joint stiffness, together with the contact stiffness.** The preset keeps the default joint stiffness of 60 Hz while its contacts go to 120 Hz. With the preset, joints at 30, 60, 90, 120 Hz: gap 1.1, 0.43, 0.20, 0.105 (lowest height of the middle plank 0.5, 2.3, 3.1, 3.6 m); at 120 Hz it is also better than the default for 4, 6, 10 and 14 planks and for loads of 30 and 300. The other settings of the preset, one back to the default's value: 4 sub-steps 0.35, one relax pass 0.43, contacts at 30 Hz 0.18, contact damping 10 0.43. At the default's 4 sub-steps the joint stiffness is capped at 60 Hz (a quarter of the sub-step rate), so raising it changes nothing (same bits); the preset's 8 sub-steps lift the cap to 120 Hz and the preset does not use it.
- **What it would cost.** Tried by hand in `core/solver.rs` (`joint_hertz` added to the preset) against the stiff-contact tests: 120 Hz moves two pins of `stability` (no contact of the random bins deep once calm; a whip with a heavy last link touches the pyramid on its first swing in steps 50 to 80), 90 Hz moves the second only; the bridge test and the other test files stay green. Both are chaotic scenes where a stiffer joint changes the timing; whether to take the change and re-pin them is the owner's choice (card 8-134). The preset is unchanged.
- **Does it matter for a game.** The largest gap of 0.43 m is 43% of a plank length, which would show; but the load is 500 times the mass of a plank, which a game seldom does, and the sandbox uses the default solver, so nothing today depends on it.
- **Not shown.** 2D (the bridge pinned in card 8-57 was fine), distance joints, joints with sleeping on, a clamped chain, heavy bodies in the middle of a chain, columns of capsules (all still untried from section 16), why the preset's joints at 60 Hz stretch further than the default's at 60 Hz (only the dependence on the settings is shown, not the solver equations), the hosted Linux and ARM64 runs.

## 24. A contact that follows its load: the opt-in `load_scaled_contacts` (card 8-56)

```mermaid
flowchart TD
  H["heavy top on a column of light boxes"] --> L["the contacts that carry the weight are the lower ones: mass ratio 1 between their two bodies"]
  L --> R["scaling by the mass ratio of a pair changes nothing (tried by hand: no better than unscaled)"]
  L --> Q["scaling by the load the contact carried in the last step: hertz grows with sqrt(load), capped"]
  Q --> S["4 sub-steps: the columns with a ratio of 30 and 70 settle 4 of 5 offsets; 8 sub-steps, 1 relax, 30 Hz: all 5"]
  Q --> P["a tall pile of boxes still moves at 0.2 to 0.6 m/s: not for a big pile, cause not found"]
```

Measured on 2026-11-30, Windows x86-64, 3D, release profile; `engine/physics/tests/load_scaled_contacts.rs` (7 tests) pins the first three results below (with thresholds, not exact counts), the determinism and the pyramid observation; the other figures are probe measurements that no test holds; the columns are those of section 22 (`stack_mass_ratio.rs`: a column of unit boxes, the top one `ratio` times as dense and shifted by one of five offsets, 600 steps, settled when no body is a metre from the axis).

- **What it is.** `SolverConfig::load_scaled_contacts` (3D only, off by default, so no hash and no golden moves): before each step every contact takes its stiffness from the normal impulse it carried in the last step, measured against the weight impulse of its effective mass over one sub-step (at the standard gravity, not the gravity of the world). Stiffness is the base contact hertz times the square root of that load (a load of one or less keeps the base), capped at a quarter of the sub-step rate, and twice that against a static body as before. One square root per contact per step; the root is correctly rounded by IEEE 754 so the result is the same on every platform (the D2 job has not run it: no golden covers the option).
- **Why not the mass ratio.** The card proposed scaling by the mass ratio of the two bodies. In a column the heavy top rests on a light box (a ratio near 1 to 30), but the weight is carried by every contact below it, and each of those joins two bodies of equal mass. Tried by hand with the pair ratio to the power one half and one: settled counts were no better than the unscaled default. The load, which grows down the column, is what matters.
- **Result, settled offsets out of 5, cases (boxes, ratio) = (8, 30), (5, 70), (8, 50), (5, 100), (3, 100), (8, 20).** Default 4 sub-steps: 0, 1, 0, 0, 5, 3. Option on, 4 sub-steps, 1 relax pass: 4, 4, 1, 2, 5, 5. Option on, 8 sub-steps, 1 relax pass, 30 Hz, damping ratio 10: 5 in every case. The stiff-contact preset (8 sub-steps, 2 relax passes, 120 Hz, damping ratio 5): 5 in every case. Option on, 8 sub-steps, 2 relax passes, damping ratio 5: 5 in every case. The same 8 sub-steps without the option: 0 for (8, 30), at most 1 for (5, 70).
- **Cost.** Pyramids of boxes, 300 steps, release, best of three (milliseconds per step): 12 rows: default 0.58, option at 4 sub-steps 0.55 to 0.59, 8 sub-steps with the option 0.95, preset 1.28; 24 rows: 2.14, 2.19, 3.84, 5.1; 44 rows: 7.5, 7.7, 13.2, 17.5. The option itself is within the noise of the default (0.55 to 0.59 against 0.58 ms at 12 rows); what costs is the sub-steps, and 8 sub-steps with the option is about three quarters of the preset's cost. One laptop, noisy (the idle ramp of `reviews/8-126.md`), so read the ratios only.
- **What it does not do.** A pile does not come to rest with it at 4 sub-steps: 24 rows, default 0.063 m sank and 0.002 m/s afterwards, option 0.019 m sank and 0.24 m/s (the preset 0.027 m, 0.026 m/s); 44 rows 0.17 / 0.04 m sank, 0.02 / 0.5 to 0.6 m/s (preset 0.047, 0.10). Damping ratio 5 or 3, a second relax pass, or rounding the scale to a power of two did not settle it (0.16 to 0.6 m/s at 44 rows). So the option keeps a tall pile up but leaves it moving; the cause was not found. A pinned test says so. It is for a column under a heavy top, not for a big pile.
- **Not shown.** 2D (the option is ignored there, pinned), joints, rolling or tilted contacts, a load that arrives in one step (a dropped top: the first step has no carried load, so it is as the default), sleeping, the hosted Linux and ARM64 runs, any scene of the sandbox. Nothing enables the option; the preset is unchanged.

## 25. The points of a contact solved together: the opt-in `block_contacts` (card 9-77)

Measured on 2026-12-03, Windows x86-64, 3D; `engine/physics/tests/d3_block_contacts.rs` (8 tests), the unit tests of `engine/physics/src/d3/solver/block.rs` (15) and five unit tests in `constraint.rs` pin the results below that carry a test name or a bound; the spike figures are probe measurements that no test holds.

- **What was wrong.** The default solves the points of a contact one after another (friction, then the normal, point by point). A hit that is the same at every point of a face pushes harder at the points solved first, so the bodies turn: three equal unit cubes in a row, the first sent head-on, with no friction and no bounce, turn at 0.07 rad/s at 5 m/s and 1.0 rad/s at 59 m/s when they start apart, 0.37 and 2.5 rad/s when they start in touch, and drift sideways at up to 0.8 m/s (`by_default_three_boxes_hit_head_on_in_a_row_turn`). Two boxes barely turn (0.003 rad/s at 59 m/s); the third body is what breaks the symmetry. Above the follow limit the time of impact parts the row and nothing turns. More relax passes reduce it 3 to 10 times, more sub-steps less.
- **What the option does.** `SolverConfig::block_contacts` (3D only, off by default, so no hash and no golden moves): before the passes of a step, each contact of two to four points gets the matrix `K` that couples its normal impulses and its pseudo-inverse. A face couples its points through one push and two tilts, so for three or four points `K = Phi Q Phi^T` has rank three and the pseudo-inverse comes in closed form from two 3x3 inverses; two points take the 2x2 inverse; points on one line, or two that act alike, have none and are solved point by point. In each normal pass the totals solve the contact problem (no point pulls, no point that pushes is left closing, no point left out closes): the whole set first, taken only when every point stops at it (four points on a face give a matrix of rank three, so the pseudo-inverse is only the nearest fit when the speeds are not those of a face that closes as a whole; the independent review found that the first draft took it anyway), then the smaller sets of active points from the largest down in a fixed order, then none. A bounce, when every point bounces, is solved the same way. Friction stays point by point. All contact passes run on the calling thread, whatever the execution, so the step is the same bits at any worker count (`with_the_option_a_pyramid_steps_to_the_same_bits_twice_and_with_a_pool_of_four_workers`).
- **Result.** The row of three turns nothing and moves only along the row, at 5, 20 and 59 m/s, in touch or apart, with and without bounce (spin and sideways speed below 1e-4); an elastic row that starts apart hands the whole speed to the last box; a box dropped flat rests where it fell (with the default it drifts 0.9 mm); a box dropped on an edge tips over and rests flat; a column of eight boxes stands still.
- **Cost.** `tools_physics3d_bench icount-workload --layers 20 --steps 600` (2870 bodies, release, one machine, wall time, best of runs): 32 s by default, 47 s with the option (about 1.5 times); 45 s after the fix of the independent review, when the whole set of points was taken in 66% of the block solves and a smaller set in the rest (none fell back), with the whole set refused for a point left closing in about 3%. With the option off the default takes the same time and gives the same hash; this needed `#[inline]` on four small helpers of the solver (`relative_velocity`, `push_apart`, `velocity_at`, `push`): without it the second caller made the default about 15% slower.
- **What it moves.** With the option made the default for a trial, 41 recorded tests moved (the same count after the fix of the review; three of them are the tests of this card that measure the default). Better: the default pyramid of 24 rows sinks 0.043 m instead of 0.063. Worse: a bridge of ten planks under a load of 100 opens 0.58 m at its joints instead of 0.15 to 0.3, and some columns under a heavy top settle in fewer runs; the speed-edge refusals move both ways. Every stronger contact solve tried in the spike opened the bridge further, so the bridge's joints, not the contacts, may be the weak part (Backlog card).
- **The spike before it (owner's choices of 2026-12-03, in this order).** A centre row solved before the points (an impulse at the middle of the points, shared equally): spin 0, but 37 recorded tests moved and the bridge opened 0.65 m. The centre row only for a contact that arrives faster than the bounce threshold: 21 moved, three bodies that meet at once gained 0.37% of their energy (bound 0.2%), a row of eight boxes at 450 m/s passed through itself, a dropped box drifted 1.5 mm. The block solve falling back to the points one by one when a point would pull: spin 3 to 12 times smaller but not zero (the fallback fires each time a contact lets go). The block solve clamping each point at zero instead: spin 0, but 90 tests failed (stacks ended in the floor, prisms rolled wrongly). The search over sets of active points (this option): spin 0; as the default, in the spike, it cost 1.8 times a step, and the owner chose an opt-in.
- **Not shown.** 2D (the option is ignored there), friction solved together (it stays point by point), joints, the hosted Linux run and the D2 job (no golden covers the option), any scene of the sandbox. Nothing enables the option; the preset is unchanged.

```mermaid
flowchart TD
    prepare["prepare the step: constraints made"] --> on{"block_contacts?"}
    on -- "no (default)" --> passes["passes as before: colour pairs, staged chunks"]
    on -- yes --> blocks["make_blocks: K and its pseudo-inverse per constraint"]
    blocks --> serial["every pass on the calling thread, in solve order"]
    serial --> friction["friction: point by point"]
    friction --> whole{"whole set: no point pulls and every point stops?"}
    whole -- yes --> apply["apply the totals"]
    whole -- no --> sets["sets of active points, largest first, fixed order"]
    sets -- "one fits" --> apply
    sets -- "none fits, or no block" --> points["the points one after another"]
```
