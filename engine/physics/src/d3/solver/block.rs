//! The block normal solve of a contact (card 9-77, [`crate::SolverConfig::block_contacts`]): the
//! normal impulses of all the points of a manifold are found together from the matrix `K` that
//! couples them (entry `(i, j)` is the speed along the normal at point `i` that a unit impulse at
//! point `j` makes), so points placed alike get alike impulses and a flat hit turns nothing.
//!
//! The totals solve the contact problem `x >= 0`, `w = K x / scale + c >= 0`, `x_i w_i = 0`: the
//! whole set of points is tried first, with the pseudo-inverse of `K`, then the smaller sets of
//! active points from the largest down in a fixed order, then none. A face couples its points
//! through one push and two tilts only, so the `K` of three or four points of a face has rank
//! three and its pseudo-inverse comes in closed form from two 3x3 inverses
//! ([`face_inverse`]).

use crate::d3::MAX_MANIFOLD_POINTS;
use std::array::from_fn;

/// A square matrix of the size of the largest manifold.
pub(super) type Square = [[f32; MAX_MANIFOLD_POINTS]; MAX_MANIFOLD_POINTS];

/// One value per point of a manifold.
pub(super) type Column = [f32; MAX_MANIFOLD_POINTS];

/// A 3x3 matrix.
pub(super) type Three = [[f32; 3]; 3];

/// A 3x3 matrix is taken as singular when its determinant is below this share of the cube of its
/// largest entry (rounding of `f32`).
const SINGULAR: f32 = 1.0e-6;

/// A speed along the normal this share of the largest speed (or of 1 m/s, if larger) below zero
/// still counts as not closing, and as stopped next to zero (rounding).
const SLACK: f32 = 1.0e-5;

/// The largest set of points solved by `solve_picked` (a manifold has at most four points, and the
/// whole set of four goes through the pseudo-inverse).
const MOST_PICKED: usize = 3;

const _: () = assert!(MAX_MANIFOLD_POINTS == MOST_PICKED + 1);

/// The pseudo-inverse of `K = Phi Q Phi^T`, with one row `(1, t1, t2)` of `phi` per point of a
/// face (the rows past the points are zero) and the 3x3 matrix `q` of the two bodies:
/// `K+ = P^T inv(Q) P` with `P = inv(Phi^T Phi) Phi^T`. `None` when the points are on one line
/// (`Phi^T Phi` is singular) or `q` is singular.
pub(super) fn face_inverse(phi: &[[f32; 3]; MAX_MANIFOLD_POINTS], q: &Three) -> Option<Square> {
    let gram = phi
        .iter()
        .fold([[0.0; 3]; 3], |sum, row| add3(&sum, &outer3(row, row)));
    let gram_inverse = inverse3(&gram)?;
    let q_inverse = inverse3(q)?;
    let p: [[f32; 3]; MAX_MANIFOLD_POINTS] = phi.map(|row| times3(&gram_inverse, &row));
    let pulled = p.map(|column| times3(&q_inverse, &column));
    Some(from_fn(|i| from_fn(|j| dot3(&p[i], &pulled[j]))))
}

/// The inverse of the 2x2 coupling of a manifold of two points, from its first two rows and
/// columns; `None` when the two points act alike (the matrix is singular).
pub(super) fn pair_inverse(k: &Square) -> Option<Square> {
    let (a, b, d) = (entry(k, 0, 0), entry(k, 0, 1), entry(k, 1, 1));
    let det = a * d - b * b;
    let regular = det > SINGULAR * a * d;
    if !regular {
        return None;
    }
    let mut out = [[0.0; MAX_MANIFOLD_POINTS]; MAX_MANIFOLD_POINTS];
    out[0][0] = d / det;
    out[0][1] = -b / det;
    out[1][0] = -b / det;
    out[1][1] = a / det;
    Some(out)
}

/// The inverse of `m`, or `None` when it is singular next to the size of its entries or not
/// finite.
pub(super) fn inverse3(m: &Three) -> Option<Three> {
    let minor =
        |r0: usize, r1: usize, c0: usize, c1: usize| m[r0][c0] * m[r1][c1] - m[r0][c1] * m[r1][c0];
    let adjugate = [
        [minor(1, 2, 1, 2), -minor(0, 2, 1, 2), minor(0, 1, 1, 2)],
        [-minor(1, 2, 0, 2), minor(0, 2, 0, 2), -minor(0, 1, 0, 2)],
        [minor(1, 2, 0, 1), -minor(0, 2, 0, 1), minor(0, 1, 0, 1)],
    ];
    let det = m[0][0] * adjugate[0][0] + m[0][1] * adjugate[1][0] + m[0][2] * adjugate[2][0];
    let size = m
        .iter()
        .flatten()
        .fold(0.0_f32, |most, v| most.max(v.abs()));
    let regular = det.abs() > SINGULAR * size * size * size;
    if !regular || !det.is_finite() {
        return None;
    }
    Some(adjugate.map(|row| row.map(|v| v / det)))
}

