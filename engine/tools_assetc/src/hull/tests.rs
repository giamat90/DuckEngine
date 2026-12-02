use super::*;

const EPS: f64 = 1.0e-9;

fn cube(side: f64) -> Vec<[f64; 3]> {
    (0..8)
        .map(|k| [k & 1, (k >> 1) & 1, (k >> 2) & 1].map(|bit| f64::from(bit) * side))
        .collect()
}

/// A deterministic spread of `n` points on a sphere of radius 1 (a spiral), no three on a line.
fn sphere(n: usize) -> Vec<[f64; 3]> {
    let golden = core::f64::consts::PI * (3.0 - 5.0_f64.sqrt());
    let count = f64::from(u32::try_from(n).unwrap_or(u32::MAX));
    (0..n)
        .map(|i| {
            let step = f64::from(u32::try_from(i).unwrap_or(u32::MAX));
            let y = 1.0 - 2.0 * (step + 0.5) / count;
            let ring = (1.0 - y * y).sqrt();
            let turn = golden * step;
            [ring * turn.cos(), y, ring * turn.sin()]
        })
        .collect()
}

/// The points as `f32`, rounded the way a file would hold them.
fn single(points: &[[f64; 3]]) -> Vec<[f32; 3]> {
    points
        .iter()
        .map(|p| p.map(|x| x.to_string().parse::<f32>().unwrap_or_default()))
        .collect()
}

fn text_points(bytes: &[u8]) -> Vec<[f32; 3]> {
    String::from_utf8_lossy(bytes)
        .lines()
        .filter_map(|l| l.strip_prefix("v "))
        .map(|l| {
            let n: Vec<f32> = l
                .split_whitespace()
                .filter_map(|w| w.parse().ok())
                .collect();
            [n[0], n[1], n[2]]
        })
        .collect()
}

fn obj_of(points: &[[f64; 3]], faces: &[&str]) -> Vec<u8> {
    let vertices = points
        .iter()
        .map(|p| format!("v {} {} {}\n", p[0], p[1], p[2]));
    let faces = faces.iter().map(|f| format!("f {f}\n"));
    vertices.chain(faces).collect::<String>().into_bytes()
}

#[test]
fn a_cube_has_eight_corners_and_its_volume() {
    let h = convex_hull(&cube(2.0), EPS).unwrap_or_else(|| unreachable!());
    assert_eq!(h.corners.len(), 8);
    assert!((h.volume - 8.0).abs() < 1.0e-9, "{}", h.volume);
}

#[test]
fn points_inside_on_a_face_and_on_an_edge_are_not_corners() {
    let mut p = cube(2.0);
    p.push([1.0, 1.0, 1.0]); // inside
    p.push([1.0, 1.0, 0.0]); // on a face
    p.push([1.0, 0.0, 0.0]); // on an edge
    p.push([0.0, 0.0, 0.0]); // a repeat
    let h = convex_hull(&p, EPS).unwrap_or_else(|| unreachable!());
    assert_eq!(h.corners.len(), 8);
    assert!((h.volume - 8.0).abs() < 1.0e-9);
}

#[test]
fn a_tetrahedron_has_four_corners_and_a_sixth_of_the_cube_corner_volume() {
    let p = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
    ];
    let h = convex_hull(&p, EPS).unwrap_or_else(|| unreachable!());
    assert_eq!(h.corners.len(), 4);
    assert!((h.volume - 1.0 / 6.0).abs() < 1.0e-12);
}

#[test]
fn points_with_no_volume_have_no_hull() {
    assert!(convex_hull(&[], EPS).is_none());
    assert!(convex_hull(&[[0.0; 3]; 3], EPS).is_none());
    let line = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [2.0, 0.0, 0.0],
        [3.0, 0.0, 0.0],
    ];
    assert!(convex_hull(&line, EPS).is_none());
    let square = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [1.0, 1.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.5, 0.5, 0.0],
    ];
    assert!(convex_hull(&square, EPS).is_none());
}

#[test]
fn the_hull_does_not_depend_on_the_order_of_the_points() {
    let mut p = sphere(60);
    let a = convex_hull(&p, EPS).unwrap_or_else(|| unreachable!());
    p.reverse();
    let b = convex_hull(&p, EPS).unwrap_or_else(|| unreachable!());
    assert_eq!(a.corners.len(), b.corners.len());
    assert!((a.volume - b.volume).abs() < 1.0e-9);
}

