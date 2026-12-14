//! A session: the flight, its view and its renderer, driven one frame at a time.

use crate::bodies::Body;
use crate::controls::{Controls, Requests};
use crate::demo;
use crate::eva::{Eva, Start};
use crate::font;
use crate::game::{Game, GameError};
use crate::hud::{Glyphs, INSTANCES};
use crate::imagery;
use crate::map::Map;
use crate::recording::{DeliveryReplay, Recording};
use crate::replay::{Player, Recorder, Replay, Verdict};
use crate::thrusters::Keys;
use crate::view::{SCENE_OBJECTS, SPACE, View};
use app_sandbox3d::Error;
use app_sandbox3d::renderer::{Renderer, Target};
use app_sandbox3d::sandbox::{Draw, MAX_STEPS, STEP_TICKS};
use assets::dshd::Program;
use base::math::{Quat, Vec3};
use frame::FixedStep;
use platform::window::Event;
use render::device::IRenderDevice;
use render::ids::{SurfaceId, TextureId};
use std::path::Path;

/// Gas in the tank at the start (kg): the 19 m of the demo cost about 6, the rest is for turning.
pub const START_GAS: f32 = 12.0;

/// The start of the flight: at the origin, at rest, with a full tank.
fn start() -> Start {
    Start {
        position: Vec3::ZERO,
        rotation: Quat::IDENTITY,
        spin: Vec3::ZERO,
        gas: START_GAS,
    }
}

/// Where the keys of the flight come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// From the keyboard.
    Player,
    /// From the scripted demo flight, by physics step.
    Demo,
    /// From the keyboard, in the delivery game: the choice of a mission, the transit, the docking
    /// and the verdict (card 9-177).
    Delivery,
}

/// A failed frame of the game as the error of the session.
fn game_error(error: &GameError) -> Error {
    Error::Render(error.to_string())
}

/// What the session shows and runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// The astronaut flight: the physics runs.
    Flight,
    /// The map of the solar system: the game clock runs, the flight waits.
    Map,
}

/// Gives back the textures of `maps` and passes `error` on.
fn give_back(device: &mut dyn IRenderDevice, maps: Vec<(Body, TextureId)>, error: Error) -> Error {
    for (_, texture) in maps {
        device.destroy_texture(texture);
    }
    error
}

/// The test map of each body that has one, on `device`; when one fails the ones made before it
/// are given back.
fn body_maps(device: &mut dyn IRenderDevice) -> Result<Vec<(Body, TextureId)>, Error> {
    let mut maps = Vec::new();
    for body in Body::ALL.into_iter().filter(|b| imagery::has_map(*b)) {
        let map = imagery::graticule(body.colour()).for_sphere();
        let texture = match imagery::upload(device, &map) {
            Ok(texture) => texture,
            Err(e) => return Err(give_back(device, maps, e)),
        };
        maps.push((body, texture));
    }
    Ok(maps)
}

/// What loading the map files did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MapReport {
    /// The bodies whose map is now the one from a file.
    pub loaded: Vec<Body>,
    /// The bodies whose file was there and could not be used, with the reason; their test picture
    /// stays.
    pub problems: Vec<(Body, String)>,
}

/// One running flight with its renderer.
pub struct Session {
    eva: Eva,
    view: View,
    renderer: Renderer,
    controls: Controls,
    source: Source,
    recorder: Recorder,
    player: Option<Player>,
    mode: Mode,
    map: Map,
    /// The delivery game, when the source is [`Source::Delivery`]; the flight above is then not
    /// used.
    game: Option<Game>,
    clock: FixedStep,
    steps: u32,
    frames: u32,
}

impl Session {
    /// A session on `device` for a surface of `size` pixels.
    ///
    /// # Errors
    /// The error of whatever cannot be built.
    pub fn new(
        device: &mut dyn IRenderDevice,
        program: &Program<'_>,
        (surface, size): (SurfaceId, (u32, u32)),
        source: Source,
    ) -> Result<Self, Error> {
        let mut renderer =
            Renderer::with_capacity(device, program, (surface, size), None, SCENE_OBJECTS)?;
        let first_mesh = renderer.enable_overlay(device, program, &font::meshes(), INSTANCES)?;
        renderer.set_clear_colour(SPACE);
        // The things of the scene are plain colours: they are drawn with the white texel of the
        // overlay, not with the checker the sandbox puts on everything.
        let plain = renderer
            .overlay_texture()
            .unwrap_or_else(|| renderer.texture());
        let mut view = View::new(plain, size)?;
        view.set_maps(&body_maps(device)?);
        if let Some(texture) = renderer.overlay_texture() {
            view.set_glyphs(Glyphs {
                first_mesh,
                texture,
            });
        }
        Ok(Self {
            eva: Eva::new(&start())?,
            view,
            renderer,
            controls: Controls::new().map_err(|e| Error::Render(format!("{e:?}")))?,
            source,
            recorder: Recorder::new(),
            player: None,
            mode: Mode::Flight,
            map: Map::new(),
            game: (source == Source::Delivery)
                .then(Game::new)
                .transpose()
                .map_err(|e| game_error(&e))?,
            clock: FixedStep::new(STEP_TICKS, MAX_STEPS)
                .map_err(|e| Error::Render(format!("{e:?}")))?,
            steps: 0,
            frames: 0,
        })
    }

