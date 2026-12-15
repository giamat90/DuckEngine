//! Card 9-178 (S8a): map textures on the bodies of the map. The picture on a texture is a map
//! (north up, east to the right, longitude 0 in the middle); the stock sphere runs its U the other
//! way and starts at longitude 0, so the texture put on it is turned, and these tests pin that the
//! marked places of the map land on the right places of the sphere, without a device.

use app_sandbox3d::mesh::unit_meshes;
use app_space_courier::bodies::{Body, position};
use app_space_courier::imagery::{
    EAST_MARK, NORTH_MARK, PRIME_MARK, SOUTH_MARK, Texels, graticule, has_map, orientation, upload,
};
use app_space_courier::map::Map;
use app_space_courier::view::View;
use base::math::Vec3;
use render::device::IRenderDevice;
use render::ids::TextureId;
use render::mesh::MeshVertex;
use render::null::NullDevice;
use render::srgb::{colour_to_linear, to_linear};
use std::fmt::Debug;

const VIEW: (u32, u32) = (800, 450);
fn plain() -> TextureId {
    TextureId::from_raw(0, 1)
}

fn moon_map() -> TextureId {
    TextureId::from_raw(7, 1)
}
/// Segments around the stock sphere and the bands from pole to pole.
const SEGMENTS: usize = 24;
const RINGS: usize = 12;

fn ok<T, E: Debug>(result: Result<T, E>) -> Result<T, String> {
    result.map_err(|e| format!("{e:?}"))
}

fn sphere_vertices() -> Result<Vec<MeshVertex>, String> {
    let [sphere, _, _] = unit_meshes().ok_or("no meshes")?;
    Ok(sphere.vertices)
}

/// The vertex of the stock sphere at segment `s` and ring `k` (the vertices run ring by ring, each
/// ring with `SEGMENTS + 1` of them).
fn vertex_at(vertices: &[MeshVertex], s: usize, k: usize) -> Result<MeshVertex, String> {
    vertices
        .get(k * (SEGMENTS + 1) + s)
        .copied()
        .ok_or_else(|| format!("no vertex {s} {k}"))
}

/// The map as it is drawn on a sphere, and the colour it gives at `vertex`.
fn colour_at(sphere_map: &Texels, vertex: &MeshVertex) -> [u8; 4] {
    sphere_map.sample(vertex.uv[0], vertex.uv[1])
}

fn sphere_map() -> Texels {
    graticule([0.5, 0.5, 0.5, 1.0]).for_sphere()
}

#[test]
fn the_graticule_has_the_marks_where_a_map_has_them() {
    let map = graticule([0.5, 0.5, 0.5, 1.0]);
    // North up: the top row is the north cap, the bottom row the south cap.
    assert_eq!(map.texel(map.width() / 4, 0), NORTH_MARK);
    assert_eq!(map.texel(map.width() / 4, map.height() - 1), SOUTH_MARK);
    // Longitude 0 in the middle.
    assert_eq!(map.texel(map.width() / 2, map.height() / 2 + 2), PRIME_MARK);
    // East to the right: the mark of 90 degrees east is in the right half, at 45 degrees north,
    // so above the middle.
    let (x, y) = (map.width() * 3 / 4, map.height() / 4);
    assert_eq!(map.texel(x, y), EAST_MARK);
    assert_ne!(map.texel(map.width() / 4, y), EAST_MARK);
}

#[test]
fn the_east_mark_lands_at_ninety_degrees_east_on_the_sphere() -> Result<(), String> {
    let vertices = sphere_vertices()?;
    let map = sphere_map();
    // Longitude 90 east, latitude 45 north: east is -z where longitude 0 is +x, north is +y.
    let ring = RINGS / 4;
    let vertex = vertex_at(&vertices, SEGMENTS * 3 / 4, ring)?;
    let want = [
        0.0,
        45.0_f32.to_radians().sin(),
        -(45.0_f32.to_radians().cos()),
    ];
    for (got, wanted) in vertex.position.iter().zip(want) {
        assert!(
            (got - wanted).abs() < 1e-5,
            "vertex at {:?}",
            vertex.position
        );
    }
    assert_eq!(colour_at(&map, &vertex), EAST_MARK);
    // 90 degrees west, the same latitude: not the mark.
    let west = vertex_at(&vertices, SEGMENTS / 4, ring)?;
    assert_ne!(colour_at(&map, &west), EAST_MARK);
    Ok(())
}

