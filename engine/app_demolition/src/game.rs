//! The game world: the ECS world, the physics world, the scene and the one `frame` call that runs
//! the nine phases of the frame plan over them, as in the sandbox. A level is a floor and a tower
//! of boxes; the cannon adds balls, up to [`MAX_SHOTS`] until the level is started again.

use crate::aim::{Aim, MUZZLE, POWER_STEP, TURN_STEP};
use crate::controls::Requests;
use crate::hud::{Glyphs, Hud, Line};
use crate::impact::{Impact, Impacts};
use crate::level::{BOX_DENSITY, DEEP, HALF, TOWER_BOXES, WIDE, floor_centre, floor_half, tower};
use crate::replay::{LEVEL_TOWER, Replay, Shot};
use app_sandbox3d::Error;
use app_sandbox3d::mesh::{BOX, SPHERE};
use app_sandbox3d::orbit::OrbitCamera;
use app_sandbox3d::sandbox::{DT, Draw, MAX_STEPS, STEP_TICKS};
use base::math::{Quat, Vec3};
use core::fmt::Write;
use ecs::World;
use frame::{FixedStep, FramePlan, Phase};
use physics::d3::{
    BodyDesc, BodyHandle, BodyKind, DEFAULT_BROADPHASE_MARGIN, DEFAULT_SPECULATIVE_MARGIN,
    STANDARD_GRAVITY, Shape3, SleepConfig, SolverConfig, SolverExecution, World as PhysicsWorld,
    WorldConfig,
};
use render::camera::PerspectiveCamera;
use render::ids::TextureId;
use render::lit::{DirectionalLight, Material};
use render::mesh_scene::{MeshRef, MeshScene};
use scene::{Transform3D, TransformUpdater3D};
use sync_physics::d3::{attach_body, pull_transforms, push_forces};
use sync_render::d3::{MeshRenderer, extract_meshes};

/// Balls the cannon has in one level.
pub const MAX_SHOTS: u32 = 8;
/// Instances the scene holds at most: the floor, the tower and every ball.
pub const OBJECTS: usize = 1 + TOWER_BOXES + MAX_SHOTS as usize;
/// Radius of a ball, metres, and its density (five times a box).
pub const BALL_RADIUS: f32 = 0.4;
pub const BALL_DENSITY: f32 = 5.0;
/// How fast a ball's spin dies away, per second.
pub const BALL_SPIN_DAMPING: f32 = 2.0;
/// The edge of a box, metres: how far a box must have moved to count as knocked down.
const BOX_EDGE: f32 = 2.0 * HALF;
/// Boxes in one level of the tower.
const BOXES_PER_LEVEL: usize = WIDE as usize * DEEP as usize;
/// Pairs and manifolds the physics world holds (a collapsing tower needs thousands).
const CONTACTS: u32 = 8192;
const SLATE: [f32; 4] = [0.28, 0.35, 0.5, 1.0];
/// The colour of a box: two tones, level by level, so the levels of the tower can be told apart.
const BOX_COLOURS: [[f32; 4]; 2] = [[0.9, 0.62, 0.35, 1.0], [0.8, 0.5, 0.3, 1.0]];
const BALL_COLOUR: [f32; 4] = [0.25, 0.25, 0.3, 1.0];
/// Where the camera starts: the target, yaw, pitch and distance.
const CAMERA_TARGET: Vec3 = Vec3::new(-1.0, 2.0, 0.0);
const CAMERA_YAW: f32 = -1.0;
const CAMERA_PITCH: f32 = 0.4;
const CAMERA_DISTANCE: f32 = 16.0;

/// What one frame did.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct FrameReport {
    /// Physics steps run.
    pub steps: u32,
    /// Balls fired.
    pub fired: u32,
    /// Mesh instances extracted for the frame.
    pub extracted: u32,
}