#[test]
fn a_sphere_of_points_is_all_corners_and_close_to_the_ball() {
    let h = convex_hull(&sphere(200), EPS).unwrap_or_else(|| unreachable!());
    assert_eq!(h.corners.len(), 200);
    let ball = 4.0 / 3.0 * core::f64::consts::PI;
    assert!(h.volume < ball && h.volume > 0.95 * ball, "{}", h.volume);
}

#[test]
fn a_hull_of_few_corners_is_kept_whole_with_ratio_one() {
    let r = reduce(&single(&cube(2.0)), MAX_CORNERS).unwrap_or_else(|| unreachable!());
    assert_eq!(r.corners.len(), 8);
    assert_eq!(r.exact_corners, 8);
    assert!((r.volume_ratio - 1.0).abs() < 1.0e-12);
}

#[test]
fn a_hull_of_many_corners_is_reduced_to_the_limit_from_inside() {
    let r = reduce(&single(&sphere(70)), MAX_CORNERS).unwrap_or_else(|| unreachable!());
    assert_eq!(r.exact_corners, 70);
    assert_eq!(r.corners.len(), MAX_CORNERS);
    assert!(
        r.volume_ratio < 1.0 && r.volume_ratio > 0.8,
        "{}",
        r.volume_ratio
    );
    // Every kept corner is one of the input points: the reduction does not invent points.
    let input = single(&sphere(70));
    for c in &r.corners {
        assert!(input.contains(c), "{c:?}");
    }
}

#[test]
fn a_smaller_limit_keeps_less_volume() {
    let a = reduce(&single(&sphere(70)), 32).unwrap_or_else(|| unreachable!());
    let b = reduce(&single(&sphere(70)), 12).unwrap_or_else(|| unreachable!());
    assert_eq!(b.corners.len(), 12);
    assert!(b.volume_ratio < a.volume_ratio);
}

#[test]
fn the_reduction_is_the_same_for_the_same_points() {
    let a = reduce(&single(&sphere(50)), MAX_CORNERS).unwrap_or_else(|| unreachable!());
    let b = reduce(&single(&sphere(50)), MAX_CORNERS).unwrap_or_else(|| unreachable!());
    assert_eq!(a, b);
}

#[test]
fn a_box_with_a_dent_of_many_points_keeps_the_box() {
    // 8 corners of a box and a cloud of points inside: the reduction is the box.
    let mut p = cube(4.0);
    for i in 0..40 {
        let t = f64::from(i) / 40.0;
        p.push([1.0 + 2.0 * t, 1.0 + (t * 7.0) % 2.0, 1.0 + (t * 3.0) % 2.0]);
    }
    let r = reduce(&single(&p), MAX_CORNERS).unwrap_or_else(|| unreachable!());
    assert_eq!(r.corners.len(), 8);
}

#[test]
fn text_output_has_a_report_line_and_one_v_line_per_corner() {
    let obj = obj_of(&cube(2.0), &["1 2 4 3", "5 6 8 7"]);
    let out = convert_obj_hull(&obj).unwrap_or_else(|_| unreachable!());
    let text = String::from_utf8_lossy(&out).into_owned();
    let first = text.lines().next().unwrap_or("");
    assert!(first.starts_with('#'), "{first}");
    assert!(
        first.contains("8 corners") && first.contains("volume ratio 1"),
        "{first}"
    );
    assert_eq!(text_points(&out).len(), 8);
    assert!(text.ends_with('\n'));
}

#[test]
fn only_points_that_a_face_uses_count() {
    // A far point that no face names must not widen the hull.
    let mut p = cube(2.0);
    p.push([100.0, 100.0, 100.0]);
    let obj = obj_of(&p, &["1 2 4 3", "5 6 8 7"]);
    let out = convert_obj_hull(&obj).unwrap_or_else(|_| unreachable!());
    assert!(
        text_points(&out)
            .iter()
            .all(|q| q.iter().all(|&x| x <= 2.0))
    );
}

