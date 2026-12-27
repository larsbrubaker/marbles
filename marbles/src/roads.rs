//! A course's roads in the physics: one mesh a marble crosses without a knock. `course` says
//! where the roads are; `sim` puts this in its world.

use box3d_rust::mesh::MeshDef;
use glam::Vec3;

use crate::course::{Course, Road, ROAD_THICK};
use crate::physics::bv;
use crate::steel::Steel;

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
