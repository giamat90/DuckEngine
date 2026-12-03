//! The fast swarm of the 3D benchmark (card 9-78): a block of boxes in zero gravity, all moving
//! at one speed, to time what the time of impact costs when every body is followed.

use tools_physics_bench::swarm3d::{SWARM_BODIES, SWARMS, Swarm, measure_swarm, run_swarm};

type Failure = Box<dyn std::error::Error>;

#[test]
fn the_swarm_has_216_boxes_and_rows_below_and_above_the_follow_limit() {
    assert_eq!(SWARM_BODIES, 216);
    // 60 m/s is the follow limit at 60 Hz (one metre a step).
    assert!(SWARMS.iter().any(|swarm| swarm.speed < 60.0));
    assert!(SWARMS.iter().any(|swarm| swarm.speed > 180.0));
    assert!(SWARMS.iter().any(|swarm| swarm.gap == 0.0));
    assert!(SWARMS.iter().any(|swarm| swarm.gap > 0.0));
}

#[test]
fn a_swarm_moves_as_one_block_and_nothing_slows_it() -> Result<(), Failure> {
    for swarm in SWARMS {
        let run = run_swarm(swarm, 5)?;
        assert!(run.complete, "{swarm:?}");
        // Every box moved its whole way: no pair met, nothing was held back (a hold-back keeps a
        // fraction of a step, at least 1e-3 of the way at 30 m/s; the bound is rounding).
        let moved = swarm.speed * 5.0 / 60.0;
        let off = |got: f32| (got - moved).abs() / moved;
        assert!(
            off(run.least_moved) < 1e-5 && off(run.most_moved) < 1e-5,
            "{swarm:?}: {} to {} m, expected {moved}",
            run.least_moved,
            run.most_moved
        );
    }
    Ok(())
}

#[test]
fn a_swarm_replays_the_same_and_is_timed_per_step() -> Result<(), Failure> {
    let swarm = Swarm {
        speed: 250.0,
        gap: 0.05,
    };
    assert_eq!(run_swarm(swarm, 3)?.hash, run_swarm(swarm, 3)?.hash);
    let measured = measure_swarm(swarm, 3, 2).map_err(|error| error.to_string())?;
    assert_eq!(measured.samples, 6);
    assert!(measured.time.min > 0.0);
    Ok(())
}