#[test]
fn a_flat_mesh_is_refused_and_an_empty_one_too() {
    let flat = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [1.0, 1.0, 0.0],
        [0.0, 1.0, 0.0],
    ];
    let obj = obj_of(&flat, &["1 2 3 4"]);
    assert_eq!(convert_obj_hull(&obj), Err(ConvertError::NoVolume));
    assert_eq!(
        convert_obj_hull(b"v 0 0 0\n"),
        Err(ConvertError::NoTriangles)
    );
    assert_eq!(
        convert_obj_hull(b"v 0 0\nf 1 1 1\n"),
        Err(ConvertError::MeshSyntax(1))
    );
}

#[test]
fn a_reduced_mesh_reports_the_volume_it_lost() {
    let obj = obj_of(&sphere(70), &["1 2 3"]);
    let out = convert_obj_hull(&obj);
    // Only three points are named by a face: no volume.
    assert_eq!(out, Err(ConvertError::NoVolume));
    let all: Vec<String> = (1..=70).map(|i| i.to_string()).collect();
    let obj = obj_of(&sphere(70), &[&all.join(" ")]);
    let out = convert_obj_hull(&obj).unwrap_or_else(|_| unreachable!());
    let text = String::from_utf8_lossy(&out).into_owned();
    let first = text.lines().next().unwrap_or("");
    assert!(
        first.contains("70 corners") && first.contains("32 kept"),
        "{first}"
    );
    assert_eq!(text_points(&out).len(), 32);
}

/// The 8 corners of a cube, the 12 midpoints of its edges and the 6 centres of its faces.
fn cube_with_surface_points() -> Vec<[f64; 3]> {
    let mut all = cube(2.0);
    for axis in 0..3 {
        let across = [(axis + 1) % 3, (axis + 2) % 3];
        for edge in 0..4_u8 {
            let mut mid = [0.0; 3];
            mid[axis] = 1.0;
            mid[across[0]] = f64::from(edge & 1) * 2.0;
            mid[across[1]] = f64::from(edge >> 1) * 2.0;
            all.push(mid);
        }
        for side in [0.0, 2.0] {
            let mut centre = [1.0; 3];
            centre[axis] = side;
            all.push(centre);
        }
    }
    all
}

#[test]
fn points_on_the_surface_are_not_corners_in_any_order() {
    let all = cube_with_surface_points();
    assert_eq!(all.len(), 26);
    for start in 0..all.len() {
        let mut p = all.clone();
        p.rotate_left(start);
        let h = convex_hull(&p, EPS).unwrap_or_else(|| unreachable!());
        assert_eq!(h.corners.len(), 8, "rotated by {start}");
        let mut p = all.clone();
        p.reverse();
        p.rotate_left(start);
        let h = convex_hull(&p, EPS).unwrap_or_else(|| unreachable!());
        assert_eq!(h.corners.len(), 8, "reversed, rotated by {start}");
    }
}

#[test]
fn a_reduction_keeps_the_full_limit_when_the_surface_has_extra_points() {
    // A sphere of 100 points inside a cube whose faces carry extra points: only real corners count.
    let mut p = sphere(100);
    p.extend(
        cube_with_surface_points()
            .into_iter()
            .map(|q| q.map(|x| x * 3.0 - 3.0)),
    );
    let r = reduce(&single(&p), MAX_CORNERS).unwrap_or_else(|| unreachable!());
    assert_eq!(r.exact_corners, 8);
    assert_eq!(r.corners.len(), 8);
}

/// A cheap deterministic generator of numbers in `[0, 1)`.
fn lcg(state: &mut u64) -> f64 {
    *state = state
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    f64::from(u32::try_from(*state >> 40).unwrap_or(0)) / f64::from(1_u32 << 24)
}

/// A cube of side 2 whose faces and edges carry points that are off the surface by up to twice
/// the reach of the hull, so some are seen by a face and some are not.
fn noisy_cube(seed: u64, count: usize, amp: f64) -> Vec<[f64; 3]> {
    let mut state = seed;
    let mut points = cube(2.0);
    for _ in 0..count {
        let mut p = [
            lcg(&mut state) * 2.0,
            lcg(&mut state) * 2.0,
            lcg(&mut state) * 2.0,
        ];
        let pick = lcg(&mut state);
        let axis = if pick < 1.0 / 3.0 {
            0
        } else if pick < 2.0 / 3.0 {
            1
        } else {
            2
        };
        let side = if lcg(&mut state) < 0.5 { 0.0 } else { 2.0 };
        p[axis] = side + (lcg(&mut state) - 0.5) * 2.0 * amp * REACH * 2.0;
        points.push(p);
    }
    points
}

