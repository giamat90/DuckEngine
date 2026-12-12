use super::*;

#[test]
fn the_tower_has_three_hundred_boxes() {
    assert_eq!(TOWER_BOXES, 300);
    assert_eq!(tower().count(), TOWER_BOXES);
}

#[test]
fn the_boxes_touch_and_stand_on_the_floor() {
    let boxes: Vec<Vec3> = tower().collect();
    let lowest = boxes.iter().map(|b| b.y).fold(f32::MAX, f32::min);
    assert!(
        (lowest - HALF).abs() < 1.0e-6,
        "the first level rests on y = 0"
    );
    let highest = boxes.iter().map(|b| b.y).fold(f32::MIN, f32::max);
    assert!((highest - (HALF + 9.0 * EDGE)).abs() < 1.0e-6);
    // No two centres are closer than one edge, and every box has a neighbour one edge away.
    for (i, a) in boxes.iter().enumerate() {
        let nearest = boxes
            .iter()
            .enumerate()
            .filter(|(j, _)| *j != i)
            .map(|(_, b)| (*a - *b).length())
            .fold(f32::MAX, f32::min);
        assert!((nearest - EDGE).abs() < 1.0e-5, "box {i} nearest {nearest}");
    }
}

#[test]
fn the_tower_is_centred_on_the_vertical_axis() {
    let boxes: Vec<Vec3> = tower().collect();
    let n = f32::from(u16::try_from(boxes.len()).unwrap_or(u16::MAX));
    let mean_x = boxes.iter().map(|b| b.x).sum::<f32>() / n;
    let mean_z = boxes.iter().map(|b| b.z).sum::<f32>() / n;
    assert!(mean_x.abs() < 1.0e-5 && mean_z.abs() < 1.0e-5);
    let widest = boxes.iter().map(|b| b.x.abs()).fold(0.0, f32::max);
    assert!((widest - 2.5 * EDGE).abs() < 1.0e-6);
}

#[test]
fn the_floor_top_is_at_zero_and_wider_than_the_tower() {
    assert!((floor_centre().y + floor_half().y).abs() < 1.0e-6);
    assert!(floor_half().x > 10.0 && floor_half().z > 10.0);
}
