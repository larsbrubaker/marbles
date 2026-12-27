//! A course's roads in the physics: one mesh a marble crosses without a knock. `course` says
//! where the roads are; `sim` puts this in its world.

use box3d_rust::mesh::MeshDef;
use glam::Vec3;

use crate::course::{Course, Road, ROAD_THICK};
use crate::physics::bv;
use crate::steel::{Steel, LIP_HIGH};

/// How near a corner lies to a line to be on it, metres.
pub(crate) const TOUCHING: f32 = 0.002;

/// How far along `a` to `b` (0 to 1) `p` is, if it lies between them.
fn along(a: Vec3, b: Vec3, p: Vec3) -> Option<f32> {
    let ab = b - a;
    let t = (p - a).dot(ab) / ab.length_squared();
    let on = (a + ab * t).distance(p) < TOUCHING;
    (on && (0.0..=1.0).contains(&t)).then_some(t)
}

/// The roads as one mesh. Where roads meet they share their edges, whatever their widths: each
/// edge is cut at its neighbours' corners, and no wall stands under a shared stretch. Without
/// that, a marble crossing a perfectly level joint is kicked by the hidden corner under it.
pub(crate) fn mesh(course: &Course) -> MeshDef {
    let mut def = MeshDef {
        weld_vertices: true,
        weld_tolerance: TOUCHING,
        identify_edges: true,
        ..MeshDef::default()
    };
    let mut triangle = |a: Vec3, b: Vec3, c: Vec3| {
        let first = def.vertices.len() as i32;
        def.vertices.extend([bv(a), bv(b), bv(c)]);
        def.indices.extend([first, first + 1, first + 2]);
    };
    // Steel meets roads edge to edge as they meet each other.
    let ends: Vec<[Vec3; 2]> = course.steels.iter().flat_map(Steel::ends).collect();
    let tops: Vec<[Vec3; 4]> = course.roads.iter().map(Road::corners).collect();
    let down = Vec3::new(0.0, 0.0, -ROAD_THICK);
    for (i, top) in tops.iter().enumerate() {
        let others = || tops.iter().enumerate().filter(move |(k, _)| *k != i);
        let middle = (top[0] + top[2]) / 2.0;
        for side in 0..4 {
            let (a, b) = (top[side], top[(side + 1) % 4]);
            let mut cuts: Vec<f32> = others()
                .flat_map(|(_, t)| t.as_slice())
                .chain(ends.iter().flatten())
                .filter_map(|p| along(a, b, *p))
                .chain([0.0, 1.0])
                .collect();
            cuts.sort_by(f32::total_cmp);
            cuts.dedup_by(|x, y| (*x - *y) * a.distance(b) < TOUCHING);
            for cut in cuts.windows(2) {
                let (p, q) = (a.lerp(b, cut[0]), a.lerp(b, cut[1]));
                triangle(middle, p, q);
                let shared = others().any(|(_, t)| {
                    (0..4).any(|k| along(t[k], t[(k + 1) % 4], (p + q) / 2.0).is_some())
                }) || ends
                    .iter()
                    .any(|e| along(e[0], e[1], (p + q) / 2.0).is_some());
                if !shared {
                    triangle(p, p + down, q + down);
                    triangle(p, q + down, q);
                }
            }
        }
        triangle(top[0] + down, top[2] + down, top[1] + down);
        triangle(top[0] + down, top[3] + down, top[2] + down);
    }
    for steel in &course.steels {
        let half = steel.wide / 2.0;
        for w in steel.parts.windows(2) {
            let [a, b] = [w[0], w[1]].map(|s| [s.at - s.side * half, s.at + s.side * half]);
            triangle(a[0], b[0], b[1]);
            triangle(a[0], b[1], a[1]);
        }
    }
    def
}

/// How wide the bars along steel are.
const LIP_WIDE: f32 = 0.1;