/// The light: from above and to one side, a little ambient.
fn sun() -> DirectionalLight {
    DirectionalLight {
        direction: Vec3::new(-0.4, -1.0, -0.3),
        colour: [1.0, 0.96, 0.9],
        ambient: [0.22, 0.24, 0.28],
    }
}

/// The aspect of a view.
fn aspect_of(view: (u32, u32)) -> Result<f32, Error> {
    if view.0 == 0 || view.1 == 0 {
        return Err(Error::NoView);
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "window sizes are far below 2^24, so the f32 ratio is exact enough for a lens"
    )]
    Ok(view.0 as f32 / view.1 as f32)
}

/// How hard the body `handle` was hit in the last step: the change of its velocity from `last`,
/// which becomes its velocity now. `None` for a body the world does not have.
fn impact_of(physics: &PhysicsWorld, handle: BodyHandle, last: &mut Vec3) -> Option<Impact> {
    let body = physics.body(handle).ok()?;
    let velocity = body.linear_velocity();
    let impact = Impact {
        at: body.position(),
        jolt: (velocity - *last).length(),
    };
    *last = velocity;
    Some(impact)
}

/// An empty physics world: gravity down, room for the floor, the tower and the balls.
fn build_physics() -> Result<PhysicsWorld, Error> {
    let bodies = u32::try_from(OBJECTS).unwrap_or(u32::MAX);
    Ok(PhysicsWorld::new(WorldConfig {
        max_bodies: bodies,
        gravity: STANDARD_GRAVITY,
        max_pairs: CONTACTS,
        broadphase_margin: DEFAULT_BROADPHASE_MARGIN,
        max_manifolds: CONTACTS,
        max_joints: 0,
        speculative_margin: DEFAULT_SPECULATIVE_MARGIN,
        solver: SolverConfig::DEFAULT,
        sleep: SleepConfig::DEFAULT,
    })?)
}

/// The game.
pub struct Game {
    texture: TextureId,
    view: (u32, u32),
    world: World,
    physics: PhysicsWorld,
    execution: SolverExecution,
    clock: FixedStep,
    updater: TransformUpdater3D,
    scene: MeshScene,
    orbit: OrbitCamera,
    aim: Aim,
    steps: u64,
    fired: u32,
    /// The shots of this level so far, for the replay.
    shots: Vec<Shot>,
    /// Every moving body and the velocity it had after the last step, to find what was hit.
    tracked: Vec<(BodyHandle, Vec3)>,
    /// What was hit in the last frame, loudest first kept.
    impacts: Impacts,
    /// Where each box of the tower started, in the order of the first entries of `tracked`.
    starts: Vec<Vec3>,
    /// Boxes of the tower knocked down, as of the last frame.
    down: u32,
    /// The text over the picture.
    hud: Hud,
    /// Whether the room of a full level has been reserved in this world.
    room_made: bool,
}

impl Game {
    /// A game for a view of `view` pixels whose meshes are drawn with `texture`.
    ///
    /// # Errors
    /// [`Error::NoView`] for a view with a zero side, or the error of whatever cannot be built.
    pub fn new(texture: TextureId, view: (u32, u32)) -> Result<Self, Error> {
        let orbit = OrbitCamera::new(CAMERA_TARGET, CAMERA_YAW, CAMERA_PITCH, CAMERA_DISTANCE);
        let scene = MeshScene::new(OBJECTS, orbit.camera(aspect_of(view)?), sun())
            .map_err(|e| Error::Render(format!("{e:?}")))?;
        let mut game = Self {
            texture,
            view,
            world: World::new(),
            physics: build_physics()?,
            execution: SolverExecution::SERIAL,
            clock: FixedStep::new(STEP_TICKS, MAX_STEPS)
                .map_err(|e| Error::Render(format!("{e:?}")))?,
            updater: TransformUpdater3D::new(),
            scene,
            orbit,
            aim: Aim::default(),
            steps: 0,
            fired: 0,
            shots: Vec::with_capacity(MAX_SHOTS as usize),
            tracked: Vec::with_capacity(OBJECTS),
            impacts: Impacts::new(),
            starts: Vec::with_capacity(TOWER_BOXES),
            down: 0,
            hud: Hud::new(view)?,
            room_made: false,
        };
        game.populate()?;
        Ok(game)
    }

