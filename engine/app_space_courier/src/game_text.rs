//! The words of the delivery game (card 9-177): what each stage writes over the picture. The font
//! has capitals, digits and `:/-.` only, a line holds [`crate::hud::LINE_CHARS`] characters and the
//! HUD [`LINES`] lines.

use crate::clock::DAY;
use crate::delivery::{Delivery, Loss, MAX_DOCK_STEPS, MISSIONS, Verdict};
use crate::eva::Eva;
use crate::game::{Game, Stage};
use crate::hud::{LINES, Line};
use core::fmt::{Arguments, Write};

/// The lines of the HUD for the stage the game is in; the lines it does not use are empty.
pub type Lines = [Line; LINES];

/// Physics steps in a minute (60 a second).
const STEPS_PER_MINUTE: u32 = 3600;
/// Metres in a million kilometres.
const MILLION_KM: f64 = 1.0e9;

const KEYS_CHOOSE: [&str; 3] = ["KEYS 1-3 MISSION", "4-5 THRUST", "ENTER GO ESC QUIT"];
const KEYS_TRANSIT: [&str; 2] = ["KEYS 1-5 TIME RATE", "TAB FOCUS R MENU"];
const KEYS_DOCKING: [&str; 3] = ["WASD SPACE SHIFT", "ARROWS EQ TURN", "H HOLD R MENU"];
const KEYS_OVER: &str = "R MENU ESC QUIT";

/// A line written from `args` (cut at [`LINE_CHARS`]).
fn line(args: Arguments<'_>) -> Line {
    let mut line = Line::new();
    // A line that does not fit is cut; these always fit.
    let _ = line.write_fmt(args);
    line
}

/// The lines written from `texts`, in order, from the first.
fn lines_of(texts: &[Line]) -> Lines {
    let mut lines = [Line::new(); LINES];
    for (place, text) in lines.iter_mut().zip(texts) {
        *place = *text;
    }
    lines
}

/// The name of the mission chosen (there is always one: the game only holds numbers below the
/// number of missions).
fn name_of(game: &Game) -> &'static str {
    MISSIONS[game.mission()].name
}

/// The words for the game as it stands.
#[must_use]
pub fn lines(game: &Game) -> Lines {
    match game.stage() {
        Stage::Choose => choose(game),
        Stage::Transit => transit(game),
        Stage::Docking => docking(game),
        Stage::Over => over(game),
    }
}

fn choose(game: &Game) -> Lines {
    let name = line(format_args!("{}", name_of(game)));
    let keys = KEYS_CHOOSE.map(|text| line(format_args!("{text}")));
    let thrust = line(format_args!("THRUST {:.2} M/S2", game.acceleration()));
    let Some(delivery) = game.delivery() else {
        return lines_of(&[
            name,
            line(format_args!("NO TRIP WITH THIS")),
            line(format_args!("TOO MUCH GAS")),
            thrust,
            keys[1],
            keys[2],
        ]);
    };
    let (plan, mission) = (delivery.plan(), delivery.mission());
    let trip = plan.arrive - plan.depart;
    let limit = if trip > mission.deadline {
        line(format_args!(
            "LIMIT {:.0} DAYS LATE",
            mission.deadline / DAY
        ))
    } else {
        line(format_args!("LIMIT {:.0} DAYS", mission.deadline / DAY))
    };
    lines_of(&[
        name,
        line(format_args!("TRIP {:.1} DAYS", trip / DAY)),
        line(format_args!(
            "GAS {:.1} OF {:.0}",
            plan.gas_used, mission.gas
        )),
        limit,
        thrust,
        keys[0],
        keys[1],
        keys[2],
    ])
}

fn transit(game: &Game) -> Lines {
    let map = game.map();
    let eta = game.delivery().map_or(0.0, |delivery| {
        (delivery.plan().arrive - map.clock().seconds()) / DAY
    });
    let keys = KEYS_TRANSIT.map(|text| line(format_args!("{text}")));
    lines_of(&[
        line(format_args!("{}", name_of(game))),
        line(format_args!("{}", map.clock())),
        line(format_args!("RATE X{:.0}", map.clock().rate())),
        line(format_args!(
            "{} {:.2} MKM",
            map.focus().name(),
            map.distance_to_focus() / MILLION_KM
        )),
        line(format_args!("ETA {eta:.1} DAYS")),
        keys[0],
        keys[1],
    ])
}

fn docking(game: &Game) -> Lines {
    let keys = KEYS_DOCKING.map(|text| line(format_args!("{text}")));
    let flight = game.delivery().and_then(Delivery::eva);
    let hold = flight.is_some_and(Eva::hold);
    lines_of(&[
        line(format_args!("{}", name_of(game))),
        line(format_args!(
            "GAS {:.1} {}",
            flight.map_or(0.0, Eva::gas),
            if hold { "HOLD" } else { "FREE" }
        )),
        line(format_args!(
            "SPEED {:.2}",
            flight.map_or(0.0, |eva| eva.velocity().length())
        )),
        line(format_args!(
            "GOAL {:.1}",
            flight.map_or(0.0, Eva::distance_to_goal)
        )),
        keys[0],
        keys[1],
        keys[2],
    ])
}

fn over(game: &Game) -> Lines {
    let name = line(format_args!("{}", name_of(game)));
    let keys = line(format_args!("{KEYS_OVER}"));
    match game.verdict() {
        Some(Verdict::Won { points }) => lines_of(&[
            name,
            line(format_args!("DELIVERED")),
            line(format_args!("POINTS {points:.0}")),
            keys,
        ]),
        Some(Verdict::Lost(Loss::Late)) => {
            let (trip, limit) = game.delivery().map_or((0.0, 0.0), |delivery| {
                (
                    (delivery.plan().arrive - delivery.plan().depart) / DAY,
                    delivery.mission().deadline / DAY,
                )
            });
            lines_of(&[
                name,
                line(format_args!("TOO LATE")),
                line(format_args!("TRIP {trip:.1} DAYS")),
                line(format_args!("LIMIT {limit:.0} DAYS")),
                keys,
            ])
        }
        Some(Verdict::Lost(Loss::Lost)) => lines_of(&[
            name,
            line(format_args!("LOST IN SPACE")),
            line(format_args!("NO GAS OR ADRIFT")),
            keys,
        ]),
        Some(Verdict::Lost(Loss::TimedOut)) => lines_of(&[
            name,
            line(format_args!("TIMED OUT")),
            line(format_args!(
                "OVER {} MIN",
                MAX_DOCK_STEPS / STEPS_PER_MINUTE
            )),
            keys,
        ]),
        None => lines_of(&[name, keys]),
    }
}
