//! Dev-time benchmark of the physics crate (card 4-22). Prints the environment and markdown
//! tables: workload W1 (the pyramid, one thread), the 3D scene catalogue (card 8-12), the work counters, the scaling scene on the
//! work-stealing pool at 1, 2, 4 and 6 workers, and the scheduler overhead. Report only: no
//! threshold is applied to a time, and the exit code is non-zero only when an argument is bad or
//! a measurement could not run.
//!
//! Run: `cargo run --release -p tools_physics_bench` (a full report takes several minutes).
//! Instruction counting helpers: `icount-workload`, `icount-parse`, `icount-spread` (see `USAGE`).
//! Not part of the engine.

use physics::d2::SolverExecution;
use std::process::ExitCode;
use tools_physics_bench::pile3d::{BALL_SPEED, PILE_ROWS, PILE_STEPS, measure_pile};
use tools_physics_bench::scene3d::{Scene3, run_scene3};
use tools_physics_bench::spread3d::{FAST_SPEED, SPREAD_CUBES, SPREAD_ROWS, measure_spread};
use tools_physics_bench::swarm3d::{SWARM_BODIES, SWARMS, measure_swarm};
use tools_physics_bench::{
    BenchError, Command, GateFeasibility, Measured, Options, USAGE, WorkCounters, counters_header,
    counters_row, gate_feasibility, icount_workload, measure_scene3, measure_w1, overhead_table,
    parse, parse_instructions, pile_header, pile_row, relative_spread, run_overhead, run_scaling,
    run_scaling3, run_scene, scaling_table, scene3_header, scene3_row, scene3_timed_header,
    scene3_timed_row, spread_header, spread_row, stability_table, swarm_header, swarm_row,
    w1_header, w1_row,
};

