//! A model dropped into the box (card 9-47): the drawn mesh rests on the floor the way its hull
//! does, because the mesh was baked into the frame of the hull.

use crate::common::{Failure, Recorder, run, sandbox, step};
use app_sandbox3d::controls::{Piece, Requests};
use app_sandbox3d::mesh::MODEL;
use app_sandbox3d::model::Model;
use app_sandbox3d::sandbox::{DT, Sandbox};
use assets::dmesh::{IndexType, Vertex, encode_into, encoded_len};
use base::math::{Quat, Vec3};
use physics::core::BodyHandle;
use physics::d3::{
    BodyDesc, BodyKind, D3, DEFAULT_BROADPHASE_MARGIN, DEFAULT_SPECULATIVE_MARGIN,
    STANDARD_GRAVITY, Shape3, SleepConfig, SolverConfig, World, WorldConfig,
};

const BOX_TRIANGLES: [u32; 36] = [
    0, 1, 3, 0, 3, 2, 4, 6, 7, 4, 7, 5, 0, 4, 5, 0, 5, 1, 2, 3, 7, 2, 7, 6, 0, 2, 6, 0, 6, 4, 1, 5,
    7, 1, 7, 3,
];

/// A box of half sides 0.4, 0.8 and 1.2 that a modelling tool turned and put away from the origin.
fn corners() -> Vec<Vec3> {
    let turn = Quat::from_axis_angle(
        Vec3::new(1.0, 2.0, 3.0).normalized().unwrap_or(Vec3::Y),
        0.9,
    )
    .unwrap_or(Quat::IDENTITY);
    (0..8)
        .map(|k| {
            let sign = |bit: u32| if (k >> bit) & 1 == 1 { 1.0 } else { -1.0 };
            turn.rotate(Vec3::new(0.4 * sign(0), 0.8 * sign(1), 1.2 * sign(2)))
                + Vec3::new(5.0, -3.0, 2.0)
        })
        .collect()
}

pub(crate) fn model() -> Model {
    let points = corners();
    let vertices: Vec<Vertex> = points
        .iter()
        .map(|p| Vertex {
            position: [p.x, p.y, p.z],
            normal: [0.0, 1.0, 0.0],
            uv: [0.0, 0.0],
        })
        .collect();
    let len = encoded_len(8, BOX_TRIANGLES.len(), IndexType::U16).unwrap_or(0);
    let mut bytes = vec![0_u8; len];
    assert!(encode_into(&mut bytes, &vertices, &BOX_TRIANGLES, IndexType::U16).is_ok());
    let lines: Vec<String> = points
        .iter()
        .map(|p| format!("v {} {} {}", p.x, p.y, p.z))
        .collect();
    let text = lines.join("\n");
    Model::load(&bytes, &text).unwrap_or_else(|_| unreachable!())
}

fn with_model(seed: u64) -> Result<Sandbox, Failure> {
    let mut sandbox = sandbox(seed)?;
    sandbox.set_model(model());
    Ok(sandbox)
}

fn drop_model() -> Requests {
    Requests {
        drop: Some(Piece::Model),
        ..Requests::default()
    }
}

#[test]
fn a_model_piece_without_a_model_is_not_dropped() -> Result<(), Failure> {
    let mut quiet = sandbox(24)?;
    let mut asking = sandbox(24)?;
    let mut draw = Recorder::default();
    let base = step(&mut quiet, Requests::default(), &mut draw)?;
    let asked = step(&mut asking, drop_model(), &mut draw)?;
    assert_eq!(
        asked.spawned, base.spawned,
        "only the stream dropped a piece"
    );
    assert_eq!(asking.pieces(), quiet.pieces());
    run(&mut quiet, 200, &mut draw)?;
    run(&mut asking, 200, &mut draw)?;
    assert_eq!(
        asking.state_hash(),
        quiet.state_hash(),
        "the random stream was not touched"
    );
    Ok(())
}

