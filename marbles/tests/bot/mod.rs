//! A marble that follows a course's own line, for the tests that roll every course and level.

use glam::Vec2;
use marbles::course::{self, Course, Line, Toy};
use marbles::sim::{Command, Event, Sim, HZ};

/// Steers through `path` in turn, waiting for a platform it has to ride.
pub struct Bot {
    course: &'static Course,
    path: Line,
    pub next: usize,
}

impl Bot {
    /// Each point is x, y and the speed to pass it at.
    pub fn new(course: &'static Course, path: Line) -> Bot {
        Bot {
            course,
            path,
            next: 0,
        }
    }

    pub fn command(&mut self, sim: &Sim, who: usize) -> Command {
        let at = sim.marble(who).at.truncate();
        let (x, y, speed) = self.path[self.next.min(self.path.len() - 1)];
        let mut to = Vec2::new(x, y) - at;
        if to.length() < 0.6 && self.next + 1 < self.path.len() {
            self.next += 1;
        }
        // Steel takes it one way, up and over as may be: it keeps to the middle and to that.
        if let Some(held) = sim.held(who) {
            let want = held.heading * speed.max(4.0) - held.heading.perp() * held.off * 3.0;
            return Command::new((want * 1.2 + (want - sim.pace(who)) * 6.0) / 9.0, false);
        }
        // It rides in the platform's middle, and gets on and off only where that waits.
        let mut speed = speed;
        if let Some(on) = self.ride(sim, at) {
            to = on;
            speed = speed.min(to.length() * 3.0);
        }
        let want = to.normalize_or_zero() * speed;
        let v = sim.velocity(who).truncate();
        // Cancels the drag, then closes on the wanted speed.
        Command::new((want * 1.2 + (want - v) * 6.0) / 9.0, false)
    }

    /// Takes up its line where it passes nearest a checkpoint.
    pub fn again(&mut self, checkpoint: usize) {
        let home = self.course.checkpoints[checkpoint].at.truncate();
        let far = |i: &usize| Vec2::new(self.path[*i].0, self.path[*i].1).distance(home);
        let near = (0..self.path.len()).min_by(|a, b| far(a).total_cmp(&far(b)));
        self.next = near.unwrap_or(0);
    }

    /// Where to go instead, waiting for a platform that lies on the way or riding on it.
    fn ride(&self, sim: &Sim, at: Vec2) -> Option<Vec2> {
        for (toy, now) in self.course.toys.iter().zip(sim.toys()) {
            if let Toy::Seesaw {
                at: hub, way, half, ..
            } = *toy
            {
                // It gets on once the near end is down, and waits in the middle for the far one.
                let off = at - hub.truncate();
                let (on, side) = (off.dot(way), off.perp_dot(way).abs());
                let low = |tick| (toy.pose(tick, None).turn * way.extend(0.0)).z;
                let (now, soon) = (low(sim.state(0).tick), low(sim.state(0).tick + 60));
                let down = course::TIP * 0.45;
                if on.abs() < half.x && side < half.y {
                    if now > -down && on > -0.4 {
                        return Some(hub.truncate());
                    }
                } else if (-half.x - 1.6..0.0).contains(&on)
                    && side < half.y
                    && now.min(soon) < down
                {
                    return Some(hub.truncate() - way * (half.x + 1.2));
                }
                continue;
            }
            let Toy::Shuttle { a, b, half, .. } = *toy else {
                continue;
            };
            let (a, b, now) = (a.truncate(), b.truncate(), now.at.truncate());
            let aboard = (at - now).abs().cmplt(half).all();
            let is_next = |p: Vec2| {
                let (x, y, _) = self.path[self.next.min(self.path.len() - 1)];
                Vec2::new(x, y).distance(p) < 0.1
            };
            if aboard && now.distance(b) > 0.02 {
                return Some(now - at);
            }
            // Only just come, so there is time to get on.
            let soon = toy.pose(sim.state(0).tick + 45, None).at.truncate();
            if is_next(a) && !aboard && now.distance(a).max(soon.distance(a)) > 0.02 {
                return Some(Vec2::ZERO);
            }
        }
        None
    }
}

/// Rolls a course alone, until it finishes or the time is up. Not every test file that shares this
/// one wants it.
#[allow(dead_code)]
pub fn play(course: &'static Course, path: Line, seconds: u32) -> (Sim, Vec<Command>, Vec<Event>) {
    let mut sim = Sim::along(course, 1);
    let mut bot = Bot::new(course, path);
    let (mut commands, mut events) = (Vec::new(), Vec::new());
    for _ in 0..seconds * HZ {
        let c = bot.command(&sim, 0);
        sim.step(&[c]);
        commands.push(c);
        events.extend(sim.take_events().into_iter().map(|(_, e)| e));
        if std::env::var_os("TRACE").is_some() && sim.state(0).tick.is_multiple_of(10) {
            let s = sim.state(0);
            eprintln!(
                "{} {:.2} v {:.2} next {} ground {} falls {}",
                s.tick,
                sim.marble(0).at,
                sim.velocity(0).length(),
                bot.next,
                s.grounded,
                s.falls
            );
        }
        if sim.state(0).falling() {
            bot.again(sim.state(0).checkpoint);
        }
        if sim.state(0).finished.is_some() {
            break;
        }
    }
    (sim, commands, events)
}
