//! The meshes of the course being played on, made a stretch at a time as someone comes near and let
//! go again behind them: a long level drawn whole would be some 40 MB, and a phone sees a tenth of
//! it. A short course is one stretch.

use gfg_toy::mesh::frame;
use gfg_toy::{MeshId, Part, ToyRenderer};
use glam::{Mat4, Quat, Vec2, Vec3};

use crate::course::{Course, Road, Surface, Toy};
use crate::course_look::{chevron, course_mesh, gear_mesh, toy_mesh};
use crate::run::Session;
use crate::steel::Steel;
use crate::windup_look;

/// How much road is one stretch, metres.
const STRETCH: f32 = 26.0;
/// A stretch this near someone is made, and one this far from everyone is let go. The first is
/// further than a screen shows.
const MAKE: f32 = 28.0;
const DROP: f32 = 38.0;
/// One this near is on the screen, so it cannot wait for a later frame.
const MUST: f32 = 20.0;

struct Stretch {
    /// What stands on it, as a course of its own.
    course: Course,
    /// Which of the whole course's toys are on it.
    toys: Vec<usize>,
    /// Itself, then its toys but for the wind-up ones, while it is wanted.
    made: Option<(MeshId, Vec<Option<MeshId>>)>,
    last: bool,
}

impl Stretch {
    fn far(&self, at: Vec2) -> f32 {
        let far = |r: &Road| r.nearest(at).truncate().distance(at);
        self.course.roads.iter().map(far).fold(f32::MAX, f32::min)
    }
}

pub(crate) struct CourseSet {
    course: &'static Course,
    stretches: Vec<Stretch>,
    gear: MeshId,
    chevron: MeshId,
    /// The key in each of those, and the arms that hold a glove out.
    wound: Option<[MeshId; 2]>,
    /// One of each wind-up toy the course has (`windup_look::kind`).
    windups: [Option<MeshId>; 4],
}

/// Where a toy stands.
fn foot(toy: &Toy) -> Vec3 {
    match *toy {
        Toy::Hammer { axle, .. } => axle,
        Toy::Sweeper { at, .. }
        | Toy::Flipper { at, .. }
        | Toy::Seesaw { at, .. }
        | Toy::Crab { at, .. }
        | Toy::Bird { at, .. }
        | Toy::Glove { at, .. }
        | Toy::Roller { at, .. } => at,
        Toy::Shuttle { a, .. } => a,
    }
}

/// Cuts a course into stretches, each with whatever is nearest its roads.
fn cut(course: &Course, stretch: f32) -> Vec<Stretch> {
    let empty = || Course {
        map: course.map,
        roads: Vec::new(),
        steels: Vec::new(),
        rails: Vec::new(),
        pegs: Vec::new(),
        checkpoints: Vec::new(),
        ring: course.ring,
        toys: Vec::new(),
        bridges: Vec::new(),
        gears: Vec::new(),
        lines: Vec::new(),
        look: course.look,
    };
    let mut out: Vec<Stretch> = Vec::new();
    let mut long = 0.0;
    for road in &course.roads {
        // Steel that comes to this road is much of what is drawn by it.
        let comes = |s: &&Steel| s.to().distance(road.a) < 0.1;
        let steel = course.steels.iter().find(comes);
        long += steel.map_or(0.0, |s| {
            let parts = s.parts.windows(2);
            parts.map(|w| w[0].at.distance(w[1].at)).sum()
        });
        if out.is_empty() || long > stretch {
            long = 0.0;
            out.push(Stretch {
                course: empty(),
                toys: Vec::new(),
                made: None,
                last: false,
            });
        }
        long += road.a.distance(road.b);
        if let Some(s) = out.last_mut() {
            s.course.roads.push(*road);
        }
    }
    let nearest = |out: &[Stretch], at: Vec3| {
        let far = |i: &usize| out[*i].far(at.truncate());
        let all = 0..out.len();
        all.min_by(|a, b| far(a).total_cmp(&far(b))).unwrap_or(0)
    };
    for s in &course.steels {
        let i = nearest(&out, s.parts[s.parts.len() / 2].at);
        out[i].course.steels.push(s.clone());
    }
    for r in &course.rails {
        let i = nearest(&out, (r.a + r.b) / 2.0);
        out[i].course.rails.push(*r);
    }
    for p in &course.pegs {
        let i = nearest(&out, p.at);
        out[i].course.pegs.push(*p);
    }
    for (n, t) in course.toys.iter().enumerate() {
        let i = nearest(&out, foot(t));
        out[i].course.toys.push(*t);
        out[i].toys.push(n);
    }
    for b in &course.bridges {
        let i = nearest(&out, b.at(0.5));
        out[i].course.bridges.push(*b);
    }
    for g in &course.gears {
        let i = nearest(&out, *g);
        out[i].course.gears.push(*g);
    }
    let i = nearest(&out, course.ring);
    out[i].last = true;
    out
}

