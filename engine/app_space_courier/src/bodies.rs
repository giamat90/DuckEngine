//! The bodies of the map: Sun, Earth, Moon and Mars, where they are at a game time, and the scaled
//! stand-in that draws one of them near the camera at exactly the angle the real body has.
//!
//! Everything here is in `f64` metres and seconds, in the axes of the scene (y is up, the ecliptic
//! is the x-z plane). **The positions are a stand-in too**: mean circular coplanar orbits, each
//! body at its mean longitude at the start of the year 2000. A circle of the same mean longitude is
//! at most about twice the semi-major axis times the eccentricity from the real orbit: about
//! 0.035 AU for the Earth and about 0.3 AU for Mars (so the Earth-Mars distance runs from 0.52 to
//! 2.52 AU here, against 0.37 to 2.68 AU in reality), and the Moon is a few degrees and some
//! percent of its distance off (its orbit is tilted and not a circle). The
//! ephemeris module of card 9-31 (S2) replaces [`position`] and nothing else.

use crate::clock::DAY;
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

    /// The length.
    #[must_use]
    pub fn length(self) -> f64 {
        (self.x * self.x + self.y * self.y + self.z * self.z).sqrt()
    }
}

/// A body of the map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Body {
    /// The Sun.
    Sun,
    /// The Earth.
    Earth,
    /// The Moon.
    Moon,
    /// Mars.
    Mars,
}

/// A circular orbit: radius (m), period (days) and the angle at game time zero (degrees).
struct Orbit {
    radius: f64,
    period_days: f64,
    start_degrees: f64,
}

impl Body {
    /// Every body, the Sun first.
    pub const ALL: [Body; 4] = [Body::Sun, Body::Earth, Body::Moon, Body::Mars];

    /// The name, in the capitals the font has.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Sun => "SUN",
            Self::Earth => "EARTH",
            Self::Moon => "MOON",
            Self::Mars => "MARS",
        }
    }

    /// The radius, metres.
    #[must_use]
    pub fn radius(self) -> f64 {
        match self {
            Self::Sun => 6.957e8,
            Self::Earth => 6.371e6,
            Self::Moon => 1.7374e6,
            Self::Mars => 3.3895e6,
        }
    }

    /// The colour it is drawn with.
    #[must_use]
    pub fn colour(self) -> [f32; 4] {
        match self {
            Self::Sun => [1.0, 0.9, 0.4, 1.0],
            Self::Earth => [0.25, 0.45, 0.85, 1.0],
            Self::Moon => [0.7, 0.7, 0.68, 1.0],
            Self::Mars => [0.8, 0.4, 0.25, 1.0],
        }
    }

    /// The orbit of the body: round the Sun, or round the Earth for the Moon; none for the Sun.
    fn orbit(self) -> Option<Orbit> {
        match self {
            Self::Sun => None,
            Self::Earth => Some(Orbit {
                radius: AU,
                period_days: 365.256,
                start_degrees: 100.46,
            }),
            Self::Moon => Some(Orbit {
                radius: 3.844e8,
                period_days: 27.321_661,
                start_degrees: 218.32,
            }),
            Self::Mars => Some(Orbit {
                radius: 1.524 * AU,
                period_days: 686.98,
                start_degrees: 355.45,
            }),
        }
    }

    /// The time the body takes to go round, seconds; zero for the Sun.
    #[must_use]
    pub fn period(self) -> f64 {
        self.orbit().map_or(0.0, |orbit| orbit.period_days * DAY)
    }
}

/// Where `orbit` is at `seconds`, from the centre it goes round: on the x-z plane.
fn on_orbit(orbit: &Orbit, seconds: f64) -> Vec3d {
    let turns = seconds / (orbit.period_days * DAY) + orbit.start_degrees / 360.0;
    let angle = turns.fract() * std::f64::consts::TAU;
    Vec3d::new(orbit.radius * angle.cos(), 0.0, -orbit.radius * angle.sin())
}

/// Where `body` is at game time `seconds`, from the Sun.
#[must_use]
pub fn position(body: Body, seconds: f64) -> Vec3d {
    let Some(orbit) = body.orbit() else {
        return Vec3d::new(0.0, 0.0, 0.0);
    };
    let own = on_orbit(&orbit, seconds);
    if body == Body::Moon {
        own.plus(position(Body::Earth, seconds))
    } else {
        own
    }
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