/// Whether every edge of the surface is shared by exactly two faces that run opposite ways, and
/// the volume is the cube's.
fn closed_and_solid(points: &[[f64; 3]], what: &str) {
    let eps = REACH * extent(points);
    let (faces, inside) = surface(points, eps).unwrap_or_else(|| unreachable!());
    let edges: Vec<(usize, usize)> = faces.iter().flat_map(Face::edges).collect();
    for edge in &edges {
        let twins = edges.iter().filter(|&&(a, b)| (b, a) == *edge).count();
        let same = edges.iter().filter(|e| *e == edge).count();
        assert_eq!((twins, same), (1, 1), "{what}, edge {edge:?}");
    }
    let volume = volume_of_faces(points, &faces, inside);
    assert!((volume - 8.0).abs() < 1.0e-3, "{what}: {volume}");
}

#[test]
fn a_surface_that_is_flat_to_within_the_reach_stays_closed_and_keeps_its_volume() {
    for seed in 1..=12 {
        closed_and_solid(&noisy_cube(seed, 150, 1.0), &format!("seed {seed}"));
    }
}

/// Cases found by a search where the noise is up to twice the reach, each of which came out open
/// or too small when one step of the region of faces seen by a new point was left out.
#[test]
fn a_new_point_that_sees_a_hole_or_pinches_the_region_still_leaves_a_closed_surface() {
    for (seed, amp) in [
        (138, 2.0),
        (212, 2.0),
        (265, 2.0),
        (80, 2.0),
        (382, 1.5),
        (397, 1.5),
    ] {
        closed_and_solid(
            &noisy_cube(seed, 150, amp),
            &format!("seed {seed} noise {amp}"),
        );
    }
}

#[test]
fn points_within_the_reach_of_a_face_are_not_corners() {
    // The centre of each face of a cube of side 2, a millionth of the size outside it: a point
    // that close to a face is rounding of the file, not a corner. A larger step is a corner.
    let mut near: Vec<[f64; 3]> = cube(2.0);
    near.extend([
        [1.0, 1.0, -1.0e-6],
        [1.0, 1.0, 2.0 + 1.0e-6],
        [-1.0e-6, 1.0, 1.0],
    ]);
    let r = reduce(&single(&near), MAX_CORNERS).unwrap_or_else(|| unreachable!());
    assert_eq!(r.exact_corners, 8);
    near.push([1.0, 1.0, 2.0 + 0.01]);
    let r = reduce(&single(&near), MAX_CORNERS).unwrap_or_else(|| unreachable!());
    assert_eq!(r.exact_corners, 9);
}
#[test]
fn a_tilted_disc_with_one_apex_is_reduced_although_its_axis_extremes_lie_flat() {
    // 40 points on a circle in the plane x + y + z = 0, and one point just above its middle: the
    // six axis extremes are all on the circle, so the seed of the selection has no volume.
    let u = [1.0 / 2.0_f64.sqrt(), -1.0 / 2.0_f64.sqrt(), 0.0];
    let v = [
        1.0 / 6.0_f64.sqrt(),
        1.0 / 6.0_f64.sqrt(),
        -2.0 / 6.0_f64.sqrt(),
    ];
    let mut p: Vec<[f64; 3]> = (0..40)
        .map(|k| {
            let turn = f64::from(k) * core::f64::consts::TAU / 40.0;
            [0, 1, 2].map(|i| turn.cos() * u[i] + turn.sin() * v[i])
        })
        .collect();
    let up = 0.01 / 3.0_f64.sqrt();
    p.push([up, up, up]);
    let r = reduce(&single(&p), MAX_CORNERS).unwrap_or_else(|| unreachable!());
    assert_eq!(r.exact_corners, 41);
    assert_eq!(r.corners.len(), MAX_CORNERS);
    assert!(
        r.volume_ratio > 0.5 && r.volume_ratio < 1.0,
        "{}",
        r.volume_ratio
    );
}

