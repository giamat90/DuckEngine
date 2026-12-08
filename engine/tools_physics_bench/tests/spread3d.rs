//! The spread swarm of the 3D benchmark (card 9-97): many bodies spread out and a few fast ones,
//! to time how the time of impact grows with the bodies it does not touch.

use tools_physics_bench::spread3d::{
    FAST_SPEED, SPREAD_ROWS, Spread, measure_spread, run_spread, spread_moves,
};

type Failure = Box<dyn std::error::Error>;

#[test]
fn the_spread_has_3375_cubes_and_rows_from_none_to_300_fast_balls() {
    assert_eq!(Spread::new(0).bodies(), 3375);
    assert_eq!(Spread::new(30).bodies(), 3405);
    // Card 9-98: the last rows start the balls in the middle of the lattice, the last of them
    // with a ground slab 40 km wide under it.
    let rows = SPREAD_ROWS.map(|row| (row.fast, row.mid_block, row.slab));
    assert_eq!(
        rows,
        [
            (0, false, false),
            (1, false, false),
            (30, false, false),
            (300, false, false),
            (300, true, false),
            (300, true, true),
        ]
    );
    assert_eq!(Spread::new(300).on_a_slab().bodies(), 3676);
}

#[test]
fn the_balls_fly_through_the_lanes_and_the_cubes_stay_where_they_are() -> Result<(), Failure> {
    // 30 steps is the length of a report row: a ball flies 85 m, past the 42 m of the lattice.
    const STEPS: u32 = 30;
    let flown = FAST_SPEED * 30.0 / 60.0;
    for row in SPREAD_ROWS {
        assert!(run_spread(row, STEPS)?.complete, "{row:?}");
        let moves = spread_moves(row, STEPS)?;
        // The cubes rest in zero gravity: nothing met, so nothing moved any of them.
        assert!(moves.cubes_most < 1e-6, "{row:?}: {moves:?}");
        if row.fast > 0 {
            // Every ball, not only one, flew its whole way: none was held back or deflected.
            let off = |got: f32| (got - flown).abs() / flown;
            assert!(
                off(moves.balls_least) < 1e-5 && off(moves.balls_most) < 1e-5,
                "{row:?}: {moves:?}, expected {flown}"
            );
        }
    }
    Ok(())
}

#[test]
fn a_spread_replays_the_same_and_is_timed_per_step() -> Result<(), Failure> {
    let row = Spread::new(30);
    assert_eq!(run_spread(row, 3)?.hash, run_spread(row, 3)?.hash);
    assert_ne!(
        run_spread(row, 3)?.hash,
        run_spread(Spread::new(1), 3)?.hash
    );
    // The same balls over a slab are another world, with another hash, and replay as well.
    let slab = Spread::new(30).in_the_middle().on_a_slab();
    assert_eq!(run_spread(slab, 3)?.hash, run_spread(slab, 3)?.hash);
    assert_ne!(
        run_spread(slab, 3)?.hash,
        run_spread(Spread::new(30).in_the_middle(), 3)?.hash
    );
    let measured = measure_spread(row, 3, 2).map_err(|error| error.to_string())?;
    assert_eq!(measured.samples, 6);
    assert!(measured.time.min > 0.0);
    Ok(())
}
