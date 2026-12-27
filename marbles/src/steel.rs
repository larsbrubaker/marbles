//! Steel track: a ribbon that may roll up a wall, stand on end or go round a loop, and holds a
//! marble on it whichever way it faces. Near it there is no gravity, only the pull of the steel.
//! It keeps one heading all its length, and steering is as if it were unrolled flat: a player who
//! holds that way goes up the wall, round the loop and out again, with nothing to learn. `roads`
//! puts it in the physics and `steel_look` draws it.

use box3d_rust::math_functions::compute_cos_sin;
use glam::{Mat3, Quat, Vec2, Vec3};

use crate::course::MARBLE_R;

/// How hard steel pulls, m/s².
pub(crate) const PULL: f32 = 24.0;
/// How much harder for each m/s a marble is leaving it at.
pub(crate) const CLING: f32 = 18.0;
/// How far off a marble's skin may be and still be held.
const REACH: f32 = 0.55;
/// How wide it is, and the bar along each side of it.
pub const STEEL_WIDE: f32 = 1.8;
pub const LIP_HIGH: f32 = 0.46;
/// A loop's radius, how far it leans back (radians, so the camera sees into it), and how far
/// beside its way in the way out is.
pub const LOOP_R: f32 = 2.5;
const LEAN: f32 = 0.56;
const ASIDE: f32 = 2.7;
/// How long the ribbon takes to roll into a loop's lean, and up onto a wall.
const ROLL: f32 = 2.4;
const TURN: f32 = 4.0;
/// The bends at the foot and the head of a wall it goes straight up.
const FOOT_R: f32 = 1.6;
const HEAD_R: f32 = 1.8;

/// Across the ribbon at one point of its length.
#[derive(Clone, Copy, Debug)]
pub struct Section {
    /// The middle of its surface.
    pub at: Vec3,
    /// To the left of the way it goes, along the surface.
    pub side: Vec3,
    /// Out of the surface.
    pub up: Vec3,
}

#[derive(Clone, Debug)]
pub struct Steel {
    /// The way it goes as a player steers.
    pub heading: Vec2,
    pub wide: f32,
    /// Whether it has a bar along each side.
    pub lipped: bool,
    pub parts: Vec<Section>,
}

/// Where a marble is on a ribbon, and which way everything points there.
#[derive(Clone, Copy, Debug)]
pub struct Held {
    pub heading: Vec2,
    /// The surface under it.
    pub at: Vec3,
    pub along: Vec3,
    pub side: Vec3,
    pub up: Vec3,
    /// How far left of the middle it is.
    pub off: f32,
    /// How fast the surface bends away from it, per metre: below nothing in a loop.
    pub bend: f32,
}

/// How the world lies for a marble: what its player's x and y push along, and what is up.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Lie {
    pub x: Vec3,
    pub y: Vec3,
    pub up: Vec3,
}

impl Lie {
    pub const FLAT: Lie = Lie {
        x: Vec3::X,
        y: Vec3::Y,
        up: Vec3::Z,
    };

    /// A push or a speed of the player's, in the world.
    pub fn lift(&self, v: Vec2) -> Vec3 {
        self.x * v.x + self.y * v.y
    }

    pub fn lay(&self, v: Vec3) -> Vec2 {
        Vec2::new(v.dot(self.x), v.dot(self.y))
    }
}

impl Held {
    pub(crate) fn lie(&self) -> Lie {
        let (h, left) = (self.heading, self.heading.perp());
        Lie {
            x: self.along * h.x + self.side * left.x,
            y: self.along * h.y + self.side * left.y,
            up: self.up,
        }
    }
}

/// 0 to 1, easing off at both ends.
fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Section {
    /// Turned about its own length by `angle`, the left side up, about a point `pivot` to the
    /// left of its middle.
    fn rolled(self, angle: f32, pivot: f32) -> Section {
        let t = compute_cos_sin(angle);
        let side = self.side * t.cosine + self.up * t.sine;
        let up = self.up * t.cosine - self.side * t.sine;
        let hinge = self.at + self.side * pivot;
        Section {
            at: hinge - side * pivot,
            side,
            up,
        }
    }
}

