//! The two games teams play on `pitch`, in `sim`'s ticks and by its rules.
//!
//! Football: the big ball wholly over a goal line is a goal, and everyone goes back to their
//! places. A burst sends it further. Core Heist: touch the other team's core and it hangs on you
//! by a beam, heavy and trailing; bring it to your own base for a point. A hard hit breaks the
//! beam, and so does stretching it too far. A core let go is put back by its own team's touch.

use box3d_rust::body::{
    body_apply_force_to_center, body_set_angular_velocity, body_set_linear_velocity,
    body_set_transform,
};
use glam::{Quat, Vec2, Vec3};

use crate::arena::TOP;
use crate::course::MARBLE_R;
use crate::knocks::BURSTING;
use crate::physics::{bq, bv};
use crate::pitch::{
    base, end, local, on, team, Contest, Hold, BALL_KG, BALL_R, CORE_KG, CORE_R, HALF, HOME, OUT,
};
use crate::sim::{Event, Pose, Sim, HZ};

/// Ticks from a goal to the next kick-off.
pub const AFTER_GOAL: u32 = HZ * 2;
/// The big ball's drag on the floor, per second.
const BALL_DRAG: f32 = 0.35;
/// The share of the speed a marble met it at that the ball gains, and the more it does by a burst.
const STRIKE: f32 = 0.5;
const BURST_STRIKE: f32 = 0.50;

/// A beam at rest, how hard it pulls for each metre more, how it damps that, and where it breaks.
const REST: f32 = 0.95;
const PULL: f32 = 26.0;
const DAMP: f32 = 4.0;
const BREAKS: f32 = 2.6;
/// How hard a hit breaks one, m/s: less if whoever did it had burst.
const JOLT: f32 = 4.6;
const BURST_JOLT: f32 = 2.8;
/// Ticks a hold cannot be knocked loose for, one cannot be taken after another broke, and a core
/// lies about for before it goes home by itself.
const FIRM: u32 = HZ / 3;
const SLIPPERY: u32 = HZ * 4 / 5;
const LEFT: u32 = HZ * 12;
const CORE_DRAG: f32 = 0.9;

impl Sim {
    /// The big ball, or each team's core.
    pub fn things(&self) -> Vec<Pose> {
        let things = self.pitch.iter().flat_map(|p| &p.things);
        let theirs = things.map(|t| self.pose(t.body));
        theirs.chain(self.climbing()).collect()
    }

    /// How a team's core is.
    pub fn hold(&self, team: usize) -> Hold {
        self.pitch.as_ref().map_or(Hold::Home, |p| p.holds[team])
    }

    /// Whether `who` has the other team's core.
    pub fn carries(&self, who: usize) -> bool {
        matches!(self.hold(1 - team(who)), Hold::Held(by, _) if by == who)
    }

    pub fn goals(&self) -> [u32; 2] {
        self.pitch.as_ref().map_or([0; 2], |p| p.goals)
    }

    /// Whether a goal has just been scored and nothing counts.
    pub fn is_kick_off_near(&self) -> bool {
        self.pitch.as_ref().is_some_and(|p| p.kick_off.is_some())
    }

    pub fn thing_velocity(&self, thing: usize) -> Vec3 {
        let pitch = self.pitch.as_ref();
        pitch.map_or(Vec3::ZERO, |p| p.velocity(&self.world, thing))
    }

    /// Puts the ball or a core somewhere, rolling at `velocity`.
    pub fn place_thing(&mut self, thing: usize, at: Vec3, velocity: Vec3) {
        let Some(pitch) = &self.pitch else { return };
        let body = pitch.things[thing].body;
        let r = if pitch.contest == Contest::Football {
            BALL_R
        } else {
            CORE_R
        };
        body_set_transform(&mut self.world, body, bv(at), bq(Quat::IDENTITY));
        body_set_linear_velocity(&mut self.world, body, bv(velocity));
        let spin = Vec3::Z.cross(velocity) / r;
        body_set_angular_velocity(&mut self.world, body, bv(spin));
    }

    fn push_thing(&mut self, thing: usize, force: Vec2) {
        if let Some(pitch) = &self.pitch {
            let body = pitch.things[thing].body;
            body_apply_force_to_center(&mut self.world, body, bv(force.extend(0.0)), true);
        }
    }

