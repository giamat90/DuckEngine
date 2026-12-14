//! What the game looks like: for the astronaut flight, the lit scene (the astronaut, the dock, the
//! goal marker and beacons that show how fast one moves), the third-person camera behind the
//! astronaut and the text over the picture; for the map, the stand-ins of the bodies lit by the
//! Sun, a marker on each body too small to see, and the text.

use crate::bodies::{Body, StandIn, stand_in};
use crate::delivery::Delivery;
use crate::eva::{DOCK_CENTRE, Eva, GOAL, Outcome};
use crate::game::{Game, Stage};
use crate::game_text;
use crate::hud::{Glyphs, Hud, Line};
use crate::imagery;
use crate::map::Map;
use app_sandbox3d::Error;
use app_sandbox3d::mesh::{BOX, SPHERE};
use base::math::{Quat, Vec3};
use core::fmt::Write;
use render::camera::PerspectiveCamera;
use render::ids::TextureId;
use render::lit::{DirectionalLight, Material};
use render::mesh_scene::{MeshInstance, MeshRef, MeshScene};
use render::srgb::{colour_to_linear, rgb_to_linear};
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

/// A light written as colours (sRGB, like every colour typed in this module), given to the scene in
/// linear light, the light the lit sRGB shader adds up (card 9-25).
fn linear_light(direction: Vec3, colour: [f32; 3], ambient: [f32; 3]) -> DirectionalLight {
    DirectionalLight {
        direction,
        colour: rgb_to_linear(colour),
        ambient: rgb_to_linear(ambient),
    }
}

