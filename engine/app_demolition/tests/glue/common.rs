//! Shared set-up: a game, a draw target that records, and scripted frames.

use app_demolition::aim::Aim;
use app_demolition::controls::Requests;
use app_demolition::game::{FrameReport, Game};
use app_sandbox3d::Error;
use app_sandbox3d::sandbox::Draw;
use render::ids::TextureId;
use render::mesh_scene::{MeshInstance, MeshScene};

pub(crate) type Failure = Box<dyn std::error::Error>;

pub(crate) const VIEW: (u32, u32) = (800, 450);
/// Nanoseconds in one physics step (a sixtieth of a second).
pub(crate) const STEP_TICKS: u64 = 16_666_667;
/// The floor and the 300 boxes of the tower.
pub(crate) const FIXED: usize = 301;

/// Remembers what the render phase was handed.
#[derive(Default)]
pub(crate) struct Recorder {
    pub(crate) draws: u32,
    pub(crate) instances: Vec<MeshInstance>,
    /// How many times the overlay was handed over, and what it held the last time.
    pub(crate) overlays: u32,
    pub(crate) overlay: Vec<MeshInstance>,
}

impl Draw for Recorder {
    fn draw(&mut self, scene: &MeshScene) -> Result<(), Error> {
        self.draws += 1;
        self.instances = scene.instances().to_vec();
        Ok(())
    }

    fn overlay(&mut self, overlay: &MeshScene) -> Result<(), Error> {
        self.overlays += 1;
        self.overlay = overlay.instances().to_vec();
        Ok(())
    }
}

impl Recorder {
    /// The world position of instance `index`.
    pub(crate) fn position(&self, index: usize) -> [f32; 3] {
        let m = self.instances[index].model.to_cols_array();
        [m[12], m[13], m[14]]
    }

    /// The highest point of the tower: the largest y of any instance but the floor.
    pub(crate) fn top(&self) -> f32 {
        (1..self.instances.len().min(FIXED))
            .map(|i| self.position(i)[1])
            .fold(f32::MIN, f32::max)
    }
}

pub(crate) fn texture() -> TextureId {
    TextureId::from_raw(0, 1)
}

pub(crate) fn game() -> Result<Game, Failure> {
    Ok(Game::new(texture(), VIEW)?)
}

/// One frame of exactly one physics step.
pub(crate) fn step(
    game: &mut Game,
    requests: Requests,
    draw: &mut Recorder,
) -> Result<FrameReport, Failure> {
    Ok(game.frame(requests, STEP_TICKS, draw)?)
}

/// `count` frames without requests.
pub(crate) fn run(game: &mut Game, count: u32, draw: &mut Recorder) -> Result<(), Failure> {
    for _ in 0..count {
        step(game, Requests::default(), draw)?;
    }
    Ok(())
}

/// Frames that only fire once, with an aim given outright.
pub(crate) fn fire(aim: Aim) -> Requests {
    Requests {
        fire: true,
        aim_to: Some(aim),
        ..Requests::default()
    }
}

/// Instances the aim guide and the cannon put in the scene of the last frame: the dots, the last
/// dot, and the barrel and base of a level that has a cannon.
pub(crate) fn guide_len(game: &Game) -> usize {
    let cannon = match game.level().weapon {
        app_demolition::level::Weapon::Cannon => app_demolition::cannon::PIECES,
        app_demolition::level::Weapon::Pendulum => 0,
    };
    game.guide().dots().len() + usize::from(game.guide().hit().is_some()) + cannon
}
