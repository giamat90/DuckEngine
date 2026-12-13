//! The game world: the ECS world, the physics world, the scene and the one `frame` call that runs
//! the nine phases of the frame plan over them, as in the sandbox. A level is a floor and a tower
//! of boxes; the cannon adds balls, up to [`MAX_SHOTS`] until the level is started again.

use crate::aim::{Aim, MUZZLE, POWER_STEP, TURN_STEP};
use crate::cannon;
use crate::controls::Requests;
use crate::guide::{self, Guide};
use crate::hud::{Glyphs, Hud, Line};
use crate::impact::{Impact, Impacts};
use crate::level::{
    BOX_DENSITY, HALF, LEVELS, Level, MAX_BOXES, Outcome, Weapon, floor_centre, floor_half,
};
use crate::pendulum;
use crate::replay::{Replay, Shot};
use app_sandbox3d::Error;
use app_sandbox3d::mesh::{BOX, SPHERE};
use app_sandbox3d::orbit::OrbitCamera;
use app_sandbox3d::sandbox::{DT, Draw, MAX_STEPS, STEP_TICKS};
use base::math::{Mat4, Quat, Vec3};
use core::fmt::Write;
use ecs::World;
use frame::{FixedStep, FramePlan, Phase};
use physics::d3::{
    Body, BodyDesc, BodyHandle, BodyKind, DEFAULT_BROADPHASE_MARGIN, DEFAULT_SPECULATIVE_MARGIN,
    DistanceJoint3, Joint3, JointDesc, STANDARD_GRAVITY, Shape3, SleepConfig, SolverConfig,
    SolverExecution, World as PhysicsWorld, WorldConfig,
};
use render::camera::PerspectiveCamera;
use render::ids::TextureId;
use render::lit::{DirectionalLight, Material};
use render::mesh_scene::{MeshInstance, MeshRef, MeshScene};
use scene::{Transform3D, TransformUpdater3D};
use sync_physics::d3::{attach_body, pull_transforms, push_forces};
use sync_render::d3::{MeshRenderer, extract_meshes};

/// Balls the cannon has in the level with the most.
pub const MAX_SHOTS: u32 = 8;
/// Instances the scene holds at most: the floor, the biggest tower and the most balls.
pub const OBJECTS: usize = 1 + MAX_BOXES + MAX_SHOTS as usize;
/// Instances the scene holds at most: those of the world and those of the aim guide.
pub const SCENE_OBJECTS: usize = OBJECTS + guide::INSTANCES + pendulum::EXTRAS;
const _: () = assert!(cannon::PIECES <= pendulum::EXTRAS);
/// Radius of a dot of the aim guide, metres, and its colour.
const DOT_RADIUS: f32 = 0.09;
const DOT_COLOUR: [f32; 4] = [1.0, 0.95, 0.4, 1.0];
const ROD_COLOUR: [f32; 4] = [0.75, 0.75, 0.8, 1.0];
/// Radius of a ball, metres, and its density (five times a box).
pub const BALL_RADIUS: f32 = 0.4;
pub const BALL_DENSITY: f32 = 5.0;
/// How fast a ball's spin dies away, per second.
pub const BALL_SPIN_DAMPING: f32 = 2.0;
/// The edge of a box, metres: how far a box must have moved to count as knocked down.
const BOX_EDGE: f32 = 2.0 * HALF;
/// Pairs and manifolds the physics world holds (a collapsing tower needs thousands).
const CONTACTS: u32 = 8192;
/// The colour of the floor.
const GROUND: [f32; 4] = [0.5, 0.58, 0.46, 1.0];
/// The colour of the post and the rod arm of the wrecking ball.
const SLATE: [f32; 4] = [0.28, 0.35, 0.5, 1.0];
/// The colour of the sky, which the frame is cleared to.
pub const SKY: [f32; 4] = [0.5, 0.68, 0.88, 1.0];
/// The colour of a box: two tones, level by level, so the levels of the tower can be told apart.
const BOX_COLOURS: [[f32; 4]; 2] = [[0.9, 0.62, 0.35, 1.0], [0.8, 0.5, 0.3, 1.0]];
const BALL_COLOUR: [f32; 4] = [0.25, 0.25, 0.3, 1.0];
/// How the camera starts a level: its yaw and pitch (the target and the distance are the level's).
const CAMERA_YAW: f32 = -1.0;
const CAMERA_PITCH: f32 = 0.4;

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