/// The totals of the contact problem of the first `n` points (see the module comment), with `k`
/// and its pseudo-inverse `whole`; `None` when no set of active points fits (rounding).
pub(super) fn solve_contacts(
    k: &Square,
    whole: &Square,
    n: usize,
    c: &Column,
    scale: f32,
) -> Option<Column> {
    let slack = slack_of(c, n);
    let all = whole.map(|row| -scale * dot(&row, c, n));
    // Four points on a face give a coupling of rank three: the pseudo-inverse is then only the
    // nearest fit, taken when every point stops at it.
    let stops = (0..n).all(|point| (dot(&k[point], &all, n) / scale + c[point]).abs() <= slack);
    if stops && all.iter().take(n).all(|&total| total >= 0.0) {
        return Some(all);
    }
    (1..n)
        .rev()
        .flat_map(|size| sets_of(n, size))
        .find_map(|set| with_active(k, n, c, scale, set))
        .or_else(|| {
            c.iter()
                .take(n)
                .all(|&speed| speed >= -slack)
                .then_some([0.0; MAX_MANIFOLD_POINTS])
        })
}

/// The rounding allowed on the speeds of the first `n` points of `c` (`SLACK`); not a number when
/// a speed is not.
fn slack_of(c: &Column, n: usize) -> f32 {
    let speeds = || c.iter().take(n);
    if speeds().any(|speed| speed.is_nan()) {
        return f32::NAN;
    }
    SLACK * speeds().fold(1.0_f32, |most, speed| most.max(speed.abs()))
}

/// The sets of `size` of the first `n` points as bit masks, in increasing order.
fn sets_of(n: usize, size: usize) -> impl Iterator<Item = u32> {
    (0..1_u32 << n).filter(move |set| set.count_ones() as usize == size)
}

/// The totals with the points of `set` (one to three of them) active and the others at zero, if
/// they are not negative and no other point closes.
fn with_active(k: &Square, n: usize, c: &Column, scale: f32, set: u32) -> Option<Column> {
    let mut picked = [0_usize; MOST_PICKED];
    let mut size = 0;
    for (slot, point) in picked
        .iter_mut()
        .zip((0..n).filter(|point| set & (1 << point) != 0))
    {
        *slot = point;
        size += 1;
    }
    let solved = solve_picked(k, c, scale, picked, size)?;
    let mut totals = [0.0; MAX_MANIFOLD_POINTS];
    for (&point, &total) in picked.iter().zip(&solved).take(size) {
        *totals.get_mut(point)? = total;
    }
    // A point left out fits only when its speed is known not to close (a speed that is not a
    // number does not fit).
    let fits = (0..n)
        .filter(|point| set & (1 << point) == 0)
        .all(|point| dot(&k[point], &totals, n) / scale + c[point] >= -slack_of(c, n));
    fits.then_some(totals)
}

/// The totals of the `size` points `picked` alone (`K_ss x = -scale c_s`), padded to a 3x3 system
/// with the mean diagonal of the picked points; `None` when it is singular or a total is negative.
fn solve_picked(
    k: &Square,
    c: &Column,
    scale: f32,
    picked: [usize; MOST_PICKED],
    size: usize,
) -> Option<[f32; 3]> {
    let (sum, count) = picked
        .iter()
        .take(size)
        .fold((0.0, 0.0), |(sum, count), &point| {
            (sum + entry(k, point, point), count + 1.0)
        });
    let mean = sum / count;
    let system: Three = from_fn(|r| {
        from_fn(|col| match (r < size && col < size, r == col) {
            (true, _) => entry(k, picked[r], picked[col]),
            (false, true) => mean,
            (false, false) => 0.0,
        })
    });
    let wanted: [f32; 3] = from_fn(|r| if r < size { -scale * c[picked[r]] } else { 0.0 });
    let solved = times3(&inverse3(&system)?, &wanted);
    solved.iter().all(|&total| total >= 0.0).then_some(solved)
}

/// Entry `(r, c)` of `k`, zero outside it.
fn entry(k: &Square, r: usize, c: usize) -> f32 {
    k.get(r).and_then(|row| row.get(c)).copied().unwrap_or(0.0)
}

