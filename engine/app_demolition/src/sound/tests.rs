use super::*;
use crate::impact::{IMPACT_JOLT, LOUD_JOLT};
use audio::offline::OfflineDevice;
use base::math::Vec3;

fn camera() -> PerspectiveCamera {
    PerspectiveCamera {
        position: Vec3::new(0.0, 0.0, 10.0),
        target: Vec3::ZERO,
        up: Vec3::new(0.0, 1.0, 0.0),
        fov_y: 1.0,
        aspect: 1.0,
        near: 0.1,
        far: 100.0,
    }
}

fn hit_at(x: f32, jolt: f32) -> Impact {
    Impact {
        at: Vec3::new(x, 0.0, 0.0),
        jolt,
    }
}

/// The energy of each channel of an interleaved stereo block.
fn energy(block: &[f32]) -> (f32, f32) {
    block.chunks(2).fold((0.0, 0.0), |(l, r), frame| {
        (l + frame[0] * frame[0], r + frame[1] * frame[1])
    })
}

#[test]
fn a_game_with_no_impact_is_silent() -> Result<(), SetupError> {
    let mut audio = GameAudio::mixed()?;
    for _ in 0..10 {
        assert_eq!(audio.play(&[], &camera()), Played::default());
    }
    assert!(audio.peak().abs() < f32::EPSILON);
    assert_eq!(audio.block().len(), MIX_FRAMES as usize * CHANNELS);
    Ok(())
}

#[test]
fn an_impact_is_heard_in_the_block_it_is_played_in() -> Result<(), SetupError> {
    let mut audio = GameAudio::mixed()?;
    let report = audio.play(&[hit_at(0.0, LOUD_JOLT)], &camera());
    assert_eq!(
        report,
        Played {
            played: 1,
            failed: 0
        }
    );
    assert!(audio.block_peak() > 0.1, "{}", audio.block_peak());
    // It rings on for a few frames and then dies away (the click is 50 ms).
    audio.play(&[], &camera());
    assert!(audio.block_peak() > 0.0);
    for _ in 0..10 {
        audio.play(&[], &camera());
    }
    assert!(audio.block_peak().abs() < f32::EPSILON, "silent again");
    assert!(audio.peak() > 0.1, "the peak is the loudest of the run");
    Ok(())
}

#[test]
fn a_louder_hit_is_louder_and_one_on_the_right_is_heard_on_the_right() -> Result<(), SetupError> {
    let peak_of = |x: f32, jolt: f32| -> Result<(f32, (f32, f32)), SetupError> {
        let mut audio = GameAudio::mixed()?;
        audio.play(&[hit_at(x, jolt)], &camera());
        Ok((audio.block_peak(), energy(audio.block())))
    };
    let (soft, _) = peak_of(0.0, IMPACT_JOLT)?;
    let (hard, _) = peak_of(0.0, LOUD_JOLT)?;
    assert!(hard > soft * 2.0, "{soft} against {hard}");
    let (_, (left, right)) = peak_of(6.0, LOUD_JOLT)?;
    assert!(right > left * 4.0, "left {left}, right {right}");
    let (_, (left, right)) = peak_of(-6.0, LOUD_JOLT)?;
    assert!(left > right * 4.0, "left {left}, right {right}");
    Ok(())
}

#[test]
fn more_impacts_than_voices_are_refused_not_lost_silently() -> Result<(), SetupError> {
    let mut audio = GameAudio::mixed()?;
    let many = [hit_at(0.0, 8.0); 12];
    let mut failed = 0;
    for _ in 0..8 {
        failed += audio.play(&many, &camera()).failed;
    }
    assert!(
        failed > 0,
        "96 impacts in 8 frames, a voice lasts 3 frames, the voices are 24"
    );
    Ok(())
}

#[test]
fn a_device_calls_the_mixer_and_the_hit_is_in_what_it_renders()
-> Result<(), Box<dyn std::error::Error>> {
    let mut device = OfflineDevice::new();
    let mut audio = start_on(&mut device)?;
    let mut silence = vec![0.0_f32; 2 * 480];
    device.render_into(&mut silence)?;
    assert!(silence.iter().all(|s| s.abs() < f32::EPSILON));
    audio.play(&[hit_at(6.0, LOUD_JOLT)], &camera());
    let mut out = vec![0.0_f32; 2 * 2400];
    device.render_into(&mut out)?;
    let (left, right) = energy(&out);
    assert!(right > left * 4.0, "left {left}, right {right}");
    assert!(device.status().callbacks > 0);
    // Nothing is mixed in this thread when a device does it.
    assert!(audio.block().is_empty());
    assert!(audio.peak().abs() < f32::EPSILON);
    device.stop()?;
    Ok(())
}

#[test]
fn trouble_with_the_device_is_told_apart_from_trouble_with_the_engine() {
    assert!(SetupError::Device(AudioError::NoDevice).is_device_error());
    assert!(SetupError::Device(AudioError::DeviceLost).is_device_error());
    assert!(!SetupError::Engine(EngineError::QueueFull).is_device_error());
    assert!(!SetupError::Sound(SoundError::PartialFrame).is_device_error());
    for error in [
        SetupError::Device(AudioError::NoDevice),
        SetupError::Engine(EngineError::QueueFull),
        SetupError::Sound(SoundError::PartialFrame),
    ] {
        assert!(!error.to_string().is_empty());
    }
}

#[test]
fn the_limiter_keeps_every_sample_inside_one_and_leaves_the_sign() {
    for x in [0.0, 0.1, 0.5, 1.0, 3.0, 100.0, f32::MAX, f32::INFINITY] {
        assert!(
            soft_clip(x) < 1.0 + f32::EPSILON && soft_clip(x) >= 0.0,
            "{x}"
        );
        assert!(
            soft_clip(-x) > -1.0 - f32::EPSILON && soft_clip(-x) <= 0.0,
            "{x}"
        );
        assert!((soft_clip(x) + soft_clip(-x)).abs() < 1e-6);
    }
    assert!(soft_clip(f32::NAN).abs() < f32::EPSILON);
    assert!(
        soft_clip(0.001) > 0.001 && soft_clip(0.001) < 0.0016,
        "quiet samples are lifted by the slope"
    );
    assert!(
        soft_clip(0.5) < soft_clip(0.6) && soft_clip(2.0) < soft_clip(3.0),
        "rises with the input"
    );
}

#[test]
fn the_loudest_frame_the_game_can_play_does_not_clip() -> Result<(), SetupError> {
    // Six full-strength hits at the centre every frame, for a second: far more than the game
    // plays, all in phase.
    let mut audio = GameAudio::mixed()?;
    let hits = [hit_at(0.0, LOUD_JOLT * 4.0); crate::impact::PER_FRAME];
    for _ in 0..60 {
        audio.play(&hits, &camera());
        assert!(audio.block_peak() < 1.0, "{}", audio.block_peak());
    }
    assert!(audio.peak() > 0.5, "and it is loud: {}", audio.peak());
    Ok(())
}

#[test]
fn the_threshold_of_a_hit_is_well_above_what_gravity_does_in_one_step() {
    // Gravity alone changes the velocity of a falling body by g * dt every step.
    let gravity_step = 9.81 * app_sandbox3d::sandbox::DT;
    assert!(IMPACT_JOLT > gravity_step * 10.0, "{gravity_step}");
}
