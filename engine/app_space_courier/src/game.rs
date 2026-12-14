//! The delivery game without a window (card 9-177, S7b): choose a mission and a thrust, watch the
//! transit on the map, fly the docking, read the verdict. It owns the [`Delivery`] of
//! [`crate::delivery`], the map that shows the trip, the clock of the docking steps and the
//! recorder, and it is driven one frame at a time by what the pilot asked for, so the tests play it
//! with no device.
//!
//! The stages: [`Stage::Choose`] (the keys 1 to 3 pick the mission, 4 and 5 a smaller and a bigger
//! thrust, Enter starts), [`Stage::Transit`] (the map follows the planned trip; the keys 1 to 5 set
//! the time compression and Tab looks at the next body; at the arrival the docking starts, or, for
//! a late trip, the delivery is over), [`Stage::Docking`] (the astronaut flight: one physics step
//! per step of time, with the thruster keys and H) and [`Stage::Over`] (the verdict; R goes back to
//! the choice, as it does from every stage).

use crate::controls::Requests;
use crate::delivery::{Delivery, DeliveryError, MISSIONS, Phase, Verdict};
use crate::map::Map;
use crate::recording::DeliveryReplay;
use crate::replay::{Player, Recorder, Verdict as Agreement};
use app_sandbox3d::sandbox::{MAX_STEPS, STEP_TICKS};
use frame::FixedStep;

/// The thrusts the player may choose from (m/s^2): a smaller one saves gas and takes longer.
pub const THRUSTS: [f64; 4] = [0.02, 0.05, 0.1, 0.2];
/// The number of the thrust the game starts with: the standard drive of the planner, 0.05.
pub const STANDARD_THRUST: usize = 1;
/// The time compression level the transit starts at: a day a second.
pub const TRANSIT_LEVEL: usize = 3;
/// The compression keys that lower and raise the thrust in the choice (the keys before them
/// choose the missions).
const THRUST_DOWN: usize = 3;
const THRUST_UP: usize = 4;

/// Where the game stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// The mission and the thrust are being chosen.
    Choose,
    /// The ship is on its way, shown on the map.
    Transit,
    /// The astronaut flies to the dock.
    Docking,
    /// There is a verdict.
    Over,
}

/// Why a frame of the game failed.
#[derive(Debug)]
pub enum GameError {
    /// The delivery could not be made or stepped.
    Delivery(DeliveryError),
    /// A recording names a mission or a thrust that does not exist.
    NoChoice,
    /// The step clock could not be made.
    Clock,
}

impl core::fmt::Display for GameError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Delivery(DeliveryError::Plan(error)) => {
                write!(f, "the trip cannot be planned: {error:?}")
            }
            Self::Delivery(error) => write!(f, "the delivery failed: {error:?}"),
            Self::NoChoice => f.write_str("a mission or a thrust that does not exist"),
            Self::Clock => f.write_str("the step clock cannot be made"),
        }
    }
}

impl From<DeliveryError> for GameError {
    fn from(error: DeliveryError) -> Self {
        Self::Delivery(error)
    }
}

/// The game.
pub struct Game {
    mission: usize,
    thrust: usize,
    /// The delivery of the choice (a preview while choosing), or of the run; `None` when the
    /// planner refuses the choice.
    delivery: Option<Delivery>,
    stage: Stage,
    map: Map,
    clock: FixedStep,
    recorder: Recorder,
    player: Option<Player>,
    /// The recording of the run the pilot left with R, so that a file can still be written.
    last: Option<DeliveryReplay>,
}

impl Game {
    /// The game at its choice: the first mission, the standard thrust.
    ///
    /// # Errors
    /// [`GameError::Clock`] when the step clock cannot be made.
    pub fn new() -> Result<Self, GameError> {
        let mut game = Self {
            mission: 0,
            thrust: STANDARD_THRUST,
            delivery: None,
            stage: Stage::Choose,
            map: Map::new(),
            clock: FixedStep::new(STEP_TICKS, MAX_STEPS).map_err(|_| GameError::Clock)?,
            recorder: Recorder::new(),
            player: None,
            last: None,
        };
        game.preview();
        Ok(game)
    }

