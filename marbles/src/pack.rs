//! A race of five or more on one screen is one picture, which has to keep everyone in it. Whoever
//! is left too far behind whoever leads is lifted in a bubble, floats to the back of the pack and
//! rolls on from there two seconds later. It runs in `sim`'s ticks, by its rules. What it looks
//! like is here too.

use box3d_rust::body::{
    body_disable, body_enable, body_set_angular_velocity, body_set_linear_velocity,
    body_set_transform,
};
use gfg_toy::{ease, Part, Toy};
use glam::{Mat4, Quat, Vec2, Vec3};

use crate::course::MARBLE_R;
use crate::look;
use crate::physics::{bq, bv};
use crate::run::{Session, Stage};
use crate::sim::{Event, Sim, HZ};
use crate::together::on_one;

/// As few as this share one picture: fewer each have their own.
pub const PACK: usize = 5;
/// How far behind the leader anyone may be, metres, and how far back the pack itself reaches.
pub const LEFT: f32 = 16.0;
const TAIL: f32 = 10.0;
/// Ticks in the bubble, and the most when there is nowhere to be put down.
pub const FLOAT: u32 = HZ * 2;
const LONGEST: u32 = HZ * 10;
/// The leader's trail: how far from one spot to the next, and how many are kept.
const APART: f32 = 0.5;
const SPOTS: usize = 64;
/// How far one bubble floats above another, metres.
const STACKED: f32 = 1.3;

/// How far round a course something is: the checkpoint it has had, then how near the next is.
type Far = (usize, f32);

/// Where whoever leads has rolled on plain road: a place to be put down.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Spot {
    at: Vec3,
    checkpoint: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Pack {
    trail: Vec<Spot>,
}

impl Sim {
    /// From now on whoever is left behind is brought up to the rest.
    pub fn keep_together(&mut self) {
        self.pack = Some(Pack::default());
    }

    /// Ticks this marble has been in a bubble, if it is.
    pub fn afloat(&self, who: usize) -> Option<u32> {
        self.state(who).bubble.map(|t| self.tick - t)
    }

    fn far(&self, checkpoint: usize, at: Vec3) -> Far {
        let next = self.course.map_or(Vec3::ZERO, |c| {
            c.checkpoints.get(checkpoint + 1).map_or(c.ring, |c| c.at)
        });
        (checkpoint, -at.distance(next))
    }

    fn how_far(&self, who: usize) -> Far {
        self.far(self.state(who).checkpoint, self.marble(who).at)
    }

    /// Everyone's seat, whoever is in front first.
    pub fn standings(&self) -> Vec<usize> {
        let mut all: Vec<usize> = (0..self.players()).collect();
        all.sort_by(|a, b| {
            let done = |i: usize| self.state(i).finished.unwrap_or(u32::MAX);
            let (fa, fb) = (self.how_far(*a), self.how_far(*b));
            let rest = fb.0.cmp(&fa.0).then(fb.1.total_cmp(&fa.1));
            done(*a).cmp(&done(*b)).then(rest)
        });
        all
    }

    /// Those still rolling on the course, whoever leads first.
    fn rolling(&self) -> Vec<usize> {
        let mut all = self.standings();
        all.retain(|i| {
            let s = self.state(*i);
            s.finished.is_none() && !s.falling() && s.bubble.is_none()
        });
        all
    }

    /// Its part of a tick, before anyone is moved.
    pub(crate) fn keep_up(&mut self) {
        if self.pack.is_none() {
            return;
        }
        let rolling = self.rolling();
        let Some(lead) = rolling.first().copied() else {
            return;
        };
        let at = self.marble(lead).at;
        let plain = self.state(lead).grounded
            && self.held(lead).is_none()
            && self.course.is_some_and(|c| c.under(at).is_some());
        let checkpoint = self.state(lead).checkpoint;
        if let Some(pack) = self.pack.as_mut().filter(|_| plain) {
            let last = pack.trail.last();
            if last.is_none_or(|s| s.at.distance(at) > APART) {
                pack.trail.push(Spot { at, checkpoint });
                if pack.trail.len() > SPOTS {
                    pack.trail.remove(0);
                }
            }
        }
        for who in rolling.into_iter().skip(1) {
            if self.marble(who).at.distance(at) > LEFT {
                self.marbles[who].state.bubble = Some(self.tick);
                self.marbles[who].state.wind = 0;
                body_disable(&mut self.world, self.marbles[who].body);
                self.events.push((who, Event::Lifted));
            }
        }
    }

