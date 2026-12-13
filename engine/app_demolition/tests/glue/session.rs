use crate::common::{FIXED, Failure, STEP_TICKS, VIEW};
use app_demolition::session::{Session, Source};
use assets::dshd::Program;
use render::desc::SurfaceDesc;
use render::device::IRenderDevice;
use render::null::NullDevice;

fn null_session(source: Source) -> Result<(NullDevice, Session), Failure> {
    let mut device = NullDevice::with_capacity(1024);
    let surface = device.create_surface(SurfaceDesc {
        native_token: 1,
        width: VIEW.0,
        height: VIEW.1,
    })?;
    let program = Program::parse(app_sandbox3d::renderer::LIT_GLSL)?;
    let session = Session::new(&mut device, &program, (surface, VIEW), source)?;
    Ok((device, session))
}

#[test]
fn a_session_draws_the_floor_and_the_tower_on_the_null_device() -> Result<(), Failure> {
    let (mut device, mut session) = null_session(Source::Player)?;
    let report = session.frame(&mut device, STEP_TICKS)?;
    assert_eq!(report.extracted as usize, FIXED);
    // The floor and the tower, and over them the text of the HUD: a shadow and a character each.
    let text = "LEVEL1TOWERSHOTS8/8DOWN0/270".len();
    let guide = crate::common::guide_len(session.game());
    assert_eq!(
        session.renderer().stats().draws as usize,
        FIXED + 2 * text + guide
    );
    assert_eq!(session.size(), VIEW);
    Ok(())
}

#[test]
fn a_scripted_session_ignores_the_time_it_is_given() -> Result<(), Failure> {
    let (mut device_a, mut a) = null_session(Source::Script)?;
    let (mut device_b, mut b) = null_session(Source::Script)?;
    for frame in 0..100u64 {
        a.frame(&mut device_a, STEP_TICKS)?;
        b.frame(&mut device_b, STEP_TICKS * (1 + frame % 3))?;
    }
    assert_eq!(a.game().steps(), 100);
    assert_eq!(b.game().steps(), 100);
    assert_eq!(a.game().state_hash(), b.game().state_hash());
    Ok(())
}

#[test]
fn a_scripted_session_fires_its_shots_on_their_frames() -> Result<(), Failure> {
    let (mut device, mut session) = null_session(Source::Script)?;
    for _ in 0..31 {
        session.frame(&mut device, STEP_TICKS)?;
    }
    assert_eq!(
        session.game().shots_left(),
        app_demolition::game::MAX_SHOTS - 1
    );
    Ok(())
}

#[test]
fn a_session_follows_a_resize_and_refuses_a_zero_side() -> Result<(), Failure> {
    let (mut device, mut session) = null_session(Source::Player)?;
    session.resize(&mut device, (1024, 576))?;
    assert_eq!(session.size(), (1024, 576));
    assert!(session.resize(&mut device, (0, 576)).is_err());
    assert_eq!(session.size(), (1024, 576));
    session.frame(&mut device, STEP_TICKS)?;
    Ok(())
}

#[test]
fn a_session_has_no_quit_until_the_player_asks() -> Result<(), Failure> {
    let (_, session) = null_session(Source::Player)?;
    assert!(!session.quit());
    Ok(())
}

#[test]
fn the_renderer_writes_only_the_objects_that_changed() -> Result<(), Failure> {
    let (mut device, mut session) = null_session(Source::Player)?;
    session.frame(&mut device, STEP_TICKS)?;
    assert_eq!(
        session.renderer().uploads() as usize,
        FIXED + crate::common::guide_len(session.game()),
        "the first frame writes all, the aim guide too"
    );
    for _ in 0..250 {
        session.frame(&mut device, STEP_TICKS)?;
    }
    // The tower is asleep: nothing moves, so nothing is written, and it is still drawn.
    session.frame(&mut device, STEP_TICKS)?;
    assert_eq!(session.renderer().uploads(), 0);
    assert_eq!(
        session.renderer().overlay_uploads(),
        0,
        "the text did not change either"
    );
    assert_eq!(
        session.renderer().stats().draws as usize,
        FIXED + 2 * "LEVEL1TOWERSHOTS8/8DOWN0/270".len() + crate::common::guide_len(session.game())
    );
    Ok(())
}

#[test]
fn an_object_that_moves_is_written_again() -> Result<(), Failure> {
    let (mut device, mut session) = null_session(Source::Script)?;
    for _ in 0..250 {
        session.frame(&mut device, STEP_TICKS)?;
    }
    // The first shot (frame 30) is in the air or in the tower: something changes every frame.
    assert!(session.renderer().uploads() > 0);
    Ok(())
}