    /// The level: the floor, a static body and an entity to draw, and the tower of boxes.
    fn populate(&mut self) -> Result<(), Error> {
        self.physics.create_body(&BodyDesc::new(
            BodyKind::Static,
            floor_centre(),
            Shape3::Box {
                half_extents: floor_half(),
            },
        ))?;
        let floor = self.world.spawn()?;
        self.world.insert(
            floor,
            Transform3D {
                position: floor_centre(),
                rotation: Quat::IDENTITY,
                scale: floor_half(),
            },
        )?;
        let mut renderer = MeshRenderer::new(MeshRef(BOX), self.texture);
        renderer.material = Material { colour: SLATE };
        self.world.insert(floor, renderer)?;
        for (index, at) in tower().enumerate() {
            self.add_box(index, at)?;
        }
        Ok(())
    }

    /// Box number `index` of the tower, at `at`; its level (a layer of [`WIDE`] by [`DEEP`] boxes)
    /// picks its tone.
    fn add_box(&mut self, index: usize, at: Vec3) -> Result<(), Error> {
        let half = Vec3::splat(HALF);
        let entity = self.world.spawn()?;
        self.world.insert(
            entity,
            Transform3D {
                scale: half,
                ..Transform3D::IDENTITY
            },
        )?;
        let desc = BodyDesc {
            density: BOX_DENSITY,
            ..BodyDesc::new(BodyKind::Dynamic, at, Shape3::Box { half_extents: half })
        };
        let handle = attach_body(&mut self.world, &mut self.physics, entity, &desc)?;
        self.tracked.push((handle, desc.linear_velocity));
        self.starts.push(at);
        let mut renderer = MeshRenderer::new(MeshRef(BOX), self.texture);
        renderer.material = Material {
            colour: BOX_COLOURS[(index / BOXES_PER_LEVEL) % BOX_COLOURS.len()],
        };
        self.world.insert(entity, renderer)?;
        Ok(())
    }

    /// Starts the level again: a new world with the tower standing and every shot back. The aim
    /// and the camera stay as the player left them. It allocates (it builds the worlds anew), as
    /// the first frames of a level do; a reset is not a warm frame.
    fn restart(&mut self) -> Result<(), Error> {
        self.world = World::new();
        self.physics = build_physics()?;
        self.physics.set_execution(self.execution.clone());
        self.steps = 0;
        self.fired = 0;
        self.shots.clear();
        self.tracked.clear();
        self.starts.clear();
        self.down = 0;
        self.impacts.clear();
        self.room_made = false;
        self.populate()
    }

    /// Reserves the room of every ball once per level, after the first update: that update inserts
    /// the world transform of every entity, so by now every table a ball lives in exists and a
    /// reserve covers it. From then on a frame that fires makes no allocator call.
    fn make_room(&mut self) -> Result<(), Error> {
        if self.room_made {
            return Ok(());
        }
        self.world.reserve(MAX_SHOTS as usize)?;
        self.updater.reserve_roots(OBJECTS)?;
        self.room_made = true;
        Ok(())
    }