/// The sum of the first `n` products of `row` and `x`.
fn dot(row: &Column, x: &Column, n: usize) -> f32 {
    row.iter()
        .zip(x)
        .take(n)
        .fold(0.0, |sum, (a, b)| sum + a * b)
}

fn dot3(a: &[f32; 3], b: &[f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn times3(m: &Three, x: &[f32; 3]) -> [f32; 3] {
    m.map(|row| dot3(&row, x))
}

fn outer3(a: &[f32; 3], b: &[f32; 3]) -> Three {
    a.map(|x| b.map(|y| x * y))
}

fn add3(a: &Three, b: &Three) -> Three {
    from_fn(|r| from_fn(|c| a[r][c] + b[r][c]))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The four corners of a face of a unit cube on a static floor: inverse mass 1, inverse
    /// inertia 6 about every axis (the tilts are about x and z).
    fn cube_on_floor() -> ([[f32; 3]; 4], Three, Square) {
        let corners = [(0.5, 0.5), (0.5, -0.5), (-0.5, 0.5), (-0.5, -0.5)];
        let phi = corners.map(|(x, z)| [1.0, x, z]);
        let q = [[1.0, 0.0, 0.0], [0.0, 6.0, 0.0], [0.0, 0.0, 6.0]];
        let k = from_fn(|i| from_fn(|j| dot3(&phi[i], &times3(&q, &phi[j]))));
        (phi, q, k)
    }

    fn product(a: &Square, b: &Square) -> Square {
        from_fn(|r| from_fn(|c| (0..4).map(|i| a[r][i] * b[i][c]).sum()))
    }

    #[test]
    fn the_face_inverse_of_a_cube_on_the_floor_is_the_pseudo_inverse_of_its_coupling() {
        let (phi, q, k) = cube_on_floor();
        let inverse = face_inverse(&phi, &q).unwrap_or_default();
        let back = product(&product(&k, &inverse), &k);
        for (row, expected) in back.iter().flatten().zip(k.iter().flatten()) {
            assert!((row - expected).abs() < 1e-5, "{back:?}");
        }
        // A push at all four corners at once is shared equally: a quarter of the total each.
        let shares = inverse.map(|row| row.iter().sum::<f32>());
        assert!(
            shares.iter().all(|share| (share - 0.25).abs() < 1e-6),
            "{shares:?}"
        );
    }

    #[test]
    fn points_on_one_line_or_a_body_pair_that_cannot_move_have_no_face_inverse() {
        let (_, q, _) = cube_on_floor();
        let line = [[1.0, 0.5, 0.0], [1.0, 0.0, 0.0], [1.0, -0.5, 0.0], [0.0; 3]];
        assert_eq!(face_inverse(&line, &q), None);
        let (phi, _, _) = cube_on_floor();
        assert_eq!(face_inverse(&phi, &[[0.0; 3]; 3]), None);
    }

    #[test]
    fn the_inverse_of_a_3x3_matrix_times_the_matrix_is_one_and_a_singular_one_has_none() {
        let m = [[4.0, 1.0, 2.0], [1.0, 3.0, 0.5], [2.0, 0.5, 5.0]];
        let inverse = inverse3(&m).unwrap_or_default();
        let identity: Three = from_fn(|r| times3(&inverse, &m.map(|line| line[r])));
        let one: Three = from_fn(|r| from_fn(|c| f32::from(u8::from(r == c))));
        for (value, expected) in identity.iter().flatten().zip(one.iter().flatten()) {
            assert!((value - expected).abs() < 1e-6, "{identity:?}");
        }
        assert_eq!(
            inverse3(&[[1.0, 2.0, 3.0], [2.0, 4.0, 6.0], [0.0, 1.0, 1.0]]),
            None
        );
        assert_eq!(
            inverse3(&[[f32::NAN, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]),
            None
        );
    }

    #[test]
    fn the_pair_inverse_inverts_two_points_and_has_none_for_two_that_act_alike() {
        let mut k = [[0.0; 4]; 4];
        (k[0][0], k[0][1], k[1][0], k[1][1]) = (2.0, 1.0, 1.0, 2.0);
        let inverse = pair_inverse(&k).unwrap_or_default();
        assert_eq!(
            (inverse[0][0], inverse[0][1], inverse[1][0], inverse[1][1]),
            (2.0 / 3.0, -1.0 / 3.0, -1.0 / 3.0, 2.0 / 3.0)
        );
        (k[0][1], k[1][0]) = (2.0, 2.0);
        assert_eq!(pair_inverse(&k), None);
    }

    #[test]
    fn a_face_that_closes_evenly_gets_one_total_per_corner() -> Result<(), String> {
        let (phi, q, k) = cube_on_floor();
        let whole = face_inverse(&phi, &q).ok_or("no inverse")?;
        let totals = solve_contacts(&k, &whole, 4, &[-2.0; 4], 1.0).ok_or("no totals")?;
        // A unit mass that closes at 2 m/s stops by an impulse of 2, half a unit per corner.
        assert!(
            totals.iter().all(|total| (total - 0.5).abs() < 1e-6),
            "{totals:?}"
        );
        Ok(())
    }

    #[test]
    fn a_face_that_closes_at_one_edge_and_opens_at_the_other_pushes_only_where_it_closes()
    -> Result<(), String> {
        let (phi, q, k) = cube_on_floor();
        let whole = face_inverse(&phi, &q).ok_or("no inverse")?;
        // The corners at x = 0.5 close, those at x = -0.5 open fast: the whole set would pull.
        let c = [-1.0, -1.0, 3.0, 3.0];
        let totals = solve_contacts(&k, &whole, 4, &c, 1.0).ok_or("no totals")?;
        assert!(totals[0] > 0.0 && totals[1] > 0.0, "{totals:?}");
        assert_eq!((totals[2], totals[3]), (0.0, 0.0));
        // The two that push leave their corners at rest along the normal.
        for point in 0..2 {
            let speed = dot(&k[point], &totals, 4) + c[point];
            assert!(speed.abs() < 1e-5, "{point}: {speed}");
        }
        Ok(())
    }

    #[test]
    fn a_face_that_opens_everywhere_gets_no_push_and_a_speed_that_is_not_a_number_gets_none()
    -> Result<(), String> {
        let (phi, q, k) = cube_on_floor();
        let whole = face_inverse(&phi, &q).ok_or("no inverse")?;
        assert_eq!(
            solve_contacts(&k, &whole, 4, &[1.0; 4], 1.0),
            Some([0.0; 4])
        );
        // A speed that is not a number fits no set.
        let lost = [f32::NAN, -1.0, 1.0, 1.0];
        assert_eq!(solve_contacts(&k, &whole, 4, &lost, 1.0), None);
        Ok(())
    }

    #[test]
    fn the_scale_softens_the_totals_in_proportion() -> Result<(), String> {
        let (phi, q, k) = cube_on_floor();
        let whole = face_inverse(&phi, &q).ok_or("no inverse")?;
        let half = solve_contacts(&k, &whole, 4, &[-2.0; 4], 0.5).ok_or("no totals")?;
        assert!(
            half.iter().all(|total| (total - 0.25).abs() < 1e-6),
            "{half:?}"
        );
        Ok(())
    }

    #[test]
    fn a_face_that_closes_at_its_last_two_corners_pushes_only_there_also_when_softened()
    -> Result<(), String> {
        let (phi, q, k) = cube_on_floor();
        let whole = face_inverse(&phi, &q).ok_or("no inverse")?;
        let c = [3.0, 3.0, -1.0, -1.0];
        for scale in [1.0, 0.5] {
            let totals = solve_contacts(&k, &whole, 4, &c, scale).ok_or("no totals")?;
            assert_eq!((totals[0], totals[1]), (0.0, 0.0), "{scale}: {totals:?}");
            let speeds: Vec<f32> = (0..4)
                .map(|point| dot(&k[point], &totals, 4) / scale + c[point])
                .collect();
            // The corners that push stop; the corners left out open at their own speed and more.
            assert!(
                speeds[2..].iter().all(|speed| speed.abs() < 1e-5),
                "{scale}: {speeds:?}"
            );
            assert!(
                speeds[..2].iter().all(|&speed| speed > 1.0),
                "{scale}: {speeds:?}"
            );
        }
        Ok(())
    }

    #[test]
    fn speeds_that_no_push_of_all_four_corners_stops_are_met_by_a_smaller_set() -> Result<(), String>
    {
        let (phi, q, k) = cube_on_floor();
        let whole = face_inverse(&phi, &q).ok_or("no inverse")?;
        // Not a closing of the face as a whole (not one speed plus two tilts): the nearest fit of
        // the four corners would leave two of them closing (card 9-77, independent review).
        let c = [-1.0, -1.0, -1.0, -0.9];
        let totals = solve_contacts(&k, &whole, 4, &c, 1.0).ok_or("no totals")?;
        for (point, total) in totals.iter().enumerate() {
            let speed = dot(&k[point], &totals, 4) + c[point];
            assert!(
                *total >= 0.0 && speed >= -1e-5,
                "{point}: {totals:?} {speed}"
            );
            assert!((total * speed).abs() < 1e-5, "{point}: {totals:?} {speed}");
        }
        Ok(())
    }

    #[test]
    fn the_rounding_allowed_grows_with_the_speeds() {
        assert_eq!(
            slack_of(&[0.5, -0.2, 0.0, 9.0], 3).to_bits(),
            SLACK.to_bits()
        );
        assert_eq!(
            slack_of(&[0.5, -200.0, 0.0, 9.0], 3).to_bits(),
            (200.0 * SLACK).to_bits()
        );
        assert!(slack_of(&[0.5, f32::NAN, 0.0, 0.0], 2).is_nan());
    }

    #[test]
    fn totals_found_by_a_smaller_set_meet_the_contact_conditions() -> Result<(), String> {
        let (phi, q, k) = cube_on_floor();
        let whole = face_inverse(&phi, &q).ok_or("no inverse")?;
        // Three corners close, the fourth opens fast: the whole set would pull at the fourth.
        let c = [-1.0, -1.0, -1.0, 2.0];
        let all = whole.map(|row| -dot(&row, &c, 4));
        assert!(all[3] < 0.0, "the whole set must pull: {all:?}");
        let totals = solve_contacts(&k, &whole, 4, &c, 1.0).ok_or("no totals")?;
        // Measured: the diagonal pair of corners 1 and 2 carries it, half a unit each.
        assert_eq!(
            totals.map(f32::to_bits),
            [0.0, 0.5, 0.5, 0.0].map(f32::to_bits)
        );
        for (point, total) in totals.iter().enumerate() {
            let speed = dot(&k[point], &totals, 4) + c[point];
            assert!(*total >= 0.0 && speed >= -1e-5, "{point}: {total} {speed}");
            assert!((total * speed).abs() < 1e-5, "{point}: {total} {speed}");
        }
        Ok(())
    }

    #[test]
    fn matrices_far_from_unit_size_invert_and_nearly_singular_ones_do_not() {
        for scale in [1.0e-3_f32, 1.0e3] {
            let m = [[2.0, 0.5, 0.0], [0.5, 2.0, 0.5], [0.0, 0.5, 2.0]]
                .map(|row| row.map(|v| v * scale));
            assert!(inverse3(&m).is_some(), "{scale}");
            let mut k = [[0.0; 4]; 4];
            (k[0][0], k[0][1], k[1][0], k[1][1]) = (2.0 * scale, scale, scale, 2.0 * scale);
            assert!(pair_inverse(&k).is_some(), "{scale}");
        }
        // A determinant of a millionth of the entries' size is taken as zero, a thousandth is not.
        let nearly = [[1.0, 1.0, 0.0], [1.0, 1.0 + 1.0e-7, 0.0], [0.0, 0.0, 1.0]];
        assert_eq!(inverse3(&nearly), None);
        let enough = [[1.0, 1.0, 0.0], [1.0, 1.001, 0.0], [0.0, 0.0, 1.0]];
        assert!(inverse3(&enough).is_some());
        let mut k = [[0.0; 4]; 4];
        (k[0][0], k[0][1], k[1][0], k[1][1]) = (1.0, 1.0, 1.0, 1.0 + 1.0e-7);
        assert_eq!(pair_inverse(&k), None);
        (k[1][1]) = 1.001;
        assert!(pair_inverse(&k).is_some());
    }

    #[test]
    fn a_3x3_inverse_with_no_symmetry_is_right() {
        let m = [[2.0, 1.0, 0.0], [0.0, 3.0, 1.0], [1.0, 0.0, 4.0]];
        let inverse = inverse3(&m).unwrap_or_default();
        let identity: Three = from_fn(|r| from_fn(|c| dot3(&m[r], &inverse.map(|line| line[c]))));
        let wrong = (0..9).find(|&at| {
            let (r, c) = (at / 3, at % 3);
            (identity[r][c] - f32::from(u8::from(r == c))).abs() >= 1e-6
        });
        assert_eq!(wrong, None, "{identity:?}");
    }

    #[test]
    fn the_sets_of_a_size_are_listed_in_increasing_order() {
        assert_eq!(sets_of(3, 2).collect::<Vec<_>>(), [0b011, 0b101, 0b110]);
        assert_eq!(
            sets_of(4, 3).collect::<Vec<_>>(),
            [0b0111, 0b1011, 0b1101, 0b1110]
        );
    }
}