#[test]
fn longitude_zero_is_at_plus_x_and_the_poles_are_up_and_down() -> Result<(), String> {
    let vertices = sphere_vertices()?;
    let map = sphere_map();
    // The equator is ring RINGS / 2; segment 0 and the last segment are the same point, +x.
    let first = vertex_at(&vertices, 0, RINGS / 2)?;
    let last = vertex_at(&vertices, SEGMENTS, RINGS / 2)?;
    assert!(first.position[0] > 0.99);
    assert_eq!(colour_at(&map, &first), PRIME_MARK);
    assert_eq!(colour_at(&map, &last), PRIME_MARK);
    let north = vertex_at(&vertices, 3, 0)?;
    let south = vertex_at(&vertices, 3, RINGS)?;
    assert!(north.position[1] > 0.99 && south.position[1] < -0.99);
    assert_eq!(colour_at(&map, &north), NORTH_MARK);
    assert_eq!(colour_at(&map, &south), SOUTH_MARK);
    Ok(())
}

#[test]
fn turning_the_map_for_the_sphere_keeps_every_texel() {
    let map = graticule([0.5, 0.5, 0.5, 1.0]);
    let turned = map.for_sphere();
    assert_eq!(
        (turned.width(), turned.height()),
        (map.width(), map.height())
    );
    let count = |t: &Texels, c: [u8; 4]| {
        (0..t.height())
            .flat_map(|y| (0..t.width()).map(move |x| (x, y)))
            .filter(|&(x, y)| t.texel(x, y) == c)
            .count()
    };
    for mark in [NORTH_MARK, SOUTH_MARK, PRIME_MARK, EAST_MARK] {
        assert_eq!(count(&map, mark), count(&turned, mark));
        assert!(count(&map, mark) > 0);
    }
}

#[test]
fn only_the_moon_the_earth_and_mars_have_a_map() {
    assert!(has_map(Body::Earth) && has_map(Body::Moon) && has_map(Body::Mars));
    assert!(!has_map(Body::Sun) && !has_map(Body::Jupiter));
}

#[test]
fn the_moon_shows_the_earth_its_longitude_zero_and_the_others_keep_theirs() {
    for t in [0.0, 1.0e6, 9.0e8] {
        let to_earth = {
            let (e, m) = (position(Body::Earth, t), position(Body::Moon, t));
            let (dx, dz) = (e.x - m.x, e.z - m.z);
            let length = dx.hypot(dz);
            (dx / length, dz / length)
        };
        let prime = orientation(Body::Moon, t).rotate(Vec3::new(1.0, 0.0, 0.0));
        assert!(
            (f64::from(prime.x) - to_earth.0).abs() < 1e-4,
            "t {t}: {prime:?}"
        );
        assert!(
            (f64::from(prime.z) - to_earth.1).abs() < 1e-4,
            "t {t}: {prime:?}"
        );
        assert!(prime.y.abs() < 1e-6);
        // The north pole stays up.
        let up = orientation(Body::Moon, t).rotate(Vec3::new(0.0, 1.0, 0.0));
        assert!((up.y - 1.0).abs() < 1e-6);
        let mars = orientation(Body::Mars, t).rotate(Vec3::new(1.0, 0.0, 0.0));
        assert!((mars.x - 1.0).abs() < 1e-6);
    }
}

#[test]
fn the_map_draws_a_body_with_its_map_and_the_others_plain() -> Result<(), String> {
    let mut view = ok(View::new(plain(), VIEW))?;
    view.set_maps(&[(Body::Moon, moon_map())]);
    let map = Map::new();
    view.update_map(&map);
    let instances = view.scene().instances();
    assert!(!instances.is_empty());
    let with_map = instances.iter().filter(|i| i.texture == moon_map()).count();
    // The Moon is drawn once as a sphere (and once more as a marker when it is too small to see);
    // the marker is plain.
    assert_eq!(with_map, 1, "one sphere has the Moon's map");
    assert!(instances.iter().any(|i| i.texture == plain()));
    Ok(())
}

