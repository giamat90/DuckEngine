//! After a warm-up the update makes no allocator call on the calling thread (digest section 4:
//! zero heap allocations per frame on hot paths; counting allocator with per-thread counters).

use base::alloc::{CountingAllocator, count_allocations};
use base::math::Vec2;
use ecs::World;
use scene::{SceneError, Transform2D, TransformUpdater, set_parent};
use std::alloc::System;

#[global_allocator]
static ALLOCATOR: CountingAllocator<System> = CountingAllocator::new(System);

#[test]
fn the_counter_sees_an_allocation() {
    let ((), counts) = count_allocations(|| drop(std::hint::black_box(vec![1_u8; 16])));
    assert!(counts.allocations >= 1);
}

#[test]
fn updating_a_warm_scene_does_not_allocate() -> Result<(), SceneError> {
    let mut world = World::new();
    let mut parents = Vec::new();
    for i in 0..8_u8 {
        let root = world.spawn()?;
        world.insert(
            root,
            Transform2D::from_position(Vec2::new(f32::from(i), 0.0)),
        )?;
        parents.push(root);
        for _ in 0..8 {
            let child = world.spawn()?;
            world.insert(child, Transform2D::from_position(Vec2::new(0.0, 1.0)))?;
            set_parent(&mut world, child, root)?;
        }
    }
    let mut updater = TransformUpdater::new();
    updater.update(&mut world)?;
    let (report, counts) = count_allocations(|| updater.update(&mut world));
    assert_eq!(report?.updated, 72);
    assert_eq!(counts.allocations, 0);
    Ok(())
}

const FIRST: usize = 8;
const BATCH: usize = 64;

/// A world with `FIRST` roots that has been updated once, so its tables exist.
fn warm_world(updater: &mut TransformUpdater) -> Result<World, SceneError> {
    let mut world = World::new();
    for i in 0..FIRST {
        let entity = world.spawn()?;
        world.insert(
            entity,
            Transform2D::from_position(Vec2::new(f32::from(u8::try_from(i).unwrap_or(0)), 0.0)),
        )?;
    }
    updater.update(&mut world)?;
    Ok(world)
}

/// A frame that adds `BATCH` roots and updates: the first update of an entity inserts its world
/// transform, so the entity changes table.
fn spawning_frame(world: &mut World, updater: &mut TransformUpdater) -> Result<usize, SceneError> {
    for _ in 0..BATCH {
        let entity = world.spawn()?;
        world.insert(entity, Transform2D::from_position(Vec2::new(0.0, 1.0)))?;
    }
    Ok(updater.update(world)?.updated)
}

#[test]
fn a_frame_that_adds_roots_allocates_without_reserves() -> Result<(), SceneError> {
    let mut updater = TransformUpdater::new();
    let mut world = warm_world(&mut updater)?;
    let (touched, counts) = count_allocations(|| spawning_frame(&mut world, &mut updater));
    assert_eq!(touched?, FIRST + BATCH);
    assert!(counts.calls() > 0);
    Ok(())
}

#[test]
fn a_frame_that_adds_roots_does_not_allocate_after_the_reserves() -> Result<(), SceneError> {
    let mut updater = TransformUpdater::new();
    let mut world = warm_world(&mut updater)?;
    world.reserve(BATCH)?;
    updater.reserve_roots(FIRST + BATCH)?;
    let (touched, counts) = count_allocations(|| spawning_frame(&mut world, &mut updater));
    assert_eq!(touched?, FIRST + BATCH);
    assert_eq!(counts.calls(), 0);
    Ok(())
}

#[test]
fn a_reserve_of_roots_that_cannot_be_named_is_an_error() {
    let mut updater = TransformUpdater::new();
    assert_eq!(
        updater.reserve_roots(usize::MAX),
        Err(SceneError::Ecs(ecs::EcsError::OutOfMemory))
    );
}