impl CourseSet {
    /// `ringed`: it ends at a finish.
    pub fn new(course: &'static Course, ringed: bool, renderer: &mut ToyRenderer) -> CourseSet {
        let long: f32 = course.roads.iter().map(|r| r.a.distance(r.b)).sum();
        // The short courses are seen whole, over everyone's shoulders.
        let stretch = if long > 120.0 { STRETCH } else { f32::MAX };
        let mut stretches = cut(course, stretch);
        stretches.iter_mut().for_each(|s| s.last &= ringed);
        let mut windups = [None; 4];
        for toy in &course.toys {
            if let Some(kind) = windup_look::kind(toy) {
                windups[kind].get_or_insert_with(|| renderer.add(toy_mesh(toy, &course.look)));
            }
        }
        CourseSet {
            windups,
            course,
            stretches,
            gear: renderer.add(gear_mesh()),
            chevron: renderer.add(chevron()),
            wound: windups.iter().any(Option::is_some).then(|| {
                [windup_look::key_mesh(), windup_look::arms_mesh()].map(|m| renderer.add(m))
            }),
        }
    }

    pub fn is(&self, course: &'static Course) -> bool {
        std::ptr::eq(self.course, course)
    }

    pub fn meshes(&self) -> Vec<MeshId> {
        let made = self.stretches.iter().filter_map(|s| s.made.as_ref());
        let theirs = made.flat_map(|(m, toys)| toys.iter().flatten().chain([m]).copied());
        theirs
            .chain([self.gear, self.chevron])
            .chain(self.wound.into_iter().flatten())
            .chain(self.windups.into_iter().flatten())
            .collect()
    }

    /// Has what is near these places ready. What is only coming up is made one stretch a call.
    pub fn stream(&mut self, near: impl Iterator<Item = Vec3>, renderer: &mut ToyRenderer) {
        let near: Vec<Vec2> = near.map(Vec3::truncate).collect();
        let whole = self.stretches.len() == 1;
        let mut spare = 1;
        for s in &mut self.stretches {
            let far = near.iter().map(|at| s.far(*at)).fold(f32::MAX, f32::min);
            if s.made.is_none() && (whole || far < MUST || (far < MAKE && spare > 0)) {
                spare -= i32::from(far >= MUST);
                let look = &s.course.look;
                let toys = s.course.toys.iter();
                s.made = Some((
                    renderer.add(course_mesh(&s.course, s.last)),
                    toys.map(|t| {
                        let own = windup_look::kind(t).is_none();
                        own.then(|| renderer.add(toy_mesh(t, look)))
                    })
                    .collect(),
                ));
            } else if !whole && far > DROP {
                if let Some((mesh, toys)) = s.made.take() {
                    toys.into_iter()
                        .flatten()
                        .chain([mesh])
                        .for_each(|m| renderer.remove(m));
                }
            }
        }
    }