#[test]
fn a_session_with_no_replay_has_no_verdict_and_is_never_finished() -> Result<(), Failure> {
    let (_, session) = null_session(Source::Player)?;
    assert!(session.verdict().is_none());
    assert!(!session.replay_finished());
    Ok(())
}

#[test]
fn a_session_plays_a_replay_to_its_end_and_agrees_with_it() -> Result<(), Failure> {
    use app_demolition::replay::Replay;
    // The scripted session is the game that gets recorded.
    let (mut device, mut scripted) = null_session(Source::Script)?;
    for _ in 0..400 {
        scripted.frame(&mut device, STEP_TICKS)?;
    }
    let recorded: Replay = scripted.game().replay();
    let (mut device, mut session) = null_session(Source::Player)?;
    session.start_replay(recorded)?;
    assert!(!session.replay_finished());
    let mut frames = 0;
    while !session.replay_finished() {
        // The wall clock handed in is ignored: a replay brings its own time.
        session.frame(&mut device, STEP_TICKS * 7)?;
        frames += 1;
        assert!(frames < 1000, "the replay never ended");
    }
    assert!(session.verdict().is_some_and(|v| v.agrees()));
    assert_eq!(session.game().state_hash(), scripted.game().state_hash());
    Ok(())
}

/// A scripted session on the Null device whose sound is mixed in the program.
fn sounding_session() -> Result<(NullDevice, Session), Failure> {
    use app_demolition::sound::GameAudio;
    let (device, mut session) = null_session(Source::Script)?;
    session.set_audio(GameAudio::mixed()?);
    Ok((device, session))
}

fn peak_of(session: &Session) -> f32 {
    session
        .audio()
        .map_or(f32::NAN, app_demolition::sound::GameAudio::block_peak)
}

#[test]
fn nothing_is_heard_until_the_first_shot_and_the_hit_is_heard_after_it() -> Result<(), Failure> {
    let (mut device, mut session) = sounding_session()?;
    // The script fires at frame 30; the ball needs about 16 steps to reach the tower.
    for frame in 0..30 {
        session.frame(&mut device, STEP_TICKS)?;
        assert!(peak_of(&session).abs() < f32::EPSILON, "frame {frame}");
    }
    let mut first_heard = None;
    for frame in 30..150 {
        session.frame(&mut device, STEP_TICKS)?;
        if first_heard.is_none() && peak_of(&session) > 0.05 {
            first_heard = Some(frame);
        }
    }
    let heard = first_heard.ok_or("no hit was heard")?;
    assert!(
        (35..80).contains(&heard),
        "the hit is heard on frame {heard}"
    );
    Ok(())
}

#[test]
fn the_sound_does_not_change_the_game() -> Result<(), Failure> {
    let (mut device_a, mut with_sound) = sounding_session()?;
    let (mut device_b, mut without) = null_session(Source::Script)?;
    for _ in 0..900 {
        with_sound.frame(&mut device_a, STEP_TICKS)?;
        without.frame(&mut device_b, STEP_TICKS)?;
    }
    assert_eq!(with_sound.game().state_hash(), without.game().state_hash());
    assert_eq!(with_sound.game().state_hash(), 0xa2fa_5e12_f3fc_b51d);
    assert!(
        with_sound.audio().is_some_and(|a| a.peak() > 0.3),
        "the run was loud"
    );
    assert!(without.audio().is_none());
    assert_eq!(with_sound.refused(), 0, "no hit of the script was refused");
    Ok(())
}

#[test]
fn the_scene_is_drawn_with_the_white_texel_and_the_frame_is_cleared_to_the_sky()
-> Result<(), Failure> {
    let (mut device, mut session) = null_session(Source::Player)?;
    session.frame(&mut device, STEP_TICKS)?;
    let white = session.renderer().overlay_texture().ok_or("no overlay")?;
    assert_ne!(white, session.renderer().texture(), "not the checker");
    let scene = session.game().scene().instances();
    assert!(!scene.is_empty());
    assert!(scene.iter().all(|instance| instance.texture == white));
    let cleared = session
        .renderer()
        .stream()
        .commands()
        .filter_map(Result::ok)
        .find_map(|command| match command {
            render::stream::Command::BeginPass(pass) => pass.clear_color,
            _ => None,
        });
    assert_eq!(cleared, Some(app_demolition::game::SKY));
    Ok(())
}
