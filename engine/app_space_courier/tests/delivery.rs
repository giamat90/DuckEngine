//! Card 9-176 (S7a): the deliveries of the game without a window: three missions, the player's
//! choice of acceleration (gas against time), the transit, the docking flight, the verdict and
//! the score, and a recorded win and loss that play back to the same verdict and hash.

use app_space_courier::bodies::Body;
use app_space_courier::clock::DAY;
use app_space_courier::delivery::{
    DOCKING_GAS, Delivery, DeliveryError, Loss, MAX_DOCK_STEPS, MISSIONS, Phase, Verdict,
};
use app_space_courier::demo;
use app_space_courier::eva::Eva;
use app_space_courier::planner::{DEFAULT_ACCELERATION, PlanError};
use app_space_courier::replay::{Player, Recorder, Replay};
use app_space_courier::thrusters::Keys;

fn forever(_step: u32) -> Keys {
    Keys {
        push: [1, 0, 0],
        turn: [0, 0, 0],
    }
}

fn idle(_step: u32) -> Keys {
    Keys::default()
}

/// Flies the docking of `delivery` with `keys` until the verdict; returns the steps run.
fn dock(delivery: &mut Delivery, keys: fn(u32) -> Keys) -> Result<u32, DeliveryError> {
    let mut steps = 0;
    while delivery.phase() == Phase::Docking {
        delivery.dock_step(keys(steps))?;
        steps += 1;
    }
    Ok(steps)
}

fn points(verdict: Option<Verdict>) -> f64 {
    match verdict {
        Some(Verdict::Won { points }) => points,
        other => panic!("not a win: {other:?}"),
    }
}

#[test]
fn there_are_three_missions_and_each_plans_with_the_standard_acceleration()
-> Result<(), DeliveryError> {
    assert_eq!(MISSIONS.len(), 3);
    let routes: Vec<(Body, Body)> = MISSIONS.iter().map(|m| (m.from, m.to)).collect();
    assert_eq!(
        routes,
        [
            (Body::Earth, Body::Moon),
            (Body::Moon, Body::Mars),
            (Body::Earth, Body::Jupiter)
        ]
    );
    for (index, mission) in MISSIONS.iter().enumerate() {
        let d = Delivery::new(index, DEFAULT_ACCELERATION)?;
        let days = (d.plan().arrive - d.plan().depart) / DAY;
        let deadline = mission.deadline / DAY;
        // Inside the deadline with room to choose a slower, thriftier thrust, and inside the gas.
        assert!(
            days < 0.8 * deadline,
            "{}: {days} days of {deadline}",
            mission.name
        );
        assert!(d.plan().gas_used < mission.gas, "{}", mission.name);
        assert_eq!(d.phase(), Phase::Transit);
        assert!(d.verdict().is_none());
    }
    Ok(())
}

#[test]
fn a_mission_that_does_not_exist_or_cannot_be_planned_is_an_error_value() {
    assert!(matches!(
        Delivery::new(3, DEFAULT_ACCELERATION),
        Err(DeliveryError::NoMission)
    ));
    assert!(matches!(
        Delivery::new(0, 0.0),
        Err(DeliveryError::Plan(PlanError::BadDrive))
    ));
    assert!(matches!(
        Delivery::new(0, f64::NAN),
        Err(DeliveryError::Plan(PlanError::BadDrive))
    ));
    // A big thrust over the long trip needs more gas than the mission gives.
    assert!(matches!(
        Delivery::new(2, 1.0),
        Err(DeliveryError::Plan(PlanError::InsufficientGas { .. }))
    ));
}

#[test]
fn a_slower_thrust_costs_less_gas_and_more_time() -> Result<(), DeliveryError> {
    for index in 0..MISSIONS.len() {
        let quick = Delivery::new(index, DEFAULT_ACCELERATION)?;
        let slow = Delivery::new(index, DEFAULT_ACCELERATION / 2.0)?;
        assert!(slow.plan().gas_used < quick.plan().gas_used);
        assert!(slow.plan().arrive > quick.plan().arrive);
    }
    Ok(())
}

