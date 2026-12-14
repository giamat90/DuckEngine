//! Where the Sun, the planets and the Moon are at a date (card 9-31, S2).
//!
//! **Planets**: the approximate Keplerian elements of the JPL Solar System Dynamics group for
//! 1800-2050 (E. M. Standish, "Keplerian Elements for Approximate Positions of the Major Planets",
//! Table 1: a semi-major axis, e eccentricity, I inclination, L mean longitude, the longitude of
//! the perihelion and of the node, each with its rate per Julian century, referred to the mean
//! ecliptic and equinox of J2000). The elements are those of the barycentre of the Earth-Moon
//! system and of each planet system (Jupiter to Neptune with their moons). Kepler's equation is
//! solved by Newton's method. Published errors over 1800-2050 are 15 to 40 arcseconds for Mercury to Mars and
//! 400 to 600 for Jupiter and Saturn.
//!
//! **Moon**: the low-precision series of the Astronomical Almanac (six terms of longitude, four of
//! latitude, four of parallax; about 0.3 degrees and some tenths of a per cent), moved from the
//! equinox of the date to that of J2000 with the general precession in longitude. The Earth is
//! the barycentre minus the Moon's share of the way to it (1/82.30057).
//!
//! Positions are `f64` metres from the centre of the Sun (the Sun is the origin: its small motion
//! about the barycentre of the solar system is ignored), in the ecliptic and equinox of J2000 with
//! z to the ecliptic north. Time is seconds since J2000.0 (2000-01-01 12:00, TT taken as TDB). A
//! date out of 1800-2050 is an error value.

use crate::bodies::{AU, Body, Vec3d};
use crate::clock::DAY;

/// The first date there are positions for: 1800-01-01 00:00, seconds since J2000.0.
pub const FIRST_SECONDS: f64 = (2_378_496.5 - JD_J2000) * DAY;
/// The last date there are positions for: 2050-01-01 00:00, seconds since J2000.0.
pub const LAST_SECONDS: f64 = (2_469_807.5 - JD_J2000) * DAY;
/// The Julian date of J2000.0.
pub(crate) const JD_J2000: f64 = 2_451_545.0;
/// Days in a Julian century.
const CENTURY_DAYS: f64 = 36_525.0;
/// Earth masses in the Moon's share of the Earth-Moon pair: the Earth is the barycentre minus the
/// geocentric Moon divided by this.
const EARTH_MOON_MASS_SUM_PER_MOON: f64 = 82.300_57;
/// The general precession in longitude, degrees per Julian century.
const PRECESSION: f64 = 1.396_971_3;
/// The Earth's equatorial radius (km), for the parallax of the Moon.
const EARTH_RADIUS_KM: f64 = 6378.14;
/// The accuracy of the Newton iteration for Kepler's equation, radians.
const KEPLER_TOLERANCE: f64 = 1.0e-12;
/// Newton steps at most (it needs three or four for e below 0.25).
const KEPLER_STEPS: u32 = 30;

/// Why there is no position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EphemerisError {
    /// The date is not between [`FIRST_SECONDS`] and [`LAST_SECONDS`].
    OutOfRange,
    /// The date is not a finite number.
    NotANumber,
}

/// The six elements at J2000 and their rates per century: (value, rate) for a (AU), e, I (degrees),
/// L, perihelion longitude, node longitude (degrees).
struct Elements {
    a: (f64, f64),
    e: (f64, f64),
    inclination: (f64, f64),
    mean_longitude: (f64, f64),
    perihelion: (f64, f64),
    node: (f64, f64),
}

/// The elements of a body that goes round the Sun; `None` for the Sun and the Moon. The Earth's
/// are the Earth-Moon barycentre's.
fn elements(body: Body) -> Option<Elements> {
    match body {
        Body::Sun | Body::Moon => None,
        Body::Mercury | Body::Venus | Body::Earth | Body::Mars => Some(inner_elements(body)),
        _ => Some(outer_elements(body)),
    }
}

/// Builds the elements from their six (value, rate) pairs.
fn pairs(six: [(f64, f64); 6]) -> Elements {
    Elements {
        a: six[0],
        e: six[1],
        inclination: six[2],
        mean_longitude: six[3],
        perihelion: six[4],
        node: six[5],
    }
}

/// The elements of Mercury, Venus, the Earth-Moon barycentre and Mars (anything else: Mars).
fn inner_elements(body: Body) -> Elements {
    pairs(match body {
        Body::Mercury => [
            (0.387_099_27, 0.000_000_37),
            (0.205_635_93, 0.000_019_06),
            (7.004_979_02, -0.005_947_49),
            (252.250_323_50, 149_472.674_111_75),
            (77.457_796_28, 0.160_476_89),
            (48.330_765_93, -0.125_340_81),
        ],
        Body::Venus => [
            (0.723_335_66, 0.000_003_90),
            (0.006_776_72, -0.000_041_07),
            (3.394_676_05, -0.000_788_90),
            (181.979_099_50, 58_517.815_387_29),
            (131.602_467_18, 0.002_683_29),
            (76.679_842_55, -0.277_694_18),
        ],
        Body::Earth => [
            (1.000_002_61, 0.000_005_62),
            (0.016_711_23, -0.000_043_92),
            (-0.000_015_31, -0.012_946_68),
            (100.464_571_66, 35_999.372_449_81),
            (102.937_681_93, 0.323_273_64),
            (0.0, 0.0),
        ],
        _ => [
            (1.523_710_34, 0.000_018_47),
            (0.093_394_10, 0.000_078_82),
            (1.849_691_42, -0.008_131_31),
            (-4.553_432_05, 19_140.302_684_99),
            (-23.943_629_59, 0.444_410_88),
            (49.559_538_91, -0.292_573_43),
        ],
    })
}