    /// Fires one ball with the current aim; false when the shots are used up.
    fn fire(&mut self) -> Result<bool, Error> {
        if self.fired >= MAX_SHOTS {
            return Ok(false);
        }
        let entity = self.world.spawn()?;
        self.world.insert(
            entity,
            Transform3D {
                scale: Vec3::splat(BALL_RADIUS),
                ..Transform3D::IDENTITY
            },
        )?;
        let desc = BodyDesc {
            linear_velocity: self.aim.velocity(),
            density: BALL_DENSITY,
            angular_damping: BALL_SPIN_DAMPING,
            ..BodyDesc::new(
                BodyKind::Dynamic,
                MUZZLE,
                Shape3::Sphere {
                    radius: BALL_RADIUS,
                },
            )
        };
        let handle = attach_body(&mut self.world, &mut self.physics, entity, &desc)?;
        self.tracked.push((handle, desc.linear_velocity));
        let mut renderer = MeshRenderer::new(MeshRef(SPHERE), self.texture);
        renderer.material = Material {
            colour: BALL_COLOUR,
        };
        self.world.insert(entity, renderer)?;
        self.fired += 1;
        self.shots.push(Shot {
            step: self.steps,
            aim: self.aim,
        });
        Ok(true)
    }

    /// The requests of the frame: a reset, the aim, a shot, then the camera.
    fn gameplay(&mut self, requests: Requests, report: &mut FrameReport) -> Result<(), Error> {
        if requests.reset {
            self.restart()?;
        }
        if let Some(aim) = requests.aim_to {
            self.aim = aim;
        } else {
            self.aim.adjust(
                requests.turn * TURN_STEP,
                requests.lift * TURN_STEP,
                requests.power * POWER_STEP,
            );
        }
        if requests.fire {
            report.fired += u32::from(self.fire()?);
        }
        self.orbit.drag(requests.orbit.x, requests.orbit.y);
        self.orbit.zoom(requests.zoom);
        self.scene
            .set_camera(self.orbit.camera(aspect_of(self.view)?));
        Ok(())
    }

    /// The overlay, then the scene.
    fn render(&mut self, draw: &mut dyn Draw) -> Result<(), Error> {
        self.update_hud();
        if self.hud.is_ready() {
            draw.overlay(self.hud.scene())?;
        }
        draw.draw(&self.scene)
    }

    /// Counts the boxes of the tower that have been knocked down: moved from where they started by
    /// at least their own size. It only reads the physics world.
    fn count_down(&self) -> u32 {
        let moved = self
            .tracked
            .iter()
            .zip(&self.starts)
            .filter(|((handle, _), start)| {
                self.physics
                    .body(*handle)
                    .is_ok_and(|body| (body.position() - **start).length() >= BOX_EDGE)
            })
            .count();
        u32::try_from(moved).unwrap_or(u32::MAX)
    }

    /// The text of the HUD: the shots left and the boxes down.
    fn update_hud(&mut self) {
        self.down = self.count_down();
        let (mut shots, mut boxes) = (Line::new(), Line::new());
        // A line that does not fit is cut; these always fit.
        let _ = write!(shots, "SHOTS {}/{MAX_SHOTS}", self.shots_left());
        let _ = write!(boxes, "DOWN {}/{TOWER_BOXES}", self.down);
        self.hud.show(&[shots.as_str(), boxes.as_str()]);
    }

    /// Notes how hard each moving body was hit in the last step: the change of its velocity.
    /// It only reads the physics world, so listening changes nothing in the simulation.
    fn find_impacts(&mut self) {
        let physics = &self.physics;
        let found = self
            .tracked
            .iter_mut()
            .filter_map(|(handle, last)| impact_of(physics, *handle, last));
        for impact in found {
            self.impacts.offer(impact);
        }
    }

    /// Runs one phase of the frame plan.
    fn run_phase(
        &mut self,
        phase: Phase,
        requests: Requests,
        draw: &mut dyn Draw,
        report: &mut FrameReport,
    ) -> Result<(), Error> {
        match phase {
            Phase::Input | Phase::SyncAudio => {}
            Phase::Gameplay => self.gameplay(requests, report)?,
            Phase::SyncPhysicsIn => {
                push_forces(&mut self.world, &mut self.physics)?;
            }
            Phase::PhysicsStep => {
                self.physics.step(DT)?;
                self.steps += 1;
            }
            Phase::SyncPhysicsOut => {
                pull_transforms(&mut self.world, &self.physics)?;
                self.find_impacts();
            }
            Phase::SceneUpdate => {
                self.updater.update(&mut self.world)?;
                self.make_room()?;
            }
            Phase::SyncRender => {
                report.extracted = extract_meshes(&mut self.world, &mut self.scene)?.extracted;
            }
            Phase::Render => self.render(draw)?,
        }
        Ok(())
    }

