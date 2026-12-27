//! A bot in a team: the nearest of its team goes for the ball or the core and the rest help. Like
//! `bot` it sees only the simulation, plays at less than full tilt, and answers with a command.

use glam::Vec2;

use crate::course::MARBLE_R;
use crate::painting;
use crate::pitch::{base, end, local, team, world, Contest, Hold, BALL_R, HALF, MOUTH};
use crate::sim::{Command, Sim};

/// How hard it pushes: a person at full push is faster.
const PACE: f32 = 0.78;

/// Where someone is and is going, in the pitch's own measure.
fn place(sim: &Sim, who: usize) -> (Vec2, Vec2) {
    let (at, v) = (sim.marble(who).at, sim.velocity(who));
    (local(at.truncate()), local(v.truncate()))
}

pub fn command(sim: &Sim, who: usize, contest: Contest) -> Command {
    if sim.state(who).falling() {
        return Command::default();
    }
    let (at, v) = place(sim, who);
    let want = match contest {
        Contest::Paint => return painting::command(sim, who),
        Contest::Football => football(sim, who, at),
        Contest::Heist => heist(sim, who, at),
    };
    let Want { to, burst } = want;
    let mut way = to - at - v * 0.18;
    // Round the posts, not into them.
    for post in contest.posts() {
        let off = at - post;
        let near = off.length();
        if near < 1.25 && (to - at).dot(-off) > 0.0 && to.distance(post) > 0.6 {
            let side = off.perp() * off.perp().dot(to - at).signum();
            way += (side / near + off / near * 0.5) * 2.0;
        }
    }
    // Off an open edge, first of all.
    if contest == Contest::Heist {
        let soon = at + v * 0.4;
        let room = HALF.y - 0.55;
        if soon.y.abs() > room && soon.x.abs() < HALF.x - 2.0 {
            way = Vec2::new(way.x * 0.3, -soon.y.signum() * 2.0);
        }
    }
    let state = sim.state(who);
    // A shot is taken when it is there; anyone else is hit on each bot's own beat.
    let each = if contest == Contest::Football {
        40
    } else {
        110
    };
    let beat = (state.tick + who as u32 * 41) % each < 14;
    let full = 16 + (who as u32 / 2 % 4) * 5;
    let winding = burst && ((state.wind > 0 && state.wind < full) || (state.wind == 0 && beat));
    let push = (way * 1.4).clamp_length_max(1.0)
        * if state.wind > 0 {
            1.0
        } else {
            // Some spells keener than others, so a shoving match has a winner.
            PACE + 0.22 * whim(sim, who + 8)
        };
    Command::new(world(push), winding)
}

/// A number from -1 to 1 that is this player's own for two seconds or so: which side they favour.
/// Without it two teams of bots mirror each other and nothing ever gives.
fn whim(sim: &Sim, who: usize) -> f32 {
    let spell = (sim.state(0).tick + who as u32 * 53) / 130;
    // Every goal shuffles them, or one end would have the same luck all match.
    let goals: u32 = sim.goals().iter().sum();
    let mut x = (spell * 16 + who as u32 + 1 + goals * 7919).wrapping_mul(0x9E37_79B9);
    for _ in 0..2 {
        x = (x ^ (x >> 15)).wrapping_mul(0x2C1B_3C6D);
    }
    (x >> 16) as f32 / 32767.5 - 1.0
}

struct Want {
    to: Vec2,
    /// It is lined up to hit something worth hitting.
    burst: bool,
}

fn go(to: Vec2) -> Want {
    Want { to, burst: false }
}

/// Its place among its team by how near each is to `to`: 0 for the nearest.
fn rank(sim: &Sim, who: usize, to: Vec2) -> usize {
    let far = |i: usize| (place(sim, i).0.distance(to), i);
    let mates = (0..sim.players()).filter(|i| team(*i) == team(who) && !sim.state(*i).falling());
    mates.filter(|i| far(*i) < far(who)).count()
}

