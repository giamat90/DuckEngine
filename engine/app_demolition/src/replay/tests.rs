use super::*;

fn sample() -> Replay {
    Replay {
        level: 0,
        steps: 600,
        shots: vec![
            Shot {
                step: 30,
                aim: Aim::new(0.0, 0.1, 35.0),
            },
            Shot {
                step: 330,
                aim: Aim::new(0.15, 0.25, 30.0),
            },
        ],
        hash: 0xa2fa_5e12_f3fc_b51d,
    }
}

fn text_with(change: impl Fn(&str) -> String) -> String {
    change(&sample().to_text())
}

#[test]
fn a_replay_written_and_read_is_the_same_replay() {
    let replay = sample();
    assert_eq!(Replay::parse(&replay.to_text()), Ok(replay));
}

#[test]
fn a_replay_without_shots_is_a_replay() {
    let replay = Replay {
        shots: Vec::new(),
        steps: 0,
        ..sample()
    };
    assert_eq!(Replay::parse(&replay.to_text()), Ok(replay));
}

#[test]
fn the_text_is_the_documented_one() {
    let text = sample().to_text();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[0], "duck-demolition-replay 1");
    assert_eq!(lines[1], "level 0");
    assert_eq!(lines[2], "steps 600");
    assert!(lines[3].starts_with("shot 30 "));
    assert_eq!(lines.last().copied(), Some("hash a2fa5e12f3fcb51d"));
}

#[test]
fn every_value_survives_to_the_last_bit() {
    let aim = Aim::new(0.123_456_79, 0.234_567_9, 31.415_926);
    let replay = Replay {
        shots: vec![Shot { step: 7, aim }],
        ..sample()
    };
    let back = Replay::parse(&replay.to_text()).map(|r| r.shots[0].aim);
    assert_eq!(back, Ok(aim));
}

#[test]
fn a_wrong_header_or_version_is_refused() {
    assert_eq!(
        Replay::parse(&text_with(
            |t| t.replace("duck-demolition-replay 1", "something 1")
        )),
        Err(ParseError::Header)
    );
    assert_eq!(
        Replay::parse(&text_with(|t| t.replace("replay 1", "replay 2"))),
        Err(ParseError::Version)
    );
    assert_eq!(Replay::parse(""), Err(ParseError::Header));
}

#[test]
fn a_level_that_does_not_exist_is_refused() {
    assert_eq!(
        Replay::parse(&text_with(|t| t.replace("level 0", "level 9"))),
        Err(ParseError::Level)
    );
}

#[test]
fn a_number_that_is_not_a_number_is_refused() {
    for bad in ["steps x", "steps -1", "steps 1.5", "steps"] {
        assert_eq!(
            Replay::parse(&text_with(|t| t.replace("steps 600", bad))),
            Err(ParseError::Number),
            "{bad}"
        );
    }
    assert_eq!(
        Replay::parse(&text_with(|t| t.replace("hash a2fa5e12f3fcb51d", "hash zz"))),
        Err(ParseError::Number)
    );
}

#[test]
fn a_file_that_is_not_exactly_what_was_written_is_refused() {
    for (from, to) in [
        ("steps 600", "steps 600 junk"),
        ("steps 600", "steps 0600"),
        ("level 0", "level +0"),
        ("hash a2fa5e12f3fcb51d", "hash +2fa5e12f3fcb51d"),
        ("hash a2fa5e12f3fcb51d", "hash a2fa5e12f3fcb51"),
        ("hash a2fa5e12f3fcb51d", "hash a2fa5e12f3fcb51d x"),
    ] {
        assert!(
            Replay::parse(&text_with(|t| t.replace(from, to))).is_err(),
            "{to}"
        );
    }
    let plus = sample()
        .to_text()
        .replace("shot 30 00000000", "shot 30 +0000000");
    assert_eq!(Replay::parse(&plus), Err(ParseError::Aim));
}

