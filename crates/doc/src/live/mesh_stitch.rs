//! Joining patches that share edges into one mesh.
//!
//! A file can write a gradient mesh as a list of separate patches (a PDF patch mesh shading does).
//! Kept apart they draw the same, but they are not the mesh that was drawn: each patch is its own
//! object. Patches that share whole edges (the same curve, with the same colours at its ends) and
//! together fill a grid are one mesh of that many rows and columns, with every patch exactly as it
//! was, so the joined mesh draws as the patches did.

use std::collections::{HashMap, VecDeque};

use super::envelope::{H_DOWN, H_LEFT, H_RIGHT, H_UP};
use super::mesh::{GradientMesh, MeshPoint};
use super::{Point, Vec2};

/// A patch's corners: top left, top right, bottom left, bottom right (a 1×1 mesh's points).
type Corners = [MeshPoint; 4];

#[derive(Clone, Copy, PartialEq)]
enum Side {
    Top,
    Right,
    Bottom,
    Left,
}

const SIDES: [Side; 4] = [Side::Top, Side::Right, Side::Bottom, Side::Left];

impl Side {
    fn opposite(self) -> Side {
        match self {
            Side::Top => Side::Bottom,
            Side::Right => Side::Left,
            Side::Bottom => Side::Top,
            Side::Left => Side::Right,
        }
    }

    /// The cell on this side of cell `at` (column, row).
    fn of(self, at: (i32, i32)) -> Option<(i32, i32)> {
        let (c, r) = at;
        Some(match self {
            Side::Top => (c, r.checked_sub(1)?),
            Side::Right => (c.checked_add(1)?, r),
            Side::Bottom => (c, r.checked_add(1)?),
            Side::Left => (c.checked_sub(1)?, r),
        })
    }
}

/// One side of a patch: its two ends (left to right, or top to bottom) and the handle at each.
struct Edge<'a> {
    a: &'a MeshPoint,
    b: &'a MeshPoint,
    ha: Vec2,
    hb: Vec2,
}

fn edge(q: &Corners, side: Side) -> Edge<'_> {
    let [tl, tr, bl, br] = q;
    match side {
        Side::Top => Edge { a: tl, b: tr, ha: tl.handles[H_RIGHT], hb: tr.handles[H_LEFT] },
        Side::Bottom => Edge { a: bl, b: br, ha: bl.handles[H_RIGHT], hb: br.handles[H_LEFT] },
        Side::Left => Edge { a: tl, b: bl, ha: tl.handles[H_DOWN], hb: bl.handles[H_UP] },
        Side::Right => Edge { a: tr, b: br, ha: tr.handles[H_DOWN], hb: br.handles[H_UP] },
    }
}

fn near(a: Vec2, b: Vec2, tol: f64) -> bool {
    (a - b).hypot() <= tol
}

impl Edge<'_> {
    fn same(&self, o: &Edge<'_>, tol: f64) -> bool {
        let end = |p: &MeshPoint, q: &MeshPoint| near(p.p.to_vec2(), q.p.to_vec2(), tol) && p.color == q.color && p.opacity == q.opacity;
        end(self.a, o.a) && end(self.b, o.b) && near(self.ha, o.ha, tol) && near(self.hb, o.hb, tol)
    }

    /// An edge of no length (two corners together, as a triangle has) joins nothing.
    fn is_point(&self, tol: f64) -> bool {
        near(self.a.p.to_vec2(), self.b.p.to_vec2(), tol) && self.ha.hypot() <= tol && self.hb.hypot() <= tol
    }
}

fn mirrored(q: Corners) -> Corners {
    let [tl, tr, bl, br] = q;
    [tr, tl, br, bl].map(|mut p| {
        p.handles.swap(H_RIGHT, H_LEFT);
        p
    })
}

fn transposed(q: Corners) -> Corners {
    let [tl, tr, bl, br] = q;
    [tl, bl, tr, br].map(|mut p| {
        p.handles.swap(H_RIGHT, H_DOWN);
        p.handles.swap(H_LEFT, H_UP);
        p
    })
}

