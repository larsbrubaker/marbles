//! What a knock does: marbles in an arena throw each other, a peg kicks, the big ball is struck, and
//! whoever touched a marble last is to blame if it falls.

use box3d_rust::shape::shape_get_body;
use box3d_rust::world::world_get_contact_events;
use glam::Vec2;

use crate::course::Peg;
use crate::physics::gv;
use crate::sim::{Event, Sim};
use crate::{pitch, power};

/// In the arena marbles throw each other harder than glass would: this much of the speed they met
/// at is added to each, and this much more to whoever is hit by a burst.
const SHOVE: f32 = 0.55;
const BURST_SHOVE: f32 = 0.6;
/// Ticks a burst counts for, and that a touch counts as the reason for a fall.
pub(crate) const BURSTING: u32 = 30;
pub(crate) const BLAMED: u32 = 180;

impl Sim {
    /// Marbles that met in an arena at `speed`, `way` from the first to the second.
    pub(crate) fn shove(&mut self, pair: [usize; 2], way: Vec2, speed: f32) {
        let tick = self.tick;
        let bursting = pair.map(|who| {
            let burst = self.marbles[who].state.burst;
            burst.is_some_and(|at| tick - at < BURSTING)
        });
        let between = (self.marble(pair[0]).at + self.marble(pair[1]).at) / 2.0;
        self.events.push((pair[0], Event::Met(between, speed)));
        for (i, way) in [(0, -way), (1, way)] {
            let (who, by) = (pair[i], pair[1 - i]);
            let extra = if bursting[1 - i] { BURST_SHOVE } else { 0.0 };
            let mut share = power::shove(self.power(by), self.power(who));
            let teams = self.pitch.is_some() && self.paint.is_none();
            if teams && pitch::team(by) == pitch::team(who) {
                share *= pitch::FRIENDLY;
            }
            self.kick(who, way * speed * (SHOVE + extra) * share);
            self.blame(who, by);
        }
    }

    /// Whether someone would be credited if `who` fell now.
    pub(crate) fn is_blamed(&self, who: usize) -> bool {
        let touched = self.marbles[who].state.touched;
        touched.is_some_and(|(_, at)| self.tick - at < BLAMED)
    }

    /// If `who` falls soon, it was `by`'s doing.
    pub(crate) fn blame(&mut self, who: usize, by: usize) {
        self.marbles[who].state.touched = Some((by, self.tick));
    }

    /// The hardest knock each marble took this tick.
    pub(crate) fn knocks(&mut self) {
        let mut hardest = vec![0.0f32; self.marbles.len()];
        let mut met = Vec::new();
        let mut balls = Vec::new();
        let ball = self.pitch.as_ref().and_then(|p| p.ball_shape());
        let mut kicked: Vec<(usize, Peg)> = Vec::new();
        for h in world_get_contact_events(&self.world).hit_events.iter() {
            let pair = [h.shape_id_a, h.shape_id_b].map(|shape| {
                let body = shape_get_body(&self.world, shape);
                self.marbles.iter().position(|m| m.body == body)
            });
            if let Some(who) = pair.into_iter().flatten().next() {
                let peg = self
                    .bumpers
                    .iter()
                    .find(|(s, _)| [h.shape_id_a, h.shape_id_b].contains(s));
                kicked.extend(peg.map(|(_, peg)| (who, *peg)));
            }
            if let (Some(who), true) = (
                pair.into_iter().flatten().next(),
                ball.is_some_and(|b| [h.shape_id_a, h.shape_id_b].contains(&b)),
            ) {
                balls.push((who, h.approach_speed));
            }
            for who in pair.into_iter().flatten() {
                hardest[who] = hardest[who].max(h.approach_speed);
            }
            if let [Some(a), Some(b)] = pair {
                met.push(([a, b], gv(h.normal).truncate(), h.approach_speed));
            }
        }
        if self.is_arena() {
            for (pair, way, speed) in met {
                self.shove(pair, way, speed);
                self.jolt(pair, speed);
            }
        }
        for (who, speed) in balls {
            self.strike(who, speed);
        }
        for (who, peg) in kicked {
            let way = (self.marble(who).at - peg.at)
                .truncate()
                .normalize_or_zero();
            self.kick(who, way * peg.kick);
            self.events.push((who, Event::Bumped(peg.at)));
        }
        for (who, speed) in hardest.into_iter().enumerate().filter(|(_, s)| *s > 0.0) {
            self.events.push((who, Event::Knock(speed)));
        }
    }
}