#[test]
fn the_transit_ends_at_the_arrival_and_the_docking_starts_at_the_goal() -> Result<(), DeliveryError>
{
    let mut d = Delivery::new(0, DEFAULT_ACCELERATION)?;
    let arrive = d.travel()?;
    assert!((arrive - d.plan().arrive).abs() < f64::MIN_POSITIVE);
    assert_eq!(d.phase(), Phase::Docking);
    assert_eq!(d.docking_steps(), 0);
    let eva = d.eva().ok_or(DeliveryError::NoMission)?;
    assert!(eva.velocity().length() < f32::MIN_POSITIVE);
    // Travelling twice, or stepping the docking in transit, changes nothing.
    let again = d.travel()?;
    assert!((again - arrive).abs() < f64::MIN_POSITIVE);
    let mut fresh = Delivery::new(0, DEFAULT_ACCELERATION)?;
    fresh.dock_step(Keys::default())?;
    assert_eq!(fresh.phase(), Phase::Transit);
    assert_eq!(fresh.docking_steps(), 0);
    Ok(())
}

#[test]
fn the_demo_flight_wins_every_mission_and_a_thriftier_trip_scores_more() -> Result<(), DeliveryError>
{
    for (index, mission) in MISSIONS.iter().enumerate() {
        let mut d = Delivery::new(index, DEFAULT_ACCELERATION)?;
        d.travel()?;
        dock(&mut d, demo::keys)?;
        let p = points(d.verdict());
        assert!((400.0..=1000.0).contains(&p), "{}: {p}", mission.name);
        assert!((p - p.round()).abs() < f64::MIN_POSITIVE, "whole points");
        assert_eq!(d.phase(), Phase::Over);
    }
    // The score follows the formula: 400 + 300 gas share + 200 time share + 100 docking gas share,
    // and a thriftier (slower) trip with the same docking scores differently from a quick one.
    let mut results = Vec::new();
    for acceleration in [DEFAULT_ACCELERATION, DEFAULT_ACCELERATION / 2.0] {
        let mut d = Delivery::new(1, acceleration)?;
        d.travel()?;
        dock(&mut d, demo::keys)?;
        let eva_gas = d.eva().ok_or(DeliveryError::NoMission)?.gas();
        let m = &MISSIONS[1];
        let trip = d.plan().arrive - d.plan().depart;
        let expected = 400.0
            + 300.0 * (m.gas - d.plan().gas_used) / m.gas
            + 200.0 * (1.0 - trip / m.deadline)
            + 100.0 * f64::from(eva_gas) / f64::from(DOCKING_GAS);
        let got = points(d.verdict());
        assert!(
            (got - expected.round()).abs() < f64::MIN_POSITIVE,
            "{got} against {expected}"
        );
        results.push(got);
    }
    assert!((results[0] - results[1]).abs() >= 1.0);
    Ok(())
}

#[test]
fn a_trip_past_the_deadline_is_lost_on_arrival() -> Result<(), DeliveryError> {
    // The Moon run has a deadline of three days; a gentler thrust takes longer.
    let mut d = Delivery::new(0, 0.015)?;
    assert!(d.plan().arrive - d.plan().depart > MISSIONS[0].deadline);
    d.travel()?;
    assert_eq!(d.phase(), Phase::Over);
    assert_eq!(d.verdict(), Some(Verdict::Lost(Loss::Late)));
    assert!(d.eva().is_none());
    Ok(())
}

#[test]
fn pushing_until_the_gas_is_gone_loses_and_hanging_about_times_out() -> Result<(), DeliveryError> {
    let mut d = Delivery::new(0, DEFAULT_ACCELERATION)?;
    d.travel()?;
    dock(&mut d, forever)?;
    assert_eq!(d.verdict(), Some(Verdict::Lost(Loss::Lost)));
    let mut waiting = Delivery::new(0, DEFAULT_ACCELERATION)?;
    waiting.travel()?;
    let steps = dock(&mut waiting, idle)?;
    assert_eq!(steps, MAX_DOCK_STEPS);
    assert_eq!(waiting.verdict(), Some(Verdict::Lost(Loss::TimedOut)));
    // The verdict does not change afterwards, and stepping after it does nothing.
    waiting.dock_step(demo::keys(0))?;
    assert_eq!(waiting.verdict(), Some(Verdict::Lost(Loss::TimedOut)));
    Ok(())
}

/// Records a delivery's docking with `keys`: the replay and the verdict it reached.
fn record(index: usize, keys: fn(u32) -> Keys) -> Result<(Replay, Option<Verdict>), DeliveryError> {
    let mut d = Delivery::new(index, DEFAULT_ACCELERATION)?;
    d.travel()?;
    let mut recorder = Recorder::new();
    let mut steps = 0;
    while d.phase() == Phase::Docking {
        recorder.step(steps, keys(steps));
        d.dock_step(keys(steps))?;
        steps += 1;
    }
    let replay = recorder
        .replay(steps, d.state_hash())
        .ok_or(DeliveryError::NoMission)?;
    Ok((replay, d.verdict()))
}

