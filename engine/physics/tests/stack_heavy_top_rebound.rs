//! Card 8-64: why a heavy box dropped on a stack settles worse with `SolverConfig::STIFF_CONTACTS`
//! than with the default (three boxes, ratio 10, from 2 m, 3D: `stack_mass_ratio_more.rs` pins
//! the default at least 3 of 5 offsets settled and the preset fewer; measured 4 and 0). Measured on 2026-11-30, Windows x86-64, 3D,
//! release and dev profiles, unit boxes on a floor, the top box `top` times as dense as the others
//! and dropped 2 m (its centre starts 2 m above its resting centre), no sleeping. The peak is the
//! highest upward speed of the top in steps 30 to 90, which includes any later bounce.
//!
//! What the numbers say: the heavy top rebounds from the impact. With the default solver it leaves
//! the stack at 1.6 m/s, with the preset at 3.6 m/s (0.65 m high), and then comes down again off
//! the axis. The rebound is the heavy-on-light property of the soft contact (equal densities give
//! 0.9 m/s with either solver), it grows with the contact stiffness (0.2 m/s at 30 Hz to 3.6 at
//! 120), falls with more relax passes and sub-steps, and needs a light box between the top and the
//! floor (a heavy box dropped on the floor alone does not rebound). These are observations of
//! one scene, not promises: a pin that moves is a finding to report, not a bound to loosen.

use base::math::Vec3;
use physics::core::{PhysicsError, SolverConfig};
use physics::d3;

const DT: f32 = 1.0 / 60.0;
const DROP: f32 = 2.0;
/// The steps in which the impact and the rebound happen (the top reaches the stack at step 38).
const FROM_STEP: u32 = 30;
const TO_STEP: u32 = 90;

const DEFAULT: SolverConfig = SolverConfig::DEFAULT;
const STIFF: SolverConfig = SolverConfig::STIFF_CONTACTS;

/// A column of `boxes` unit boxes of density `bottom` with a top box of density `top` dropped
/// from `DROP` metres above it; the peak upward speed of the top box after the impact.
fn rebound(solver: SolverConfig, boxes: u8, bottom: f32, top: f32) -> Result<f32, PhysicsError> {
    let mut world = d3::World::new(d3::WorldConfig {
        max_bodies: 16,
        gravity: d3::STANDARD_GRAVITY,
        max_pairs: 64,
        broadphase_margin: d3::DEFAULT_BROADPHASE_MARGIN,
        max_manifolds: 64,
        max_joints: 0,
        speculative_margin: d3::DEFAULT_SPECULATIVE_MARGIN,
        solver,
        sleep: d3::SleepConfig::DISABLED,
    })?;
    world.create_body(&d3::BodyDesc::new(
        d3::BodyKind::Static,
        Vec3::new(0.0, -0.5, 0.0),
        d3::Shape3::Box {
            half_extents: Vec3::new(200.0, 0.5, 200.0),
        },
    ))?;
    let shape = d3::Shape3::Box {
        half_extents: Vec3::splat(0.5),
    };
    for level in 0..boxes {
        world.create_body(&d3::BodyDesc {
            density: bottom,
            ..d3::BodyDesc::new(
                d3::BodyKind::Dynamic,
                Vec3::new(0.0, 0.5 + f32::from(level), 0.0),
                shape,
            )
        })?;
    }
    let height = f32::from(boxes) + 0.5 + DROP;
    let thrown = world.create_body(&d3::BodyDesc {
        density: top,
        ..d3::BodyDesc::new(d3::BodyKind::Dynamic, Vec3::new(0.0, height, 0.0), shape)
    })?;
    let mut peak = 0.0_f32;
    for step in 0..TO_STEP {
        world.step(DT)?;
        if step >= FROM_STEP {
            peak = peak.max(world.body(thrown)?.linear_velocity().y);
        }
    }
    Ok(peak)
}

fn with(solver: SolverConfig, change: impl Fn(&mut SolverConfig)) -> SolverConfig {
    let mut changed = solver;
    change(&mut changed);
    changed
}

#[test]
fn the_heavy_top_of_three_rebounds_at_3_to_4_2_metres_per_second_with_the_preset_and_at_1_to_2_2_with_the_default()
-> Result<(), PhysicsError> {
    let default = rebound(DEFAULT, 2, 1.0, 10.0)?;
    let stiff = rebound(STIFF, 2, 1.0, 10.0)?;
    assert!((1.0..2.2).contains(&default), "default {default}");
    assert!((3.0..4.2).contains(&stiff), "preset {stiff}");
    Ok(())
}

#[test]
fn the_rebound_grows_with_the_contact_stiffness() -> Result<(), PhysicsError> {
    let at = |hertz: f32| rebound(with(STIFF, |s| s.contact_hertz = hertz), 2, 1.0, 10.0);
    let peaks = [at(30.0)?, at(60.0)?, at(90.0)?, at(120.0)?];
    assert!(peaks[0] < 0.6, "{peaks:?}");
    assert!(
        peaks.windows(2).all(|pair| pair[1] > pair[0] + 0.3),
        "{peaks:?}"
    );
    Ok(())
}

#[test]
fn more_relax_passes_or_sub_steps_lower_the_rebound_of_the_preset() -> Result<(), PhysicsError> {
    let relax = |passes: u32| rebound(with(STIFF, |s| s.relax_iterations = passes), 2, 1.0, 10.0);
    let [one, two, four] = [relax(1)?, relax(2)?, relax(4)?];
    assert!(one > two + 0.3 && two > four + 0.5, "{one} {two} {four}");
    let sixteen = rebound(with(STIFF, |s| s.sub_steps = 16), 2, 1.0, 10.0)?;
    assert!(sixteen < two - 0.5, "{sixteen} against {two}");
    Ok(())
}

#[test]
fn a_heavy_box_dropped_on_the_floor_alone_does_not_rebound_and_on_a_light_box_it_does()
-> Result<(), PhysicsError> {
    assert!(rebound(STIFF, 0, 1.0, 10.0)? < 0.2);
    assert!(rebound(STIFF, 1, 1.0, 10.0)? > 2.0);
    Ok(())
}

#[test]
fn equal_densities_rebound_under_1_2_with_either_solver_and_a_heavy_top_far_more_with_the_preset()
-> Result<(), PhysicsError> {
    for density in [1.0, 10.0] {
        let default = rebound(DEFAULT, 1, density, density)?;
        let stiff = rebound(STIFF, 1, density, density)?;
        assert!(
            default < 1.2 && stiff < 1.2,
            "density {density}: {default} {stiff}"
        );
    }
    let (default, stiff) = (
        rebound(DEFAULT, 1, 1.0, 10.0)?,
        rebound(STIFF, 1, 1.0, 10.0)?,
    );
    assert!(stiff > 2.5 * default, "{default} against {stiff}");
    // The default rebounds too when the top is heavy: not only the preset has the property.
    assert!(rebound(DEFAULT, 1, 1.0, 5.0)? > 1.5);
    Ok(())
}
