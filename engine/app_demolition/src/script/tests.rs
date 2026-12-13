use super::*;

#[test]
fn a_shot_frame_fires_with_its_aim_and_every_other_frame_is_quiet() {
    for (frame, aim) in SHOTS {
        let asked = requests(frame);
        assert!(asked.fire);
        assert_eq!(asked.aim_to, Some(aim));
        assert!(!requests(frame + 1).fire);
    }
    assert_eq!(requests(0), Requests::default());
}

#[test]
fn the_shots_are_in_order_and_inside_the_limits() {
    let frames: Vec<u32> = SHOTS.iter().map(|(frame, _)| *frame).collect();
    assert!(frames.windows(2).all(|pair| pair[0] < pair[1]));
    for (_, aim) in SHOTS {
        assert_eq!(aim, Aim::new(aim.yaw(), aim.pitch(), aim.power()));
    }
}
