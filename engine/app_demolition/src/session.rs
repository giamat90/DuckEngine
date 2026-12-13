//! A session: the game, its renderer and its controls, driven one frame at a time.

use crate::controls::{Controls, Requests};
use crate::font;
use crate::game::{FrameReport, Game, SCENE_OBJECTS, SKY};
use crate::hud::{Glyphs, INSTANCES};
use crate::replay::{Player, Replay, Verdict};
use crate::script;
use crate::sound::{GameAudio, Played};
use app_sandbox3d::Error;
use app_sandbox3d::renderer::{Renderer, Target};
use app_sandbox3d::sandbox::STEP_TICKS;
use assets::dshd::Program;
use platform::window::Event;
use render::device::IRenderDevice;
use render::ids::SurfaceId;

/// How a session gets its requests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// From the keyboard and the pointer, with the time the caller measured.
    Player,
    /// From the scripted shots, one physics step per frame.
    Script,
}

/// One running game with its renderer and controls.
pub struct Session {
    game: Game,
    renderer: Renderer,
    controls: Controls,
    source: Source,
    /// A replay being played: it decides every frame, whatever the source says.
    player: Option<Player>,
    /// The sound of the game, when there is any.
    audio: Option<GameAudio>,
    /// Impacts the sound engine refused so far.
    refused: u32,
    frames: u32,
}

impl Session {
    /// A session on `device` for a surface of `size` pixels, taking its requests from `source`.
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
        renderer.set_clear_colour(SKY);
        // The things of the scene are plain colours: they are drawn with the white texel of the
        // overlay, not with the checker the sandbox puts on everything.
        let plain = renderer
            .overlay_texture()
            .unwrap_or_else(|| renderer.texture());
        let mut game = Game::new(plain, size)?;
        if let Some(texture) = renderer.overlay_texture() {
            game.set_glyphs(Glyphs {
                first_mesh,
                texture,
            });
        }
        Ok(Self {
            game,
            renderer,
            controls: Controls::new()?,
            source,
            player: None,
            audio: None,
            refused: 0,
            frames: 0,
        })
    }

    /// Gives the session a sound: from now on the impacts of every frame are played on it.
    pub fn set_audio(&mut self, audio: GameAudio) {
        self.audio = Some(audio);
    }

    /// The sound of the game, when there is any.
    #[must_use]
    pub fn audio(&self) -> Option<&GameAudio> {
        self.audio.as_ref()
    }

    /// Impacts the sound engine refused so far (no free voice, a full queue).
    #[must_use]
    pub fn refused(&self) -> u32 {
        self.refused
    }

    /// Starts playing `replay` on a game at its start: from now on the replay decides every
    /// frame, the keyboard and the clock are ignored.
    ///
    /// # Errors
    /// [`Error::Render`] when the replay is of a level there is not, or the error of whatever
    /// cannot be built.
    pub fn start_replay(&mut self, replay: Replay) -> Result<(), Error> {
        self.game
            .select_level(usize::try_from(replay.level).unwrap_or(usize::MAX))?;
        self.player = Some(Player::new(replay));
        Ok(())
    }

    /// Whether a replay is being played and has nothing left to do.
    #[must_use]
    pub fn replay_finished(&self) -> bool {
        self.player
            .as_ref()
            .is_some_and(|player| player.finished(self.game.steps()))
    }

    /// What the replay found, when one was played: its steps and hash against the game's.
    #[must_use]
    pub fn verdict(&self) -> Option<Verdict> {
        self.player
            .as_ref()
            .map(|player| player.verdict(self.game.steps(), self.game.state_hash()))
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

    /// Starts the game over on level `number`, counted from zero.
    ///
    /// # Errors
    /// [`Error::Render`] when there is no such level.
    pub fn select_level(&mut self, number: usize) -> Result<(), Error> {
        self.game.select_level(number)
    }

    /// The game.
    #[must_use]
    pub fn game(&self) -> &Game {
        &self.game
    }

    /// The renderer.
    #[must_use]
    pub fn renderer(&self) -> &Renderer {
        &self.renderer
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
        self.game.resize(size)
    }

    /// Forgets the events of a frame that is not drawn.
    pub fn discard_input(&mut self) {
        self.controls.begin_frame();
    }

    /// Frames run so far.
    #[must_use]
    pub fn frames(&self) -> u32 {
        self.frames
    }

    /// Runs one frame of `frame_ticks` nanoseconds (a scripted session ignores them and takes
    /// exactly one physics step) and draws it on `device`.
    ///
    /// # Errors
    /// The error of the first phase that fails.
    pub fn frame(
        &mut self,
        device: &mut dyn IRenderDevice,
        frame_ticks: u64,
    ) -> Result<FrameReport, Error> {
        let (requests, ticks) = match (&mut self.player, self.source) {
            (Some(player), _) => player
                .next_frame(self.game.steps())
                .unwrap_or((Requests::default(), 0)),
            (None, Source::Player) => (self.controls.requests(), frame_ticks),
            (None, Source::Script) => (script::requests(self.frames), STEP_TICKS),
        };
        self.controls.begin_frame();
        self.frames += 1;
        let report = self.run(device, requests, ticks)?;
        let played = self.play_sound();
        self.refused = self.refused.saturating_add(played.failed);
        Ok(report)
    }

    /// Plays what the last frame hit.
    fn play_sound(&mut self) -> Played {
        let camera = self.game.camera();
        self.audio.as_mut().map_or_else(Played::default, |audio| {
            audio.play(self.game.impacts(), &camera)
        })
    }

    fn run(
        &mut self,
        device: &mut dyn IRenderDevice,
        requests: Requests,
        ticks: u64,
    ) -> Result<FrameReport, Error> {
        let mut target = Target {
            device,
            renderer: &mut self.renderer,
        };
        self.game.frame(requests, ticks, &mut target)
    }
}