fn environment(options: &Options) {
    let cpus = std::thread::available_parallelism().map_or(0, std::num::NonZero::get);
    println!("# tools_physics_bench (card 4-22)\n");
    println!(
        "- machine: {} {}, {cpus} logical CPUs (run with the power plan and load stated by the person who ran it)",
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    if cfg!(debug_assertions) {
        println!("- BUILD: DEBUG. The times below are meaningless; build with --release.");
    } else {
        println!("- build: release");
    }
    if options.below_protocol() {
        println!(
            "- WARNING: fewer than 30 timed iterations asked for: below the measurement protocol."
        );
    }
    println!(
        "- solver: default 4 sub-steps, 1 relax pass; sleeping off for the timed rows (a sleeping pyramid stops costing); one warm-up pass discarded"
    );
    println!("- the wall times are report only; the work counters do not vary with the machine\n");
}

fn w1_section(options: &Options) -> Result<(), BenchError> {
    println!("## W1: pyramid, one thread\n");
    let off = measure_w1(
        options.rows,
        options.steps,
        options.iters,
        &SolverExecution::SERIAL,
        false,
    )?;
    let on = measure_w1(
        options.rows,
        options.steps,
        options.iters,
        &SolverExecution::SERIAL,
        true,
    )?;
    println!("{}", w1_header());
    println!(
        "{}",
        w1_row(
            "W1, sleeping off",
            options.rows,
            options.steps,
            options.iters,
            &off
        )
    );
    println!(
        "{}",
        w1_row(
            "W1, sleeping on",
            options.rows,
            options.steps,
            options.iters,
            &on
        )
    );
    println!();
    counters_section(&off, &on);
    Ok(())
}

/// Pyramid sizes of the stability sweep (rows): 55, 210, 465 and 990 boxes.
const SWEEP_ROWS: [u8; 4] = [10, 20, 30, 44];

fn stability_section(options: &Options) -> Result<(), BenchError> {
    println!(
        "## W1 stability by size (one run each, {} steps, sleeping off)
",
        options.steps
    );
    let mut runs = Vec::new();
    for rows in SWEEP_ROWS {
        runs.push((
            rows,
            run_scene(rows, options.steps, &SolverExecution::SERIAL, false)?,
        ));
    }
    println!("{}", stability_table(&runs));
    Ok(())
}

fn counters_section(off: &Measured, on: &Measured) {
    println!("## Work counters (totals over the run, deterministic)\n");
    println!("{}", counters_header());
    println!("{}", counters_row("W1, sleeping off", &off.run.counters));
    println!("{}", counters_row("W1, sleeping on", &on.run.counters));
    println!();
    if !(off.run.complete && on.run.complete) {
        println!("WARNING: the pair or manifold list overflowed, work was dropped.\n");
    }
}

fn scaling_section(options: &Options) -> Result<(), BenchError> {
    println!("## Scaling: the pyramid on the work-stealing pool\n");
    println!(
        "{} rows, {} steps, {} timed iterations per row; efficiency = time at 1 worker / (N x time at N workers), same solver path; chunk 32.\n",
        options.rows, options.scale_steps, options.scale_iters
    );
    let rows = run_scaling(options.rows, options.scale_steps, options.scale_iters)?;
    print!("{}", scaling_table(&rows, rows.first().map(|row| row.hash)));
    println!();
    Ok(())
}

fn overhead_section(options: &Options) -> Result<(), BenchError> {
    println!("## Scheduler overhead: one fork-join call\n");
    println!(
        "{} calls per repetition, {} timed repetitions; inline = no threads (the floor).\n",
        options.calls, options.reps
    );
    print!(
        "{}",
        overhead_table(&run_overhead(options.calls, options.reps)?)
    );
    Ok(())
}

fn scenes3d_section(options: &Options) -> Result<(), BenchError> {
    println!(
        "## 3D scenes: stability and determinism catalogue
"
    );
    println!(
        "{} steps per scene, serial, sleeping on; the hash is the replay hash; one run each.
",
        options.steps
    );
    println!("{}", scene3_header());
    for scene in Scene3::ALL {
        let run = run_scene3(scene, options.steps, &SolverExecution::SERIAL, true)?;
        println!("{}", scene3_row(scene, options.steps, &run));
    }
    println!();
    Ok(())
}

fn timed3d_section(options: &Options) -> Result<(), BenchError> {
    println!(
        "## 3D scenes timed (serial scalar solver, sleeping off)
"
    );
    println!(
        "{} steps per iteration, {} timed iterations, one warm-up run discarded.
",
        options.steps, options.iters
    );
    println!("{}", scene3_timed_header());
    for scene in Scene3::ALL.into_iter().chain([Scene3::LargePyramid]) {
        let measured = measure_scene3(
            scene,
            options.steps,
            options.iters,
            &SolverExecution::SERIAL,
            false,
        )?;
        println!(
            "{}",
            scene3_timed_row(scene, options.steps, options.iters, &measured)
        );
    }
    println!();
    Ok(())
}

/// Steps per iteration of a swarm row: the swarm flies off, so it is timed over a short run.
const SWARM_STEPS: u32 = 30;

fn swarm_section(options: &Options) -> Result<(), BenchError> {
    println!(
        "## 3D time of impact: a fast swarm (card 9-78)
"
    );
    println!(
        "{SWARM_BODIES} unit boxes in a block, zero gravity, all at one speed along x; serial, sleeping off; {SWARM_STEPS} steps per iteration, {} timed iterations, one warm-up run discarded. The time of impact follows a body above 60 m/s (one metre a step).
",
        options.iters
    );
    println!("{}", swarm_header());
    for swarm in SWARMS {
        let measured = measure_swarm(swarm, SWARM_STEPS, options.iters)?;
        println!(
            "{}",
            swarm_row(swarm, SWARM_STEPS, options.iters, &measured)
        );
    }
    println!();
    Ok(())
}

/// The rows of the pile table for runs of `steps` steps.
fn pile_rows(steps: u32, options: &Options) -> Result<(), BenchError> {
    for pile in PILE_ROWS {
        let measured = measure_pile(pile, steps, options.iters)?;
        println!("{}", pile_row(pile, steps, options.iters, &measured));
        if !measured.run.complete {
            println!(
                "WARNING: the pair or manifold list overflowed, work was dropped.
"
            );
        }
    }
    Ok(())
}

fn pile_section(options: &Options) -> Result<(), BenchError> {
    println!(
        "## 3D time of impact: a hit pile (card 9-108)
"
    );
    println!(
        "A lattice of unit cubes in touch hit on one face by fast balls ({BALL_SPEED} m/s along x), so the time of impact holds back many bodies that are not followed; zero gravity, serial, sleeping off; {} timed iterations per row, one warm-up run discarded. The cost is mostly in the first steps, so each pile is timed over a whole run and over its first {} steps alone (card 9-111); the mean column sees a cost in a few steps, the median does not.
",
        options.iters,
        PILE_STEPS[1]
    );
    println!("{}", pile_header());
    for steps in PILE_STEPS {
        pile_rows(steps, options)?;
    }
    println!();
    Ok(())
}

fn spread_section(options: &Options) -> Result<(), BenchError> {
    println!(
        "## 3D time of impact: a spread swarm (card 9-97)
"
    );
    println!(
        "{SPREAD_CUBES} unit cubes at rest, 3 m apart in a lattice, and fast balls ({FAST_SPEED} m/s along x, in the lanes between the cubes, so nothing meets); zero gravity, serial, sleeping off; {SWARM_STEPS} steps per iteration, {} timed iterations, one warm-up run discarded. The row with no fast ball is the floor of the cubes alone; the rows below it show what following the balls adds.
",
        options.iters
    );
    println!("{}", spread_header());
    for spread in SPREAD_ROWS {
        let measured = measure_spread(spread, SWARM_STEPS, options.iters)?;
        println!(
            "{}",
            spread_row(spread, SWARM_STEPS, options.iters, &measured)
        );
        if !measured.run.complete {
            println!(
                "WARNING: the pair or manifold list overflowed, work was dropped.
"
            );
        }
    }
    println!();
    Ok(())
}

/// The scenes with enough contacts per colour for a pool to matter.
const SCALED: [Scene3; 2] = [Scene3::LargePyramid, Scene3::MixedPile];

fn scaling3d_section(options: &Options) -> Result<(), BenchError> {
    println!(
        "## 3D scaling: the heavier scenes on the work-stealing pool
"
    );
    for scene in SCALED {
        println!(
            "### {} ({} bodies, {} steps, {} timed iterations per row; chunk 32)
",
            scene.name(),
            scene.bodies(),
            options.scale_steps,
            options.scale_iters
        );
        let rows = run_scaling3(scene, options.scale_steps, options.scale_iters)?;
        print!("{}", scaling_table(&rows, rows.first().map(|row| row.hash)));
        println!();
    }
    Ok(())
}

fn report(options: &Options) -> Result<(), BenchError> {
    environment(options);
    w1_section(options)?;
    stability_section(options)?;
    scenes3d_section(options)?;
    timed3d_section(options)?;
    swarm_section(options)?;
    spread_section(options)?;
    pile_section(options)?;
    scaling_section(options)?;
    scaling3d_section(options)?;
    overhead_section(options)
}

fn workload(rows: u8, steps: u32) -> Result<(), BenchError> {
    let (counters, hash) = icount_workload(rows, steps)?;
    let WorkCounters {
        steps,
        pairs,
        manifolds,
        constraints_solved,
        ..
    } = counters;
    println!(
        "icount-workload rows={rows} steps={steps} pairs={pairs} manifolds={manifolds} solved={constraints_solved} hash={hash:016x}"
    );
    Ok(())
}

fn parse_file(tool: tools_physics_bench::Tool, path: &str) -> Result<(), String> {
    let text = std::fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))?;
    let count = parse_instructions(tool, &text).map_err(|error| format!("{path}: {error:?}"))?;
    println!("{count}");
    Ok(())
}

fn spread(counts: &[u64]) {
    match relative_spread(counts) {
        Some(spread) => {
            let verdict = match gate_feasibility(spread) {
                GateFeasibility::Feasible => {
                    "feasible (noise <= 0.5%: warn 5% and fail 10% are readable)"
                }
                GateFeasibility::Marginal => {
                    "marginal (noise <= 5%: only the 10% fail band is readable)"
                }
                GateFeasibility::Infeasible => "infeasible (noise > 5%)",
            };
            println!(
                "runs={} spread={:.4}% gate: {verdict}",
                counts.len(),
                spread * 100.0
            );
        }
        None => println!("no spread: need two counts and a smallest above zero"),
    }
}

fn run(command: Command) -> Result<(), String> {
    match command {
        Command::Report(options) => report(&options).map_err(|error| error.to_string()),
        Command::IcountWorkload { rows, steps } => {
            workload(rows, steps).map_err(|error| error.to_string())
        }
        Command::IcountParse { tool, path } => parse_file(tool, &path),
        Command::IcountSpread(counts) => {
            spread(&counts);
            Ok(())
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let outcome = parse(&args).and_then(run);
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            eprintln!("{USAGE}");
            ExitCode::FAILURE
        }
    }
}