    /// Reads the map file of each body that has one in `dir` (see [`imagery::read_map`]) and makes it
    /// the map of that body; the test picture it replaces is given back to `device`. A body with no
    /// file, or with a file that cannot be used, keeps its test picture.
    pub fn load_maps(&mut self, device: &mut dyn IRenderDevice, dir: &Path) -> MapReport {
        let mut report = MapReport::default();
        for body in Body::ALL.into_iter().filter(|b| imagery::has_map(*b)) {
            let one = self.load_map(device, dir, body);
            match one {
                Ok(true) => report.loaded.push(body),
                Err(reason) => report.problems.push((body, reason)),
                Ok(false) => (),
            }
        }
        report
    }

    /// One body's map from its file: `Ok(false)` when there is no file.
    fn load_map(
        &mut self,
        device: &mut dyn IRenderDevice,
        dir: &Path,
        body: Body,
    ) -> Result<bool, String> {
        let Some(read) = imagery::read_map(dir, body) else {
            return Ok(false);
        };
        let texels = read.map_err(|e| e.to_string())?;
        let texture = imagery::upload(device, &texels.for_sphere()).map_err(|e| e.to_string())?;
        if let Some(old) = self.view.replace_map(body, texture) {
            device.destroy_texture(old);
        }
        Ok(true)
    }

    /// Takes in one window event.
    pub fn apply(&mut self, event: &Event) {
        self.controls.apply(event);
    }

    /// Whether the player asked to leave.
    #[must_use]
    pub fn quit(&self) -> bool {
        self.controls.quit()
    }

    /// The size of the surface.
    #[must_use]
    pub fn size(&self) -> (u32, u32) {
        self.renderer.size()
    }

    /// Forgets the events of a frame that is not drawn.
    pub fn discard_input(&mut self) {
        self.controls.begin_frame();
    }

    /// The flight.
    #[must_use]
    pub fn eva(&self) -> &Eva {
        &self.eva
    }

    /// The view.
    #[must_use]
    pub fn view(&self) -> &View {
        &self.view
    }

    /// Frames run so far.
    #[must_use]
    pub fn frames(&self) -> u32 {
        self.frames
    }

    /// Physics steps run so far.
    #[must_use]
    pub fn steps(&self) -> u32 {
        self.steps
    }

    /// Follows a new window size.
    ///
    /// # Errors
    /// [`Error::NoView`] for a zero side, or the error of the device.
    pub fn resize(
        &mut self,
        device: &mut dyn IRenderDevice,
        size: (u32, u32),
    ) -> Result<(), Error> {
        self.renderer.resize(device, size)?;
        self.view.resize(size)
    }

    /// What is shown now.
    #[must_use]
    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// The map and its game clock.
    #[must_use]
    pub fn map(&self) -> &Map {
        &self.map
    }

    /// Starts playing `replay` on a flight at its start: from now on the replay decides every
    /// step, one per frame, whatever the keyboard says.
    ///
    /// # Errors
    /// The error of the flight that cannot be started again.
    pub fn start_replay(&mut self, replay: Replay) -> Result<(), Error> {
        self.restart()?;
        self.mode = Mode::Flight;
        self.player = Some(Player::new(replay));
        Ok(())
    }

    /// The delivery game, when the session plays one.
    #[must_use]
    pub fn game(&self) -> Option<&Game> {
        self.game.as_ref()
    }

    /// Starts playing the delivery `recording`: the game goes to the start of its docking and the
    /// recording decides every step, one per frame.
    ///
    /// # Errors
    /// The error of the delivery that cannot be made.
    pub fn start_delivery_replay(&mut self, recording: &DeliveryReplay) -> Result<(), Error> {
        self.game = Some(Game::replaying(recording).map_err(|e| game_error(&e))?);
        Ok(())
    }

    /// Whether a replay is being played and has nothing left to do.
    #[must_use]
    pub fn replay_finished(&self) -> bool {
        if let Some(game) = &self.game {
            return game.replay_finished();
        }
        self.player
            .as_ref()
            .is_some_and(|player| player.finished(self.steps))
    }

