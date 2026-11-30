//! Card 8-72: a 3D body whose principal axes of inertia are not its local axes. The body keeps a
//! diagonal inverse inertia and, opt-in, a rotation `inertia_frame` from the principal axes to the
//! body frame; the default is the identity, which keeps every other scene bit for bit.
//!
//! The reference is a body of the same inertia written the old way: a box of half extents
//! (0.5, 1, 0.25) has the inverse moments of a box of half extents (1, 0.5, 0.25) turned a quarter
//! turn about z, so the second box with `inertia_frame` = that quarter turn has the same tensor
//! in its body frame as the first without it. Free of contacts, the two must move the same way.

use base::math::{Quat, Vec3};
use physics::core::PhysicsError;
use physics::d3::{
    BodyDesc, BodyHandle, BodyKind, DEFAULT_BROADPHASE_MARGIN, DEFAULT_SPECULATIVE_MARGIN, Shape3,
    SleepConfig, SolverConfig, World, WorldConfig,
};

const DT: f32 = 1.0 / 240.0;
const HALF: Vec3 = Vec3::new(0.5, 1.0, 0.25);
/// The same box with x and y swapped.
const HALF_SWAPPED: Vec3 = Vec3::new(1.0, 0.5, 0.25);

/// A third turn about (1, 1, 1): x goes to y, y to z, z to x. Unlike the quarter turn it is not its
/// own inverse, so a frame applied the wrong way round shows.
fn third_turn() -> Result<Quat, PhysicsError> {
    Quat::from_axis_angle(Vec3::new(1.0, 1.0, 1.0), 2.0 * std::f32::consts::FRAC_PI_3)
        .ok_or(PhysicsError::NotFinite)
}

/// Half extents (x, y, z) of a box and of the box with the same tensor once the third turn is
/// applied: the extents go round by one place.
const HALF_ROUND: Vec3 = Vec3::new(0.25, 0.5, 1.0);

fn quarter_turn_about_z() -> Result<Quat, PhysicsError> {
    Quat::from_axis_angle(Vec3::Z, std::f32::consts::FRAC_PI_2).ok_or(PhysicsError::NotFinite)
}

fn world(gyroscopic: bool) -> Result<World, PhysicsError> {
    World::new(WorldConfig {
        max_bodies: 4,
        gravity: Vec3::ZERO,
        max_pairs: 16,
        broadphase_margin: DEFAULT_BROADPHASE_MARGIN,
        max_manifolds: 16,
        max_joints: 0,
        speculative_margin: DEFAULT_SPECULATIVE_MARGIN,
        solver: SolverConfig {
            gyroscopic,
            ..SolverConfig::DEFAULT
        },
        sleep: SleepConfig::DISABLED,
    })
}

fn body(
    w: &mut World,
    half: Vec3,
    frame: Quat,
    turn: Quat,
    spin: Vec3,
) -> Result<BodyHandle, PhysicsError> {
    let mut desc = BodyDesc::new(
        BodyKind::Dynamic,
        Vec3::ZERO,
        Shape3::Box { half_extents: half },
    );
    desc.inertia_frame = frame;
    desc.rotation = turn;
    desc.angular_velocity = spin;
    w.create_body(&desc)
}

fn tilt() -> Result<Quat, PhysicsError> {
    Quat::from_axis_angle(Vec3::new(1.0, 2.0, 0.5), 0.7).ok_or(PhysicsError::NotFinite)
}

/// Two bodies of one tensor, one written the old way and one with a frame, side by side in a world
/// each (so they never touch), run for `steps` steps; returns the largest difference of their
/// angular velocity and of their orientation (the four components) over the run.
fn run_pair(gyroscopic: bool, steps: u32, torque: Vec3) -> Result<(f32, f32), PhysicsError> {
    let swap = (HALF, HALF_SWAPPED, quarter_turn_about_z()?);
    let round = (HALF_ROUND, HALF, third_turn()?);
    let (first, second) = (
        run_one(gyroscopic, steps, torque, swap)?,
        run_one(gyroscopic, steps, torque, round)?,
    );
    Ok((first.0.max(second.0), first.1.max(second.1)))
}

/// One pair: the box `(old, framed, frame)` written the old way and with the frame.
fn run_one(
    gyroscopic: bool,
    steps: u32,
    torque: Vec3,
    (half_old, half_framed, frame): (Vec3, Vec3, Quat),
) -> Result<(f32, f32), PhysicsError> {
    let spin = Vec3::new(1.0, 4.0, 0.5);
    let mut old = world(gyroscopic)?;
    let plain = body(&mut old, half_old, Quat::IDENTITY, tilt()?, spin)?;
    // The swapped box turned about z has the spin of the first in its own axes, so it starts from
    // the same orientation and the same world spin.
    let mut framed = world(gyroscopic)?;
    let turned = body(&mut framed, half_framed, frame, tilt()?, spin)?;
    let (mut spin_gap, mut turn_gap) = (0.0_f32, 0.0_f32);
    for _ in 0..steps {
        old.apply_torque(plain, torque)?;
        framed.apply_torque(turned, torque)?;
        old.step(DT)?;
        framed.step(DT)?;
        let (first, second) = (old.body(plain)?, framed.body(turned)?);
        spin_gap = spin_gap.max((first.angular_velocity() - second.angular_velocity()).length());
        let (left, right): (Quat, Quat) = (first.rotation(), second.rotation());
        turn_gap = turn_gap.max(
            (left.x - right.x).abs()
                + (left.y - right.y).abs()
                + (left.z - right.z).abs()
                + (left.w - right.w).abs(),
        );
    }
    Ok((spin_gap, turn_gap))
}