    /// A game at the start of the docking of `recording`, to be played back with
    /// [`Self::replay_frame`]: the transit is jumped, and a trip that was late is over at once.
    ///
    /// # Errors
    /// [`GameError::NoChoice`] for a mission or a thrust that does not exist,
    /// [`GameError::Delivery`] when the trip cannot be planned, [`GameError::Clock`].
    pub fn replaying(recording: &DeliveryReplay) -> Result<Self, GameError> {
        let mut game = Self::new()?;
        let thrust = THRUSTS.get(recording.thrust).ok_or(GameError::NoChoice)?;
        let delivery = Delivery::new(recording.mission, *thrust)?;
        game.mission = recording.mission;
        game.thrust = recording.thrust;
        game.map = Map::on_route(delivery.plan(), delivery.mission().to, TRANSIT_LEVEL);
        game.delivery = Some(delivery);
        game.arrive()?;
        game.player = Some(Player::new(recording.replay.clone()));
        Ok(game)
    }

    /// Where the game stands.
    #[must_use]
    pub fn stage(&self) -> Stage {
        self.stage
    }

    /// The number of the mission chosen.
    #[must_use]
    pub fn mission(&self) -> usize {
        self.mission
    }

    /// The number of the thrust chosen.
    #[must_use]
    pub fn thrust(&self) -> usize {
        self.thrust
    }

    /// The thrust chosen, m/s^2.
    #[must_use]
    pub fn acceleration(&self) -> f64 {
        THRUSTS[self.thrust]
    }

    /// The delivery of the choice or of the run; `None` while the choice is a trip the planner
    /// refuses.
    #[must_use]
    pub fn delivery(&self) -> Option<&Delivery> {
        self.delivery.as_ref()
    }

    /// The map of the trip.
    #[must_use]
    pub fn map(&self) -> &Map {
        &self.map
    }

    /// How the delivery ended, once it did.
    #[must_use]
    pub fn verdict(&self) -> Option<Verdict> {
        self.delivery.as_ref().and_then(Delivery::verdict)
    }

    /// Physics steps of the docking run so far.
    #[must_use]
    pub fn docking_steps(&self) -> u32 {
        self.delivery.as_ref().map_or(0, Delivery::docking_steps)
    }

    /// Hash of the docking flight (zero before it starts).
    #[must_use]
    pub fn state_hash(&self) -> u64 {
        self.delivery.as_ref().map_or(0, Delivery::state_hash)
    }

    /// Plans the trip of the choice and puts the map on it.
    fn preview(&mut self) {
        self.delivery = Delivery::new(self.mission, self.acceleration()).ok();
        self.map = self.delivery.as_ref().map_or_else(Map::new, |delivery| {
            Map::on_route(delivery.plan(), delivery.mission().to, TRANSIT_LEVEL)
        });
    }

    /// Back to the choice, with the mission and the thrust of the run just played.
    fn back_to_choice(&mut self) {
        self.last = self.recording().or_else(|| self.last.take());
        self.stage = Stage::Choose;
        self.player = None;
        self.recorder.reset();
        self.preview();
    }

    /// The pilot's frame: `requests` and `frame_ticks` nanoseconds of real time. Returns the
    /// physics steps run. R goes back to the choice from every stage. While a recording is played
    /// ([`Self::replaying`]) the recording decides and the pilot's requests are ignored.
    ///
    /// # Errors
    /// [`GameError::Delivery`] when the physics refuses a step.
    pub fn frame(&mut self, requests: Requests, frame_ticks: u64) -> Result<u32, GameError> {
        if self.player.is_some() {
            return self.replay_frame();
        }
        if requests.reset {
            self.back_to_choice();
            return Ok(0);
        }
        match self.stage {
            Stage::Choose => {
                self.choose(&requests);
                Ok(0)
            }
            Stage::Transit => self.transit(&requests, frame_ticks).map(|()| 0),
            Stage::Docking => self.dock(requests, frame_ticks),
            Stage::Over => Ok(0),
        }
    }

    /// The choice: keys 1 to 3 the mission, 4 and 5 the thrust, Enter the start (only for a trip
    /// the planner accepts).
    fn choose(&mut self, requests: &Requests) {
        if let Some(level) = requests.map.compression {
            self.pick(level);
        }
        if requests.confirm && self.delivery.is_some() {
            self.stage = Stage::Transit;
        }
    }