    /// The pitch's part of a tick.
    pub(crate) fn contest(&mut self) {
        match self.pitch.as_ref().map(|p| p.contest) {
            Some(Contest::Football) => self.football(),
            Some(Contest::Heist) => (0..2).for_each(|t| self.heist(t)),
            Some(Contest::Paint) => self.spread(),
            None => {}
        }
    }

    fn live(&self) -> bool {
        self.pitch.as_ref().is_some_and(|p| p.live.is_some())
    }

    /// A point for `team`, by the doing of `by`, unless the others did it to themselves.
    fn score(&mut self, team: usize, by: Option<usize>) {
        if let Some(pitch) = &mut self.pitch {
            pitch.goals[team] += 1;
        }
        let who = by.unwrap_or(team.min(self.players() - 1));
        self.events.push((who, Event::Goal(by.is_some())));
    }

    fn football(&mut self) {
        let tick = self.tick;
        let v = self.thing_velocity(0).truncate();
        self.push_thing(0, -v * BALL_DRAG * BALL_KG);
        // Whoever rolls it along has touched it too, however softly.
        let ball = self.things()[0].at;
        for who in 0..self.players() {
            let near = self.marble(who).at.distance(ball) < MARBLE_R + BALL_R + 0.05;
            if let Some(pitch) = self.pitch.as_mut().filter(|_| near) {
                pitch.last[team(who)] = Some(who);
            }
        }
        let kick_off = self.pitch.as_ref().and_then(|p| p.kick_off);
        if kick_off.is_some_and(|at| tick < at) {
            return;
        }
        let at = self.things()[0].at;
        let far = local(at.truncate());
        let scored = far.x.abs() > HALF.x + BALL_R * 0.6;
        if kick_off.is_some() || at.z < OUT {
            self.place_thing(0, on(Vec2::ZERO) + Vec3::Z * BALL_R, Vec3::ZERO);
            (0..self.players()).for_each(|who| self.put_back(who));
            if let Some(pitch) = &mut self.pitch {
                (pitch.kick_off, pitch.last) = (None, [None; 2]);
            }
        } else if scored && self.live() {
            // It is in one team's net, so the other's goal.
            let team = usize::from(far.x < 0.0);
            let by = self.pitch.as_ref().and_then(|p| p.last[team]);
            self.score(team, by);
            if let Some(pitch) = &mut self.pitch {
                pitch.kick_off = Some(tick + AFTER_GOAL);
            }
        } else if scored {
            self.place_thing(0, on(Vec2::ZERO) + Vec3::Z * BALL_R, Vec3::ZERO);
        }
    }

    /// `who` met the ball at `speed`.
    pub(crate) fn strike(&mut self, who: usize, speed: f32) {
        let way = (self.things()[0].at - self.marble(who).at).truncate();
        let burst = self.is_bursting(who);
        let share = STRIKE + if burst { BURST_STRIKE } else { 0.0 };
        let v = self.thing_velocity(0) + (way.normalize_or_zero() * speed * share).extend(0.0);
        if let Some(pitch) = &mut self.pitch {
            pitch.last[team(who)] = Some(who);
            let body = pitch.things[0].body;
            body_set_linear_velocity(&mut self.world, body, bv(v));
        }
    }

    pub(crate) fn is_bursting(&self, who: usize) -> bool {
        let burst = self.state(who).burst;
        burst.is_some_and(|at| self.tick - at < BURSTING)
    }

    fn set_hold(&mut self, core: usize, hold: Hold) {
        if let Some(pitch) = &mut self.pitch {
            pitch.holds[core] = hold;
        }
    }

    fn core_home(&mut self, core: usize) {
        self.set_hold(core, Hold::Home);
        self.place_thing(core, on(base(core)) + Vec3::Z * CORE_R, Vec3::ZERO);
    }

