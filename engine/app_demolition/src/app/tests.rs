use super::*;

/// What must repeat in a run: the frames and the hash (the frame time never does).
fn outcome(frames: u32, script: bool) -> Result<(u32, u64), RunError> {
    run_null(frames, script).map(|r| (r.frames, r.state_hash))
}

#[test]
fn the_null_run_needs_a_frame_count_and_otherwise_runs() {
    let no_frames = Args {
        null: true,
        ..Args::default()
    };
    assert!(matches!(run(&no_frames), Err(RunError::Failed(_))));
    let args = Args {
        frames: Some(5),
        null: true,
        ..Args::default()
    };
    assert_eq!(run(&args).map(|r| r.frames), Ok(5));
}

#[test]
fn the_shader_asset_follows_the_graphics_api() {
    assert_eq!(asset_for(false), LIT_GLSL);
    assert_eq!(asset_for(true), LIT_SPIRV);
    assert_ne!(LIT_GLSL, LIT_SPIRV);
}

#[test]
fn a_scripted_null_run_is_repeatable_and_follows_its_length() {
    let first = outcome(60, true);
    assert_eq!(first.as_ref().map(|(frames, _)| *frames), Ok(60));
    assert_eq!(first, outcome(60, true));
    assert_ne!(first, outcome(61, true));
}

#[test]
fn the_script_changes_the_world() {
    assert_ne!(outcome(120, true), outcome(120, false));
}

#[test]
fn the_mean_frame_time_is_the_total_over_the_frames_and_zero_for_none() {
    let mut timing = Timing::default();
    assert!(timing.mean_ms().abs() < f64::EPSILON);
    timing.add(Duration::from_millis(10));
    timing.add(Duration::from_millis(20));
    assert!((timing.mean_ms() - 15.0).abs() < 1.0e-9);
}

#[test]
fn a_null_run_reports_a_frame_time() {
    assert!(run_null(10, true).is_ok_and(|r| r.mean_cpu_ms > 0.0));
}