/// The eight ways a patch can lie in a grid (its turns and mirror images): the same patch each time.
fn lies(q: &Corners) -> Vec<Corners> {
    let mut out = Vec::with_capacity(8);
    let mut cur = q.clone();
    for _ in 0..4 {
        out.push(cur.clone());
        cur = mirrored(cur);
        out.push(cur.clone());
        cur = transposed(cur);
    }
    out
}

fn key(p: Point, tol: f64) -> (i64, i64) {
    // (Float to integer casts saturate, and the points are finite.)
    let q = tol * 16.0;
    ((p.x / q).round() as i64, (p.y / q).round() as i64)
}

fn corners(m: &GradientMesh) -> Option<Corners> {
    if m.rows != 1 || m.cols != 1 || !m.points.iter().all(|p| p.p.is_finite() && p.handles.iter().all(|h| h.is_finite())) {
        return None;
    }
    <[MeshPoint; 4]>::try_from(m.points.clone()).ok()
}

/// Whether every corner of `a` is at a corner of `b`.
fn covers(a: &Corners, b: &Corners, tol: f64) -> bool {
    a.iter().all(|p| b.iter().any(|q| near(p.p.to_vec2(), q.p.to_vec2(), tol)))
}

/// Whether patch `q` fits cell `at`: every patch already beside that cell shares its edge.
fn fits(cells: &HashMap<(i32, i32), (usize, Corners)>, at: (i32, i32), q: &Corners, tol: f64) -> bool {
    SIDES.iter().all(|&side| match side.of(at).and_then(|n| cells.get(&n)) {
        Some((_, n)) => edge(q, side).same(&edge(n, side.opposite()), tol),
        None => true,
    })
}

/// The mesh of `cells` when they fill a grid of more than one patch.
fn grid(cells: &HashMap<(i32, i32), (usize, Corners)>) -> Option<GradientMesh> {
    let (c0, c1) = (cells.keys().map(|k| k.0).min()?, cells.keys().map(|k| k.0).max()?);
    let (r0, r1) = (cells.keys().map(|k| k.1).min()?, cells.keys().map(|k| k.1).max()?);
    let cols = usize::try_from(i64::from(c1) - i64::from(c0) + 1).ok()?;
    let rows = usize::try_from(i64::from(r1) - i64::from(r0) + 1).ok()?;
    if cells.len() < 2 || rows.checked_mul(cols)? != cells.len() {
        return None;
    }
    let cell = |c: i64, r: i64| cells.get(&(i32::try_from(c).ok()?, i32::try_from(r).ok()?)).map(|(_, q)| q);
    let mut points = Vec::with_capacity(rows.checked_add(1)?.checked_mul(cols.checked_add(1)?)?);
    for r in i64::from(r0)..=i64::from(r1) + 1 {
        for c in i64::from(c0)..=i64::from(c1) + 1 {
            // The four patches around this point, each with the point as one of its corners.
            let [tl, tr, bl, br] =
                [cell(c, r).map(|q| &q[0]), cell(c - 1, r).map(|q| &q[1]), cell(c, r - 1).map(|q| &q[2]), cell(c - 1, r - 1).map(|q| &q[3])];
            let any = tl.or(tr).or(bl).or(br)?;
            let handle = |first: Option<&MeshPoint>, second: Option<&MeshPoint>, h: usize| first.or(second).map_or(Vec2::ZERO, |p| p.handles[h]);
            let mut handles = [Vec2::ZERO; 4];
            handles[H_RIGHT] = handle(tl, bl, H_RIGHT);
            handles[H_LEFT] = handle(tr, br, H_LEFT);
            handles[H_DOWN] = handle(tl, tr, H_DOWN);
            handles[H_UP] = handle(bl, br, H_UP);
            points.push(MeshPoint { p: any.p, color: any.color, opacity: any.opacity, handles });
        }
    }
    let m = GradientMesh { rows: u32::try_from(rows).ok()?, cols: u32::try_from(cols).ok()?, points };
    m.is_valid().then_some(m)
}

