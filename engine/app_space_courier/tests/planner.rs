//! Card 9-32 (S3): the planner of the fictional efficient drive (choice C1): accelerate towards
//! the place where the target will be, flip at half the time, brake to rest there. Sun gravity and
//! the starting speed are ignored.
//!
//! **Tolerance, stated before measuring:** the ship's end point must be within 1 km of the target's
//! position at the arrival time (the planner iterates to about 1 m; 1 km is 1e-8 of an AU).

use app_space_courier::bodies::{Body, Vec3d};
use app_space_courier::ephemeris::{EphemerisError, FIRST_SECONDS, LAST_SECONDS, position};
use app_space_courier::planner::{
    DEFAULT_ACCELERATION, Departure, Drive, PlanError, plan, plan_from, plan_to_point,
    plan_to_target,
};

const DAY: f64 = 86_400.0;
const KM: f64 = 1.0e3;

fn drive(acceleration: f64) -> Drive {
    Drive {
        acceleration,
        exhaust_speed: 1.0e6,
        wet_mass: 150.0,
        gas: 150.0,
    }
}

fn near(a: f64, b: f64, relative: f64) -> bool {
    (a - b).abs() <= relative * a.abs().max(b.abs()).max(f64::MIN_POSITIVE)
}

#[test]
fn a_fixed_target_takes_two_root_distance_over_acceleration() -> Result<(), PlanError> {
    // d = a T^2 / 4, so T = 2 sqrt(d / a): 1e9 m at 0.1 m/s^2 is 2e5 s.
    let p = plan_to_point(
        Vec3d::new(0.0, 0.0, 0.0),
        Vec3d::new(1.0e9, 0.0, 0.0),
        1000.0,
        &drive(0.1),
    )?;
    assert!(near(p.arrive - p.depart, 2.0e5, 1.0e-12));
    assert!(near(p.distance, 1.0e9, 1.0e-12));
    assert!(near(p.peak_speed, 0.1 * 1.0e5, 1.0e-12));
    assert!(near(p.flip, p.depart + 1.0e5, 1.0e-12));
    Ok(())
}

#[test]
fn the_path_accelerates_flips_and_stops_at_the_target() -> Result<(), PlanError> {
    let from = Vec3d::new(1.0e9, 2.0e9, -3.0e8);
    let to = Vec3d::new(1.0e9, 5.0e9, -3.0e8);
    let p = plan_to_point(from, to, 0.0, &drive(0.1))?;
    let half = (p.arrive - p.depart) / 2.0;
    // Before the flip: 0.5 a t^2 along the line; at the flip: half the distance; at the end: there.
    let t = half / 2.0;
    let along = 0.5 * 0.1 * t * t;
    assert!(near(
        p.position_at(p.depart + t).minus(from).length(),
        along,
        1.0e-9
    ));
    assert!(near(
        p.position_at(p.flip).minus(from).length(),
        p.distance / 2.0,
        1.0e-9
    ));
    assert!(p.position_at(p.arrive).minus(to).length() < 1.0e-3);
    assert!(near(p.speed_at(p.flip), p.peak_speed, 1.0e-12));
    // The braking half mirrors the accelerating half: at three quarters of the time the ship is
    // d - a (T/4)^2 / 2 along and has the speed a T / 4, braking.
    let three_quarters = p.depart + 1.5 * half;
    let left = half / 2.0;
    assert!(near(
        p.position_at(three_quarters).minus(from).length(),
        p.distance - 0.5 * 0.1 * left * left,
        1.0e-9
    ));
    assert!(near(p.speed_at(three_quarters), 0.1 * left, 1.0e-9));
    assert!(near(
        p.speed_at(p.depart + t),
        p.speed_at(three_quarters),
        1.0e-9
    ));
    // No jump at the flip.
    let eps = 1.0e-3;
    assert!(
        p.position_at(p.flip - eps)
            .minus(p.position_at(p.flip + eps))
            .length()
            < 2.0 * p.peak_speed * eps
    );
    assert!(p.speed_at(p.depart).abs() < 1.0e-12 && p.speed_at(p.arrive).abs() < 1.0e-9);
    // Outside the flight the ship is at its start or its end, at rest.
    assert!(p.position_at(p.depart - 5.0).minus(from).length() < 1.0e-3);
    assert!(p.position_at(p.arrive + 5.0).minus(to).length() < 1.0e-3);
    Ok(())
}

