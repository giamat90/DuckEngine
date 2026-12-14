//! What the astronaut flight looks like: the lit scene (the astronaut, the dock, the goal marker
//! and beacons that show how fast one moves), the third-person camera behind the astronaut, and
//! the text over the picture.

use crate::eva::{DOCK_CENTRE, Eva, GOAL, Outcome};
use crate::hud::{Glyphs, Hud, Line};
use app_sandbox3d::Error;
use app_sandbox3d::mesh::{BOX, SPHERE};
use base::math::{Quat, Vec3};
use core::fmt::Write;
use render::camera::PerspectiveCamera;
use render::ids::TextureId;
use render::lit::{DirectionalLight, Material};
use render::mesh_scene::{MeshInstance, MeshRef, MeshScene};
use scene::Transform3D;

/// The colour of space, which the frame is cleared to.
pub const SPACE: [f32; 4] = [0.01, 0.01, 0.03, 1.0];
/// Most instances of the scene.
pub const SCENE_OBJECTS: usize = 40;

const SUIT: [f32; 4] = [0.9, 0.9, 0.92, 1.0];
const PACK: [f32; 4] = [0.55, 0.58, 0.65, 1.0];
const VISOR: [f32; 4] = [0.95, 0.75, 0.2, 1.0];
const DOCK: [f32; 4] = [0.35, 0.5, 0.75, 1.0];
const MARKER: [f32; 4] = [1.0, 0.9, 0.3, 1.0];
const BEACON: [f32; 4] = [0.45, 0.5, 0.45, 1.0];

/// Half size of the capsule: radius and half length with its caps.
const BODY_HALF: Vec3 = Vec3::new(0.25, 0.5, 0.25);
/// How far behind the astronaut and how far above it the camera sits (m), and how far ahead it
/// looks.
const BEHIND: f32 = 5.0;
const ABOVE: f32 = 1.5;
const AHEAD: f32 = 3.0;
const FOV: f32 = 1.0;
const NEAR: f32 = 0.1;
const FAR: f32 = 500.0;
/// Beacons: boxes along the way, 4 m apart on two sides, so that moving shows.
const BEACONS: u8 = 12;
const BEACON_GAP: f32 = 4.0;
const BEACON_SIDE: f32 = 4.0;
/// Where the marker spheres are, from the goal (m).
const MARKER_OFFSETS: [Vec3; 4] = [
    Vec3::new(0.0, 0.8, 0.0),
    Vec3::new(0.0, -0.8, 0.0),
    Vec3::new(0.0, 0.0, 0.8),
    Vec3::new(0.0, 0.0, -0.8),
];