impl Steel {
    /// The start of one, level, at the end of a road.
    pub fn from(at: Vec3, heading: Vec2) -> Steel {
        let side = heading.perp().extend(0.0);
        Steel {
            heading,
            wide: STEEL_WIDE,
            lipped: true,
            parts: vec![Section {
                at,
                side,
                up: Vec3::Z,
            }],
        }
    }

    fn end(&self) -> Section {
        self.parts[self.parts.len() - 1]
    }

    /// Where it ends.
    pub fn to(&self) -> Vec3 {
        self.end().at
    }

    fn ahead(&self) -> Vec3 {
        self.heading.extend(0.0)
    }

    /// 1 if the side away from the camera is to the left, as it is going east or down the screen;
    /// -1 if it is to the right.
    fn far(&self) -> f32 {
        self.heading.dot(Vec2::new(1.0, -1.0)).signum()
    }

    /// Straight on, falling by `drop`. Its ends stay level across, so it meets a road edge to edge.
    pub fn on(mut self, long: f32, drop: f32) -> Steel {
        let from = self.end();
        let many = (long / 0.8).ceil() as u32;
        for i in 1..=many {
            let t = i as f32 / many as f32;
            let way = self.ahead() * long * t - Vec3::Z * drop * ease(t);
            let steep = 6.0 * t * (1.0 - t) * drop / long;
            self.parts.push(Section {
                at: from.at + way,
                side: from.side,
                up: (Vec3::Z + self.ahead() * steep).normalize(),
            });
        }
        self
    }

    /// Faces the pieces since `first` square to the way they really go: a middle that climbs or
    /// moves aside as it turns goes another way than its heading.
    fn square(&mut self, first: usize) {
        for i in first..self.parts.len() - 1 {
            let along = self.parts[i + 1].at - self.parts[i - 1].at;
            self.parts[i].up = along.cross(self.parts[i].side).normalize();
        }
    }

    /// Up onto the wall on the far side from the camera, along it, and down again.
    pub fn wall(mut self, long: f32) -> Steel {
        const RIGHT: f32 = std::f32::consts::FRAC_PI_2;
        let from = self.end();
        let from_part = self.parts.len();
        let left = self.far();
        let pivot = -left * self.wide / 2.0;
        let whole = long + 2.0 * TURN;
        let many = (whole / 0.3).ceil() as u32;
        for i in 1..=many {
            let run = whole * i as f32 / many as f32;
            let turned = ease(run / TURN).min(ease((whole - run) / TURN));
            let flat = Section {
                at: from.at + self.ahead() * run,
                ..from
            };
            self.parts.push(flat.rolled(left * RIGHT * turned, pivot));
        }
        self.square(from_part);
        self
    }

    /// Once right round. It comes out nearer the camera than it went in.
    pub fn round(mut self) -> Steel {
        const STEPS: u32 = 44;
        let from = self.end();
        let from_part = self.parts.len();
        let left = self.far();
        let back = from.side * left;
        let lean = -left * LEAN;
        let ahead = self.ahead();
        let bank = |s: &mut Steel, at: Vec3, turned: fn(f32) -> f32| {
            for i in 1..=8 {
                let t = i as f32 / 8.0;
                let flat = Section {
                    at: at + ahead * ROLL * t,
                    ..from
                };
                s.parts.push(flat.rolled(lean * turned(t), 0.0));
            }
        };
        bank(&mut self, from.at, ease);
        let base = self.end();
        for i in 1..=STEPS {
            let share = i as f32 / STEPS as f32;
            let t = compute_cos_sin(share * std::f32::consts::TAU);
            let aside = -back * ASIDE * ease((share - 0.15) / 0.7);
            self.parts.push(Section {
                at: base.at + (ahead * t.sine + base.up * (1.0 - t.cosine)) * LOOP_R + aside,
                side: base.side,
                up: base.up * t.cosine - ahead * t.sine,
            });
        }
        let out = self.end().at;
        bank(&mut self, out, |t| 1.0 - ease(t));
        self.square(from_part);
        self
    }