    /// Takes the choice of the compression key `level`, and plans the trip it makes.
    fn pick(&mut self, level: usize) {
        match level {
            THRUST_DOWN => self.thrust = self.thrust.saturating_sub(1),
            THRUST_UP => self.thrust = (self.thrust + 1).min(THRUSTS.len() - 1),
            n if n < MISSIONS.len() => self.mission = n,
            _ => return,
        }
        self.preview();
    }

    /// The transit: the map's clock runs; at the arrival the docking starts.
    fn transit(&mut self, requests: &Requests, frame_ticks: u64) -> Result<(), GameError> {
        self.map.apply(requests);
        self.map.advance(frame_ticks);
        let arrived = self
            .delivery
            .as_ref()
            .is_some_and(|delivery| self.map.clock().seconds() >= delivery.plan().arrive);
        if arrived {
            self.arrive()?;
        }
        Ok(())
    }

    /// The end of the transit: the docking starts, or the delivery is lost as late.
    fn arrive(&mut self) -> Result<(), GameError> {
        let Some(delivery) = self.delivery.as_mut() else {
            return Ok(());
        };
        delivery.travel()?;
        self.stage = if delivery.phase() == Phase::Docking {
            Stage::Docking
        } else {
            Stage::Over
        };
        Ok(())
    }

    /// The docking's frame: the hold, then the physics steps the time amounts to, with the keys
    /// held.
    fn dock(&mut self, requests: Requests, frame_ticks: u64) -> Result<u32, GameError> {
        let Some(delivery) = self.delivery.as_mut() else {
            return Ok(0);
        };
        if requests.toggle_hold {
            self.recorder.hold(delivery.docking_steps());
            let on = delivery.eva().is_some_and(|eva| !eva.hold());
            delivery.set_hold(on);
        }
        let due = self.clock.advance(frame_ticks).count;
        let mut run = 0;
        while run < due && delivery.phase() == Phase::Docking {
            self.recorder.step(delivery.docking_steps(), requests.keys);
            delivery.dock_step(requests.keys)?;
            run += 1;
        }
        self.settle();
        Ok(run)
    }

    /// Moves to [`Stage::Over`] when the delivery has its verdict.
    fn settle(&mut self) {
        if self
            .delivery
            .as_ref()
            .is_some_and(|delivery| delivery.phase() == Phase::Over)
        {
            self.stage = Stage::Over;
        }
    }

    /// The delivery as a recording: the choices and the docking since the arrival. Before the
    /// docking of a run it is the last run's (left with R), if there was one; `None` when there
    /// is none, and when the flight is too long to record.
    #[must_use]
    pub fn recording(&self) -> Option<DeliveryReplay> {
        if !matches!(self.stage, Stage::Docking | Stage::Over) {
            return self.last.clone();
        }
        let delivery = self.delivery.as_ref()?;
        Some(DeliveryReplay {
            mission: self.mission,
            thrust: self.thrust,
            replay: self
                .recorder
                .replay(delivery.docking_steps(), delivery.state_hash())?,
        })
    }

    /// The frame of a recording: the events due, then one step. Returns the steps run.
    ///
    /// # Errors
    /// [`GameError::Delivery`] when the physics refuses a step.
    pub fn replay_frame(&mut self) -> Result<u32, GameError> {
        if self.stage != Stage::Docking {
            return Ok(0);
        }
        let (Some(player), Some(delivery)) = (self.player.as_mut(), self.delivery.as_mut()) else {
            return Ok(0);
        };
        let next = player.advance(delivery.docking_steps());
        for _ in 0..next.toggles {
            self.recorder.hold(delivery.docking_steps());
            let on = delivery.eva().is_some_and(|eva| !eva.hold());
            delivery.set_hold(on);
        }
        let Some(keys) = next.keys else {
            return Ok(0);
        };
        self.recorder.step(delivery.docking_steps(), keys);
        delivery.dock_step(keys)?;
        self.settle();
        Ok(1)
    }

    /// Whether a recording is being played and has nothing left to do (a delivery that ended
    /// before the recording did is finished too: the verdict then disagrees).
    #[must_use]
    pub fn replay_finished(&self) -> bool {
        self.player.as_ref().is_some_and(|player| {
            player.finished(self.docking_steps()) || self.stage == Stage::Over
        })
    }

    /// What the playback found: the steps and the hash of the recording against the run's.
    #[must_use]
    pub fn replay_verdict(&self) -> Option<Agreement> {
        self.player
            .as_ref()
            .map(|player| player.verdict(self.docking_steps(), self.state_hash()))
    }
}
