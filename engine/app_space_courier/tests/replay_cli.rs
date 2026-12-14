//! Card 9-169: `--record FILE` and `--replay FILE` on the command line, and the files they write
//! and read, run on the Null device.

use app_space_courier::app::run;
use app_space_courier::cli::{
    Args, ArgsError, EXIT_FAILED, EXIT_OK, EXIT_USAGE, Report, RunError, execute,
};
use app_space_courier::eva::Outcome;
use app_space_courier::replay::{MAX_FILE_BYTES, Replay, Verdict};
use std::path::{Path, PathBuf};

fn words(args: &[&str]) -> Vec<String> {
    args.iter().map(|s| (*s).to_owned()).collect()
}

/// A path in the temp folder that only this test uses.
fn temp(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("duck-courier-{}-{name}.txt", std::process::id()))
}

fn path_of(path: &Path) -> &str {
    path.to_str().unwrap_or("")
}

#[test]
fn the_command_line_takes_a_file_to_record_and_a_file_to_replay() {
    assert_eq!(
        Args::parse(words(&["--null", "--frames", "5", "--record", "a.txt"])),
        Ok(Args {
            null: true,
            frames: Some(5),
            record: Some(PathBuf::from("a.txt")),
            ..Args::default()
        })
    );
    // A replay runs to its own end: `--null` needs no frame count with it.
    assert_eq!(
        Args::parse(words(&["--null", "--replay", "b.txt"])),
        Ok(Args {
            null: true,
            replay: Some(PathBuf::from("b.txt")),
            ..Args::default()
        })
    );
    assert_eq!(
        Args::parse(words(&["--record"])),
        Err(ArgsError::MissingPath("--record"))
    );
    assert_eq!(
        Args::parse(words(&["--replay"])),
        Err(ArgsError::MissingPath("--replay"))
    );
}

#[test]
fn a_replay_cannot_be_mixed_with_anything_that_would_change_the_flight() {
    for other in [&["--demo"][..], &["--record", "c.txt"], &["--frames", "9"]] {
        let mut args = vec!["--replay", "d.txt"];
        args.extend_from_slice(other);
        assert_eq!(
            Args::parse(words(&args)),
            Err(ArgsError::ReplayAlone),
            "{other:?}"
        );
    }
}

fn report(verdict: Option<Verdict>) -> Report {
    Report {
        frames: 10,
        state_hash: 1,
        mean_cpu_ms: 0.0,
        flight: Outcome::Flying,
        gas: 5.0,
        verdict,
        delivery: None,
    }
}

#[test]
fn a_replay_that_ends_on_another_hash_exits_with_one() {
    let same = Verdict {
        steps: (10, 10),
        hash: (1, 1),
    };
    let other = Verdict {
        steps: (10, 10),
        hash: (1, 2),
    };
    let ok = execute(words(&[]), |_| Ok(report(Some(same))));
    assert_eq!(ok.code, EXIT_OK);
    assert!(ok.message.contains("replay ok"), "{}", ok.message);
    let bad = execute(words(&[]), |_| Ok(report(Some(other))));
    assert_eq!(bad.code, EXIT_FAILED);
    assert!(bad.message.contains("replay differs"), "{}", bad.message);
    let none = execute(words(&[]), |_| Ok(report(None)));
    assert_eq!(none.code, EXIT_OK);
    assert!(!none.message.contains("replay"), "{}", none.message);
    let usage = execute(words(&["--replay"]), |_| Ok(report(None)));
    assert_eq!(usage.code, EXIT_USAGE);
}

fn record_demo(path: &Path, frames: u32) -> Result<Report, RunError> {
    run(&Args {
        null: true,
        frames: Some(frames),
        record: Some(path.to_path_buf()),
        ..Args::default()
    })
}

fn replay_file(path: &Path) -> Result<Report, RunError> {
    run(&Args {
        null: true,
        replay: Some(path.to_path_buf()),
        ..Args::default()
    })
}

fn text_of(result: Result<Report, RunError>) -> String {
    result.err().map(|e| e.to_string()).unwrap_or_default()
}

#[test]
fn a_recorded_run_replays_from_its_file_to_the_same_hash() -> Result<(), String> {
    let path = temp("roundtrip");
    let flown = record_demo(&path, 400).map_err(|e| e.to_string())?;
    let replayed = replay_file(&path).map_err(|e| e.to_string())?;
    let verdict = replayed.verdict.ok_or("no verdict")?;
    assert!(verdict.agrees(), "{verdict}");
    assert_eq!(replayed.state_hash, flown.state_hash);
    assert_eq!(replayed.frames, 400, "one step a frame");
    assert!(flown.verdict.is_none());
    let outcome = execute(words(&["--null", "--replay", path_of(&path)]), run);
    assert_eq!(outcome.code, EXIT_OK, "{}", outcome.message);
    let _ = std::fs::remove_file(&path);
    Ok(())
}

#[test]
fn a_replay_with_a_wrong_hash_is_a_failure_with_the_difference_said() -> Result<(), String> {
    let path = temp("wrong-hash");
    record_demo(&path, 100).map_err(|e| e.to_string())?;
    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let replay = Replay::parse(&text).map_err(|e| e.to_string())?;
    let wrong = Replay {
        hash: replay.hash ^ 1,
        ..replay
    };
    std::fs::write(&path, wrong.to_text()).map_err(|e| e.to_string())?;
    let outcome = execute(words(&["--null", "--replay", path_of(&path)]), run);
    assert_eq!(outcome.code, EXIT_FAILED);
    assert!(
        outcome.message.contains("replay differs"),
        "{}",
        outcome.message
    );
    let _ = std::fs::remove_file(&path);
    Ok(())
}

#[test]
fn a_file_that_cannot_be_a_replay_is_an_error_not_a_flight() -> Result<(), String> {
    let missing = temp("missing");
    assert!(text_of(replay_file(&missing)).contains("cannot open"));
    let junk = temp("junk");
    std::fs::write(&junk, "hello\n").map_err(|e| e.to_string())?;
    assert!(text_of(replay_file(&junk)).contains("not a space courier replay"));
    let big = temp("big");
    std::fs::write(&big, "x".repeat(MAX_FILE_BYTES + 1)).map_err(|e| e.to_string())?;
    assert!(text_of(replay_file(&big)).contains("longer than a replay can be"));
    let binary = temp("binary");
    std::fs::write(&binary, [0xff_u8, 0xfe, 0x00]).map_err(|e| e.to_string())?;
    assert!(text_of(replay_file(&binary)).contains("not text"));
    for path in [junk, big, binary] {
        let _ = std::fs::remove_file(path);
    }
    Ok(())
}

#[test]
fn a_record_that_cannot_be_written_is_an_error() {
    let nowhere = std::env::temp_dir()
        .join(format!(
            "duck-courier-{}-no-such-folder",
            std::process::id()
        ))
        .join("x.txt");
    assert!(text_of(record_demo(&nowhere, 5)).contains("cannot write"));
}