#[test]
fn a_target_moving_away_is_met_where_it_will_be() -> Result<(), PlanError> {
    // The target is at x = 1e9 + 1e3 t (1 km/s away); the ship starts at the origin at t = 0.
    let target = |t: f64| Some(Vec3d::new(1.0e9 + 1.0e3 * t, 0.0, 0.0));
    let p = plan_to_target(Vec3d::new(0.0, 0.0, 0.0), 0.0, target, &drive(0.1))?;
    // a T^2 / 4 = 1e9 + 1e3 T is 0.025 T^2 - 1e3 T - 1e9 = 0: its positive root.
    let (a, b, c): (f64, f64, f64) = (0.025, -1.0e3, -1.0e9);
    let root = (-b + (b * b - 4.0 * a * c).sqrt()) / (2.0 * a);
    assert!(
        near(p.arrive - p.depart, root, 1.0e-9),
        "{} against {root}",
        p.arrive
    );
    assert!(p.position_at(p.arrive).minus(p.to).length() < KM);
    assert!(target(p.arrive).is_some_and(|at| at.minus(p.to).length() < 1.0e-3));
    Ok(())
}

#[test]
fn earth_to_mars_arrives_at_mars_not_where_mars_was() -> Result<(), String> {
    let err = |e: PlanError| format!("{e:?}");
    // Mars near its opposition of 2020-10-13 (JD 2459136.0), a little before.
    let depart = (2_459_100.0 - 2_451_545.0) * DAY;
    let p = plan(Body::Earth, Body::Mars, depart, &Drive::standard()).map_err(err)?;
    let mars_then = position(Body::Mars, p.arrive).map_err(|e| format!("{e:?}"))?;
    let mars_at_start = position(Body::Mars, depart).map_err(|e| format!("{e:?}"))?;
    assert!(p.position_at(p.arrive).minus(mars_then).length() < KM);
    // The trip is the one the ship can fly: a T^2 / 4 is the distance to Mars at the arrival.
    let trip = p.arrive - p.depart;
    let covered = 0.25 * Drive::standard().acceleration * trip * trip;
    assert!((covered - p.distance).abs() < KM);
    // Aiming at where Mars was would miss by millions of km: the lead is the point of the planner.
    assert!(mars_then.minus(mars_at_start).length() > 1.0e9);
    // Weeks, as the note says (0.05 m/s^2 over about 0.5 AU).
    let days = (p.arrive - p.depart) / DAY;
    assert!((20.0..30.0).contains(&days), "{days} days");
    // The start is the Earth where it is at departure.
    let earth = position(Body::Earth, depart).map_err(|e| format!("{e:?}"))?;
    assert!(p.position_at(p.depart).minus(earth).length() < KM);
    Ok(())
}

#[test]
fn the_same_request_gives_the_same_bits() -> Result<(), PlanError> {
    let a = plan(Body::Earth, Body::Moon, 1.0e8, &Drive::standard())?;
    let b = plan(Body::Earth, Body::Moon, 1.0e8, &Drive::standard())?;
    assert_eq!(a.arrive.to_bits(), b.arrive.to_bits());
    assert_eq!(a.gas_used.to_bits(), b.gas_used.to_bits());
    assert_eq!(a, b);
    Ok(())
}