#[test]
fn a_body_with_a_map_is_not_tinted_by_its_colour() -> Result<(), String> {
    let mut view = ok(View::new(plain(), VIEW))?;
    view.set_maps(&[(Body::Moon, moon_map())]);
    view.update_map(&Map::new());
    let tint = view
        .scene()
        .instances()
        .iter()
        .find(|i| i.texture == moon_map())
        .map(|i| i.material.colour)
        .ok_or("no Moon")?;
    // The map carries the colour; the material only dims it (the Sun's glow is for the Sun alone).
    assert!(
        tint.iter().all(|c| (c - 1.0).abs() < f32::EPSILON),
        "{tint:?}"
    );
    Ok(())
}

#[test]
fn every_column_of_the_sphere_picture_is_the_column_the_turn_names() {
    let map = graticule([0.5, 0.5, 0.5, 1.0]);
    let turned = map.for_sphere();
    let width = map.width();
    // One texel off anywhere would show here, not only inside a wide mark.
    for x in 0..width {
        let from = (width / 2 + width - 1 - x) % width;
        for y in [0, 10, map.height() / 2, map.height() - 1] {
            assert_eq!(turned.texel(x, y), map.texel(from, y), "column {x} row {y}");
        }
    }
}

#[test]
fn a_picture_needs_its_exact_bytes_and_no_zero_side() {
    assert!(Texels::from_rgba(2, 2, vec![0; 16]).is_some());
    assert!(Texels::from_rgba(2, 2, vec![0; 15]).is_none());
    assert!(Texels::from_rgba(0, 2, Vec::new()).is_none());
    assert!(Texels::from_rgba(2, 0, Vec::new()).is_none());
    assert!(Texels::from_rgba(u32::MAX, u32::MAX, vec![0; 4]).is_none());
}

#[test]
fn a_texture_the_device_refuses_is_an_error_and_leaves_nothing_behind() -> Result<(), String> {
    let mut device = NullDevice::new();
    let too_wide = ok(Texels::from_rgba(8192, 1, vec![0; 8192 * 4]).ok_or("no picture"))?;
    assert!(upload(&mut device, &too_wide).is_err());
    // A good one still works on the same device.
    let good = graticule([0.5, 0.5, 0.5, 1.0]);
    let texture = ok(upload(&mut device, &good))?;
    device.destroy_texture(texture);
    Ok(())
}

// ---- linear light (card 9-25) ----

/// A colour channel that is the same up to rounding.
fn same(a: f32, b: f32) -> bool {
    (a - b).abs() < 1.0e-5
}

#[test]
fn a_body_without_a_map_enters_the_scene_as_linear_light() -> Result<(), String> {
    let mut view = ok(View::new(plain(), VIEW))?;
    view.update_map(&Map::new());
    let raw = Body::Moon.colour();
    let linear = colour_to_linear(raw);
    let colours: Vec<[f32; 4]> = view
        .scene()
        .instances()
        .iter()
        .map(|i| i.material.colour)
        .collect();
    let is = |want: [f32; 4]| {
        colours
            .iter()
            .any(|c| c.iter().zip(want).all(|(a, b)| same(*a, b)))
    };
    assert!(
        is(linear),
        "the Moon's colour, decoded: {linear:?} in {colours:?}"
    );
    assert!(
        !is(raw),
        "the raw sRGB colour {raw:?} must not reach the shader"
    );
    Ok(())
}

#[test]
fn the_light_of_the_flight_and_of_the_map_is_given_in_linear_light() -> Result<(), String> {
    let mut view = ok(View::new(plain(), VIEW))?;
    let flight = view.scene().light().ambient;
    assert!(
        same(flight[0], to_linear(0.12)) && same(flight[2], to_linear(0.16)),
        "{flight:?}"
    );
    let colour = view.scene().light().colour;
    assert!(
        same(colour[1], to_linear(0.97)) && same(colour[2], to_linear(0.9)),
        "{colour:?}"
    );
    view.update_map(&Map::new());
    let map = view.scene().light().ambient;
    assert!(
        same(map[0], to_linear(0.3)) && same(map[2], to_linear(0.34)),
        "{map:?}"
    );
    Ok(())
}
