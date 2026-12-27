//! A run of Tethered around the ticks `sim` runs: everyone is in when the last is through the
//! ring, and the time is all of theirs. One player alone steers two marbles with one hand. What it
//! looks like is here too: the course on one picture that keeps everyone in it, and the cord.

use gfg_scene::srgb;
use gfg_toy::{Part, Toy};
use glam::{Mat4, Quat, Vec2, Vec3};

use crate::look::{self, RED};
use crate::run::{Hit, Session, Sound, Stage, Word, COUNT};
use crate::signs::GOLD;
use crate::sim::Command;
use crate::tether::SLACK;

impl Session {
    pub(crate) fn start_tied(&mut self) {
        if self.is_solo() {
            self.fill(2);
        }
        // There are no points in it.
        self.bout.scores.clear();
        self.count = 3.0 * COUNT;
        self.say_count();
    }

    /// The only player's second marble does just what the first does, and so does one whose phone
    /// has gone: it would be a dead weight for the rest.
    pub(crate) fn echo(&self, commands: &mut [Command]) {
        let here = |i: &usize| !self.seats[*i].bot && !self.seats[*i].away;
        let Some(lead) = (0..self.seats.len()).find(here) else {
            return;
        };
        for i in (0..self.seats.len()).filter(|i| !here(i)) {
            commands[i] = commands[lead];
        }
    }

    /// Everyone's run is over once nobody is left on the cord.
    pub(crate) fn gather_in(&mut self, sound: &mut Sound) {
        let waiting = |i: usize| !self.seats[i].away && self.sim.state(i).finished.is_none();
        let any = (0..self.seats.len()).any(|i| self.sim.state(i).finished.is_some());
        if !any || (0..self.seats.len()).any(waiting) {
            return;
        }
        for seat in &mut self.seats {
            seat.place = Some(0);
            seat.word = None;
        }
        self.bout.shout = None;
        sound.hits.push(Hit::Finish);
        if self.is_solo() {
            let time = self.team_time();
            let way = self.steering();
            let t = self.record.tally_mut(self.mode, way);
            t.runs += 1;
            t.finishes += 1;
            self.best_yet = t.best.is_none_or(|b| time < b);
            if self.best_yet {
                t.best = Some(time);
            }
        }
        self.stage = Stage::Done;
        self.stage_age = 0.0;
    }

    /// Ticks from GO until the last was through, or until now.
    pub fn team_time(&self) -> u32 {
        let each = (0..self.seats.len()).filter(|i| !self.seats[*i].away);
        each.map(|i| self.sim.state(i).clock()).max().unwrap_or(0)
    }

    /// How often anyone has gone over.
    pub fn team_falls(&self) -> u32 {
        (0..self.seats.len()).map(|i| self.sim.state(i).falls).sum()
    }

    pub(crate) fn tell_all(&mut self, text: &str, life: f32) {
        self.bout.shout = Word::new(text, life);
    }
}

/// Everyone on one picture, moved `aside` in shares of half of it.
pub fn toy(session: &Session, set: &look::Set, size: Vec2, aside: Vec2, dim: f32) -> Toy {
    let all = session.seats.iter().map(|s| s.focus);
    let (low, high) = all.fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(a, b), p| {
        (a.min(p), b.max(p))
    });
    let (mut middle, spread) = match low.is_finite() {
        true => ((low + high) / 2.0, low.distance(high)),
        false => (session.sim.start(0, 1), 0.0),
    };
    middle += look::to_world(aside * 3.4).extend(0.0);
    let mut toy = look::scene(session, set, middle, size, dim);
    if session.eye.is_none() {
        let wide = 1.0 + (spread - 2.0).max(0.0) * 0.09;
        toy.camera.eye = middle + (toy.camera.eye - middle) * wide;
        toy.camera.far *= wide;
    }
    for [a, b] in session.sim.cords() {
        let ends = [a, b].map(|i| session.marble(i).at);
        cord(ends, set, &mut toy.parts);
    }
    toy
}

/// A cord of beads between two marbles: it sags while it is slack, and reddens as it stretches.
fn cord([a, b]: [Vec3; 2], set: &look::Set, out: &mut Vec<Part>) {
    const BEADS: usize = 11;
    let far = a.distance(b);
    let sag = (SLACK - far).max(0.0) * 0.32;
    let tight = ((far - SLACK) / 1.2).clamp(0.0, 1.0);
    for i in 1..BEADS {
        let t = i as f32 / BEADS as f32;
        let at = a.lerp(b, t) - Vec3::Z * (4.0 * sag * t * (1.0 - t));
        let size = Vec3::splat(0.15 - 0.05 * tight);
        let place = Mat4::from_scale_rotation_translation(size, Quat::IDENTITY, at);
        let mut bead = Part::new(set.signs.knob, place);
        bead.tint = srgb(GOLD).lerp(srgb(RED), tight);
        bead.glow = 0.25 + 0.5 * tight;
        out.push(bead);
    }
}