#[test]
fn gas_follows_the_rocket_equation() -> Result<(), PlanError> {
    // dv = a T = 0.1 * 2e5 = 2e4 m/s; gas = m (1 - exp(-dv / ve)) with ve = 1e6 and m = 150 kg.
    let p = plan_to_point(
        Vec3d::new(0.0, 0.0, 0.0),
        Vec3d::new(1.0e9, 0.0, 0.0),
        0.0,
        &drive(0.1),
    )?;
    let expected = 150.0 * (1.0 - (-2.0e4_f64 / 1.0e6).exp());
    assert!(
        near(p.gas_used, expected, 1.0e-9),
        "{} against {expected}",
        p.gas_used
    );
    // A slower drive over the same distance takes longer but needs less dv (2 sqrt(a d)): less gas.
    let slow = plan_to_point(
        Vec3d::new(0.0, 0.0, 0.0),
        Vec3d::new(1.0e9, 0.0, 0.0),
        0.0,
        &drive(0.01),
    )?;
    assert!(slow.gas_used < p.gas_used && slow.arrive > p.arrive);
    Ok(())
}

#[test]
fn requests_that_cannot_be_flown_are_error_values() {
    let zero = Vec3d::new(0.0, 0.0, 0.0);
    let far = Vec3d::new(1.0e9, 0.0, 0.0);
    for bad in [0.0, -0.1, f64::NAN, f64::INFINITY] {
        assert_eq!(
            plan_to_point(zero, far, 0.0, &drive(bad)),
            Err(PlanError::BadDrive),
            "{bad}"
        );
    }
    let mut broken = drive(0.1);
    broken.exhaust_speed = 0.0;
    assert_eq!(
        plan_to_point(zero, far, 0.0, &broken),
        Err(PlanError::BadDrive)
    );
    assert_eq!(
        plan(Body::Mars, Body::Mars, 0.0, &Drive::standard()),
        Err(PlanError::SameBody)
    );
    assert_eq!(
        plan_to_point(zero, far, f64::NAN, &drive(0.1)),
        Err(PlanError::NotANumber)
    );
    // Not enough gas: 1 kg for about 20 kg of need.
    let mut thin = drive(0.1);
    thin.gas = 1.0;
    let marsish = Vec3d::new(5.0e10, 0.0, 0.0);
    match plan_to_point(zero, marsish, 0.0, &thin) {
        Err(PlanError::InsufficientGas { needed, available }) => {
            assert!(needed > 1.0 && near(available, 1.0, 1.0e-12));
        }
        other => panic!("{other:?}"),
    }
    // A date outside the ephemeris, and a trip that would end after 2050.
    assert_eq!(
        plan(
            Body::Earth,
            Body::Mars,
            FIRST_SECONDS - 1.0,
            &Drive::standard()
        ),
        Err(PlanError::Ephemeris(EphemerisError::OutOfRange))
    );
    assert_eq!(
        plan(
            Body::Earth,
            Body::Neptune,
            LAST_SECONDS - DAY,
            &Drive::standard()
        ),
        Err(PlanError::NoArrival)
    );
    assert_eq!(
        plan(Body::Earth, Body::Mars, f64::NAN, &Drive::standard()),
        Err(PlanError::Ephemeris(EphemerisError::NotANumber))
    );
}

#[test]
fn a_target_that_outruns_the_ship_is_never_reached() {
    // The target flees at 1e5 m/s; the ship at 0.0001 m/s^2 never catches it inside the search.
    let flee = |t: f64| Some(Vec3d::new(1.0e9 + 1.0e5 * t, 0.0, 0.0));
    assert_eq!(
        plan_to_target(Vec3d::new(0.0, 0.0, 0.0), 0.0, flee, &drive(1.0e-4)),
        Err(PlanError::NoArrival)
    );
    // A target that vanishes (no position any more) is not reached either.
    let gone = |t: f64| (t < 10.0).then(|| Vec3d::new(1.0e9, 0.0, 0.0));
    assert_eq!(
        plan_to_target(Vec3d::new(0.0, 0.0, 0.0), 0.0, gone, &drive(0.1)),
        Err(PlanError::NoArrival)
    );
}