#[test]
fn a_torque_turns_a_framed_body_as_the_old_body_of_the_same_tensor() -> Result<(), PhysicsError> {
    let (spin_gap, turn_gap) = run_pair(false, 120, Vec3::new(3.0, -1.0, 2.0))?;
    assert!(spin_gap < 1.0e-4, "spin differs by {spin_gap}");
    assert!(turn_gap < 1.0e-4, "orientation differs by {turn_gap}");
    Ok(())
}

#[test]
fn the_gyroscopic_term_follows_the_frame() -> Result<(), PhysicsError> {
    let (spin_gap, turn_gap) = run_pair(true, 480, Vec3::ZERO)?;
    assert!(spin_gap < 1.0e-3, "spin differs by {spin_gap}");
    assert!(turn_gap < 1.0e-3, "orientation differs by {turn_gap}");
    Ok(())
}

#[test]
fn the_frame_is_not_a_no_op_the_unframed_swapped_box_moves_differently() -> Result<(), PhysicsError>
{
    // The swapped box without the frame has the swapped tensor: it must differ from the old body,
    // or the two tests above would pass with a frame that does nothing.
    let spin = Vec3::new(1.0, 4.0, 0.5);
    let torque = Vec3::new(3.0, -1.0, 2.0);
    let mut old = world(false)?;
    let reference = body(&mut old, HALF, Quat::IDENTITY, tilt()?, spin)?;
    let mut swapped = world(false)?;
    let unframed = body(&mut swapped, HALF_SWAPPED, Quat::IDENTITY, tilt()?, spin)?;
    for _ in 0..120 {
        old.apply_torque(reference, torque)?;
        swapped.apply_torque(unframed, torque)?;
        old.step(DT)?;
        swapped.step(DT)?;
    }
    let gap = (old.body(reference)?.angular_velocity()
        - swapped.body(unframed)?.angular_velocity())
    .length();
    assert!(gap > 0.05, "gap {gap}");
    Ok(())
}

#[test]
fn the_default_frame_is_the_identity_and_changes_nothing() -> Result<(), PhysicsError> {
    let desc = BodyDesc::new(
        BodyKind::Dynamic,
        Vec3::ZERO,
        Shape3::Box { half_extents: HALF },
    );
    assert_eq!(desc.inertia_frame, Quat::IDENTITY);
    let mut a = world(false)?;
    let mut b = world(false)?;
    let ha = body(
        &mut a,
        HALF,
        Quat::IDENTITY,
        tilt()?,
        Vec3::new(1.0, 4.0, 0.5),
    )?;
    let hb = body(
        &mut b,
        HALF,
        Quat::IDENTITY,
        tilt()?,
        Vec3::new(1.0, 4.0, 0.5),
    )?;
    assert_eq!(a.state_hash(), b.state_hash());
    assert_eq!(a.body(ha)?.inertia_frame(), Quat::IDENTITY);
    assert_eq!(b.body(hb)?.inertia_frame(), Quat::IDENTITY);
    Ok(())
}

#[test]
fn a_frame_changes_the_state_hash() -> Result<(), PhysicsError> {
    let mut a = world(false)?;
    let mut b = world(false)?;
    body(&mut a, HALF, Quat::IDENTITY, Quat::IDENTITY, Vec3::ZERO)?;
    body(
        &mut b,
        HALF,
        quarter_turn_about_z()?,
        Quat::IDENTITY,
        Vec3::ZERO,
    )?;
    assert_ne!(a.state_hash(), b.state_hash());
    Ok(())
}

#[test]
fn a_frame_that_is_not_a_unit_rotation_is_refused() -> Result<(), PhysicsError> {
    for bad in [
        Quat::new(0.0, 0.0, 0.0, 0.0),
        Quat::new(f32::NAN, 0.0, 0.0, 1.0),
        Quat::new(0.0, 0.0, 0.0, 2.0),
    ] {
        let mut w = world(false)?;
        let mut desc = BodyDesc::new(
            BodyKind::Dynamic,
            Vec3::ZERO,
            Shape3::Box { half_extents: HALF },
        );
        desc.inertia_frame = bad;
        assert!(w.create_body(&desc).is_err(), "{bad:?} accepted");
    }
    Ok(())
}