    /// Everything but the marbles, `time` seconds in.
    pub fn parts(&self, session: &Session, time: f32) -> Vec<Part> {
        let mut parts = Vec::new();
        for s in &self.stretches {
            let Some((mesh, toys)) = &s.made else {
                continue;
            };
            parts.push(Part::new(*mesh, Mat4::IDENTITY));
            for (n, mesh) in s.toys.iter().zip(toys) {
                let at = session.toy(*n);
                let place = Mat4::from_rotation_translation(at.turn, at.at);
                let toy = &self.course.toys[*n];
                let shared = windup_look::kind(toy).and_then(|k| self.windups[k]);
                parts.extend(mesh.or(shared).map(|m| Part::new(m, place)));
                if let Some([key, arms]) = self.wound {
                    let place = windup_look::key(toy, &at, time);
                    parts.extend(place.map(|place| Part::new(key, place)));
                    let place = windup_look::arms(toy, &at);
                    parts.extend(place.map(|place| Part::new(arms, place)));
                }
            }
            for at in &s.course.gears {
                let place = Mat4::from_rotation_translation(Quat::from_rotation_y(time * 0.5), *at);
                parts.push(Part::new(self.gear, place));
            }
            for road in &s.course.roads {
                if let Surface::Belt(flow) = road.surface {
                    self.belt(&mut parts, road, flow, time);
                }
            }
        }
        parts
    }

    /// Chevrons riding a belt, the way it goes and as fast.
    fn belt(&self, parts: &mut Vec<Part>, road: &Road, flow: Vec2, time: f32) {
        const APART: f32 = 1.1;
        let along = road.b - road.a;
        let long = along.length();
        let speed = flow.dot(along.truncate().normalize());
        let way = along * speed.signum();
        let turn = frame(way);
        let moved = (time * speed).rem_euclid(APART);
        let mut run = moved;
        while run < long {
            // Out of one end and into the other, not past them.
            let near = run.min(long - run);
            let size = ((near - 0.15) / 0.35).clamp(0.0, 1.0);
            if size > 0.01 {
                let at = road.a + along / long * run + turn * Vec3::Z * 0.004;
                let place = Mat4::from_scale_rotation_translation(Vec3::splat(size), turn, at);
                parts.push(Part::new(self.chevron, place));
            }
            run += APART;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::levels;

    #[test]
    fn a_level_is_held_a_stretch_at_a_time() {
        let mut renderer = ToyRenderer::new();
        let (mut most, mut slowest) = (0, 0.0f32);
        for n in 0..levels::many() {
            let course = &levels::get(n).course;
            let mut set = CourseSet::new(course, true, &mut renderer);
            // Nothing on it is lost in the cutting.
            let count = |f: fn(&Course) -> usize| {
                let all: usize = set.stretches.iter().map(|s| f(&s.course)).sum();
                assert_eq!(all, f(course), "level {n}");
            };
            count(|c| c.roads.len());
            count(|c| c.rails.len());
            count(|c| c.steels.len());
            count(|c| c.pegs.len());
            count(|c| c.toys.len());
            count(|c| c.bridges.len());
            assert_eq!(set.stretches.iter().filter(|s| s.last).count(), 1);
            for (x, y, _) in course.lines[0] {
                let from = std::time::Instant::now();
                set.stream([Vec3::new(*x, *y, 0.0)].into_iter(), &mut renderer);
                slowest = slowest.max(from.elapsed().as_secs_f32() * 1e3);
                most = most.max(renderer.mesh_bytes());
                for s in &set.stretches {
                    assert!(s.made.is_some() || s.far(Vec2::new(*x, *y)) >= MUST);
                }
            }
            set.meshes().into_iter().for_each(|m| renderer.remove(m));
            assert_eq!(renderer.mesh_bytes(), 0, "level {n} left a mesh behind");
        }
        println!("at most {} KB, slowest frame {slowest:.1} ms", most / 1024);
        assert!(most < 24 << 20, "{most} bytes");
    }
}
