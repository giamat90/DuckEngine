//! What a hit sounds like (card 9-19, W4): finding the impacts of a physics step, how loud and
//! from which side each is heard, and the click that is played.
//!
//! An impact is a body whose velocity changed by at least [`IMPACT_JOLT`] metres per second from
//! one step to the next. Gravity changes it by 0.16 m/s a step, so only a contact reaches that.
//! The engine plays at most [`PER_FRAME`] impacts of a frame, the loudest: a collapsing tower has
//! hundreds of boxes hitting at once, and the rest would be noise as well as cost.

use audio::sound::{Sound, SoundError};
use base::math::Vec3;
use render::camera::PerspectiveCamera;

/// A change of velocity from one step to the next that counts as an impact, metres per second.
pub const IMPACT_JOLT: f32 = 2.0;
/// The change of velocity at which an impact plays at full gain.
pub const LOUD_JOLT: f32 = 12.0;
/// The gain of the quietest impact.
pub const QUIET_GAIN: f32 = 0.2;
/// The distance to each side of the view axis at which a sound is hard left or hard right, metres.
pub const PAN_RANGE: f32 = 8.0;
/// Impacts played per frame at most.
pub const PER_FRAME: usize = 6;
/// Sample rate of the click.
pub const CLICK_RATE: u32 = 48_000;
/// Length of the click, in frames.
pub const CLICK_FRAMES: u16 = 2400;
/// Pitch of the click, in cycles per sample.
const CLICK_PITCH: f32 = 0.03;
/// Loudest sample of the click.
pub const CLICK_LEVEL: f32 = 0.5;

/// One impact: where it happened and how hard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Impact {
    /// World position of the body that was hit.
    pub at: Vec3,
    /// The change of its velocity in the step, metres per second.
    pub jolt: f32,
}

/// The loudest impacts of a frame, at most [`PER_FRAME`]. Fixed size: no allocation.
#[derive(Clone, Debug)]
pub struct Impacts {
    items: [Impact; PER_FRAME],
    len: usize,
}

impl Default for Impacts {
    fn default() -> Self {
        Self::new()
    }
}

impl Impacts {
    /// An empty list.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            items: [Impact {
                at: Vec3::ZERO,
                jolt: 0.0,
            }; PER_FRAME],
            len: 0,
        }
    }

    /// Forgets every impact.
    pub fn clear(&mut self) {
        self.len = 0;
    }

    /// Offers one impact; true when it was kept. Under [`IMPACT_JOLT`] or not a number it is
    /// not an impact; when the list is full it replaces the quietest one if it is louder.
    pub fn offer(&mut self, impact: Impact) -> bool {
        if !impact.jolt.is_finite() || impact.jolt < IMPACT_JOLT {
            return false;
        }
        if self.len < PER_FRAME {
            self.items[self.len] = impact;
            self.len += 1;
            return true;
        }
        let quietest = self.quietest();
        if impact.jolt > self.items[quietest].jolt {
            self.items[quietest] = impact;
            return true;
        }
        false
    }

    /// The index of the quietest kept impact.
    fn quietest(&self) -> usize {
        (0..self.len)
            .min_by(|a, b| self.items[*a].jolt.total_cmp(&self.items[*b].jolt))
            .unwrap_or(0)
    }

    /// The impacts kept, in no particular order.
    #[must_use]
    pub fn as_slice(&self) -> &[Impact] {
        &self.items[..self.len]
    }

    /// True when none was kept.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

/// The gain of an impact of `jolt`: [`QUIET_GAIN`] at the threshold, one at [`LOUD_JOLT`] and
/// above, a straight line between. A jolt that is not a number is the quietest.
#[must_use]
pub fn gain_of(jolt: f32) -> f32 {
    if jolt.is_nan() {
        return QUIET_GAIN;
    }
    let along = ((jolt - IMPACT_JOLT) / (LOUD_JOLT - IMPACT_JOLT)).clamp(0.0, 1.0);
    QUIET_GAIN + (1.0 - QUIET_GAIN) * along
}

/// Where in the stereo field a sound at `at` is heard from a camera: -1 hard left to 1 hard right,
/// by its distance to the side of the view axis, so it follows the camera when it is orbited. The
/// centre when the camera has no usable direction or the position is not a number.
#[must_use]
pub fn pan_of(at: Vec3, camera: &PerspectiveCamera) -> f32 {
    let Some(forward) = (camera.target - camera.position).normalized() else {
        return 0.0;
    };
    let Some(right) = forward.cross(camera.up).normalized() else {
        return 0.0;
    };
    let side = (at - camera.position).dot(right);
    if !side.is_finite() {
        return 0.0;
    }
    (side / PAN_RANGE).clamp(-1.0, 1.0)
}

/// The sound of an impact: a short decaying tone, mono at [`CLICK_RATE`].
///
/// # Errors
/// [`SoundError`] if the sound cannot be made.
pub fn click() -> Result<Sound, SoundError> {
    let samples = (0..CLICK_FRAMES)
        .map(|i| {
            let t = f32::from(i);
            let decay = 1.0 - t / f32::from(CLICK_FRAMES);
            (t * CLICK_PITCH * std::f32::consts::TAU).sin() * decay * decay * CLICK_LEVEL
        })
        .collect();
    Sound::new(CLICK_RATE, 1, samples)
}

#[cfg(test)]
mod tests;
