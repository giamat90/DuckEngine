//! The bodies of the game: the Sun, the eight planets and the Moon, and the scaled stand-in that
//! draws one of them near the camera at exactly the angle the real body has.
//!
//! Everything here is in `f64` metres and seconds, in the axes of the scene (y is up, the ecliptic
//! is the x-z plane, ecliptic north is up). Where a body is comes from [`crate::ephemeris`], which
//! knows the dates 1800 to 2050 only: [`position`] here takes the nearest date of that range, and
//! a date that is not a number gives a position that is not a number (and so no stand-in).

use crate::ephemeris::{self, FIRST_SECONDS, LAST_SECONDS};
use base::math::Vec3;

/// One astronomical unit, metres.
pub const AU: f64 = 1.495_978_707e11;
/// The nearest a stand-in is drawn to the eye, scene units.
pub const PLACE_NEAR: f64 = 50.0;
/// How much further than [`PLACE_NEAR`] the farthest stand-in is drawn.
pub const PLACE_SPAN: f64 = 50.0;
/// Where the ship sits, from the Earth: 50 000 km, a little above the ecliptic.
const SHIP_OFFSET: Vec3d = Vec3d::new(3.0e7, 4.0e7, 0.0);

/// A point or a vector in `f64` metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vec3d {
    /// Metres along x.
    pub x: f64,
    /// Metres along y (up).
    pub y: f64,
    /// Metres along z.
    pub z: f64,
}

impl Vec3d {
    /// The vector with these parts.
    #[must_use]
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }

    /// This minus `other`.
    #[must_use]
    pub fn minus(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y, self.z - other.z)
    }

    /// This plus `other`.
    #[must_use]
    pub fn plus(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y, self.z + other.z)
    }

    /// This times `factor`.
    #[must_use]
    pub fn scaled(self, factor: f64) -> Self {
        Self::new(self.x * factor, self.y * factor, self.z * factor)
    }

    /// The length.
    #[must_use]
    pub fn length(self) -> f64 {
        (self.x * self.x + self.y * self.y + self.z * self.z).sqrt()
    }
}

/// A body of the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Body {
    /// The Sun.
    Sun,
    /// Mercury.
    Mercury,
    /// Venus.
    Venus,
    /// The Earth.
    Earth,
    /// The Moon.
    Moon,
    /// Mars.
    Mars,
    /// Jupiter.
    Jupiter,
    /// Saturn.
    Saturn,
    /// Uranus.
    Uranus,
    /// Neptune.
    Neptune,
}

impl Body {
    /// The bodies the map shows (version 0: the Sun, the Earth, the Moon and Mars).
    pub const ALL: [Body; 4] = [Body::Sun, Body::Earth, Body::Moon, Body::Mars];

    /// Every body there is a position for.
    pub const EVERY: [Body; 10] = [
        Body::Sun,
        Body::Mercury,
        Body::Venus,
        Body::Earth,
        Body::Moon,
        Body::Mars,
        Body::Jupiter,
        Body::Saturn,
        Body::Uranus,
        Body::Neptune,
    ];