#[test]
fn the_standard_drive_flies_earth_to_mars_in_weeks_with_gas_to_spare() -> Result<(), PlanError> {
    assert!(near(DEFAULT_ACCELERATION, 0.05, 1.0e-12));
    let d = Drive::standard();
    assert!(near(d.acceleration, DEFAULT_ACCELERATION, 1.0e-12));
    let depart = (2_459_100.0 - 2_451_545.0) * DAY;
    let p = plan(Body::Earth, Body::Mars, depart, &d)?;
    let days = (p.arrive - p.depart) / DAY;
    assert!((20.0..30.0).contains(&days), "{days} days");
    assert!(
        p.gas_used > 10.0 && p.gas_used <= d.gas,
        "{} kg",
        p.gas_used
    );
    // The farthest trip of the same drive needs more gas than the tank holds.
    let far = plan(
        Body::Earth,
        Body::Mars,
        (2_459_100.0 + 400.0 - 2_451_545.0) * DAY,
        &d,
    );
    assert!(
        matches!(far, Err(PlanError::InsufficientGas { .. })),
        "{far:?}"
    );
    Ok(())
}

#[test]
fn a_point_at_the_start_is_reached_at_once_and_a_target_coming_closer_sooner()
-> Result<(), PlanError> {
    let zero = Vec3d::new(0.0, 0.0, 0.0);
    let here = plan_to_point(zero, zero, 5.0, &drive(0.1))?;
    assert!(here.arrive.to_bits() == 5.0_f64.to_bits() && here.gas_used.abs() < f64::MIN_POSITIVE);
    assert!(here.position_at(7.0).minus(zero).length() < f64::MIN_POSITIVE);
    assert!(here.speed_at(5.0).abs() < f64::MIN_POSITIVE);
    // A target coming at 1 km/s is met sooner than a fixed one at the same distance.
    let coming = |t: f64| Some(Vec3d::new(1.0e9 - 1.0e3 * t, 0.0, 0.0));
    let fixed = plan_to_point(zero, Vec3d::new(1.0e9, 0.0, 0.0), 0.0, &drive(0.1))?;
    let met = plan_to_target(zero, 0.0, coming, &drive(0.1))?;
    assert!(met.arrive < fixed.arrive);
    assert!(coming(met.arrive).is_some_and(|at| at.minus(met.to).length() < 1.0e-3));
    Ok(())
}

#[test]
fn values_that_are_not_numbers_and_unusable_drives_are_error_values() {
    let zero = Vec3d::new(0.0, 0.0, 0.0);
    let nan = |_: f64| Some(Vec3d::new(f64::NAN, 0.0, 0.0));
    assert_eq!(
        plan_to_target(zero, 0.0, nan, &drive(0.1)),
        Err(PlanError::NoArrival)
    );
    let start = Vec3d::new(f64::NAN, 0.0, 0.0);
    assert_eq!(
        plan_to_point(start, zero, 0.0, &drive(0.1)),
        Err(PlanError::NotANumber)
    );
    let mut heavy = drive(0.1);
    heavy.gas = heavy.wet_mass + 1.0;
    assert_eq!(
        plan_to_point(zero, zero, 0.0, &heavy),
        Err(PlanError::BadDrive)
    );
    let mut mass = drive(0.1);
    mass.wet_mass = 0.0;
    assert_eq!(
        plan_to_point(zero, zero, 0.0, &mass),
        Err(PlanError::BadDrive)
    );
    // An empty tank is a drive, and a trip needs gas: an error value of its own.
    let mut empty = drive(0.1);
    empty.gas = 0.0;
    let far = Vec3d::new(1.0e9, 0.0, 0.0);
    assert!(matches!(
        plan_to_point(zero, far, 0.0, &empty),
        Err(PlanError::InsufficientGas { .. })
    ));
    // A drive too weak to go 1e9 m inside ten years: 2 sqrt(1e9 / 1e-12) s is 6e10 s.
    assert_eq!(
        plan_to_point(zero, far, 0.0, &drive(1.0e-12)),
        Err(PlanError::NoArrival)
    );
}