    /// One tick of team `core`'s core.
    fn heist(&mut self, core: usize) {
        let at = self.things()[core].at;
        let touches = |sim: &Sim, who: usize| {
            let m = sim.marble(who).at;
            let up = m.z > TOP && !sim.state(who).falling();
            up && m.distance(at) < MARBLE_R + CORE_R + 0.07
        };
        let hold = self.hold(core);
        match hold {
            Hold::Held(by, _) => return self.drag(core, by, at),
            Hold::Home => {
                // It stands where it is, whoever leans on it.
                self.place_thing(core, on(base(core)) + Vec3::Z * CORE_R, Vec3::ZERO);
            }
            Hold::Loose(since) => {
                let v = self.thing_velocity(core).truncate();
                self.push_thing(core, -v * CORE_DRAG * CORE_KG);
                let own = (0..self.players()).find(|i| team(*i) == core && touches(self, *i));
                if let Some(who) = own {
                    self.events.push((who, Event::Returned));
                }
                if own.is_some() || at.z < OUT || self.tick - since > LEFT {
                    return self.core_home(core);
                }
                if self.tick - since < SLIPPERY {
                    return;
                }
            }
        }
        // One hand each: someone who has it cannot be anyone else's thief too.
        let thief = (0..self.players()).find(|i| team(*i) != core && touches(self, *i));
        if let Some(who) = thief.filter(|_| self.live()) {
            self.set_hold(core, Hold::Held(who, self.tick));
            self.events.push((who, Event::Grabbed));
        }
    }

    fn drag(&mut self, core: usize, by: usize, at: Vec3) {
        let marble = self.marble(by).at;
        let off = marble - at;
        let far = off.length();
        if self.state(by).falling() || at.z < OUT || far > BREAKS {
            return self.let_go(core, by);
        }
        // Home with it: the core only has to be over the line.
        let own = team(by);
        let near = |p: Vec3, far: f32| local(p.truncate()).distance(base(own)) < far;
        if self.live() && (near(at, HOME) || near(marble, HOME * 0.7)) {
            self.score(own, Some(by));
            return self.core_home(core);
        }
        let v = self.thing_velocity(core);
        let mut pull = -v.truncate() * CORE_DRAG * CORE_KG;
        if far > REST {
            let way = off / far;
            let apart = (self.velocity(by) - v).dot(way);
            let force = ((far - REST) * PULL + apart * DAMP).max(0.0);
            pull += way.truncate() * force;
            self.force(by, -way.truncate() * force);
        }
        self.push_thing(core, pull);
    }

    fn let_go(&mut self, core: usize, by: usize) {
        self.set_hold(core, Hold::Loose(self.tick));
        let at = self.things()[core].at;
        self.events.push((by, Event::Snapped(at)));
    }

    /// Two marbles met at `speed`: enough of that breaks a beam.
    pub(crate) fn jolt(&mut self, pair: [usize; 2], speed: f32) {
        for (who, by) in [(pair[0], pair[1]), (pair[1], pair[0])] {
            let core = 1 - team(who);
            let Hold::Held(holder, since) = self.hold(core) else {
                continue;
            };
            let hard = if self.is_bursting(by) {
                BURST_JOLT
            } else {
                JOLT
            };
            let firm = self.tick - since < FIRM;
            if holder == who && team(by) != team(who) && speed > hard && !firm {
                self.let_go(core, who);
            }
        }
    }

    /// `hash` with what the physics does not know of the game.
    pub(crate) fn hash_pitch(&self, mut hash: u64) -> u64 {
        let Some(pitch) = &self.pitch else {
            return hash;
        };
        let mut add = |n: u32| hash = (hash ^ u64::from(n)).wrapping_mul(0x0100_0000_01B3);
        for hold in pitch.holds {
            let (kind, n) = match hold {
                Hold::Home => (0, 0),
                Hold::Held(who, since) => (1 + who as u32, since),
                Hold::Loose(since) => (99, since),
            };
            add(kind);
            add(n);
        }
        pitch.goals.into_iter().for_each(&mut add);
        add(pitch.kick_off.unwrap_or(0));
        add(pitch.live.map_or(0, |at| at + 1));
        for last in pitch.last {
            add(last.map_or(0, |i| i as u32 + 1));
        }
        hash
    }

    /// The end `who`'s team attacks, -1 or 1.
    pub fn attacks(&self, who: usize) -> f32 {
        -end(team(who))
    }
}