#[test]
fn the_report_counts_distinct_points_once() {
    // The same eight points named by many faces, and two more spelled the same way.
    let obj = obj_of(&cube(2.0), &["1 2 4 3", "1 2 4 3", "5 6 8 7", "1 2 4 3"]);
    let text = String::from_utf8_lossy(&convert_obj_hull(&obj).unwrap_or_else(|_| unreachable!()))
        .into_owned();
    assert!(
        text.lines().next().unwrap_or("").contains(" 8 points,"),
        "{text}"
    );
    let doubled =
        b"v 0 0 0\nv 0 0 0\nv 1 0 0\nv 0 1 0\nv 0 0 1\nf 1 3 4\nf 2 3 5\nf 2 4 5\nf 1 4 5\n";
    let text =
        String::from_utf8_lossy(&convert_obj_hull(doubled).unwrap_or_else(|_| unreachable!()))
            .into_owned();
    assert!(
        text.lines().next().unwrap_or("").contains(" 4 points,"),
        "{text}"
    );
}

#[test]
fn a_coordinate_that_is_not_a_finite_number_is_refused() {
    let cube_text =
        String::from_utf8_lossy(&obj_of(&cube(2.0), &["1 2 4 3", "5 6 8 7"])).into_owned();
    for bad in ["nan", "inf", "-inf"] {
        let text = cube_text.replacen("v 0 0 0", &format!("v {bad} 0 0"), 1);
        assert_eq!(
            convert_obj_hull(text.as_bytes()),
            Err(ConvertError::NotFinite),
            "{bad}"
        );
    }
    // A bad point that no face uses does not matter.
    let unused = format!(
        "v nan 0 0
{cube_text}"
    )
    .replace("f 1 2 4 3", "f 2 3 5 4")
    .replace("f 5 6 8 7", "f 6 7 9 8");
    assert!(convert_obj_hull(unused.as_bytes()).is_ok());
}