    /// Straight up a wall and over its head, or with `high` below nothing, over an edge and
    /// straight down.
    pub fn stand(mut self, high: f32) -> Steel {
        let ahead = self.ahead();
        let sign = high.signum();
        let (first, second) = if high > 0.0 {
            (FOOT_R, HEAD_R)
        } else {
            (HEAD_R, FOOT_R)
        };
        let from = self.end();
        for i in 1..=12 {
            let t = compute_cos_sin(i as f32 / 12.0 * std::f32::consts::FRAC_PI_2);
            let up = Vec3::Z * t.cosine - ahead * sign * t.sine;
            self.parts.push(Section {
                at: from.at + (Vec3::Z - up) * sign * first,
                side: from.side,
                up,
            });
        }
        let foot = self.end();
        let straight = (high.abs() - first - second).max(0.0);
        let many = (straight / 0.8).ceil() as u32;
        for i in 1..=many {
            let up = Vec3::Z * sign * straight * i as f32 / many as f32;
            self.parts.push(Section {
                at: foot.at + up,
                ..foot
            });
        }
        let head = self.end();
        for i in 1..=12 {
            let t = compute_cos_sin(i as f32 / 12.0 * std::f32::consts::FRAC_PI_2);
            let bent = ahead * (1.0 - t.cosine) + Vec3::Z * sign * t.sine;
            self.parts.push(Section {
                at: head.at + bent * second,
                side: from.side,
                up: Vec3::Z * t.sine - ahead * sign * t.cosine,
            });
        }
        // Exactly level again, so the next road meets it.
        let last = self.parts.len() - 1;
        self.parts[last].up = Vec3::Z;
        self
    }

    /// Where its magnet stands: behind the middle of whatever is not lying flat.
    pub(crate) fn magnet(&self) -> Option<Vec3> {
        let steep = || self.parts.iter().filter(|p| p.up.z < 0.3).map(|p| p.at);
        let low = steep().map(|at| at.z).reduce(f32::min)?;
        let middle = steep().sum::<Vec3>() / steep().count() as f32;
        // Away from the camera, which looks from (-1, -1).
        let back = self.heading.perp().abs().extend(0.0);
        Some((middle + back * 2.9).with_z(low + 0.4))
    }

    /// The two edges it shares with whatever is before and after it.
    pub(crate) fn ends(&self) -> [[Vec3; 2]; 2] {
        [self.parts[0], self.end()].map(|s| {
            let half = s.side * (self.wide / 2.0);
            [s.at - half, s.at + half]
        })
    }