#[test]
fn a_ship_leaving_the_earth_for_the_moon_keeps_the_earths_speed() -> Result<(), PlanError> {
    let depart = (2_461_389.0 - 2_451_545.0) * DAY;
    let p = plan(Body::Earth, Body::Moon, depart, &Drive::standard())?;
    // The thrust crosses the Earth-Moon distance (about 3.8e8 m), not the 5e9 m the Earth itself
    // moves in the two days; 2 sqrt(3.8e8 / 0.05) s is about 2 days.
    assert!((3.3e8..4.3e8).contains(&p.distance), "{}", p.distance);
    let days = (p.arrive - p.depart) / DAY;
    assert!((1.5..2.5).contains(&days), "{days} days");
    assert!(
        p.drift.length() > 2.5e4 && p.drift.length() < 3.5e4,
        "{}",
        p.drift.length()
    );
    // The ship meets the Moon and is with the Earth at the start.
    let moon = position(Body::Moon, p.arrive).map_err(PlanError::Ephemeris)?;
    assert!(p.position_at(p.arrive).minus(moon).length() < KM);
    let earth = position(Body::Earth, depart).map_err(PlanError::Ephemeris)?;
    assert!(p.position_at(p.depart).minus(earth).length() < KM);
    // Half way through, the ship is still within a few Moon distances of the Earth's own place.
    let earth_mid = position(Body::Earth, p.flip).map_err(PlanError::Ephemeris)?;
    assert!(p.position_at(p.flip).minus(earth_mid).length() < 1.0e9);
    Ok(())
}

#[test]
fn a_target_that_drifts_with_the_ship_is_reached_in_the_closed_form_time() -> Result<(), PlanError>
{
    // The ship starts with 3e4 m/s along y; the target keeps that speed and is 1e9 m ahead on x:
    // in the drifting frame it is a fixed target, so T = 2 sqrt(d / a) = 2e5 s.
    let v = Vec3d::new(0.0, 3.0e4, 0.0);
    let from = Vec3d::new(1.0e10, 0.0, 0.0);
    let target = |t: f64| Some(Vec3d::new(1.1e10, 3.0e4 * t, 0.0));
    let departure = Departure {
        point: from,
        velocity: v,
        time: 500.0,
    };
    let p = plan_from(&departure, |t| target(t - 500.0), &drive(0.1))?;
    assert!(near(p.arrive - p.depart, 2.0e5, 1.0e-12));
    assert!(near(p.distance, 1.0e9, 1.0e-12));
    // Half way: drifted by v T / 2 and 1e9 / 2 along x.
    let half = p.position_at(p.flip);
    let expected = Vec3d::new(1.0e10 + 5.0e8, 3.0e4 * 1.0e5, 0.0);
    assert!(half.minus(expected).length() < 1.0);
    // The speed figures are relative to the drifting frame.
    assert!(near(p.peak_speed, 0.1 * 1.0e5, 1.0e-12));
    Ok(())
}

#[test]
fn a_velocity_that_is_not_a_number_is_an_error_value_and_the_range_end_still_plans() {
    let zero = Vec3d::new(0.0, 0.0, 0.0);
    let bad = Departure {
        point: zero,
        velocity: Vec3d::new(f64::NAN, 0.0, 0.0),
        time: 0.0,
    };
    assert_eq!(
        plan_from(&bad, |_| Some(Vec3d::new(1.0e9, 0.0, 0.0)), &drive(0.1)),
        Err(PlanError::NotANumber)
    );
    // Two days before the end of the ephemeris the velocity is taken backwards; the Moon run
    // still fits (the trip is two days and the target needs positions until its end).
    let near_end = LAST_SECONDS - 10.0 * DAY;
    assert!(plan(Body::Earth, Body::Moon, near_end, &Drive::standard()).is_ok());
    assert!(plan(Body::Earth, Body::Moon, LAST_SECONDS, &Drive::standard()).is_err());
}