/// The light: the Sun, from one side, with a little light that bounces.
fn sun() -> DirectionalLight {
    linear_light(
        Vec3::new(-0.5, -0.3, -0.8),
        [1.0, 0.97, 0.9],
        [0.12, 0.12, 0.16],
    )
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

/// `colour` made `gain` times brighter (not its opacity).
fn brighter([r, g, b, a]: [f32; 4], gain: f32) -> [f32; 4] {
    [r * gain, g * gain, b * gain, a]
}

/// The key hints under the numbers (the font has capitals, digits and `:/-.` only).
const KEYS_PUSH: &str = "WASD SPACE SHIFT";
const KEYS_TURN: &str = "ARROWS EQ TURN";
const KEYS_OTHER: &str = "H HOLD R AGAIN M MAP";
const MAP_KEYS_FOCUS: &str = "M FLIGHT TAB FOCUS";
const MAP_KEYS_RATE: &str = "KEYS 1-5 TIME RATE";
/// Light on the map from the Sun is a little brighter than the starlight; a body the Sun lights
/// from behind (the Sun itself) is drawn bright by its colour.
const MAP_AMBIENT: [f32; 3] = [0.3, 0.3, 0.34];
/// The Sun and the markers are drawn this much brighter than the colour of the body, to stand out
/// against the ambient light only.
const GLOW: f32 = 3.3;
/// The marker of a body is a sphere of about this angular radius (sine, a little more because it
/// is drawn nearer), so that a body too small to see can still be found; a body whose stand-in is
/// already bigger has no marker. The light is the same direction for every body (from the Sun to
/// the ship), so Mars shows the phase the Earth would see, not its own.
const MARKER_SINE: f32 = 0.006;
const MARKER_NEARER: f32 = 0.95;

/// The side of the path beacon `n` stands on: the beacons take turns.
fn beacon_side(n: u8) -> f32 {
    if n.is_multiple_of(2) {
        BEACON_SIDE
    } else {
        -BEACON_SIDE
    }
}

/// The colour that leaves a map as it is.
const WHITE: [f32; 4] = [1.0, 1.0, 1.0, 1.0];

/// Metres in a million kilometres.
const MILLION_KM: f64 = 1.0e9;

/// The scene and the overlay of the flight.
pub struct View {
    texture: TextureId,
    /// The map of each body that has one, set once at start.
    maps: Vec<(Body, TextureId)>,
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
            maps: Vec::new(),
            scene,
            hud: Hud::new(size)?,
        })
    }

    /// Tells the view which texture is the map of which body; a body not named is drawn in its
    /// plain colour.
    pub fn set_maps(&mut self, maps: &[(Body, TextureId)]) {
        self.maps.clear();
        self.maps.extend_from_slice(maps);
    }

    /// The texture that is the map of `body`, if it has one.
    #[must_use]
    pub fn map_texture(&self, body: Body) -> Option<TextureId> {
        self.maps.iter().find(|m| m.0 == body).map(|m| m.1)
    }

    /// Makes `texture` the map of `body`; returns the one it replaces, for the caller to give back.
    pub fn replace_map(&mut self, body: Body, texture: TextureId) -> Option<TextureId> {
        if let Some(entry) = self.maps.iter_mut().find(|m| m.0 == body) {
            return Some(std::mem::replace(&mut entry.1, texture));
        }
        self.maps.push((body, texture));
        None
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
            material: Material {
                colour: colour_to_linear(colour),
            },
            texture: self.texture,
        };
        // The capacity is the most the scene ever holds; a full scene would only drop a beacon.
        let _ = self.scene.push(instance);
    }

    /// A body's stand-in with its map.
    fn put_mapped(&mut self, body: Body, drawn: StandIn, texture: TextureId, seconds: f64) {
        let transform = Transform3D {
            position: drawn.position,
            rotation: imagery::orientation(body, seconds),
            scale: Vec3::splat(drawn.radius),
        };
        let instance = MeshInstance {
            mesh: MeshRef(SPHERE),
            model: transform.to_mat4(),
            material: Material { colour: WHITE },
            texture,
        };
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
        self.place_flight(eva);
        self.show_text(eva);
    }

    /// Sets the scene and the text for the delivery game as it stands: the map for the choice and
    /// the transit (and for a late trip, which has no docking), the flight for the docking and a
    /// verdict that came from it.
    pub fn update_game(&mut self, game: &Game) {
        let eva = game.delivery().and_then(Delivery::eva);
        match (game.stage(), eva) {
            (Stage::Docking | Stage::Over, Some(eva)) => self.place_flight(eva),
            _ => self.place_map(game.map()),
        }
        let lines = game_text::lines(game);
        self.hud.show(&lines.each_ref().map(Line::as_str));
    }

    fn place_flight(&mut self, eva: &Eva) {
        self.scene.clear();
        self.scene.set_light(sun());
        self.add_astronaut(eva);
        self.put(BOX, DOCK_CENTRE, Vec3::ONE, DOCK);
        self.add_goal_marker();
        self.add_beacons();
        let aspect = self.scene.camera().aspect;
        self.scene
            .set_camera(follow(eva.position(), eva.rotation(), aspect));
    }

    /// Sets the scene and the text for the map: the stand-ins of the bodies, a marker on each, the
    /// Sun as the light.
    pub fn update_map(&mut self, map: &Map) {
        self.place_map(map);
        self.show_map_text(map);
    }

    fn place_map(&mut self, map: &Map) {
        self.scene.clear();
        let (eye, t) = (map.ship(), map.clock().seconds());
        let drawn = map
            .bodies()
            .filter_map(|body| stand_in(eye, body, t).map(|s| (body, s)));
        for (body, stand) in drawn {
            self.add_body(body, stand, t);
        }
        // The light travels from the Sun to the ship.
        let mut light = sun();
        light.ambient = rgb_to_linear(MAP_AMBIENT);
        if let Some(from_sun) = stand_in(eye, Body::Sun, t) {
            light.direction = from_sun.position * (-1.0 / from_sun.position.length());
        }
        self.scene.set_light(light);
        let aspect = self.scene.camera().aspect;
        self.scene.set_camera(map.camera(aspect));
    }

    /// A body as its stand-in, and a marker of fixed angular size on the line to it. A body that
    /// has a map is drawn with it, turned the way the body is at `seconds`, in white so the map
    /// keeps its own colours.
    fn add_body(&mut self, body: Body, drawn: StandIn, seconds: f64) {
        // Only the Sun glows, and the Sun has no map.
        let glow = if body == Body::Sun { GLOW } else { 1.0 };
        let map = self.map_texture(body);
        match map {
            Some(texture) => self.put_mapped(body, drawn, texture, seconds),
            None => self.put(
                SPHERE,
                drawn.position,
                Vec3::splat(drawn.radius),
                brighter(body.colour(), glow),
            ),
        }
        let marker = drawn.position.length() * MARKER_SINE;
        if drawn.radius < marker {
            self.put(
                SPHERE,
                drawn.position * MARKER_NEARER,
                Vec3::splat(marker),
                brighter(body.colour(), GLOW),
            );
        }
    }

    /// The date, the rate, where the focus is, and the keys.
    fn show_map_text(&mut self, map: &Map) {
        let (mut date, mut rate, mut focus) = (Line::new(), Line::new(), Line::new());
        // A line that does not fit is cut; these always fit.
        let _ = write!(date, "{}", map.clock());
        let _ = write!(rate, "RATE X{:.0}", map.clock().rate());
        let _ = write!(
            focus,
            "{} {:.2} MKM",
            map.focus().name(),
            map.distance_to_focus() / MILLION_KM
        );
        self.hud.show(&[
            date.as_str(),
            rate.as_str(),
            focus.as_str(),
            MAP_KEYS_FOCUS,
            MAP_KEYS_RATE,
        ]);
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
