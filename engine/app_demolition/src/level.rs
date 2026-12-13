//! The levels: a tower of boxes on a floor, three of them in turn. The first has the numbers of the
//! feasibility measurement (card 9-143): 6 wide, 5 deep, 10 high, edge 0.5 m, touching, density 1.

use base::math::Vec3;

/// Edge of a box, metres.
pub const EDGE: f32 = 0.5;
/// Half the edge: the half extents of a box are this in each axis.
pub const HALF: f32 = EDGE / 2.0;
/// The most boxes any level has: the room the physics world and the scene are made with.
pub const MAX_BOXES: usize = 300;
/// Physics steps a game waits after the last shot before it is judged lost: five seconds at 60 Hz,
/// time for the boxes the last ball hit to fall.
pub const SETTLE_STEPS: u64 = 300;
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

/// How a game stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Outcome {
    /// Still being played.
    #[default]
    Playing,
    /// Enough boxes are down.
    Won,
    /// The shots are used up, the last one has had time to land, and too few boxes are down.
    Lost,
}

impl core::fmt::Display for Outcome {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::Playing => "playing",
            Self::Won => "won",
            Self::Lost => "lost",
        })
    }
}

/// What the player shoots with on a level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weapon {
    /// The cannon: a ball leaves the muzzle at a speed.
    Cannon,
    /// The wrecking ball: a heavy ball let go on a rod from a post (see [`crate::pendulum`]).
    Pendulum,
}

/// One level: the size of the tower and what the player must do.
#[derive(Clone, Copy, Debug)]
pub struct Level {
    /// The name shown on screen: letters and digits only (the font has no more).
    pub name: &'static str,
    /// Boxes along x, along z and in height.
    pub wide: u8,
    pub deep: u8,
    pub high: u8,
    /// What is shot with.
    pub weapon: Weapon,
    /// Balls the cannon has, or times the wrecking ball can be let go.
    pub shots: u32,
    /// Boxes that must be down to win.
    pub target: u32,
    /// What the camera looks at, and from how far, when the level starts.
    pub look_at: Vec3,
    pub distance: f32,
}

/// The levels, in the order they are played.
pub const LEVELS: [Level; 4] = [
    Level {
        name: "TOWER",
        wide: 6,
        deep: 5,
        high: 10,
        weapon: Weapon::Cannon,
        shots: 8,
        target: 270,
        look_at: Vec3::new(-1.0, 2.0, 0.0),
        distance: 16.0,
    },
    Level {
        name: "WALL",
        wide: 2,
        deep: 14,
        high: 8,
        weapon: Weapon::Cannon,
        shots: 6,
        target: 210,
        look_at: Vec3::new(-1.0, 2.0, 0.0),
        distance: 18.0,
    },
    Level {
        name: "BUNKER",
        wide: 6,
        deep: 8,
        high: 6,
        weapon: Weapon::Cannon,
        shots: 7,
        target: 260,
        look_at: Vec3::new(-1.0, 1.5, 0.0),
        distance: 17.0,
    },
    Level {
        name: "WRECKER",
        wide: 6,
        deep: 5,
        high: 8,
        weapon: Weapon::Pendulum,
        shots: 1,
        target: 120,
        look_at: Vec3::new(-3.0, 3.0, 0.0),
        distance: 20.0,
    },
];

impl Level {
    /// Boxes in the tower.
    #[must_use]
    pub const fn boxes(&self) -> usize {
        self.wide as usize * self.deep as usize * self.high as usize
    }

    /// Boxes in one layer of the tower, which picks the tone of a box.
    #[must_use]
    pub const fn per_layer(&self) -> usize {
        self.wide as usize * self.deep as usize
    }

    /// The centres of the boxes of the tower, layer by layer from the floor up, each layer row by
    /// row: [`Self::boxes`] of them. The tower stands on the floor with its middle at x = z = 0.
    pub fn tower(&self) -> impl Iterator<Item = Vec3> + use<> {
        let (wide, deep, high) = (self.wide, self.deep, self.high);
        let cells = (0..high)
            .flat_map(move |y| (0..deep).flat_map(move |z| (0..wide).map(move |x| (x, y, z))));
        cells.map(move |(x, y, z)| {
            Vec3::new(
                centred(x, wide),
                HALF + f32::from(y) * EDGE,
                centred(z, deep),
            )
        })
    }

    /// How the game stands: won as soon as the target is down, lost when no shot is left and the
    /// last one was fired [`SETTLE_STEPS`] or more steps ago. A loss is final: boxes that would
    /// still fall past that time do not count.
    #[must_use]
    pub fn judge(&self, down: u32, shots_left: u32, since_last_shot: u64) -> Outcome {
        if down >= self.target {
            Outcome::Won
        } else if shots_left == 0 && since_last_shot >= SETTLE_STEPS {
            Outcome::Lost
        } else {
            Outcome::Playing
        }
    }
}

#[cfg(test)]
mod tests;