    /// The name, in the capitals the font has.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Sun => "SUN",
            Self::Mercury => "MERCURY",
            Self::Venus => "VENUS",
            Self::Earth => "EARTH",
            Self::Moon => "MOON",
            Self::Mars => "MARS",
            Self::Jupiter => "JUPITER",
            Self::Saturn => "SATURN",
            Self::Uranus => "URANUS",
            Self::Neptune => "NEPTUNE",
        }
    }

    /// The mean radius, metres.
    #[must_use]
    pub fn radius(self) -> f64 {
        match self {
            Self::Sun => 6.957e8,
            Self::Mercury => 2.4397e6,
            Self::Venus => 6.0518e6,
            Self::Earth => 6.371e6,
            Self::Moon => 1.7374e6,
            Self::Mars => 3.3895e6,
            Self::Jupiter => 6.9911e7,
            Self::Saturn => 5.8232e7,
            Self::Uranus => 2.5362e7,
            Self::Neptune => 2.4622e7,
        }
    }

    /// The colour it is drawn with.
    #[must_use]
    pub fn colour(self) -> [f32; 4] {
        match self {
            Self::Sun => [1.0, 0.9, 0.4, 1.0],
            Self::Mercury => [0.6, 0.57, 0.55, 1.0],
            Self::Venus => [0.9, 0.8, 0.55, 1.0],
            Self::Earth => [0.25, 0.45, 0.85, 1.0],
            Self::Moon => [0.7, 0.7, 0.68, 1.0],
            Self::Mars => [0.8, 0.4, 0.25, 1.0],
            Self::Jupiter => [0.8, 0.65, 0.5, 1.0],
            Self::Saturn => [0.85, 0.78, 0.55, 1.0],
            Self::Uranus => [0.6, 0.82, 0.88, 1.0],
            Self::Neptune => [0.3, 0.4, 0.85, 1.0],
        }
    }

    /// The tropical period, seconds; zero for the Sun.
    #[must_use]
    pub fn period(self) -> f64 {
        ephemeris::period(self)
    }
}

/// The scene axes (y up) of a point given in the ecliptic axes (z north).
pub(crate) fn to_scene(ecliptic: Vec3d) -> Vec3d {
    Vec3d::new(ecliptic.x, ecliptic.z, -ecliptic.y)
}

/// Where `body` is at game time `seconds`, from the Sun, in the axes of the scene. Outside the
/// dates the ephemeris knows it is where the body is on the nearest date it knows; a time that is
/// not a number gives a position that is not a number.
#[must_use]
pub fn position(body: Body, seconds: f64) -> Vec3d {
    ephemeris::position(body, seconds.clamp(FIRST_SECONDS, LAST_SECONDS))
        .map_or(Vec3d::new(f64::NAN, f64::NAN, f64::NAN), to_scene)
}

/// Where the ship is at `seconds`: near the Earth, going with it.
#[must_use]
pub fn ship(seconds: f64) -> Vec3d {
    position(Body::Earth, seconds).plus(SHIP_OFFSET)
}

/// How far from the eye a body at `distance` metres is drawn: the nearer the body, the nearer
/// its stand-in, between [`PLACE_NEAR`] and [`PLACE_NEAR`] + [`PLACE_SPAN`]. A nearer body hides a
/// farther one when the gap between their stand-ins is wider than their radii, which holds for
/// the ship near the Earth; it is not promised for any eye.
#[must_use]
pub fn place_distance(distance: f64) -> f64 {
    PLACE_NEAR + PLACE_SPAN * distance / (distance + AU)
}

/// A body drawn near the eye, seen from the eye at the angle the real body has.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StandIn {
    /// Where the centre is, from the eye (scene units).
    pub position: Vec3,
    /// The radius of the sphere (scene units).
    pub radius: f32,
}

/// The stand-in of `body` at `seconds` for an eye at `eye`: its centre on the line to the body, at
/// [`place_distance`], with a radius of that distance times the body's radius over its distance,
/// which gives the body's real angular size exactly. All the arithmetic is `f64`; only the result
/// is `f32`, and it is small. `None` when the eye is inside the body or the time is not a number.
#[must_use]
pub fn stand_in(eye: Vec3d, body: Body, seconds: f64) -> Option<StandIn> {
    let to = position(body, seconds).minus(eye);
    let distance = to.length();
    if !distance.is_finite() || distance <= body.radius() {
        return None;
    }
    let place = place_distance(distance);
    let scale = place / distance;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the stand-in is at most 100 units from the eye: f32 holds it to 7 digits"
    )]
    let at = |metres: f64| (metres * scale) as f32;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a radius of at most 100 units, as above"
    )]
    let radius = (body.radius() * scale) as f32;
    Some(StandIn {
        position: Vec3::new(at(to.x), at(to.y), at(to.z)),
        radius,
    })
}
