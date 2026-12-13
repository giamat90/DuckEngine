use super::*;

/// What must repeat in a run: the frames and the hash (the frame time never does).
fn outcome(frames: u32, script: bool) -> Result<(u32, u64), RunError> {
    run_null(Some(frames), &Job::of(script)).map(|r| (r.frames, r.state_hash))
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
    assert!(run_null(Some(10), &Job::of(true)).is_ok_and(|r| r.mean_cpu_ms > 0.0));
}

/// A file name of its own in the temporary folder, for one test.
fn temp_file(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("duck-demolition-{}-{name}.txt", std::process::id()))
}

fn replay_args(path: &Path) -> Args {
    Args {
        null: true,
        replay: Some(path.to_owned()),
        ..Args::default()
    }
}

#[test]
fn a_recorded_run_replays_to_the_same_hash() -> Result<(), RunError> {
    let path = temp_file("round-trip");
    let job = Job {
        record: Some(path.clone()),
        ..Job::of(true)
    };
    let played = run_null(Some(400), &job)?;
    let replayed = run(&replay_args(&path))?;
    let _ = std::fs::remove_file(&path);
    assert!(played.verdict.is_none());
    assert_eq!(replayed.state_hash, played.state_hash);
    assert!(replayed.verdict.is_some_and(|v| v.agrees()));
    assert!(replayed.frames > 400, "the shots are frames of their own");
    Ok(())
}

#[test]
fn a_replay_with_another_hash_is_reported_as_differing() -> Result<(), RunError> {
    let path = temp_file("tampered");
    run_null(
        Some(100),
        &Job {
            record: Some(path.clone()),
            ..Job::of(true)
        },
    )?;
    let text = std::fs::read_to_string(&path).map_err(failed)?;
    let hash = text.lines().last().unwrap_or("");
    std::fs::write(&path, text.replace(hash, "hash 0000000000000001")).map_err(failed)?;
    let replayed = run(&replay_args(&path));
    let _ = std::fs::remove_file(&path);
    assert!(replayed?.verdict.is_some_and(|v| !v.agrees()));
    Ok(())
}

#[test]
fn a_replay_that_cannot_be_read_is_a_failure_that_names_the_file() {
    let missing = temp_file("missing");
    let error = run(&replay_args(&missing));
    assert!(
        matches!(&error, Err(RunError::Failed(m)) if m.contains("missing")),
        "{error:?}"
    );
    let path = temp_file("garbage");
    assert!(std::fs::write(&path, "not a replay\n").is_ok());
    let error = run(&replay_args(&path));
    let _ = std::fs::remove_file(&path);
    assert!(matches!(error, Err(RunError::Failed(_))));
}

#[test]
fn a_file_over_the_limit_is_refused_without_being_read_whole() {
    let path = temp_file("huge");
    assert!(std::fs::write(&path, vec![b'x'; MAX_FILE_BYTES * 10]).is_ok());
    let text = read_text(&path);
    let _ = std::fs::remove_file(&path);
    assert!(
        matches!(&text, Err(RunError::Failed(m)) if m.contains("longer")),
        "{text:?}"
    );
}

#[test]
fn a_record_that_cannot_be_written_is_a_failure() {
    let job = Job {
        record: Some(temp_file("no-such-folder").join("deeper").join("file.txt")),
        ..Job::of(true)
    };
    assert!(matches!(run_null(Some(3), &job), Err(RunError::Failed(_))));
}

#[test]
fn a_run_can_start_on_another_level() -> Result<(), RunError> {
    let job = Job {
        level: Some(3),
        ..Job::of(true)
    };
    let report = run_null(Some(5), &job)?;
    assert!(report.standing.to_string().contains("level 4 WRECKER"));
    let bad = Job {
        level: Some(9),
        ..Job::of(true)
    };
    assert!(matches!(run_null(Some(3), &bad), Err(RunError::Failed(_))));
    Ok(())
}

#[test]
fn the_level_of_the_command_line_is_counted_from_one_and_the_game_from_zero() -> Result<(), RunError>
{
    let first = Args::parse(["--level".to_owned(), "1".to_owned()])
        .map_err(|e| RunError::Failed(e.to_string()))?;
    assert_eq!(job_of(&first)?.level, Some(0));
    assert_eq!(job_of(&Args::default())?.level, None);
    let path = temp_file("level-record");
    let job = Job {
        level: Some(3),
        record: Some(path.clone()),
        ..Job::of(true)
    };
    run_null(Some(5), &job)?;
    let text = std::fs::read_to_string(&path).map_err(|e| RunError::Failed(e.to_string()))?;
    let _ = std::fs::remove_file(&path);
    assert!(text.contains("level 3"), "{text}");
    Ok(())
}