    /// Runs one frame: the physics steps `frame_ticks` nanoseconds amount to, in the nine phases
    /// of the frame plan, and the render phase draws through `draw`.
    ///
    /// # Errors
    /// The error of the first phase that fails.
    pub fn frame(
        &mut self,
        requests: Requests,
        frame_ticks: u64,
        draw: &mut dyn Draw,
    ) -> Result<FrameReport, Error> {
        self.impacts.clear();
        let steps = self.clock.advance(frame_ticks).count;
        let mut report = FrameReport {
            steps,
            ..FrameReport::default()
        };
        for phase in FramePlan::new(steps) {
            self.run_phase(phase, requests, draw, &mut report)?;
        }
        Ok(report)
    }

    /// Follows a window resize: the lens gets the new aspect.
    ///
    /// # Errors
    /// [`Error::NoView`] for a zero side; nothing changes then.
    pub fn resize(&mut self, view: (u32, u32)) -> Result<(), Error> {
        let aspect = aspect_of(view)?;
        self.scene.set_camera(self.orbit.camera(aspect));
        self.hud.resize(view)?;
        self.view = view;
        Ok(())
    }

    /// Balls left to fire in this level.
    #[must_use]
    pub fn shots_left(&self) -> u32 {
        MAX_SHOTS - self.fired
    }

    /// Where the cannon points.
    #[must_use]
    pub fn aim(&self) -> Aim {
        self.aim
    }

    /// Physics steps run since the start or the last reset.
    #[must_use]
    pub fn steps(&self) -> u64 {
        self.steps
    }

    /// The game since its start or last reset as a replay: the shots, the steps run and the hash
    /// of the physics state now.
    #[must_use]
    pub fn replay(&self) -> Replay {
        Replay {
            level: LEVEL_TOWER,
            steps: self.steps,
            shots: self.shots.clone(),
            hash: self.state_hash(),
        }
    }

    /// A hash of the state of the world after the last frame: the physics state.
    #[must_use]
    pub fn state_hash(&self) -> u64 {
        self.physics.state_hash()
    }

    /// How the physics solver runs; it changes the speed, never a bit of the result.
    pub fn set_execution(&mut self, execution: SolverExecution) {
        self.physics.set_execution(execution.clone());
        self.execution = execution;
    }

    /// The camera the last frame was drawn with: where the sound of an impact is heard from.
    #[must_use]
    pub fn camera(&self) -> PerspectiveCamera {
        *self.scene.camera()
    }

    /// Tells the game where the glyph meshes and the white texture are on the renderer; the HUD
    /// shows nothing before that.
    pub fn set_glyphs(&mut self, glyphs: Glyphs) {
        self.hud.set_glyphs(glyphs);
    }

    /// The HUD.
    #[must_use]
    pub fn hud(&self) -> &Hud {
        &self.hud
    }

    /// Boxes of the tower knocked down (moved by at least their own size from where they
    /// started), as of the last frame.
    #[must_use]
    pub fn down(&self) -> u32 {
        self.down
    }

    /// What was hit in the last frame: at most [`crate::impact::PER_FRAME`], the loudest.
    #[must_use]
    pub fn impacts(&self) -> &[Impact] {
        self.impacts.as_slice()
    }

    /// The orbit camera.
    #[must_use]
    pub fn orbit(&self) -> &OrbitCamera {
        &self.orbit
    }

    /// The scene of the last frame.
    #[must_use]
    pub fn scene(&self) -> &MeshScene {
        &self.scene
    }
}