#[test]
fn a_replay_that_is_too_long_is_refused() {
    assert_eq!(
        Replay::parse(&text_with(|t| t.replace("steps 600", "steps 1000001"))),
        Err(ParseError::TooLong)
    );
    assert_eq!(
        Replay::parse(&text_with(
            |t| t.replace("steps 600", "steps 99999999999999999999999")
        )),
        Err(ParseError::Number)
    );
    let huge = "x".repeat(MAX_FILE_BYTES + 1);
    assert_eq!(Replay::parse(&huge), Err(ParseError::TooLong));
}

#[test]
fn an_aim_outside_the_limits_or_not_a_number_is_refused() {
    let nan = format!("{:08x}", f32::NAN.to_bits());
    let too_much_yaw = format!("{:08x}", 3.0_f32.to_bits());
    let line = text_with(|t| {
        t.lines()
            .find(|l| l.starts_with("shot 30"))
            .unwrap_or("")
            .to_owned()
    });
    let fields: Vec<&str> = line.split(' ').collect();
    for bad in [&nan, &too_much_yaw] {
        let broken = format!("shot 30 {bad} {} {}", fields[3], fields[4]);
        assert_eq!(
            Replay::parse(&text_with(|t| t.replace(&line, &broken))),
            Err(ParseError::Aim),
            "{bad}"
        );
    }
}

#[test]
fn shots_out_of_order_or_after_the_end_are_refused() {
    let late = Replay {
        shots: vec![Shot {
            step: 601,
            aim: Aim::default(),
        }],
        ..sample()
    };
    assert_eq!(Replay::parse(&late.to_text()), Err(ParseError::Order));
    let backwards = Replay {
        shots: vec![
            Shot {
                step: 100,
                aim: Aim::default(),
            },
            Shot {
                step: 50,
                aim: Aim::default(),
            },
        ],
        ..sample()
    };
    assert_eq!(Replay::parse(&backwards.to_text()), Err(ParseError::Order));
}

#[test]
fn more_shots_than_a_level_has_are_refused() {
    let shots = (0..=crate::game::MAX_SHOTS)
        .map(|n| Shot {
            step: u64::from(n),
            aim: Aim::default(),
        })
        .collect();
    let many = Replay { shots, ..sample() };
    assert_eq!(
        Replay::parse(&many.to_text()),
        Err(ParseError::TooManyShots)
    );
}

#[test]
fn missing_or_extra_lines_are_refused() {
    assert_eq!(
        Replay::parse(&text_with(|t| t.replace("hash a2fa5e12f3fcb51d\n", ""))),
        Err(ParseError::Missing)
    );
    assert_eq!(
        Replay::parse(&text_with(|t| format!("{t}extra 1\n"))),
        Err(ParseError::Extra)
    );
    assert_eq!(
        Replay::parse(&text_with(|t| t.replace("level 0\n", ""))),
        Err(ParseError::Missing)
    );
}

#[test]
fn every_error_says_what_is_wrong() {
    for error in [
        ParseError::Header,
        ParseError::Version,
        ParseError::Level,
        ParseError::Number,
        ParseError::TooLong,
        ParseError::Aim,
        ParseError::Order,
        ParseError::TooManyShots,
        ParseError::Missing,
        ParseError::Extra,
    ] {
        assert!(!error.to_string().is_empty());
    }
}

// The player: what a replay asks of each frame.

fn ticks_of(player: &mut Player, steps: &mut u64) -> Vec<(bool, u64)> {
    let mut frames = Vec::new();
    while let Some((requests, ticks)) = player.next_frame(*steps) {
        frames.push((requests.fire, ticks));
        if ticks > 0 {
            *steps += 1;
        }
    }
    frames
}

#[test]
fn the_player_fires_each_shot_in_a_frame_of_no_time_and_steps_one_at_a_time() {
    let replay = Replay {
        steps: 5,
        shots: vec![
            Shot {
                step: 0,
                aim: Aim::default(),
            },
            Shot {
                step: 2,
                aim: Aim::new(0.1, 0.2, 20.0),
            },
        ],
        ..sample()
    };
    let mut player = Player::new(replay);
    let mut steps = 0;
    let frames = ticks_of(&mut player, &mut steps);
    let step = STEP_TICKS;
    assert_eq!(
        frames,
        vec![
            (true, 0),
            (false, step),
            (false, step),
            (true, 0),
            (false, step),
            (false, step),
            (false, step)
        ]
    );
    assert_eq!(steps, 5);
    assert!(player.finished(steps));
}

