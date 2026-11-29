//! After a warm-up that has created the tables and grown the columns, structural changes and the
//! command buffer make no allocator call on the calling thread (digest section 4: zero heap
//! allocations per frame on hot paths; counting allocator with per-thread counters).

use base::alloc::{CountingAllocator, count_allocations};
use ecs::{Commands, EcsError, Entity, World};
use std::alloc::System;

#[global_allocator]
static ALLOCATOR: CountingAllocator<System> = CountingAllocator::new(System);

#[derive(Clone, Copy)]
struct Position(f32);

#[derive(Clone, Copy)]
struct Velocity(f32);

#[derive(Clone, Copy)]
struct Marker(u32);

const ENTITIES: usize = 64;

/// Reads every component an entity has, so the fields are used.
fn read_sum(world: &World, entity: Entity) -> f32 {
    let position = world.get::<Position>(entity).map_or(0.0, |p| p.0);
    let velocity = world.get::<Velocity>(entity).map_or(0.0, |v| v.0);
    let marker = world.get::<Marker>(entity).map_or(0, |m| m.0);
    position + velocity + f32::from(u16::try_from(marker).unwrap_or(0))
}

/// One frame of structural churn through the world's own calls.
fn direct_frame(world: &mut World, scratch: &mut Vec<Entity>) -> usize {
    scratch.clear();
    for i in 0..ENTITIES {
        let Ok(entity) = world.spawn() else { return 0 };
        scratch.push(entity);
        let _ = world.insert(entity, Position(1.0));
        let _ = world.insert(entity, Velocity(2.0));
        if i % 2 == 0 {
            let _ = world.insert(entity, Marker(3));
        }
    }
    for entity in scratch.iter().step_by(2) {
        let _ = world.remove::<Marker>(*entity);
    }
    for entity in scratch.iter().step_by(3) {
        let _ = world.remove::<Velocity>(*entity);
    }
    let alive = world.len();
    for entity in scratch.iter() {
        assert!(read_sum(world, *entity) >= 0.0);
        let _ = world.despawn(*entity);
    }
    alive
}

#[test]
fn the_counter_sees_an_allocation() {
    let ((), counts) = count_allocations(|| drop(std::hint::black_box(vec![1_u8; 16])));
    assert!(
        counts.calls() >= 1,
        "the counting allocator is not installed"
    );
}

#[test]
fn the_warm_up_does_allocate_so_the_zero_below_means_something() {
    let mut world = World::new();
    let mut scratch = Vec::with_capacity(ENTITIES);
    let (alive, counts) = count_allocations(|| direct_frame(&mut world, &mut scratch));
    assert_eq!(alive, ENTITIES);
    assert!(counts.calls() > 0);
}

#[test]
fn direct_structural_changes_do_not_allocate_after_warm_up() {
    let mut world = World::new();
    let mut scratch = Vec::with_capacity(ENTITIES);
    assert_eq!(direct_frame(&mut world, &mut scratch), ENTITIES);
    let (alive, counts) = count_allocations(|| {
        let mut alive = 0;
        for _ in 0..20 {
            alive += direct_frame(&mut world, &mut scratch);
        }
        alive
    });
    assert_eq!(alive, 20 * ENTITIES);
    assert_eq!(counts.calls(), 0);
}

#[test]
fn the_command_buffer_does_not_allocate_after_warm_up() {
    let mut world = World::new();
    let mut commands = Commands::new();
    // One warm-up frame creates the tables, the queues and the capacities.
    buffered_frame_no_vec(&mut world, &mut commands);
    let ((), counts) = count_allocations(|| {
        for _ in 0..20 {
            buffered_frame_no_vec(&mut world, &mut commands);
        }
    });
    assert_eq!(counts.calls(), 0);
}

/// One frame of churn through the command buffer: spawn and fill, then remove and despawn.
fn buffered_frame_no_vec(world: &mut World, commands: &mut Commands) {
    for i in 0..ENTITIES {
        let pending = commands.spawn();
        commands.insert(pending, Position(1.0));
        commands.insert(pending, Velocity(2.0));
        if i % 2 == 0 {
            commands.insert(pending, Marker(3));
        }
    }
    commands.apply(world);
    for i in 0..commands.spawned().len() {
        let Some(Some(entity)) = commands.spawned().get(i).copied() else {
            continue;
        };
        commands.remove::<Marker>(entity);
        commands.despawn(entity);
    }
    commands.apply(world);
}

