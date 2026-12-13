//! The hit pile of the 3D benchmark (card 9-108): cubes in touch and fast balls that fly into one
//! face of them, to time what the time of impact costs when many bodies are held back.

use tools_physics_bench::pile3d::{
    PILE_ROWS, PILE_STEPS, Pile, cubes_moved, measure_pile, run_pile,
};

type Failure = Box<dyn std::error::Error>;

#[test]
fn a_pile_has_its_cubes_and_its_balls() {
    assert_eq!(Pile { side: 6, balls: 36 }.bodies(), 252);
    let rows = PILE_ROWS.map(|row| (row.side, row.balls, row.bodies()));
    assert_eq!(rows, [(6, 36, 252), (10, 10, 1010), (10, 100, 1100)]);
}

#[test]
fn the_balls_hit_the_pile_and_move_it() -> Result<(), Failure> {
    for row in PILE_ROWS {
        let run = run_pile(row, 6)?;
        assert!(run.complete, "{row:?}");
        // A ball flies 30 m in six steps, so `most_moved` alone would pass with no hit at all. A
        // cube in touch in zero gravity stays where it is unless a hit reached it, so any move of
        // the cubes (the least row: 0.45 m) shows that the balls hit the pile.
        let moved = cubes_moved(row, 6)?;
        assert!(moved > 0.1, "{row:?}: the cubes moved only {moved}");
    }
    Ok(())
}

#[test]
fn a_pile_replays_the_same_and_is_timed_per_step() -> Result<(), Failure> {
    let row = PILE_ROWS[0];
    assert_eq!(run_pile(row, 3)?.hash, run_pile(row, 3)?.hash);
    assert_ne!(run_pile(row, 3)?.hash, run_pile(row, 4)?.hash);
    let measured = measure_pile(row, 3, 2).map_err(|error| error.to_string())?;
    assert_eq!(measured.samples, 6);
    assert!(measured.time.min > 0.0);
    Ok(())
}

#[test]
fn a_pile_is_timed_over_a_whole_run_and_over_its_first_steps() -> Result<(), Failure> {
    // The cost of the time of impact sits in the first steps of a hit pile (card 9-111), which a
    // mean over a long run dilutes: the first steps are timed on their own.
    assert!(
        0 < PILE_STEPS[1] && PILE_STEPS[1] < PILE_STEPS[0],
        "{PILE_STEPS:?}"
    );
    let row = PILE_ROWS[0];
    for steps in PILE_STEPS {
        let measured = measure_pile(row, steps, 2).map_err(|error| error.to_string())?;
        assert_eq!(measured.samples, 2 * steps as usize);
    }
    Ok(())
}
