//! A session: the flight, its view and its renderer, driven one frame at a time.

use crate::controls::{Controls, Requests};
use crate::demo;
use crate::eva::{Eva, Start};
use crate::font;
use crate::hud::{Glyphs, INSTANCES};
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
use render::ids::SurfaceId;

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
}

/// One running flight with its renderer.
pub struct Session {
    eva: Eva,
    view: View,
    renderer: Renderer,
    controls: Controls,
    source: Source,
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
            clock: FixedStep::new(STEP_TICKS, MAX_STEPS)
                .map_err(|e| Error::Render(format!("{e:?}")))?,
            steps: 0,
            frames: 0,
        })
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

    /// The thruster keys of the next physics step.
    fn keys_of(&self, requests: Requests) -> Keys {
        match self.source {
            Source::Player => requests.keys,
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
        if requests.toggle_hold {
            self.eva.set_hold(!self.eva.hold());
        }
        // A reset puts everything back, the hold on included, whatever else was pressed.
        if requests.reset {
            self.eva = Eva::new(&start())?;
            self.steps = 0;
        }
        let due = self.clock.advance(frame_ticks).count;
        for _ in 0..due {
            self.eva.step(self.keys_of(requests))?;
            self.steps += 1;
        }
        self.view.update(&self.eva);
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