    /// Where `who` could be put down now: the furthest on that is behind everyone in the pack.
    fn room_behind(&self, who: usize, rolling: &[usize]) -> Option<Spot> {
        let lead = self.marble(*rolling.first()?).at;
        let near = |i: &&usize| self.marble(**i).at.distance(lead) < TAIL;
        let tail = self.how_far(*rolling.iter().rfind(near)?);
        let clear = |at: Vec3| {
            (0..self.players())
                .all(|o| o == who || self.marble(o).at.distance(at) > 2.0 * MARBLE_R + 0.05)
        };
        let spots = self.pack.iter().flat_map(|p| &p.trail).copied();
        spots
            .map(|s| (self.far(s.checkpoint, s.at), s))
            .filter(|(far, s)| *far <= tail && s.at.distance(lead) < LEFT - 2.0 && clear(s.at))
            .max_by(|(a, _), (b, _)| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)))
            .map(|(_, s)| s)
    }

    /// One tick of a marble in its bubble.
    pub(crate) fn float(&mut self, who: usize) {
        let Some(age) = self.afloat(who) else { return };
        let rolling = self.rolling();
        let spot = self.room_behind(who, &rolling);
        let at = self.marble(who).at;
        let Some(lead) = rolling.first().copied() else {
            // Whoever leads has only fallen, and is back in a moment. With nobody left to be brought
            // up to, it goes on from its own checkpoint.
            if !(0..self.players()).any(|i| self.state(i).falling()) {
                self.set_down(who, None);
            }
            return;
        };
        if age >= LONGEST {
            // Whoever leads stands in the only place there is: it goes on from their checkpoint.
            let theirs = self.state(lead).checkpoint;
            let state = &mut self.marbles[who].state;
            state.checkpoint = state.checkpoint.max(theirs);
        }
        if age >= LONGEST || age >= FLOAT && spot.is_some() {
            return self.set_down(who, spot);
        }
        let over = self.marble(lead).at + Vec3::Z * 2.0;
        let left = FLOAT.saturating_sub(age).max(10) as f32;
        let goal = spot.map_or(over, |s| s.at + Vec3::Z * (left * 0.04).min(2.0));
        // Several at once float one above another, each waiting for room below.
        let below = (0..who).filter(|o| self.afloat(*o).is_some()).count();
        let goal = goal + Vec3::Z * (STACKED * below as f32);
        let to = at + (goal - at) / left;
        let body = self.marbles[who].body;
        body_set_transform(&mut self.world, body, bv(to), bq(Quat::IDENTITY));
    }

    fn set_down(&mut self, who: usize, spot: Option<Spot>) {
        let body = self.marbles[who].body;
        self.marbles[who].state.bubble = None;
        body_enable(&mut self.world, body);
        let Some(spot) = spot else {
            return self.put_back(who);
        };
        body_set_transform(&mut self.world, body, bv(spot.at), bq(Quat::IDENTITY));
        body_set_linear_velocity(&mut self.world, body, bv(Vec3::ZERO));
        body_set_angular_velocity(&mut self.world, body, bv(Vec3::ZERO));
        let state = &mut self.marbles[who].state;
        state.checkpoint = state.checkpoint.max(spot.checkpoint);
        self.events.push((who, Event::Back));
    }

    pub(crate) fn hash_pack(&self, mut hash: u64) -> u64 {
        let mut add = |n: u32| hash = (hash ^ u64::from(n)).wrapping_mul(0x0100_0000_01B3);
        for (who, m) in self.marbles.iter().enumerate() {
            if let Some(t) = m.state.bubble {
                add(who as u32);
                add(t);
            }
        }
        for s in self.pack.iter().flat_map(|p| &p.trail) {
            s.at.to_array().iter().for_each(|v| add(v.to_bits()));
            add(s.checkpoint as u32);
        }
        hash
    }
}

impl Session {
    /// Whether this is a race of so many on one screen that they share one picture of it.
    pub fn is_pack(&self) -> bool {
        self.sim.pack.is_some()
    }

    /// Whether a race begun now would be one. With friends who have their own screens it is not:
    /// there nobody can be out of the picture.
    pub(crate) fn makes_a_pack(&self, players: usize) -> bool {
        let own = self.net.online.is_some() || self.net.remote != 0;
        self.mode.is_race() && !own && players >= PACK
    }

    /// Which place each seat is in now, from 1.
    pub(crate) fn standing(&self, who: usize) -> usize {
        let place = self.sim.standings().iter().position(|i| *i == who);
        self.seats[who].place.or(place).unwrap_or(0) + 1
    }
}

/// The race with the whole pack on one picture.
pub fn toy(session: &Session, set: &look::Set, size: Vec2, aside: Vec2, dim: f32) -> Toy {
    let racing = |i: &usize| {
        let afloat = session.sim.afloat(*i).is_some();
        !afloat && !session.seats[*i].away && session.sim.state(*i).finished.is_none()
    };
    let mut on: Vec<usize> = (0..session.seats.len()).filter(racing).collect();
    if on.is_empty() || session.stage == Stage::Done {
        on = (0..session.seats.len()).collect();
    }
    let all: Vec<Vec3> = on.iter().map(|i| session.seats[*i].focus).collect();
    let mut toy = on_one(session, set, &all, size, aside, dim);
    let face = (toy.camera.eye - toy.camera.target).normalize_or(Vec3::Z);
    for i in 0..session.seats.len() {
        let Some(age) = session.sim.afloat(i) else {
            continue;
        };
        // Two hoops round it, one to the camera, that swell and sway.
        let sway = session.seconds * 2.0 + i as f32;
        let wide = MARBLE_R * (1.75 + 0.08 * sway.sin()) * ease::pop(age as f32 / 14.0);
        let turns = [
            Quat::from_rotation_arc(Vec3::Z, face),
            Quat::from_rotation_z(sway) * Quat::from_rotation_x(0.9),
        ];
        for turn in turns {
            let place = Mat4::from_scale_rotation_translation(
                Vec3::splat(wide),
                turn,
                session.marble(i).at,
            );
            let mut hoop = Part::new(set.signs.hoop, place);
            hoop.tint = look::color(session.seats[i].color);
            hoop.glow = 0.4;
            toy.parts.push(hoop);
        }
    }
    toy
}