    /// What the replay found, when one was played: its steps and hash against the flight's.
    #[must_use]
    pub fn verdict(&self) -> Option<Verdict> {
        if let Some(game) = &self.game {
            return game.replay_verdict();
        }
        self.player
            .as_ref()
            .map(|player| player.verdict(self.steps, self.eva.state_hash()))
    }

    /// The flight since its last reset, as a replay; `None` when it is too long to record.
    #[must_use]
    pub fn recorded(&self) -> Option<Replay> {
        self.recorder.replay(self.steps, self.eva.state_hash())
    }

    /// What a run writes to its record file: the delivery since the arrival, or the flight since
    /// its last reset; `None` when there is nothing to record yet or it is too long.
    #[must_use]
    pub fn recording(&self) -> Option<Recording> {
        match &self.game {
            Some(game) => game.recording().map(Recording::Delivery),
            None => self.recorded().map(Recording::Flight),
        }
    }

    /// Puts the flight back at its start: a full tank, the hold on, nothing recorded.
    fn restart(&mut self) -> Result<(), Error> {
        self.eva = Eva::new(&start())?;
        self.steps = 0;
        self.recorder.reset();
        Ok(())
    }

    /// Switches the attitude hold, and notes it.
    fn toggle_hold(&mut self) {
        self.recorder.hold(self.steps);
        self.eva.set_hold(!self.eva.hold());
    }

    /// Runs one physics step with `keys`, and notes them.
    fn step_with(&mut self, keys: Keys) -> Result<(), Error> {
        self.recorder.step(self.steps, keys);
        self.eva.step(keys)?;
        self.steps += 1;
        Ok(())
    }

    /// The player's frame. M switches between the flight and the map first; on the map the game
    /// clock runs and the flight waits. Returns the steps run.
    fn act(&mut self, requests: Requests, frame_ticks: u64) -> Result<u32, Error> {
        if requests.map.toggle {
            self.mode = match self.mode {
                Mode::Flight => Mode::Map,
                Mode::Map => Mode::Flight,
            };
        }
        match self.mode {
            Mode::Flight => self.play(requests, frame_ticks),
            Mode::Map => {
                self.map.apply(&requests);
                self.map.advance(frame_ticks);
                Ok(0)
            }
        }
    }

    /// The flight's frame: the requests, then the physics steps the time since the last frame
    /// amounts to. Returns the steps run.
    fn play(&mut self, requests: Requests, frame_ticks: u64) -> Result<u32, Error> {
        if requests.toggle_hold {
            self.toggle_hold();
        }
        // A reset puts everything back, the hold on included, whatever else was pressed.
        if requests.reset {
            self.restart()?;
        }
        let due = self.clock.advance(frame_ticks).count;
        for _ in 0..due {
            self.step_with(self.keys_of(requests))?;
        }
        Ok(due)
    }

    /// The frame of a replay: the events due, then one step; the keyboard and the clock do not
    /// count. Returns the steps run.
    fn replay_frame(&mut self) -> Result<u32, Error> {
        let Some(next) = self.player.as_mut().map(|p| p.advance(self.steps)) else {
            return Ok(0);
        };
        for _ in 0..next.toggles {
            self.toggle_hold();
        }
        match next.keys {
            Some(keys) => {
                self.step_with(keys)?;
                Ok(1)
            }
            None => Ok(0),
        }
    }

    /// The thruster keys of the next physics step.
    fn keys_of(&self, requests: Requests) -> Keys {
        match self.source {
            Source::Player | Source::Delivery => requests.keys,
            Source::Demo => demo::keys(self.steps),
        }
    }

    /// Runs one frame of `frame_ticks` nanoseconds (the physics steps they amount to, with the
    /// keys of the player or of the demo) and draws it on `device`. Returns the steps run.
    ///
    /// # Errors
    /// The error of the first thing that fails.
    pub fn frame(
        &mut self,
        device: &mut dyn IRenderDevice,
        frame_ticks: u64,
    ) -> Result<u32, Error> {
        let requests = self.controls.requests();
        self.controls.begin_frame();
        self.frames += 1;
        let due = if let Some(game) = self.game.as_mut() {
            game.frame(requests, frame_ticks)
                .map_err(|e| game_error(&e))?
        } else if self.player.is_some() {
            self.replay_frame()?
        } else {
            self.act(requests, frame_ticks)?
        };
        if let Some(game) = &self.game {
            self.view.update_game(game);
        } else {
            match self.mode {
                Mode::Flight => self.view.update(&self.eva),
                Mode::Map => self.view.update_map(&self.map),
            }
        }
        let mut target = Target {
            device,
            renderer: &mut self.renderer,
        };
        if let Some(overlay) = self.view.overlay() {
            target.overlay(overlay)?;
        }
        target.draw(self.view.scene())?;
        Ok(due)
    }
}
