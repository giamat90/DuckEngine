//! The level: a tower of boxes on a floor. The numbers are those of the feasibility measurement
//! (card 9-143): 6 wide, 5 deep, 10 high, edge 0.5 m, touching, density 1.

use base::math::Vec3;

/// Edge of a box, metres.
pub const EDGE: f32 = 0.5;
/// Half the edge: the half extents of a box are this in each axis.
pub const HALF: f32 = EDGE / 2.0;
/// Boxes along x, along z and in height.
pub const WIDE: u8 = 6;
pub const DEEP: u8 = 5;
pub const HIGH: u8 = 10;
/// Boxes in the tower.
pub const TOWER_BOXES: usize = WIDE as usize * DEEP as usize * HIGH as usize;
/// Density of a box (the cannon ball is five times as dense).
pub const BOX_DENSITY: f32 = 1.0;
/// Half the side of the square floor, metres; the floor is a slab 2 m thick, its top at y = 0.
pub const FLOOR_HALF: f32 = 30.0;
pub const FLOOR_HALF_THICKNESS: f32 = 1.0;

/// The centre of the floor slab.
#[must_use]
pub const fn floor_centre() -> Vec3 {
    Vec3::new(0.0, -FLOOR_HALF_THICKNESS, 0.0)
}

/// The half extents of the floor slab.
#[must_use]
pub const fn floor_half() -> Vec3 {
    Vec3::new(FLOOR_HALF, FLOOR_HALF_THICKNESS, FLOOR_HALF)
}

/// The centre of a box along one axis: `count` boxes side by side are centred on zero.
fn centred(index: u8, count: u8) -> f32 {
    (f32::from(index) - (f32::from(count) - 1.0) / 2.0) * EDGE
}

/// The centres of the boxes of the tower, level by level from the floor up, each level row by
/// row: [`TOWER_BOXES`] of them. The tower stands on the floor with its middle at x = z = 0.
pub fn tower() -> impl Iterator<Item = Vec3> {
    let cells =
        (0..HIGH).flat_map(|y| (0..DEEP).flat_map(move |z| (0..WIDE).map(move |x| (x, y, z))));
    cells.map(|(x, y, z)| {
        Vec3::new(
            centred(x, WIDE),
            HALF + f32::from(y) * EDGE,
            centred(z, DEEP),
        )
    })
}

#[cfg(test)]
mod tests;