fn football(sim: &Sim, who: usize, at: Vec2) -> Want {
    let Some(ball) = sim.things().first().map(|b| local(b.at.truncate())) else {
        return go(at);
    };
    let ball = ball + local(sim.thing_velocity(0).truncate()) * 0.25;
    let side = end(team(who));
    let goal = Vec2::new(-side * (HALF.x + 0.6), whim(sim, who) * MOUTH);
    if rank(sim, who, ball + Vec2::X * side) > 0 {
        // Between the ball and its own goal.
        let own = Vec2::new(side * (HALF.x - 0.9), 0.0);
        // Roughly: a wall of them would never let anything by.
        let aside = Vec2::Y * whim(sim, who) * 1.5;
        let to = own.lerp(ball, 0.3) + aside;
        // One minds the goal; any more wait up the pitch for it to come loose.
        if rank(sim, who, own) > 0 {
            let up = ball.x - side * (1.0 + 0.4 * (who / 2) as f32);
            let wing = if whim(sim, who) > 0.0 { 2.4 } else { -2.4 };
            return go(Vec2::new(up.clamp(-HALF.x + 1.2, HALF.x - 1.2), wing));
        }
        return Want {
            to,
            burst: at.distance(ball) < 1.8 && (ball.x - at.x) * side < -0.3,
        };
    }
    let mut way = (goal - ball).normalize();
    let foe = |i: usize| team(i) != team(who) && place(sim, i).0.distance(ball) < 1.3;
    if (0..sim.players()).any(foe) {
        // Head to head neither gets anywhere: past them, on one side or the other.
        way = Vec2::new(1.0, whim(sim, who)).normalize().rotate(way);
    }
    let behind = ball - way * (BALL_R + MARBLE_R + 0.15);
    let lined = (ball - at).normalize_or_zero().dot(way);
    if lined > 0.8 {
        return Want {
            to: ball + way,
            burst: (1.1..2.6).contains(&at.distance(ball)),
        };
    }
    // Round it, never through it toward its own goal.
    let off = at - ball;
    if lined < 0.2 && off.length() < 2.2 {
        let turn = off.perp() * off.perp().dot(behind - at).signum();
        return go(ball + (off + turn * 1.1).normalize_or_zero() * 1.6);
    }
    go(behind)
}

fn heist(sim: &Sim, who: usize, at: Vec2) -> Want {
    let own = team(who);
    let things: Vec<Vec2> = (sim.things().iter())
        .map(|t| local(t.at.truncate()))
        .collect();
    let (ours, theirs) = (things[own], things[1 - own]);
    if sim.carries(who) {
        // Home, by whichever side fewer of them are on.
        let near = |i: &usize| team(*i) != own && (place(sim, *i).0 - at).x * end(own) > -0.5;
        let above: f32 = (0..sim.players())
            .filter(near)
            .map(|i| (place(sim, i).0.y - at.y).signum())
            .sum();
        let far = (at.x - base(own).x).abs();
        let aside = if far > 3.0 {
            -above.signum() * 1.2
        } else {
            0.0
        };
        return go(Vec2::new(
            base(own).x,
            (at.y + aside).clamp(-2.4, 2.4) * (far / 6.0),
        ));
    }
    let chase = |to: Vec2, v: Vec2| Want {
        to: to + v * 0.3,
        burst: at.distance(to) < 2.6,
    };
    let after = |i: usize| {
        let (p, v) = place(sim, i);
        chase(p, v)
    };
    match (sim.hold(own), sim.hold(1 - own)) {
        // Theirs to stop: whoever is nearest, and everyone if nobody has anything to bring home.
        (Hold::Held(thief, _), mine) => {
            let (p, _) = place(sim, thief);
            if rank(sim, who, p) == 0 || !matches!(mine, Hold::Home | Hold::Loose(_)) {
                return after(thief);
            }
            go(theirs)
        }
        (Hold::Loose(_), _) if rank(sim, who, ours) == 0 => go(ours),
        // A friend has theirs: see off whoever is nearest to them.
        (_, Hold::Held(friend, _)) => {
            let (p, _) = place(sim, friend);
            let foes = (0..sim.players()).filter(|i| team(*i) != own && !sim.state(*i).falling());
            let far = |i: &usize| place(sim, *i).0.distance(p);
            foes.min_by(|a, b| far(a).total_cmp(&far(b)))
                .map_or(go(p), after)
        }
        // One goes for theirs, the next too; anyone more minds the base.
        _ if rank(sim, who, theirs) < 2 || sim.players() < 6 => {
            // Down one side or the other until it is past the middle.
            let far = (at.x - theirs.x).abs();
            let aside = whim(sim, who) * 2.6 * ((far - 2.0) / 4.0).clamp(0.0, 1.0);
            let near = theirs.x + end(own) * (far - 2.0).max(0.0);
            go(Vec2::new(near, aside))
        }
        _ => {
            let foes = (0..sim.players()).filter(|i| team(*i) != own && !sim.state(*i).falling());
            let far = |i: &usize| place(sim, *i).0.distance(ours);
            match foes.min_by(|a, b| far(a).total_cmp(&far(b))) {
                Some(foe) if far(&foe) < 4.0 => after(foe),
                _ => go(ours + Vec2::new(-end(own) * 1.8, 0.0)),
            }
        }
    }
}