/// The light: the Sun, from one side, with a little light that bounces.
fn sun() -> DirectionalLight {
    DirectionalLight {
        direction: Vec3::new(-0.5, -0.3, -0.8),
        colour: [1.0, 0.97, 0.9],
        ambient: [0.12, 0.12, 0.16],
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

/// The camera behind and above the astronaut, turning with it, looking ahead of it. The astronaut
/// is seen from behind (its back is the -x side), its head (the +y end of the capsule) is up.
#[must_use]
pub fn follow(position: Vec3, rotation: Quat, aspect: f32) -> PerspectiveCamera {
    let forward = rotation.rotate(Vec3::new(1.0, 0.0, 0.0));
    let up = rotation.rotate(Vec3::new(0.0, 1.0, 0.0));
    PerspectiveCamera {
        position: position - forward * BEHIND + up * ABOVE,
        target: position + forward * AHEAD,
        up,
        fov_y: FOV,
        aspect,
        near: NEAR,
        far: FAR,
    }
}

/// The key hints under the numbers (the font has capitals, digits and `:/-.` only).
const KEYS_PUSH: &str = "WASD SPACE SHIFT";
const KEYS_TURN: &str = "ARROWS EQ TURN";
const KEYS_OTHER: &str = "H HOLD R AGAIN";

/// The side of the path beacon `n` stands on: the beacons take turns.
fn beacon_side(n: u8) -> f32 {
    if n.is_multiple_of(2) {
        BEACON_SIDE
    } else {
        -BEACON_SIDE
    }
}

/// The scene and the overlay of the flight.
pub struct View {
    texture: TextureId,
    scene: MeshScene,
    hud: Hud,
}

impl View {
    /// A view of `size` pixels whose meshes are drawn with `texture`.
    ///
    /// # Errors
    /// [`Error::NoView`] for a size with a zero side, or the error of whatever cannot be built.
    pub fn new(texture: TextureId, size: (u32, u32)) -> Result<Self, Error> {
        let aspect = aspect_of(size)?;
        let scene = MeshScene::new(
            SCENE_OBJECTS,
            follow(Vec3::ZERO, Quat::IDENTITY, aspect),
            sun(),
        )
        .map_err(|e| Error::Render(format!("{e:?}")))?;
        Ok(Self {
            texture,
            scene,
            hud: Hud::new(size)?,
        })
    }

    /// Tells the overlay where its glyphs are.
    pub fn set_glyphs(&mut self, glyphs: Glyphs) {
        self.hud.set_glyphs(glyphs);
    }

    /// Follows a new window size.
    ///
    /// # Errors
    /// [`Error::NoView`] for a zero side; nothing changes then (the aspect is checked first, and
    /// it is the only thing that can fail).
    pub fn resize(&mut self, size: (u32, u32)) -> Result<(), Error> {
        let aspect = aspect_of(size)?;
        let mut camera = *self.scene.camera();
        camera.aspect = aspect;
        self.scene.set_camera(camera);
        self.hud.resize(size)?;
        Ok(())
    }

    /// The lit scene.
    #[must_use]
    pub fn scene(&self) -> &MeshScene {
        &self.scene
    }

    /// The overlay, when it has glyphs.
    #[must_use]
    pub fn overlay(&self) -> Option<&MeshScene> {
        self.hud.is_ready().then(|| self.hud.scene())
    }

    fn push(&mut self, mesh: u32, transform: Transform3D, colour: [f32; 4]) {
        let instance = MeshInstance {
            mesh: MeshRef(mesh),
            model: transform.to_mat4(),
            material: Material { colour },
            texture: self.texture,
        };
        // The capacity is the most the scene ever holds; a full scene would only drop a beacon.
        let _ = self.scene.push(instance);
    }

    fn put(&mut self, mesh: u32, at: Vec3, scale: Vec3, colour: [f32; 4]) {
        self.push(
            mesh,
            Transform3D {
                position: at,
                rotation: Quat::IDENTITY,
                scale,
            },
            colour,
        );
    }

    /// Sets the scene and the text for the flight as it stands.
    pub fn update(&mut self, eva: &Eva) {
        self.scene.clear();
        self.add_astronaut(eva);
        self.put(BOX, DOCK_CENTRE, Vec3::ONE, DOCK);
        self.add_goal_marker();
        self.add_beacons();
        let aspect = self.scene.camera().aspect;
        self.scene
            .set_camera(follow(eva.position(), eva.rotation(), aspect));
        self.show_text(eva);
    }

    /// Four small spheres around the goal.
    fn add_goal_marker(&mut self) {
        for offset in MARKER_OFFSETS {
            self.put(SPHERE, GOAL + offset, Vec3::splat(0.12), MARKER);
        }
    }

    /// The beacons along the way.
    fn add_beacons(&mut self) {
        for n in 0..BEACONS {
            let at = Vec3::new(BEACON_GAP * f32::from(n), beacon_side(n), -BEACON_SIDE);
            self.put(BOX, at, Vec3::splat(0.2), BEACON);
        }
    }

    /// The astronaut: a body, a pack on its back and a visor on its front.
    fn add_astronaut(&mut self, eva: &Eva) {
        let (at, q) = (eva.position(), eva.rotation());
        let body = Transform3D {
            position: at,
            rotation: q,
            scale: BODY_HALF,
        };
        self.push(SPHERE, body, SUIT);
        let pack = Transform3D {
            position: at + q.rotate(Vec3::new(-0.3, 0.1, 0.0)),
            rotation: q,
            scale: Vec3::new(0.12, 0.25, 0.2),
        };
        self.push(BOX, pack, PACK);
        let visor = Transform3D {
            position: at + q.rotate(Vec3::new(0.2, 0.3, 0.0)),
            rotation: q,
            scale: Vec3::splat(0.1),
        };
        self.push(SPHERE, visor, VISOR);
    }

    /// The lines of text: the gas and the hold, the speed, the distance or how it ended, and the
    /// keys, which a player has nowhere else to read.
    fn show_text(&mut self, eva: &Eva) {
        let (mut top, mut middle) = (Line::new(), Line::new());
        // A line that does not fit is cut; these always fit.
        let hold = if eva.hold() { "HOLD" } else { "FREE" };
        let _ = write!(top, "GAS {:.1} {hold}", eva.gas());
        let _ = write!(middle, "SPEED {:.2}", eva.velocity().length());
        let bottom = bottom_line(eva);
        self.hud.show(&[
            top.as_str(),
            middle.as_str(),
            bottom.as_str(),
            KEYS_PUSH,
            KEYS_TURN,
            KEYS_OTHER,
        ]);
    }
}

/// The last line: the distance to the goal while flying, or how the flight ended.
fn bottom_line(eva: &Eva) -> Line {
    let mut line = Line::new();
    let _ = match eva.outcome() {
        Outcome::Flying => write!(line, "GOAL {:.1}", eva.distance_to_goal()),
        Outcome::Delivered => write!(line, "DELIVERED"),
        Outcome::Lost => write!(line, "LOST"),
    };
    line
}