impl GradientMesh {
    /// `patches` with the 1×1 meshes that share edges and together fill a grid joined into one mesh
    /// each (see the module's notes). The rest stay as they are, and the order is kept: a joined
    /// mesh takes the place of its first patch.
    pub fn stitched(patches: Vec<GradientMesh>) -> Vec<GradientMesh> {
        if patches.len() < 2 {
            return patches;
        }
        let quads: Vec<Option<Corners>> = patches.iter().map(corners).collect();
        let size = quads.iter().flatten().flatten().map(|p| p.p.x.abs().max(p.p.y.abs())).fold(1.0, f64::max);
        let tol = size * 1e-9;
        let mut at_corner: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
        for (i, q) in quads.iter().enumerate() {
            for p in q.iter().flatten() {
                let list = at_corner.entry(key(p.p, tol)).or_default();
                if list.last() != Some(&i) {
                    list.push(i);
                }
            }
        }
        let mut taken = vec![false; patches.len()];
        let mut joined: HashMap<usize, GradientMesh> = HashMap::new();
        let mut gone = vec![false; patches.len()];
        for (start, q) in quads.iter().enumerate() {
            let Some(q) = q else { continue };
            if taken.get(start).copied().unwrap_or(true) {
                continue;
            }
            let mut cells: HashMap<(i32, i32), (usize, Corners)> = HashMap::from([((0, 0), (start, q.clone()))]);
            if let Some(t) = taken.get_mut(start) {
                *t = true;
            }
            let mut queue = VecDeque::from([(0, 0)]);
            while let Some(at) = queue.pop_front() {
                for side in SIDES {
                    let Some(to) = side.of(at).filter(|to| !cells.contains_key(to)) else { continue };
                    let Some((_, here)) = cells.get(&at) else { continue };
                    let shared = edge(here, side);
                    if shared.is_point(tol) {
                        continue;
                    }
                    let free =
                        at_corner.get(&key(shared.a.p, tol)).into_iter().flatten().copied().filter(|&i| !taken.get(i).copied().unwrap_or(true));
                    let found = free.into_iter().find_map(|i| {
                        // A patch lying on this one (the same patch again) is not beside it.
                        let q = quads.get(i)?.as_ref().filter(|q| !covers(q, here, tol))?;
                        let lie = lies(q).into_iter().find(|l| fits(&cells, to, l, tol))?;
                        Some((i, lie))
                    });
                    if let Some((i, lie)) = found {
                        if let Some(t) = taken.get_mut(i) {
                            *t = true;
                        }
                        cells.insert(to, (i, lie));
                        queue.push_back(to);
                    }
                }
            }
            if let Some(m) = grid(&cells) {
                for (i, _) in cells.values() {
                    if let Some(g) = gone.get_mut(*i) {
                        *g = *i != start;
                    }
                }
                joined.insert(start, m);
            }
        }
        patches
            .into_iter()
            .enumerate()
            .filter(|(i, _)| !gone.get(*i).copied().unwrap_or(false))
            .map(|(i, m)| joined.remove(&i).unwrap_or(m))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::Color;

    /// The patches of a `rows` × `cols` mesh over a wavy surface, each as its own 1×1 mesh.
    fn whole(rows: u32, cols: u32) -> GradientMesh {
        let s = |u: f64, v: f64| Point::new(100.0 * u + 7.0 * (3.0 * v).sin(), 60.0 * v + 5.0 * (4.0 * u).cos());
        GradientMesh::from_surface(rows, cols, &s, &|u, v| Color::rgb(u as f32, v as f32, 0.5))
    }

    fn patch_of(m: &GradientMesh, r: usize, c: usize) -> GradientMesh {
        let keep = |p: &MeshPoint, hs: [usize; 2]| {
            let mut handles = [Vec2::ZERO; 4];
            for h in hs {
                handles[h] = p.handles[h];
            }
            MeshPoint { handles, ..p.clone() }
        };
        GradientMesh {
            rows: 1,
            cols: 1,
            points: vec![
                keep(&m.points[m.idx(r, c)], [H_RIGHT, H_DOWN]),
                keep(&m.points[m.idx(r, c + 1)], [H_LEFT, H_DOWN]),
                keep(&m.points[m.idx(r + 1, c)], [H_RIGHT, H_UP]),
                keep(&m.points[m.idx(r + 1, c + 1)], [H_LEFT, H_UP]),
            ],
        }
    }

    fn patches(m: &GradientMesh) -> Vec<GradientMesh> {
        (0..m.rows as usize).flat_map(|r| (0..m.cols as usize).map(move |c| (r, c))).map(|(r, c)| patch_of(m, r, c)).collect()
    }

    fn turned(m: &GradientMesh, n: usize) -> GradientMesh {
        let q = corners(m).unwrap();
        GradientMesh { rows: 1, cols: 1, points: lies(&q)[n % 8].to_vec() }
    }

    /// Every part is one of the joined mesh's patches, turned or mirrored at most: the same
    /// corners, handles and colours, so the same surface.
    fn assert_draws_as(joined: &GradientMesh, parts: &[GradientMesh]) {
        let cells = patches(joined);
        let same = |a: &Corners, b: &Corners| {
            a.iter().zip(b).all(|(p, q)| {
                p.p.distance(q.p) < 1e-9 && p.color == q.color && p.handles.iter().zip(&q.handles).all(|(h, k)| (*h - *k).hypot() < 1e-9)
            })
        };
        for part in parts {
            let q = corners(part).unwrap();
            assert!(cells.iter().any(|c| lies(&corners(c).unwrap()).iter().any(|l| same(l, &q))), "a patch is missing: {part:?}");
        }
    }

    #[test]
    fn patches_in_order_join_into_the_mesh_they_came_from() {
        let m = whole(3, 4);
        let out = GradientMesh::stitched(patches(&m));
        assert_eq!(out.len(), 1);
        assert_eq!((out[0].rows, out[0].cols), (3, 4));
        assert_eq!(out[0], m);
    }

    #[test]
    fn patches_in_any_order_and_any_way_round_join_too() {
        let m = whole(4, 3);
        let mut parts = patches(&m);
        parts.reverse();
        parts.swap(1, 7);
        let parts: Vec<GradientMesh> = parts.iter().enumerate().map(|(i, p)| turned(p, i * 3 + 1)).collect();
        let out = GradientMesh::stitched(parts.clone());
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].rows * out[0].cols, 12);
        assert_draws_as(&out[0], &parts);
    }

    #[test]
    fn patches_that_do_not_fill_a_grid_or_differ_in_colour_stay_apart() {
        let m = whole(2, 2);
        // An L of three patches.
        let mut l = patches(&m);
        l.pop();
        assert_eq!(GradientMesh::stitched(l.clone()), l);
        // Two patches side by side whose shared corners differ in colour: a sharp edge, two meshes.
        let mut two = patches(&whole(1, 2));
        two[1].points[0].color = Color::rgb(1.0, 0.0, 0.0);
        assert_eq!(GradientMesh::stitched(two.clone()), two);
    }

    #[test]
    fn two_meshes_in_one_list_come_out_as_two_in_their_order() {
        let a = whole(2, 2);
        let mut b = whole(1, 3);
        b.transform(crate::live::Affine::translate((500.0, 0.0)));
        let lone = {
            let mut t = whole(1, 1);
            t.transform(crate::live::Affine::translate((0.0, 900.0)));
            t
        };
        let mut parts = patches(&a);
        parts.push(lone.clone());
        parts.extend(patches(&b));
        let out = GradientMesh::stitched(parts);
        assert_eq!(out.len(), 3);
        assert_eq!(out[0], a);
        assert_eq!(out[1], lone);
        assert_eq!(out[2], b);
    }

    #[test]
    fn the_same_patch_twice_is_two_patches() {
        let twice = vec![whole(1, 1), whole(1, 1), whole(1, 1)];
        assert_eq!(GradientMesh::stitched(twice.clone()), twice);
    }

    #[test]
    fn triangles_around_a_point_are_not_joined_through_it() {
        let c = Color::rgb(0.2, 0.4, 0.6);
        let tri = |a: (f64, f64), b: (f64, f64)| {
            GradientMesh::triangle([(Point::new(a.0, a.1), c), (Point::new(b.0, b.1), c), (Point::new(0.0, 0.0), c)]).unwrap()
        };
        let fan = vec![tri((10.0, 0.0), (20.0, 5.0)), tri((-10.0, 3.0), (-20.0, 9.0)), tri((1.0, 30.0), (9.0, 40.0))];
        assert_eq!(GradientMesh::stitched(fan.clone()), fan);
    }
}