#[test]
fn two_shots_at_the_same_step_are_two_frames_of_no_time() {
    let replay = Replay {
        steps: 1,
        shots: vec![
            Shot {
                step: 0,
                aim: Aim::default(),
            },
            Shot {
                step: 0,
                aim: Aim::new(0.2, 0.0, 12.0),
            },
        ],
        ..sample()
    };
    let mut player = Player::new(replay);
    let mut steps = 0;
    assert_eq!(
        ticks_of(&mut player, &mut steps),
        vec![(true, 0), (true, 0), (false, STEP_TICKS)]
    );
}

#[test]
fn a_shot_at_the_very_end_is_still_fired() {
    let replay = Replay {
        steps: 2,
        shots: vec![Shot {
            step: 2,
            aim: Aim::default(),
        }],
        ..sample()
    };
    let mut player = Player::new(replay);
    let mut steps = 0;
    assert_eq!(
        ticks_of(&mut player, &mut steps),
        vec![(false, STEP_TICKS), (false, STEP_TICKS), (true, 0)]
    );
}

#[test]
fn the_shot_carries_its_aim() {
    let aim = Aim::new(0.2, 0.3, 22.0);
    let replay = Replay {
        steps: 1,
        shots: vec![Shot { step: 0, aim }],
        ..sample()
    };
    let mut player = Player::new(replay);
    let first = player.next_frame(0).map(|(requests, _)| requests.aim_to);
    assert_eq!(first, Some(Some(aim)));
}

#[test]
fn the_verdict_compares_the_hash_and_the_steps() {
    let replay = sample();
    let ok = Player::new(replay.clone()).verdict(600, replay.hash);
    assert!(ok.agrees());
    assert!(
        !Player::new(replay.clone())
            .verdict(600, replay.hash ^ 1)
            .agrees()
    );
    assert!(
        !Player::new(replay.clone())
            .verdict(599, replay.hash)
            .agrees()
    );
    assert!(ok.to_string().contains("ok"));
    let bad = Player::new(replay.clone()).verdict(600, replay.hash ^ 1);
    assert!(bad.to_string().contains("differs"));
}

#[test]
fn every_level_there_is_can_be_replayed_and_the_next_one_cannot() {
    for level in 0..u32::try_from(LEVELS.len()).unwrap_or(0) {
        let most = usize::try_from(LEVELS[level as usize].shots).unwrap_or(0);
        let mut one = Replay { level, ..sample() };
        one.shots.truncate(most);
        assert_eq!(Replay::parse(&one.to_text()), Ok(one));
    }
    let none = Replay {
        level: u32::try_from(LEVELS.len()).unwrap_or(u32::MAX),
        ..sample()
    };
    assert_eq!(Replay::parse(&none.to_text()), Err(ParseError::Level));
}

#[test]
fn a_level_with_fewer_shots_refuses_more_than_it_has() {
    let level = 1;
    let most = usize::try_from(LEVELS[level].shots).unwrap_or(0);
    assert!(most < usize::try_from(crate::game::MAX_SHOTS).unwrap_or(0));
    let shots = |count: usize| {
        (0..count)
            .map(|n| Shot {
                step: u64::try_from(n).unwrap_or(0),
                aim: Aim::default(),
            })
            .collect()
    };
    let level = u32::try_from(level).unwrap_or(0);
    let fits = Replay {
        level,
        shots: shots(most),
        ..sample()
    };
    assert_eq!(Replay::parse(&fits.to_text()), Ok(fits));
    let over = Replay {
        level,
        shots: shots(most + 1),
        ..sample()
    };
    assert_eq!(
        Replay::parse(&over.to_text()),
        Err(ParseError::TooManyShots)
    );
}