/// Plays a replay back into a fresh delivery: the verdict and whether steps and hash agree.
fn play(index: usize, replay: Replay) -> Result<(Option<Verdict>, bool), DeliveryError> {
    let mut d = Delivery::new(index, DEFAULT_ACCELERATION)?;
    d.travel()?;
    let mut player = Player::new(replay);
    while let Some(keys) = player.advance(d.docking_steps()).keys {
        d.dock_step(keys)?;
    }
    let agrees = player.verdict(d.docking_steps(), d.state_hash()).agrees();
    Ok((d.verdict(), agrees))
}

#[test]
fn a_recorded_win_and_a_recorded_loss_of_each_mission_play_back_the_same()
-> Result<(), DeliveryError> {
    for index in 0..MISSIONS.len() {
        for keys in [demo::keys as fn(u32) -> Keys, forever, idle] {
            let (replay, verdict) = record(index, keys)?;
            let (again, agrees) = play(index, replay)?;
            assert_eq!(again, verdict, "mission {index}");
            assert!(agrees, "mission {index}");
        }
    }
    let wins = record(0, demo::keys)?.1;
    assert!(matches!(wins, Some(Verdict::Won { .. })));
    Ok(())
}

#[test]
fn the_docking_is_the_flight_of_the_core_and_ends_on_its_hash() -> Result<(), DeliveryError> {
    let mut d = Delivery::new(1, DEFAULT_ACCELERATION)?;
    d.travel()?;
    let steps = dock(&mut d, demo::keys)?;
    // The same keys on a bare flight of the same start give the same state.
    let mut bare =
        Eva::new(&app_space_courier::delivery::docking_start()).map_err(DeliveryError::Physics)?;
    for step in 0..steps {
        bare.step(demo::keys(step))
            .map_err(DeliveryError::Physics)?;
    }
    assert_eq!(bare.state_hash(), d.state_hash());
    Ok(())
}

/// Steps at which the hold is switched in the hold script, and the keys it flies with.
const HOLD_OFF_AT: u32 = 100;
const HOLD_ON_AT: u32 = 200;

#[test]
fn the_hold_is_switched_recorded_and_played_back() -> Result<(), DeliveryError> {
    // A delivery that switches the hold off at one step and on at another, recorded and replayed.
    let mut d = Delivery::new(0, DEFAULT_ACCELERATION)?;
    d.set_hold(false); // outside the docking: nothing happens
    d.travel()?;
    let mut recorder = Recorder::new();
    let mut steps = 0;
    while d.phase() == Phase::Docking {
        if steps == HOLD_OFF_AT || steps == HOLD_ON_AT {
            let on = steps == HOLD_ON_AT;
            d.set_hold(on);
            recorder.hold(steps);
        }
        recorder.step(steps, demo::keys(steps));
        d.dock_step(demo::keys(steps))?;
        steps += 1;
    }
    let verdict = d.verdict();
    let replay = recorder
        .replay(steps, d.state_hash())
        .ok_or(DeliveryError::NoMission)?;
    let mut again = Delivery::new(0, DEFAULT_ACCELERATION)?;
    again.travel()?;
    let mut player = Player::new(replay);
    let mut hold = true;
    loop {
        let step = player.advance(again.docking_steps());
        for _ in 0..step.toggles {
            hold = !hold;
            again.set_hold(hold);
        }
        let Some(keys) = step.keys else { break };
        again.dock_step(keys)?;
    }
    assert!(again.eva().is_some_and(|eva| eva.hold() == hold));
    assert_eq!(again.verdict(), verdict);
    assert!(hold, "the hold is on again at the end");
    assert!(
        player
            .verdict(again.docking_steps(), again.state_hash())
            .agrees()
    );
    Ok(())
}

#[test]
fn the_replay_does_not_carry_the_mission_but_the_points_follow_it() -> Result<(), DeliveryError> {
    let (replay, _) = record(0, demo::keys)?;
    let (moon, agrees_moon) = play(0, replay.clone())?;
    let (mars, agrees_mars) = play(1, replay)?;
    // The same docking agrees with its hash in either mission, but each mission scores it
    // differently.
    assert!(agrees_moon && agrees_mars);
    assert!(points(moon) > 0.0 && (points(moon) - points(mars)).abs() >= 1.0);
    Ok(())
}