/// The elements of the four giant planets (anything else: Neptune).
fn outer_elements(body: Body) -> Elements {
    pairs(match body {
        Body::Jupiter => [
            (5.202_887_00, -0.000_116_07),
            (0.048_386_24, -0.000_132_53),
            (1.304_396_95, -0.001_837_14),
            (34.396_440_51, 3_034.746_127_75),
            (14.728_479_83, 0.212_526_68),
            (100.473_909_09, 0.204_691_06),
        ],
        Body::Saturn => [
            (9.536_675_94, -0.001_250_60),
            (0.053_861_79, -0.000_509_91),
            (2.485_991_87, 0.001_936_09),
            (49.954_244_23, 1_222.493_622_01),
            (92.598_878_31, -0.418_972_16),
            (113.662_424_48, -0.288_677_94),
        ],
        Body::Uranus => [
            (19.189_164_64, -0.001_961_76),
            (0.047_257_44, -0.000_043_97),
            (0.772_637_83, -0.002_429_39),
            (313.238_104_51, 428.482_027_85),
            (170.954_276_30, 0.408_052_81),
            (74.016_925_03, 0.042_405_89),
        ],
        _ => [
            (30.069_922_76, 0.000_262_91),
            (0.008_590_48, 0.000_051_05),
            (1.770_043_47, 0.000_353_72),
            (-55.120_029_69, 218.459_453_25),
            (44.964_762_27, -0.322_414_64),
            (131.784_225_74, -0.005_086_64),
        ],
    })
}

/// `value + rate * centuries`.
fn at(pair: (f64, f64), centuries: f64) -> f64 {
    pair.0 + pair.1 * centuries
}

/// The angle in radians nearest zero for `degrees`.
fn wrap_radians(degrees: f64) -> f64 {
    let turns = degrees / 360.0;
    (turns - turns.round()) * std::f64::consts::TAU
}

/// Solves `E - e sin E = m` for the eccentric anomaly by Newton's method.
fn kepler(m: f64, e: f64) -> f64 {
    let mut big_e = m + e * m.sin();
    for _ in 0..KEPLER_STEPS {
        let step = (big_e - e * big_e.sin() - m) / (1.0 - e * big_e.cos());
        big_e -= step;
        if step.abs() < KEPLER_TOLERANCE {
            break;
        }
    }
    big_e
}

/// The position on the orbit `el` at `centuries`, ecliptic of J2000, metres.
fn on_orbit(el: &Elements, centuries: f64) -> Vec3d {
    let axis = at(el.a, centuries);
    let ecc = at(el.e, centuries);
    let perihelion = at(el.perihelion, centuries);
    let node_degrees = at(el.node, centuries);
    let anomaly = wrap_radians(at(el.mean_longitude, centuries) - perihelion);
    let eccentric = kepler(anomaly, ecc);
    // In the plane of the orbit, perihelion along the first axis.
    let along = axis * (eccentric.cos() - ecc);
    let across = axis * (1.0 - ecc * ecc).sqrt() * eccentric.sin();
    let turn = Turn {
        argument: (perihelion - node_degrees).to_radians(),
        node: node_degrees.to_radians(),
        inclination: at(el.inclination, centuries).to_radians(),
    };
    turn.apply(along, across).scaled(AU)
}

/// The three turns that put the plane of an orbit into the ecliptic.
struct Turn {
    /// Argument of the perihelion, radians.
    argument: f64,
    /// Longitude of the ascending node, radians.
    node: f64,
    /// Inclination, radians.
    inclination: f64,
}

impl Turn {
    /// The ecliptic point of the orbit-plane point (`along`, `across`).
    fn apply(&self, along: f64, across: f64) -> Vec3d {
        let (sin_w, cos_w) = self.argument.sin_cos();
        let (sin_n, cos_n) = self.node.sin_cos();
        let (sin_i, cos_i) = self.inclination.sin_cos();
        Vec3d::new(
            (cos_w * cos_n - sin_w * sin_n * cos_i) * along
                + (-sin_w * cos_n - cos_w * sin_n * cos_i) * across,
            (cos_w * sin_n + sin_w * cos_n * cos_i) * along
                + (-sin_w * sin_n + cos_w * cos_n * cos_i) * across,
            sin_w * sin_i * along + cos_w * sin_i * across,
        )
    }
}