/// The orbit camera a level starts with.
fn level_camera(level: &Level) -> OrbitCamera {
    OrbitCamera::new(level.look_at, CAMERA_YAW, CAMERA_PITCH, level.distance)
}

/// The light: from above and to one side, a little ambient.
fn sun() -> DirectionalLight {
    DirectionalLight {
        direction: Vec3::new(-0.4, -1.0, -0.3),
        colour: [1.0, 0.96, 0.9],
        ambient: [0.34, 0.37, 0.42],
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
        max_joints: MAX_SHOTS,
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
    /// The number of the level being played.
    level: usize,
    outcome: Outcome,
    steps: u64,
    /// The step the last ball was fired at.
    last_shot: u64,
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
    /// Where the next shot would go, as of the last frame; empty when there is no next shot.
    guide: Guide,
    /// The post the wrecking ball hangs from, on a level that has one.
    post: Option<BodyHandle>,
    /// Whether the room of a full level has been reserved in this world.
    room_made: bool,
}

impl Game {
    /// A game for a view of `view` pixels whose meshes are drawn with `texture`.
    ///
    /// # Errors
    /// [`Error::NoView`] for a view with a zero side, or the error of whatever cannot be built.
    pub fn new(texture: TextureId, view: (u32, u32)) -> Result<Self, Error> {
        let orbit = level_camera(&LEVELS[0]);
        let scene = MeshScene::new(SCENE_OBJECTS, orbit.camera(aspect_of(view)?), sun())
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
            level: 0,
            outcome: Outcome::Playing,
            steps: 0,
            last_shot: 0,
            fired: 0,
            shots: Vec::with_capacity(MAX_SHOTS as usize),
            tracked: Vec::with_capacity(OBJECTS),
            impacts: Impacts::new(),
            starts: Vec::with_capacity(MAX_BOXES),
            down: 0,
            hud: Hud::new(view)?,
            guide: Guide::empty(),
            post: None,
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
        renderer.material = Material { colour: GROUND };
        self.world.insert(floor, renderer)?;
        for (index, at) in self.level().tower().enumerate() {
            self.add_box(index, at)?;
        }
        if self.level().weapon == Weapon::Pendulum {
            self.post = Some(self.physics.create_body(&BodyDesc::new(
                BodyKind::Static,
                pendulum::ANCHOR,
                Shape3::Sphere {
                    radius: pendulum::POST_RADIUS,
                },
            ))?);
        }
        Ok(())
    }

    /// Box number `index` of the tower, at `at`; its layer picks its tone.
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
            colour: BOX_COLOURS[(index / self.level().per_layer()) % BOX_COLOURS.len()],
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
        self.clock =
            FixedStep::new(STEP_TICKS, MAX_STEPS).map_err(|e| Error::Render(format!("{e:?}")))?;
        self.steps = 0;
        self.last_shot = 0;
        self.outcome = Outcome::Playing;
        self.fired = 0;
        self.shots.clear();
        self.tracked.clear();
        self.post = None;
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

    /// The ball of the level's weapon for the current aim: leaving the muzzle, or let go from the
    /// rod's let-go point at rest.
    fn ball_desc(&self) -> BodyDesc {
        let (at, velocity, density) = match self.level().weapon {
            Weapon::Cannon => (MUZZLE, self.aim.velocity(), BALL_DENSITY),
            Weapon::Pendulum => (
                pendulum::release_at(&self.aim),
                Vec3::ZERO,
                pendulum::BALL_DENSITY,
            ),
        };
        BodyDesc {
            linear_velocity: velocity,
            density,
            angular_damping: BALL_SPIN_DAMPING,
            ..BodyDesc::new(
                BodyKind::Dynamic,
                at,
                Shape3::Sphere {
                    radius: BALL_RADIUS,
                },
            )
        }
    }

    /// Fires one ball with the current aim; false when the shots are used up.
    fn fire(&mut self) -> Result<bool, Error> {
        if self.fired >= self.level().shots || self.outcome != Outcome::Playing {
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
        let desc = self.ball_desc();
        let handle = attach_body(&mut self.world, &mut self.physics, entity, &desc)?;
        if let Some(post) = self.post {
            self.physics.create_joint(&JointDesc::new(
                post,
                handle,
                Joint3::Distance(DistanceJoint3::new(
                    Vec3::ZERO,
                    Vec3::ZERO,
                    pendulum::rod_length(&self.aim),
                )),
            ))?;
        }
        self.tracked.push((handle, desc.linear_velocity));
        let mut renderer = MeshRenderer::new(MeshRef(SPHERE), self.texture);
        renderer.material = Material {
            colour: BALL_COLOUR,
        };
        self.world.insert(entity, renderer)?;
        self.fired += 1;
        self.last_shot = self.steps;
        self.shots.push(Shot {
            step: self.steps,
            aim: self.aim,
        });
        Ok(true)
    }

    /// The requests of the frame: a reset, the aim, a shot, then the camera.
    fn gameplay(&mut self, requests: Requests, report: &mut FrameReport) -> Result<(), Error> {
        if requests.next && self.outcome == Outcome::Won && self.level + 1 < LEVELS.len() {
            self.select_level(self.level + 1)?;
        } else if requests.reset {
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

    /// Puts the aim guide in the scene while a shot can be fired: a dot every two physics steps of
    /// flight, the last where the ball first touches. They are drawn, nothing more: no body,
    /// no entity, so the physics does not know them.
    fn add_guide(&mut self) {
        self.guide = if self.outcome == Outcome::Playing && self.shots_left() > 0 {
            self.predict()
        } else {
            Guide::empty()
        };
        let landing = self.guide.hit();
        let guide = self.guide;
        for at in guide.dots().iter().copied().chain(landing) {
            self.push_drawn(SPHERE, at, Vec3::splat(DOT_RADIUS), DOT_COLOUR);
        }
        match self.level().weapon {
            Weapon::Pendulum => self.add_gantry(),
            Weapon::Cannon => self.add_cannon(),
        }
    }

    /// The cannon: the barrel turned as the aim is, and its base.
    fn add_cannon(&mut self) {
        let barrel = Mat4::from_translation(cannon::barrel_centre(&self.aim))
            * Mat4::from_mat3(cannon::barrel_rotation(&self.aim))
            * Mat4::from_scale(cannon::BARREL_HALF);
        self.push_model(BOX, barrel, cannon::COLOUR);
        let base =
            Mat4::from_translation(cannon::base_centre()) * Mat4::from_scale(cannon::BASE_HALF);
        self.push_model(BOX, base, cannon::COLOUR);
    }

    /// Puts one drawn thing in the scene; the scene has room for all of them, one that does not fit
    /// is not drawn.
    fn push_drawn(&mut self, mesh: u32, at: Vec3, scale: Vec3, colour: [f32; 4]) {
        let model = Mat4::from_translation(at) * Mat4::from_scale(scale);
        self.push_model(mesh, model, colour);
    }

    /// Puts one drawn thing with its own model matrix in the scene.
    fn push_model(&mut self, mesh: u32, model: Mat4, colour: [f32; 4]) {
        let _ = self.scene.push(MeshInstance {
            mesh: MeshRef(mesh),
            model,
            material: Material { colour },
            texture: self.texture,
        });
    }

    /// The post of the wrecking ball, its rod (dots from the top of the post to the ball) and, until
    /// it is let go, the ball held at the let-go point.
    fn add_gantry(&mut self) {
        let top = pendulum::ANCHOR;
        let back = pendulum::POST_BEHIND;
        let post = Vec3::new(top.x, top.y / 2.0, top.z + back);
        let half = Vec3::new(pendulum::POST_HALF, top.y / 2.0, pendulum::POST_HALF);
        self.push_drawn(BOX, post, half, SLATE);
        let arm = Vec3::new(top.x, top.y, top.z + back / 2.0);
        let arm_half = Vec3::new(
            pendulum::POST_HALF / 2.0,
            pendulum::POST_HALF / 2.0,
            back / 2.0,
        );
        self.push_drawn(BOX, arm, arm_half, SLATE);
        let held = self.outcome == Outcome::Playing && self.shots_left() > 0;
        let end = match self.tracked.last() {
            Some((ball, _)) if !held => self.physics.body(*ball).map_or(top, Body::position),
            _ => pendulum::release_at(&self.aim),
        };
        if held {
            self.push_drawn(SPHERE, end, Vec3::splat(BALL_RADIUS), BALL_COLOUR);
        }
        let rod = end - top;
        let toward = rod * (1.0 / rod.length().max(f32::EPSILON));
        let along = (1..=pendulum::MAX_ROD_DOTS)
            .map(|n| f32::from(n) * pendulum::ROD_DOT_SPACING)
            .take_while(|reach| *reach < rod.length());
        for reach in along {
            self.push_drawn(
                SPHERE,
                top + toward * reach,
                Vec3::splat(DOT_RADIUS),
                ROD_COLOUR,
            );
        }
    }

    /// The path of the next shot: the flight of a cannon ball or the swing of the wrecking ball.
    fn predict(&self) -> Guide {
        match self.level().weapon {
            Weapon::Cannon => guide::predict(self.aim, self.level()),
            Weapon::Pendulum => pendulum::swing(self.aim, self.level()),
        }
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

    /// Counts the boxes down and decides whether the game is won or lost; once it is, it stays so
    /// (and the count stops) until the level is started again.
    fn judge(&mut self) {
        if self.outcome != Outcome::Playing {
            return;
        }
        self.down = self.count_down();
        let since = self.steps.saturating_sub(self.last_shot);
        self.outcome = self.level().judge(self.down, self.shots_left(), since);
    }

    /// The text of the HUD: the level, the shots left (or what to do next) and the boxes down
    /// against the target.
    fn update_hud(&mut self) {
        let level = self.level();
        let (mut top, mut middle, mut bottom) = (Line::new(), Line::new(), Line::new());
        // A line that does not fit is cut; these always fit.
        let _ = match self.outcome {
            Outcome::Playing => write!(top, "LEVEL {} {}", self.level + 1, level.name),
            Outcome::Won => write!(top, "LEVEL {} WON", self.level + 1),
            Outcome::Lost => write!(top, "LEVEL {} LOST", self.level + 1),
        };
        let _ = match self.outcome {
            Outcome::Playing => write!(middle, "SHOTS {}/{}", self.shots_left(), level.shots),
            Outcome::Won if self.level + 1 < LEVELS.len() => write!(middle, "N NEXT LEVEL"),
            Outcome::Won => write!(middle, "ALL LEVELS DONE"),
            Outcome::Lost => write!(middle, "R TRY AGAIN"),
        };
        let _ = write!(bottom, "DOWN {}/{}", self.down, level.target);
        self.hud
            .show(&[top.as_str(), middle.as_str(), bottom.as_str()]);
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
                self.judge();
                self.add_guide();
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
        self.level().shots.saturating_sub(self.fired)
    }

    /// The level being played.
    #[must_use]
    pub fn level(&self) -> &'static Level {
        &LEVELS[self.level]
    }

    /// The number of the level being played, from zero.
    #[must_use]
    pub fn level_number(&self) -> usize {
        self.level
    }

    /// Whether the game is being played, won or lost.
    #[must_use]
    pub fn outcome(&self) -> Outcome {
        self.outcome
    }

    /// Starts level `number` (from zero): its tower stands, every shot is back, the camera looks
    /// at it. Like a reset it allocates.
    ///
    /// # Errors
    /// [`Error::Render`] when there is no such level, or the error of whatever cannot be built.
    pub fn select_level(&mut self, number: usize) -> Result<(), Error> {
        let level = LEVELS
            .get(number)
            .ok_or_else(|| Error::Render(format!("there is no level {number}")))?;
        self.level = number;
        self.orbit = level_camera(level);
        self.restart()
    }

    /// Where the next shot would go, as of the last frame.
    #[must_use]
    pub fn guide(&self) -> &Guide {
        &self.guide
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
            level: u32::try_from(self.level).unwrap_or(u32::MAX),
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