/// FNV-1a over a list of numbers.
fn fnv(numbers: impl IntoIterator<Item = u64>) -> u64 {
    numbers.into_iter().fold(0xcbf2_9ce4_8422_2325, |hash, n| {
        n.to_le_bytes().into_iter().fold(hash, |h, byte| {
            (h ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        })
    })
}

/// A fingerprint of the whole surface the builder makes: every face in its order, its corners and
/// its volume to the last bit. A faster builder must give the same one (card 9-45).
fn surface_fingerprint(points: &[[f64; 3]]) -> u64 {
    let eps = REACH * extent(points);
    let (faces, inside) = surface(points, eps).unwrap_or_else(|| unreachable!());
    let corners = faces.iter().flat_map(|f| f.corners.map(|c| c as u64));
    fnv(corners.chain([volume_of_faces(points, &faces, inside).to_bits()]))
}

/// A fingerprint of a reduction: the corners kept and the volume ratio to the last bit.
fn reduction_fingerprint(points: &[[f64; 3]], limit: usize) -> u64 {
    let reduction = reduce(&single(points), limit).unwrap_or_else(|| unreachable!());
    let corners = reduction
        .corners
        .iter()
        .flat_map(|c| c.map(|x| u64::from(x.to_bits())));
    fnv(corners.chain([
        reduction.volume_ratio.to_bits(),
        reduction.exact_corners as u64,
    ]))
}

/// The values the builder gave before card 9-45 (characterization: written from the slow builder
/// and kept for the fast one); the two reductions of noisy cubes were re-pinned by card 9-46, which
/// drops the corners that the neighbours of a point enclose (9 corners of a cube became 8, 10 became 9).
const PINNED: [u64; 14] = [
    13_293_937_196_357_490_786,
    16_625_729_438_433_566_085,
    6_840_777_880_364_926_445,
    12_627_239_922_071_904_549,
    14_960_866_568_036_230_502,
    9_376_471_084_316_596_613,
    11_684_896_734_751_380_098,
    7_225_651_788_355_835_971,
    7_179_764_128_986_971_081,
    13_755_791_342_488_845_842,
    6_876_512_468_131_792_304,
    6_626_493_015_556_118_573,
    17_952_996_686_813_090_835,
    13_754_756_821_149_580_845,
];

#[test]
fn the_surfaces_and_reductions_are_bit_for_bit_what_the_first_builder_made() {
    let mut all = vec![
        surface_fingerprint(&sphere(300)),
        surface_fingerprint(&cube_with_surface_points()),
        reduction_fingerprint(&sphere(400), 32),
        reduction_fingerprint(&sphere(200), 12),
    ];
    for (seed, amp) in [
        (138, 2.0),
        (212, 2.0),
        (265, 2.0),
        (80, 2.0),
        (382, 1.5),
        (7, 1.0),
    ] {
        all.push(surface_fingerprint(&noisy_cube(seed, 150, amp)));
    }
    for seed in 1..=4 {
        all.push(reduction_fingerprint(&noisy_cube(seed, 200, 1.0), 16));
    }
    assert_eq!(all, PINNED.to_vec());
}

/// The seconds `work` takes.
fn seconds<T>(work: impl FnOnce() -> T) -> (T, f64) {
    let start = std::time::Instant::now();
    let result = work();
    (result, start.elapsed().as_secs_f64())
}

#[test]
fn a_hull_of_two_thousand_corners_and_its_reduction_take_seconds_not_minutes() {
    let points = sphere(2_000);
    let (hull, hull_time) = seconds(|| convex_hull(&points, REACH * extent(&points)));
    assert_eq!(hull.map(|h| h.corners.len()), Some(2_000));
    let (reduction, reduction_time) = seconds(|| reduce(&single(&points), 32));
    assert!(reduction.is_some());
    // The crate is optimised in dev builds (card 9-64). On the laptop the builder of today takes
    // 0.05 s for the hull and 1.7 s for the reduction, the slow builder (before card 9-45) 1.1 and
    // 5.0 s; with coverage instrumentation (the metrics job) today's takes 0.26 and 4.4 s. The hull
    // limit is what fails a builder as slow as the old one, on a runner 1.4 times as slow as the
    // laptop or slower (the hosted ARM64 runner took about twice the laptop); the reduction limit
    // keeps "seconds, not minutes" with room for an instrumented run on such a runner under load.
    assert!(hull_time < 1.5, "the hull took {hull_time:.1} s");
    assert!(
        reduction_time < 12.0,
        "the hull and its reduction took {reduction_time:.1} s"
    );
}

/// The corners of the exact hull of `points`, as the tool finds them.
fn corner_count(points: &[[f64; 3]]) -> usize {
    let eps = REACH * extent(points);
    convex_hull(points, eps).map_or(0, |h| h.corners.len())
}

#[test]
fn a_point_in_the_middle_of_an_edge_pushed_out_by_less_than_the_reach_is_not_a_corner() {
    for bump in [0.0, 1.0e-6, 3.0e-6, 6.0e-6] {
        for (axis_a, axis_b) in [(1, 2), (0, 2), (0, 1)] {
            let mut points = cube(1.0);
            let mut middle = [0.0, 0.0, 0.0];
            middle[3 - axis_a - axis_b] = 0.5;
            middle[axis_a] = bump;
            middle[axis_b] = bump * 0.5;
            points.push(middle);
            assert_eq!(
                corner_count(&points),
                8,
                "bump {bump}, edge off axes {axis_a}, {axis_b}"
            );
        }
    }
}

#[test]
fn a_point_pushed_out_of_a_face_by_more_than_the_reach_is_a_corner() {
    let mut points = cube(1.0);
    points.push([0.5, 0.5, 1.0 + 1.0e-3]);
    assert_eq!(corner_count(&points), 9);
}

#[test]
fn a_small_face_in_the_plane_of_a_large_one_is_a_different_plane_when_the_large_one_leaves_it() {
    // The small triangle lies within the reach of the large one's plane, but the large one's far
    // corners lie farther than the reach from the small one's plane, which is tilted.
    let points = [
        [0.0, 0.0, 0.0],
        [10.0, 0.0, 0.0],
        [0.0, 10.0, 0.0],
        [1.0, 0.0, 0.005],
        [0.0, 1.0, 0.005],
    ];
    let inside = [3.0, 3.0, -1.0];
    let large = Face::through(&points, [0, 1, 2], inside).unwrap_or_else(|| unreachable!());
    let small = Face::through(&points, [0, 3, 4], inside).unwrap_or_else(|| unreachable!());
    assert!(!coplanar(&points, &large, &small, 0.01));
    assert!(!coplanar(&points, &small, &large, 0.01));
    assert!(coplanar(&points, &large, &large, 0.01));
}

/// The 48 points that the faces of the Kenney Platformer Kit 4.1 model
/// `platform-overhang` (CC0) use, as `f32`.
const OVERHANG: [[f32; 3]; 48] = [
    [-0.5, 0.3575, -0.499_762_2],
    [-0.5, 0.3575, -0.299_762_2],
    [-0.5, 0.3575, -0.242_262_2],
    [-0.5, 0.3575, -0.042_262_19],
    [-0.5, 0.395, -0.499_762_2],
    [-0.5, 0.395, -0.299_762_2],
    [-0.5, 0.4325, -0.242_262_2],
    [-0.5, 0.4325, -0.042_262_19],
    [-0.38, 0.2375, -0.499_762_2],
    [-0.38, 0.2375, -0.042_262_2],
    [-0.38, 0.3575, -0.499_762_2],
    [-0.38, 0.3575, -0.042_262_2],
    [-0.350_497_6, 0.0, -0.5],
    [-0.350_497_6, 0.12, -0.5],
    [-0.350_251_4, 0.2375, -0.285_908_6],
    [-0.35, 0.2375, -0.067_262_2],
    [-0.290_497_6, 0.0, -0.5],
    [-0.290_497_6, 0.12, -0.5],
    [-0.290_251_4, 0.2375, -0.285_908_6],
    [-0.29, 0.2375, -0.067_262_2],
    [-0.26, 0.2375, -0.499_762_2],
    [-0.26, 0.2375, -0.042_262_2],
    [-0.26, 0.3575, -0.499_762_2],
    [-0.26, 0.3575, -0.042_262_2],
    [0.26, 0.2375, -0.499_762_2],
    [0.26, 0.2375, -0.042_262_2],
    [0.26, 0.3575, -0.499_762_2],
    [0.26, 0.3575, -0.042_262_2],
    [0.289_502_4, 0.0, -0.5],
    [0.289_502_4, 0.12, -0.5],
    [0.289_748_6, 0.2375, -0.285_908_6],
    [0.29, 0.2375, -0.067_262_2],
    [0.349_502_4, 0.0, -0.5],
    [0.349_502_4, 0.12, -0.5],
    [0.349_748_6, 0.2375, -0.285_908_6],
    [0.35, 0.2375, -0.067_262_2],
    [0.38, 0.2375, -0.499_762_2],
    [0.38, 0.2375, -0.042_262_2],
    [0.38, 0.3575, -0.499_762_2],
    [0.38, 0.3575, -0.042_262_2],
    [0.5, 0.3575, -0.499_762_2],
    [0.5, 0.3575, -0.299_762_2],
    [0.5, 0.3575, -0.242_262_2],
    [0.5, 0.3575, -0.042_262_19],
    [0.5, 0.395, -0.242_262_2],
    [0.5, 0.395, -0.042_262_19],
    [0.5, 0.4325, -0.499_762_2],
    [0.5, 0.4325, -0.299_762_2],
];

#[test]
fn the_exact_hull_of_platform_overhang_has_only_vertices_as_corners() {
    let points: Vec<[f64; 3]> = OVERHANG.iter().map(|p| p.map(f64::from)).collect();
    let eps = REACH * extent(&points);
    let hull = convex_hull(&points, eps).unwrap_or_else(|| unreachable!());
    // Two of the 18 corners found by the first version lie on the surface within rounding of the
    // file (the middle of an edge, a bump of a millionth); SciPy finds 16.
    assert_eq!(hull.corners.len(), 16);
}

#[test]
fn points_that_bump_a_flat_cube_by_less_than_the_reach_do_not_add_corners() {
    let points = noisy_cube(1, 200, 1.0);
    let reduction = reduce(&single(&points), 16).unwrap_or_else(|| unreachable!());
    assert_eq!(reduction.exact_corners, 8);
}