#[test]
fn queries_do_not_allocate_after_warm_up() {
    use ecs::{Read, Write};
    use jobs::inline::InlineScheduler;
    use jobs::reversed::ReversedScheduler;

    let mut world = World::new();
    let mut scratch = Vec::with_capacity(ENTITIES);
    for i in 0..ENTITIES {
        let Ok(entity) = world.spawn() else {
            panic!("spawn");
        };
        scratch.push(entity);
        assert!(world.insert(entity, Position(1.0)).is_ok());
        if i % 2 == 0 {
            assert!(world.insert(entity, Velocity(2.0)).is_ok());
        }
    }
    let run = |world: &mut World| {
        let _ = world.for_each::<(Write<Position>, Read<Velocity>), _>(|(p, v)| p.0 += v.0);
        let _ = world.par_for_each::<Write<Position>, _>(&InlineScheduler, 4, |p| p.0 += 1.0);
        let _ = world.par_for_each::<Write<Position>, _>(&ReversedScheduler, 4, |p| p.0 += 1.0);
    };
    run(&mut world);
    let ((), counts) = count_allocations(|| {
        for _ in 0..20 {
            run(&mut world);
        }
    });
    assert_eq!(counts.calls(), 0);
    // The queries really ran: 21 rounds of +1 +1 on every entity, +2 more on the even ones.
    let first = scratch.first().and_then(|e| world.get::<Position>(*e));
    assert_eq!(
        first.map(|p| p.0.to_bits()),
        Some((1.0_f32 + 21.0 * 4.0).to_bits())
    );
}

/// One frame that only spawns `count` entities with two components and then despawns them: the
/// frame of a game that drops a batch of pieces.
fn spawning_frame(
    world: &mut World,
    scratch: &mut Vec<Entity>,
    count: usize,
) -> Result<(), EcsError> {
    scratch.clear();
    for _ in 0..count {
        let entity = world.spawn()?;
        scratch.push(entity);
        world.insert(entity, Position(1.0))?;
        world.insert(entity, Velocity(2.0))?;
    }
    for entity in scratch.iter() {
        world.despawn(*entity)?;
    }
    Ok(())
}

const BIG_BATCH: usize = 4 * ENTITIES;

#[test]
fn a_batch_larger_than_the_warm_up_allocates_without_a_reserve() -> Result<(), EcsError> {
    let mut world = World::new();
    let mut scratch = Vec::with_capacity(BIG_BATCH);
    spawning_frame(&mut world, &mut scratch, ENTITIES)?;
    let (frame, counts) = count_allocations(|| spawning_frame(&mut world, &mut scratch, BIG_BATCH));
    frame?;
    assert!(counts.calls() > 0);
    Ok(())
}

#[test]
fn a_batch_larger_than_the_warm_up_does_not_allocate_after_a_reserve() -> Result<(), EcsError> {
    let mut world = World::new();
    let mut scratch = Vec::with_capacity(BIG_BATCH);
    // The warm-up creates the tables; the reserve then makes room for the bigger batch.
    spawning_frame(&mut world, &mut scratch, ENTITIES)?;
    world.reserve(BIG_BATCH)?;
    let (frame, counts) = count_allocations(|| spawning_frame(&mut world, &mut scratch, BIG_BATCH));
    frame?;
    assert_eq!(counts.calls(), 0);
    assert_eq!(scratch.len(), BIG_BATCH);
    assert_eq!(world.len(), 0);
    Ok(())
}

#[test]
fn a_reserve_counts_the_live_entities_already_there() -> Result<(), EcsError> {
    let mut world = World::new();
    let mut scratch = Vec::with_capacity(BIG_BATCH);
    spawning_frame(&mut world, &mut scratch, ENTITIES)?;
    let mut kept = Vec::new();
    for _ in 0..ENTITIES {
        let entity = world.spawn()?;
        world.insert(entity, Position(0.0))?;
        world.insert(entity, Velocity(0.0))?;
        kept.push(entity);
    }
    world.reserve(BIG_BATCH)?;
    let (frame, counts) = count_allocations(|| spawning_frame(&mut world, &mut scratch, BIG_BATCH));
    frame?;
    assert_eq!(counts.calls(), 0);
    assert_eq!(scratch.len(), BIG_BATCH);
    assert_eq!(world.len(), kept.len());
    Ok(())
}