    /// Where a marble is on it, and how far from the surface its skin is, if it is near enough to
    /// be held.
    fn near(&self, at: Vec3) -> Option<(f32, Held)> {
        let mut best: Option<(f32, usize, f32)> = None;
        for (i, w) in self.parts.windows(2).enumerate() {
            let way = w[1].at - w[0].at;
            let from = at - w[0].at;
            if from.length_squared() > 4.0 {
                continue;
            }
            let t = from.dot(way) / way.length_squared();
            // A little past an end still counts, or a marble between two pieces of the inside of
            // a bend would be on neither.
            if !(-0.6..=1.6).contains(&t) {
                continue;
            }
            let t = t.clamp(0.0, 1.0);
            let far = (at - w[0].at - way * t).length_squared();
            if best.is_none_or(|b| far < b.0) {
                best = Some((far, i, t));
            }
        }
        let (_, i, t) = best?;
        let (a, b) = (self.parts[i], self.parts[i + 1]);
        let middle = a.at.lerp(b.at, t);
        let from = at - middle;
        // Where it twists, it faces another way at its edge than in its middle, and a pull that
        // is not square to it would hold a marble back.
        let side = a.side.lerp(b.side, t).normalize();
        let out = from.dot(side);
        let along = (b.at + b.side * out - a.at - a.side * out).normalize();
        let up = along.cross(side).normalize();
        let along = side.cross(up);
        let (off, gap) = (from.dot(side), from.dot(up) - MARBLE_R);
        // Past the ends of the whole ribbon there is no steel.
        let past = from.dot(along).abs() > 0.3;
        if past || off.abs() > self.wide / 2.0 + 0.1 || !(-0.25..REACH).contains(&gap) {
            return None;
        }
        let bend = (b.up - a.up).dot(along) / (b.at - a.at).length();
        let held = Held {
            heading: self.heading,
            at: at - up * (gap + MARBLE_R),
            along,
            side,
            up,
            off,
            bend,
        };
        Some((gap.abs(), held))
    }

    /// The turn of a piece of it.
    pub(crate) fn turn(a: &Section, b: &Section) -> Quat {
        let up = (a.up + b.up).normalize();
        let along = (b.at - a.at).normalize();
        let side = up.cross(along).normalize();
        Quat::from_mat3(&Mat3::from_cols(along, side, along.cross(side)))
    }

    /// How long it is along its middle.
    pub fn long(&self) -> f32 {
        self.parts
            .windows(2)
            .map(|w| w[0].at.distance(w[1].at))
            .sum()
    }
}

/// What holds a marble at `at`, of all of these.
pub(crate) fn held(all: &[Steel], at: Vec3) -> Option<Held> {
    let near = all.iter().filter_map(|s| s.near(at));
    near.min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, h)| h)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> Vec<Steel> {
        let mut out = Vec::new();
        for way in [Vec2::X, Vec2::NEG_X, Vec2::NEG_Y, Vec2::Y] {
            let from = || Steel::from(Vec3::new(1.0, 2.0, 5.0), way);
            out.extend([
                from().on(4.0, 0.5),
                from().wall(5.0),
                from().round(),
                from().stand(5.0),
                from().stand(-5.0),
            ]);
        }
        out
    }

    #[test]
    fn it_is_square_all_along_and_ends_level() {
        for s in all() {
            for w in s.parts.windows(2) {
                let along = (w[1].at - w[0].at).normalize();
                assert!(w[0].side.dot(w[0].up).abs() < 1e-4);
                assert!((w[0].side.length() - 1.0).abs() < 1e-4);
                // It goes the way it faces, and never turns sharply.
                let up = (w[0].up + w[1].up).normalize();
                assert!(along.dot(up).abs() < 0.12, "{along} on {up}");
                assert!(w[0].up.dot(w[1].up) > 0.95, "{:?}", w);
            }
            let end = s.end();
            assert!(end.up.distance(Vec3::Z) < 1e-4, "{end:?}");
            assert!(end.side.distance(s.parts[0].side) < 1e-4, "{end:?}");
        }
    }

    #[test]
    fn a_marble_on_it_is_held_all_along_and_one_off_it_is_not() {
        for s in all() {
            for w in s.parts.windows(2) {
                let at = (w[0].at + w[1].at) / 2.0;
                let up = (w[0].up + w[1].up).normalize();
                for off in [-0.5, 0.0, 0.5] {
                    let on = at + w[0].side * off + up * MARBLE_R;
                    let held = s.near(on).expect("held").1;
                    // Its edges twist more than its middle does.
                    assert!(off != 0.0 || held.up.dot(up) > 0.99, "{held:?}, not {up}");
                    assert!((held.off - off).abs() < 0.12, "{held:?}, not {off}");
                }
                assert!(s.near(at + up * (MARBLE_R + 0.8)).is_none_or(|h| h.0 > 0.3));
            }
        }
    }
}
