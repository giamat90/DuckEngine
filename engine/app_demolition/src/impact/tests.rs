use super::*;

fn hit(jolt: f32) -> Impact {
    Impact {
        at: Vec3::ZERO,
        jolt,
    }
}

fn camera() -> PerspectiveCamera {
    // Looks along -z from z = 10: the right hand is +x.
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

#[test]
fn a_jolt_under_the_threshold_is_not_an_impact() {
    let mut impacts = Impacts::new();
    assert!(!impacts.offer(hit(IMPACT_JOLT - 0.01)));
    assert!(!impacts.offer(hit(f32::NAN)));
    assert!(!impacts.offer(hit(f32::INFINITY)));
    assert!(impacts.is_empty());
    assert!(impacts.offer(hit(IMPACT_JOLT)));
    assert_eq!(impacts.as_slice().len(), 1);
}

#[test]
fn only_the_loudest_impacts_of_a_frame_are_kept() {
    let mut impacts = Impacts::new();
    let count = u8::try_from(PER_FRAME).unwrap_or(0) + 4;
    for n in 0..count {
        impacts.offer(hit(IMPACT_JOLT + f32::from(n)));
    }
    let mut kept: Vec<f32> = impacts.as_slice().iter().map(|i| i.jolt).collect();
    kept.sort_by(f32::total_cmp);
    let expected: Vec<f32> = (4..count).map(|n| IMPACT_JOLT + f32::from(n)).collect();
    assert_eq!(kept, expected);
}

#[test]
fn a_quieter_impact_does_not_replace_a_kept_one_when_the_list_is_full() {
    let mut impacts = Impacts::new();
    for _ in 0..PER_FRAME {
        impacts.offer(hit(10.0));
    }
    assert!(!impacts.offer(hit(5.0)));
    assert!(
        impacts
            .as_slice()
            .iter()
            .all(|i| i.jolt.to_bits() == 10.0_f32.to_bits())
    );
}

#[test]
fn clearing_empties_the_list() {
    let mut impacts = Impacts::new();
    impacts.offer(hit(9.0));
    impacts.clear();
    assert!(impacts.is_empty());
}

#[test]
fn the_gain_rises_with_the_jolt_between_the_quietest_and_full() {
    assert!((gain_of(IMPACT_JOLT) - QUIET_GAIN).abs() < 0.2);
    assert!(gain_of(IMPACT_JOLT) >= QUIET_GAIN);
    assert!((gain_of(LOUD_JOLT) - 1.0).abs() < 1e-6);
    assert!((gain_of(LOUD_JOLT * 10.0) - 1.0).abs() < 1e-6);
    assert!(gain_of(5.0) < gain_of(8.0));
    assert!((gain_of(f32::NAN) - QUIET_GAIN).abs() < 1e-6);
}

#[test]
fn a_sound_to_the_right_of_the_view_is_panned_right_and_to_the_left_left() {
    let camera = camera();
    assert!(pan_of(Vec3::new(4.0, 0.0, 0.0), &camera) > 0.4);
    assert!(pan_of(Vec3::new(-4.0, 0.0, 0.0), &camera) < -0.4);
    assert!(pan_of(Vec3::ZERO, &camera).abs() < 1e-6);
    assert!((pan_of(Vec3::new(1000.0, 0.0, 0.0), &camera) - 1.0).abs() < 1e-6);
    assert!((pan_of(Vec3::new(-1000.0, 0.0, 0.0), &camera) + 1.0).abs() < 1e-6);
}

#[test]
fn the_pan_follows_the_camera_when_it_is_orbited() {
    // From a camera on the +x side looking back along -x, the right hand is -z.
    let camera = PerspectiveCamera {
        position: Vec3::new(10.0, 0.0, 0.0),
        target: Vec3::ZERO,
        ..camera()
    };
    assert!(pan_of(Vec3::new(0.0, 0.0, -4.0), &camera) > 0.4);
    assert!(pan_of(Vec3::new(0.0, 0.0, 4.0), &camera) < -0.4);
    assert!(
        pan_of(Vec3::new(4.0, 0.0, 0.0), &camera).abs() < 1e-6,
        "in line with the view: centre"
    );
}

#[test]
fn a_degenerate_camera_or_position_pans_to_the_centre() {
    let flat = PerspectiveCamera {
        position: Vec3::ZERO,
        ..camera()
    };
    assert!(pan_of(Vec3::new(3.0, 0.0, 0.0), &flat).abs() < 1e-6);
    assert!(pan_of(Vec3::new(f32::NAN, 0.0, 0.0), &camera()).abs() < 1e-6);
}

#[test]
fn the_click_is_a_short_decaying_mono_sound() -> Result<(), SoundError> {
    let sound = click()?;
    assert_eq!(sound.sample_rate(), CLICK_RATE);
    assert_eq!(sound.frame_count(), usize::from(CLICK_FRAMES));
    let samples = sound.samples();
    let early = samples[..200].iter().fold(0.0_f32, |p, s| p.max(s.abs()));
    let late = samples[samples.len() - 200..]
        .iter()
        .fold(0.0_f32, |p, s| p.max(s.abs()));
    assert!(early > 0.1 && early <= CLICK_LEVEL + 1e-3, "{early}");
    assert!(late < early / 10.0, "{late}");
    Ok(())
}