/// The bars along the sides of steel that has them, open underneath where nothing gets.
pub(crate) fn lips(course: &Course) -> Option<MeshDef> {
    let mut def = MeshDef {
        weld_vertices: true,
        weld_tolerance: TOUCHING,
        identify_edges: true,
        ..MeshDef::default()
    };
    let mut triangle = |a: Vec3, b: Vec3, c: Vec3| {
        let first = def.vertices.len() as i32;
        def.vertices.extend([bv(a), bv(b), bv(c)]);
        def.indices.extend([first, first + 1, first + 2]);
    };
    // Where each bar begins and ends.
    let feet: Vec<Vec3> = (course.steels.iter().filter(|s| s.lipped))
        .flat_map(|s| {
            let off = s.wide / 2.0 - LIP_WIDE / 2.0;
            let ends = s.parts.first().into_iter().chain(s.parts.last());
            ends.flat_map(move |p| [-off, off].map(|o| p.at + p.side * o))
        })
        .collect();
    for steel in course.steels.iter().filter(|s| s.lipped) {
        for side in [-1.0f32, 1.0] {
            // Round a bar from the foot of its inner face over the top to the outer foot.
            let round = |s: &crate::steel::Section| {
                let out = s.side * side;
                let [inner, outer] =
                    [steel.wide / 2.0 - LIP_WIDE, steel.wide / 2.0].map(|o| s.at + out * o);
                let up = s.up * LIP_HIGH;
                [inner, inner + up, outer + up, outer]
            };
            for w in steel.parts.windows(2) {
                let (a, b) = (round(&w[0]), round(&w[1]));
                for i in 0..3 {
                    // Each face looks away from the bar, whichever side that is.
                    let corners = [a[i], b[i], b[i + 1], a[i + 1]];
                    let [p, q, r, s] = match side > 0.0 {
                        true => corners,
                        false => [corners[3], corners[2], corners[1], corners[0]],
                    };
                    triangle(p, q, r);
                    triangle(p, r, s);
                }
            }
            // And its two ends, but not where another bar goes on: a hidden face knocks a marble.
            for (n, s) in [(false, steel.parts.first()), (true, steel.parts.last())] {
                let Some(s) = s else { continue };
                let [p, q, r, s] = round(s);
                let foot = (p + s) / 2.0;
                let same = |f: &&Vec3| f.distance(foot) < TOUCHING;
                if feet.iter().filter(same).count() > 1 {
                    continue;
                }
                let [p, q, r, s] = match n == (side > 0.0) {
                    true => [s, r, q, p],
                    false => [p, q, r, s],
                };
                triangle(p, q, r);
                triangle(p, r, s);
            }
        }
    }
    (!def.vertices.is_empty()).then_some(def)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_bar_faces_outward() {
        for n in 0..crate::levels::many() {
            let course = &crate::levels::get(n).course;
            let Some(def) = lips(course) else { continue };
            let at = |i: i32| {
                let v = def.vertices[i as usize];
                Vec3::new(v.x, v.y, v.z)
            };
            // The middle line of every bar.
            let bars: Vec<Vec3> = (course.steels.iter().filter(|s| s.lipped))
                .flat_map(|s| {
                    let off = s.wide / 2.0 - LIP_WIDE / 2.0;
                    s.parts.windows(2).flat_map(move |w| {
                        (0..20).flat_map(move |n| {
                            let t = (n as f32 + 0.5) / 20.0;
                            [-off, off].map(|o| {
                                let at = |p: &crate::steel::Section| {
                                    p.at + p.side * o + p.up * LIP_HIGH / 2.0
                                };
                                at(&w[0]).lerp(at(&w[1]), t)
                            })
                        })
                    })
                })
                .collect();
            for t in def.indices.chunks(3) {
                let [a, b, c] = [at(t[0]), at(t[1]), at(t[2])];
                let middle = (a + b + c) / 3.0;
                let from = (bars.iter())
                    .min_by(|p, q| p.distance(middle).total_cmp(&q.distance(middle)))
                    .expect("a bar");
                let out = (b - a).cross(c - a).normalize();
                assert!(out.dot(middle - *from) > 0.0, "level {n} at {middle}");
            }
        }
    }
}