/// The sandbox's physics world, without the stream.
fn physics_world() -> Result<World, Failure> {
    Ok(World::new(WorldConfig {
        max_bodies: 8,
        gravity: STANDARD_GRAVITY,
        max_pairs: 256,
        broadphase_margin: DEFAULT_BROADPHASE_MARGIN,
        max_manifolds: 256,
        max_joints: 0,
        speculative_margin: DEFAULT_SPECULATIVE_MARGIN,
        solver: SolverConfig::DEFAULT,
        sleep: SleepConfig::DEFAULT,
    })?)
}

/// The world heights of the baked mesh of `model` carried by the body `handle`.
fn drawn_heights(
    world: &World,
    handle: BodyHandle<D3>,
    model: &Model,
) -> Result<Vec<f32>, Failure> {
    let body = world.body(handle)?;
    let (at, turn) = (body.position(), body.rotation());
    Ok(model
        .mesh
        .vertices
        .iter()
        .map(|v| (at + turn.rotate(Vec3::new(v.position[0], v.position[1], v.position[2]))).y)
        .collect())
}

#[test]
fn a_dropped_model_rests_with_its_lowest_drawn_point_on_the_floor() -> Result<(), Failure> {
    let loaded = model();
    for (axis, angle) in [
        (Vec3::X, 0.3),
        (Vec3::new(1.0, 1.0, 0.0), 1.2),
        (Vec3::Z, 2.0),
        (Vec3::new(0.2, 1.0, 0.7), 2.9),
    ] {
        let mut world = physics_world()?;
        world.create_body(&BodyDesc::new(
            BodyKind::Static,
            Vec3::new(0.0, -0.5, 0.0),
            Shape3::Box {
                half_extents: Vec3::new(10.0, 0.5, 10.0),
            },
        ))?;
        let mut desc = BodyDesc::new(
            BodyKind::Dynamic,
            Vec3::new(0.0, 3.0, 0.0),
            Shape3::Hull(loaded.hull),
        );
        desc.rotation = Quat::from_axis_angle(axis.normalized().unwrap_or(Vec3::Y), angle)
            .unwrap_or(Quat::IDENTITY);
        let handle = world.create_body(&desc)?;
        for _ in 0..400 {
            world.step(DT)?;
        }
        let settled = drawn_heights(&world, handle, &loaded)?;
        let lowest = settled.iter().copied().fold(f32::INFINITY, f32::min);
        assert!(
            (-0.05..=0.05).contains(&lowest),
            "{axis:?} {angle}: the lowest drawn point is at {lowest}"
        );
        for _ in 0..60 {
            world.step(DT)?;
        }
        let later = drawn_heights(&world, handle, &loaded)?;
        for (a, b) in settled.iter().zip(&later) {
            assert!(
                (a - b).abs() < 0.01,
                "{axis:?} {angle}: it was still moving"
            );
        }
    }
    Ok(())
}

#[test]
fn the_stream_drops_the_model_when_there_is_one_and_not_otherwise() -> Result<(), Failure> {
    let mut with = with_model(24)?;
    let mut draw = Recorder::default();
    run(&mut with, 900, &mut draw)?;
    assert!(draw.instances.iter().any(|i| i.mesh.0 == MODEL));
    let mut without = sandbox(24)?;
    let mut other = Recorder::default();
    run(&mut without, 900, &mut other)?;
    assert!(other.instances.iter().all(|i| i.mesh.0 != MODEL));
    Ok(())
}

#[test]
fn a_model_run_is_repeatable() -> Result<(), Failure> {
    let hashes: Vec<u64> = (0..2)
        .map(|_| -> Result<u64, Failure> {
            let mut sandbox = with_model(24)?;
            let mut draw = Recorder::default();
            run(&mut sandbox, 300, &mut draw)?;
            Ok(sandbox.state_hash())
        })
        .collect::<Result<_, _>>()?;
    assert_eq!(hashes[0], hashes[1]);
    Ok(())
}