/// `sin` of an argument `degrees = base + rate * t`.
fn sin_of(base: f64, rate: f64, t: f64) -> f64 {
    (base + rate * t).to_radians().sin()
}

/// `cos` of an argument `degrees = base + rate * t`.
fn cos_of(base: f64, rate: f64, t: f64) -> f64 {
    (base + rate * t).to_radians().cos()
}

/// The Moon from the centre of the Earth, ecliptic of J2000, metres.
fn moon_from_earth(t: f64) -> Vec3d {
    let longitude = 218.32 + 481_267.881 * t + 6.29 * sin_of(135.0, 477_198.87, t)
        - 1.27 * sin_of(259.3, -413_335.36, t)
        + 0.66 * sin_of(235.7, 890_534.22, t)
        + 0.21 * sin_of(269.9, 954_397.74, t)
        - 0.19 * sin_of(357.5, 35_999.05, t)
        - 0.11 * sin_of(186.5, 966_404.03, t);
    let latitude = 5.13 * sin_of(93.3, 483_202.02, t) + 0.28 * sin_of(228.2, 960_400.89, t)
        - 0.28 * sin_of(318.3, 6003.15, t)
        - 0.17 * sin_of(217.6, -407_332.21, t);
    let parallax = 0.9508
        + 0.0518 * cos_of(135.0, 477_198.87, t)
        + 0.0095 * cos_of(259.3, -413_335.36, t)
        + 0.0078 * cos_of(235.7, 890_534.22, t)
        + 0.0028 * cos_of(269.9, 954_397.74, t);
    // The longitude of the date, moved to the equinox of J2000.
    let (lon, lat) = (
        (longitude - PRECESSION * t).to_radians(),
        latitude.to_radians(),
    );
    let metres = EARTH_RADIUS_KM / parallax.to_radians().sin() * 1.0e3;
    Vec3d::new(
        metres * lat.cos() * lon.cos(),
        metres * lat.cos() * lon.sin(),
        metres * lat.sin(),
    )
}

/// Whether `seconds` is a finite time inside the range.
fn check(seconds: f64) -> Result<(), EphemerisError> {
    if !seconds.is_finite() {
        return Err(EphemerisError::NotANumber);
    }
    if !(FIRST_SECONDS..=LAST_SECONDS).contains(&seconds) {
        return Err(EphemerisError::OutOfRange);
    }
    Ok(())
}

/// The position of `body` at `seconds` since J2000.0, from the centre of the Sun (the Moon too: it
/// is the Earth's position plus its own from the Earth), in the ecliptic and equinox of J2000.
///
/// # Errors
/// [`EphemerisError::NotANumber`] for a date that is not finite, [`EphemerisError::OutOfRange`]
/// for one before [`FIRST_SECONDS`] or after [`LAST_SECONDS`].
pub fn position(body: Body, seconds: f64) -> Result<Vec3d, EphemerisError> {
    check(seconds)?;
    let t = seconds / (DAY * CENTURY_DAYS);
    Ok(match body {
        Body::Sun => Vec3d::new(0.0, 0.0, 0.0),
        Body::Earth | Body::Moon => earth_or_moon(body, t),
        planet => elements(planet).map_or(Vec3d::new(0.0, 0.0, 0.0), |el| on_orbit(&el, t)),
    })
}

/// The Earth-Moon barycentre at `t` centuries.
fn barycentre_at(t: f64) -> Vec3d {
    on_orbit(&inner_elements(Body::Earth), t)
}

/// The Earth-Moon barycentre at `seconds` since J2000.0, from the Sun, ecliptic of J2000.
///
/// # Errors
/// As [`position`].
pub fn earth_moon_barycentre(seconds: f64) -> Result<Vec3d, EphemerisError> {
    check(seconds)?;
    Ok(barycentre_at(seconds / (DAY * CENTURY_DAYS)))
}

/// The Moon from the centre of the Earth at `seconds` since J2000.0, ecliptic of J2000.
///
/// # Errors
/// As [`position`].
pub fn moon_from_earth_at(seconds: f64) -> Result<Vec3d, EphemerisError> {
    check(seconds)?;
    Ok(moon_from_earth(seconds / (DAY * CENTURY_DAYS)))
}

/// The Earth, or the Moon (the Earth plus the Moon from the Earth), at `t` centuries.
fn earth_or_moon(body: Body, t: f64) -> Vec3d {
    let moon = moon_from_earth(t);
    let barycentre = barycentre_at(t);
    let earth = barycentre.minus(moon.scaled(1.0 / EARTH_MOON_MASS_SUM_PER_MOON));
    if body == Body::Moon {
        earth.plus(moon)
    } else {
        earth
    }
}

/// The tropical period of a body (the Moon: the tropical month), seconds, zero for the Sun: from the rate of its mean
/// longitude.
#[must_use]
pub fn period(body: Body) -> f64 {
    let degrees_per_century = match body {
        Body::Moon => 481_267.881,
        other => elements(other).map_or(0.0, |el| el.mean_longitude.1),
    };
    if degrees_per_century > 0.0 {
        360.0 / degrees_per_century * CENTURY_DAYS * DAY
    } else {
        0.0
    }
}
