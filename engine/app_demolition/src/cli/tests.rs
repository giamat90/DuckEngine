use super::*;

fn words(args: &[&str]) -> Vec<String> {
    args.iter().map(|a| (*a).to_owned()).collect()
}

#[test]
fn the_arguments_are_read() {
    assert_eq!(Args::parse(words(&[])), Ok(Args::default()));
    assert_eq!(
        Args::parse(words(&["--null", "--frames", "5", "--script"])),
        Ok(Args {
            frames: Some(5),
            null: true,
            vulkan: false,
            script: true,
            ..Args::default()
        })
    );
    assert_eq!(
        Args::parse(words(&["--vulkan", "--frames", "9"])).map(|a| (a.vulkan, a.frames)),
        Ok((true, Some(9)))
    );
}

#[test]
fn bad_arguments_are_refused() {
    assert_eq!(
        Args::parse(words(&["--fast"])),
        Err(ArgsError::Unknown("--fast".to_owned()))
    );
    assert_eq!(
        Args::parse(words(&["--frames"])),
        Err(ArgsError::MissingValue)
    );
    for bad in ["0", "-3", "x", "1000001"] {
        assert_eq!(
            Args::parse(words(&["--frames", bad])),
            Err(ArgsError::BadValue(bad.to_owned()))
        );
    }
    assert_eq!(
        Args::parse(words(&["--null"])),
        Err(ArgsError::NullNeedsFrames)
    );
    assert_eq!(
        Args::parse(words(&["--null", "--vulkan", "--frames", "2"])),
        Err(ArgsError::VulkanWithNull)
    );
}

fn standing() -> Standing {
    Standing {
        level: 1,
        name: "WALL",
        result: crate::level::Outcome::Won,
        down: (211, 210),
    }
}

#[test]
fn a_run_gives_a_message_and_a_failure_an_exit_code() {
    let ok = execute(words(&["--null", "--frames", "3"]), |_| {
        Ok(Report {
            frames: 3,
            state_hash: 0xabc,
            mean_cpu_ms: 1.234,
            verdict: None,
            sound: SoundReport::Off,
            standing: standing(),
        })
    });
    assert_eq!(ok.code, EXIT_OK);
    assert_eq!(
        ok.message,
        "drew 3 frames, state hash 0000000000000abc, mean CPU frame 1.23 ms, sound off\nlevel 2 WALL: won, 211/210 boxes down"
    );
    let usage = execute(words(&["--nope"]), |_| unreachable!("not run"));
    assert_eq!(usage.code, EXIT_USAGE);
    assert!(usage.message.contains("usage: app_demolition"));
    let failed = execute(words(&[]), |_| Err(RunError::Failed("boom".to_owned())));
    assert_eq!(failed.code, EXIT_FAILED);
}

#[test]
fn record_and_replay_take_a_file_name() {
    let args = Args::parse(words(&["--null", "--frames", "5", "--record", "game.txt"]));
    assert_eq!(args.map(|a| a.record), Ok(Some(PathBuf::from("game.txt"))));
    let args = Args::parse(words(&["--null", "--replay", "game.txt"]));
    assert_eq!(args.map(|a| a.replay), Ok(Some(PathBuf::from("game.txt"))));
    for flag in ["--record", "--replay"] {
        assert!(matches!(
            Args::parse(words(&[flag])),
            Err(ArgsError::MissingPath(_))
        ));
        assert!(matches!(
            Args::parse(words(&[flag, ""])),
            Err(ArgsError::MissingPath(_))
        ));
    }
}

#[test]
fn a_replay_stands_alone() {
    for other in [
        &["--script"][..],
        &["--record", "b.txt"],
        &["--frames", "9"],
    ] {
        let mut args = words(&["--replay", "a.txt"]);
        args.extend(words(other));
        assert_eq!(Args::parse(args), Err(ArgsError::ReplayAlone), "{other:?}");
    }
}

#[test]
fn a_replay_that_ends_on_another_hash_is_a_failure_and_says_so() {
    let verdict = |hash| Verdict {
        steps: (10, 10),
        hash: (0xaa, hash),
    };
    let report = |verdict| Report {
        frames: 12,
        state_hash: 0xaa,
        mean_cpu_ms: 0.5,
        verdict: Some(verdict),
        sound: SoundReport::Off,
        standing: standing(),
    };
    let ok = execute(words(&["--replay", "a.txt"]), |_| Ok(report(verdict(0xaa))));
    assert_eq!(ok.code, EXIT_OK);
    assert!(ok.message.contains("replay ok"), "{}", ok.message);
    let bad = execute(words(&["--replay", "a.txt"]), |_| Ok(report(verdict(0xbb))));
    assert_eq!(bad.code, EXIT_FAILED);
    assert!(bad.message.contains("replay differs"), "{}", bad.message);
}

#[test]
fn a_level_is_one_of_the_levels_there_are_counted_from_one() {
    assert_eq!(Args::parse(words(&[])).map(|a| a.level), Ok(None));
    assert_eq!(
        Args::parse(words(&["--level", "4"])).map(|a| a.level),
        Ok(Some(4))
    );
    let last = crate::level::LEVELS.len().to_string();
    assert!(Args::parse(words(&["--level", &last])).is_ok());
    for bad in ["0", "5", "-1", "two", ""] {
        assert_eq!(
            Args::parse(words(&["--level", bad])),
            Err(ArgsError::BadLevel(bad.to_owned())),
            "{bad}"
        );
    }
    assert_eq!(
        Args::parse(words(&["--level"])),
        Err(ArgsError::MissingValue)
    );
}

#[test]
fn a_replay_brings_its_own_level() {
    assert_eq!(
        Args::parse(words(&["--replay", "a.txt", "--level", "2"])),
        Err(ArgsError::ReplayAlone)
    );
}
