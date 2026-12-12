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

#[test]
fn a_run_gives_a_message_and_a_failure_an_exit_code() {
    let ok = execute(words(&["--null", "--frames", "3"]), |_| {
        Ok(Report {
            frames: 3,
            state_hash: 0xabc,
            mean_cpu_ms: 1.234,
        })
    });
    assert_eq!(ok.code, EXIT_OK);
    assert_eq!(
        ok.message,
        "drew 3 frames, state hash 0000000000000abc, mean CPU frame 1.23 ms"
    );
    let usage = execute(words(&["--nope"]), |_| unreachable!("not run"));
    assert_eq!(usage.code, EXIT_USAGE);
    assert!(usage.message.contains("usage: app_demolition"));
    let failed = execute(words(&[]), |_| Err(RunError::Failed("boom".to_owned())));
    assert_eq!(failed.code, EXIT_FAILED);
}
