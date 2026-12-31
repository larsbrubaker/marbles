//! Where the buttons are (`buttons`: the view asks it what a tap means, `signs` where to build
//! them), and the small print. y is up.

use agg_gui::draw_ctx::DrawCtx;
use agg_gui::Color;
use gfg_toy::gauge;
use glam::Vec2;

use crate::hands::{Hands, Steer};
use crate::knockout::{FIRST_TO, NAMES};
use crate::mode::Mode;
use crate::night::Night;
use crate::pitch::{team, Contest};
use crate::power::{Power, LASTS};
use crate::run::{time, Action, Session, Stage, HZ};
use crate::teams::COLORS;

pub(crate) const INK: Color = Color::rgba(0.07, 0.09, 0.15, 1.0);
pub(crate) const PAPER: Color = Color::rgba(0.97, 0.98, 1.0, 1.0);
/// Ink on maple.
pub(crate) const BARK: Color = Color::rgba(0.28, 0.13, 0.08, 1.0);
pub(crate) const GOLD: Color = Color::rgba(1.0, 0.79, 0.24, 1.0);

fn faded(c: Color, alpha: f32) -> Color {
    Color::rgba(c.r, c.g, c.b, alpha)
}

/// A button: its lower left corner, its size, and what it does.
#[derive(Clone, Copy, Debug)]
pub struct Button {
    pub at: Vec2,
    pub size: Vec2,
    pub action: Action,
}

impl Button {
    pub fn holds(&self, p: Vec2) -> bool {
        let d = p - self.at;
        d.x >= 0.0 && d.y >= 0.0 && d.x <= self.size.x && d.y <= self.size.y
    }
}

/// The size everything here scales with: 1 on a phone, more on a big window.
pub(crate) fn unit(size: Vec2) -> f32 {
    (size.min_element() / 390.0).clamp(0.8, 1.6)
}

/// How far up the ways to steer without the sensor stand: clear of the marble under them.
const REFUSED: f32 = 0.57;

/// The three ways to steer: side by side on a wide screen, stacked on a tall one. `top` is the
/// height they start from.
fn cards(size: Vec2, top: f32) -> [Button; 3] {
    let u = unit(size);
    let gap = 12.0 * u;
    let wide = size.x > size.y;
    let card = if wide {
        Vec2::new(((size.x - 5.0 * gap) / 3.0).min(210.0 * u), 104.0 * u)
    } else {
        Vec2::new((size.x - 4.0 * gap).min(320.0 * u), 78.0 * u)
    };
    std::array::from_fn(|i| {
        let n = i as f32;
        let at = if wide {
            let left = (size.x - 3.0 * card.x - 2.0 * gap) / 2.0;
            Vec2::new(left + n * (card.x + gap), top - card.y)
        } else {
            let left = (size.x - card.x) / 2.0;
            Vec2::new(left, top - card.y - n * (card.y + gap))
        };
        Button {
            at,
            size: card,
            action: Action::Pick(Steer::ALL[i]),
        }
    })
}

/// Where the cards start on each screen, as a share of the height.
pub(crate) fn cards_top(size: Vec2, stage: Stage) -> f32 {
    let wide = size.x > size.y;
    size.y
        * match (stage, wide) {
            (Stage::Done, true) => 0.42,
            (Stage::Done, false) => 0.50,
            (_, true) => 0.62,
            (_, false) => 0.76,
        }
}

/// The way out of whatever is on.
pub(crate) fn menu(size: Vec2) -> Button {
    let u = unit(size);
    let small = Vec2::new(78.0, 34.0) * u;
    Button {
        at: Vec2::new(10.0 * u, size.y - small.y - 10.0 * u),
        size: small,
        action: Action::Menu,
    }
}

pub fn buttons(session: &Session, size: Vec2) -> Vec<Button> {
    if let Some(board) = session.picking {
        return crate::picker::buttons(size, board);
    }
    let u = unit(size);
    let small = Vec2::new(78.0 * u, 34.0 * u);
    let corner = |x: f32, action| Button {
        at: Vec2::new(x, size.y - small.y - 10.0 * u),
        size: small,
        action,
    };
    // Phones play, or there is nothing to play yet, or a party night goes on by itself: this screen
    // only has the way out.
    let night = session.night.as_ref().is_some_and(Night::is_on) && session.stage == Stage::Done;
    if session.notice.is_some() || night || session.party && session.stage != Stage::Lobby {
        return vec![corner(10.0 * u, Action::Menu)];
    }
    match session.stage {
        Stage::Choose => {
            let mut out = cards(size, cards_top(size, Stage::Choose)).to_vec();
            if session.bound {
                out.push(corner(10.0 * u, Action::Menu));
                return out;
            }
            let low = out[2].at.y;
            // The other games and the phones: side by side, or one under the other on a tall screen.
            let big = Vec2::new(250.0 * u, 54.0 * u);
            let (gap, y) = (14.0 * u, low - big.y - 16.0 * u);
            let mut under = vec![Action::Games];
            under.extend(session.meets.then_some(Action::Friends));
            under.extend(session.phones.then_some(Action::Together));
            let many = under.len() as f32;
            let big = Vec2::new(big.x.min((size.x - gap * (many + 1.0)) / many), big.y);
            let big = if size.x > size.y {
                big
            } else {
                Vec2::new(250.0 * u, big.y)
            };
            for (i, action) in under.into_iter().enumerate() {
                let i = i as f32;
                let at = if size.x > size.y {
                    let left = (size.x - many * big.x - (many - 1.0) * gap) / 2.0;
                    Vec2::new(left + i * (big.x + gap), y)
                } else {
                    Vec2::new((size.x - big.x) / 2.0, y - i * (big.y + 27.0 * u))
                };
                out.push(Button {
                    at,
                    size: big,
                    action,
                });
            }
            // At the foot, side by side.
            let small = Vec2::new(165.0 * u, 30.0 * u);
            let mut foot = vec![Action::Measure];
            foot.extend(session.music.map(|_| Action::Music));
            let left = size.x / 2.0 - small.x * foot.len() as f32 / 2.0;
            for (i, action) in foot.into_iter().enumerate() {
                out.push(Button {
                    at: Vec2::new(left + small.x * i as f32, 6.0 * u),
                    size: small,
                    action,
                });
            }
            out
        }
        Stage::Lobby => crate::lobby::buttons(session, size),
        Stage::Play => {
            let mut out = vec![corner(10.0 * u, Action::Menu)];
            // A game with friends is the host's to start over.
            if (session.net.online.is_none() || session.net.told) && session.night.is_none() {
                out.push(corner(size.x - small.x - 10.0 * u, Action::Restart));
            }
            if session.hands.tilt_refused() && !session.net.watching {
                // The ways that need no sensor, right here: the run goes on.
                let (big, gap) = (Vec2::new(130.0, 48.0) * u, 14.0 * u);
                for (steer, x) in [
                    (Steer::Swipe, -big.x - gap / 2.0),
                    (Steer::Stick, gap / 2.0),
                ] {
                    out.push(Button {
                        at: Vec2::new(size.x / 2.0 + x, size.y * REFUSED),
                        size: big,
                        action: Action::Use(steer),
                    });
                }
            }
            out
        }
        Stage::Done => {
            let mut out = cards(size, cards_top(size, Stage::Done)).to_vec();
            out.push(corner(10.0 * u, Action::Menu));
            if session.mode.next_level().is_some() {
                // Under the cards, or on a wide screen, where they reach the foot, in the corner.
                let (big, at) = if size.x > size.y {
                    let big = Vec2::new(170.0, 44.0) * u;
                    (big, size - big - 10.0 * u)
                } else {
                    let big = Vec2::new(250.0, 54.0) * u;
                    let y = out[2].at.y - big.y - 14.0 * u;
                    (big, Vec2::new((size.x - big.x) / 2.0, y))
                };
                out.push(Button {
                    at,
                    size: big,
                    action: Action::Next,
                });
            }
            out
        }
    }
}

pub(crate) fn text(ctx: &mut dyn DrawCtx, s: &str, cx: f32, y: f32, size: f32, color: Color) {
    ctx.set_font_size(f64::from(size));
    let w = ctx.measure_text(s).map_or(0.0, |m| m.width);
    ctx.set_fill_color(color);
    ctx.fill_text(s, f64::from(cx) - w / 2.0, f64::from(y));
}

/// How big `s` is written to be `size` or fit `wide`, whichever is smaller.
pub(crate) fn fit(ctx: &mut dyn DrawCtx, s: &str, size: f32, wide: f32) -> f32 {
    ctx.set_font_size(f64::from(size));
    let w = ctx.measure_text(s).map_or(0.0, |m| m.width as f32);
    size * (wide / w.max(1.0)).min(1.0)
}

/// Text that reads over anything.
pub(crate) fn banner(ctx: &mut dyn DrawCtx, s: &str, cx: f32, y: f32, size: f32, color: Color) {
    let off = (size / 15.0).max(1.5);
    text(ctx, s, cx + off * 0.6, y - off, size, faded(INK, color.a));
    text(ctx, s, cx, y, size, color);
}

/// How shown something is that waits `from` seconds and then fades in.
fn shown(age: f32, from: f32) -> f32 {
    ((age - from) / 0.25).clamp(0.0, 1.0)
}

/// What goes on the cards under their names.
fn card_print(ctx: &mut dyn DrawCtx, session: &Session, size: Vec2) {
    let u = unit(size);
    for (i, b) in buttons(session, size).iter().enumerate() {
        let Action::Pick(steer) = b.action else {
            continue;
        };
        let alpha = shown(session.stage_age, 0.7 + i as f32 * 0.09);
        let (cx, middle) = (b.at.x + b.size.x / 2.0, b.at.y + b.size.y / 2.0);
        let t = session.tally(steer);
        if !session.mode.is_race() {
            let big = fit(ctx, steer.how(), 12.5 * u, b.size.x * 0.88);
            text(
                ctx,
                steer.how(),
                cx,
                middle - 17.0 * u,
                big,
                faded(BARK, alpha),
            );
            continue;
        }
        let line = match (t.runs, t.best) {
            (0, _) => steer.how().to_string(),
            (n, None) => format!("{n} run{}, no finish yet", if n == 1 { "" } else { "s" }),
            (n, Some(best)) => format!(
                "{n} run{}, best {}",
                if n == 1 { "" } else { "s" },
                time(best)
            ),
        };
        let big = fit(ctx, &line, 12.5 * u, b.size.x * 0.88);
        text(ctx, &line, cx, middle - 17.0 * u, big, faded(BARK, alpha));
    }
}

/// The small print over a player's own screen. The solid things, words and buttons, are `signs`'.
pub fn draw(ctx: &mut dyn DrawCtx, session: &Session, size: Vec2) {
    if let Some(board) = session.picking {
        return crate::picker::print(ctx, size, board, Some(&session.record));
    }
    let u = unit(size);
    let cx = size.x / 2.0;
    if let Some((_, why)) = session.notice {
        let big = fit(ctx, why, 17.0 * u, size.x * 0.92);
        return banner(ctx, why, cx, size.y * 0.42, big, PAPER);
    }
    match session.stage {
        Stage::Choose => {
            card_print(ctx, session, size);
            let top = cards_top(size, Stage::Choose);
            let alpha = shown(session.stage_age, 0.9);
            let how = match session.bound {
                true => "Pick how you steer, and in you go".to_string(),
                false => format!("{}. Pick how you steer", session.mode.rule()),
            };
            let big = fit(ctx, &how, 16.0 * u, size.x * 0.94);
            banner(ctx, &how, cx, top + 16.0 * u, big, faded(PAPER, alpha));
            for b in buttons(session, size) {
                let how = match b.action {
                    Action::Together => "Steer with your phone, alone or together",
                    Action::Friends => "Each on their own screen, anywhere",
                    Action::Games => "Long levels, races, brawls and teams",
                    _ => "",
                };
                let (x, y) = (b.at.x + b.size.x / 2.0, b.at.y - 15.0 * u);
                let big = fit(ctx, how, 11.5 * u, b.size.x);
                banner(ctx, how, x, y, big, faded(PAPER, alpha));
                let small = match (b.action, session.music) {
                    (Action::Measure, _) => "Time this device",
                    (Action::Music, Some(true)) => "Music: on",
                    (Action::Music, _) => "Music: off",
                    _ => continue,
                };
                let y = b.at.y + 11.0 * u;
                text(ctx, small, x, y, 12.0 * u, faded(PAPER, 0.85));
            }
            if let Some(c) = &session.cost {
                let line = format!(
                    "{:.0} frames a second; step {:.2} ms, save {:.2}, restore {:.2}, {}-tick rewind {:.1} ms",
                    1.0 / session.frame.max(0.001),
                    c.step,
                    c.save,
                    c.restore,
                    crate::bench::REWIND,
                    c.rewind
                );
                let fit = (size.x / 40.0).min(13.0 * u);
                banner(ctx, &line, cx, 56.0 * u, fit, GOLD);
            }
        }
        Stage::Lobby => {}
        Stage::Play => play(ctx, session, size),
        Stage::Done => {
            card_print(ctx, session, size);
            let top = cards_top(size, Stage::Done);
            let falls = match session.sim.state(session.me).falls {
                _ if session.mode.is_together() => match session.team_falls() {
                    0 => "nobody fell".to_string(),
                    1 => "1 fall".to_string(),
                    n => format!("{n} falls"),
                },
                _ if !session.mode.is_race() || session.is_pack() => String::new(),
                0 => "no falls".to_string(),
                1 => "1 fall".to_string(),
                n => format!("{n} falls"),
            };
            let own = (session.party || session.mode.is_together()) && session.is_solo();
            let best = session.own_tally().best.filter(|_| own);
            let line = match best {
                Some(best) => format!("{falls}, best {}", time(best)),
                None => falls,
            };
            let alpha = shown(session.stage_age, 1.0);
            if session.party && session.night.is_none() {
                let how = "Press AGAIN on your phone";
                banner(ctx, how, cx, top - 24.0 * u, 17.0 * u, faded(GOLD, alpha));
            }
            banner(
                ctx,
                &line,
                cx,
                top + 12.0 * u,
                15.0 * u,
                faded(PAPER, alpha),
            );
        }
    }
}

/// Dims the course behind the menus. Drawn under the solid things' own shine, it keeps them the
/// brightest thing there.
pub fn dim(session: &Session) -> f32 {
    match session.stage {
        _ if session.notice.is_some() => 0.45,
        _ if session.picking.is_some() => 0.5 * shown(session.stage_age, 0.0),
        Stage::Play | Stage::Lobby => 0.0,
        _ => 0.35 * shown(session.stage_age, 0.0),
    }
}

/// How the phone leans and where level is. A tap on it is `Hands`' to answer.
fn dial(ctx: &mut dyn DrawCtx, session: &Session, size: Vec2) {
    let lean = session.hands.lean().filter(|_| !session.net.watching);
    if let Some(l) = lean {
        let (at, r) = Hands::dial(size);
        gauge::dial(
            ctx,
            at.as_dvec2().into(),
            r.into(),
            (l.x, l.y),
            l.level,
            PAPER,
        );
    }
}

fn play(ctx: &mut dyn DrawCtx, session: &Session, size: Vec2) {
    let u = unit(size);
    dial(ctx, session, size);
    let cx = size.x / 2.0;
    if session.net.watching {
        let y = size.y * 0.10;
        banner(ctx, "You play from the next game on", cx, y, 17.0 * u, GOLD);
        let who = NAMES[session.seats[session.me].color % 8];
        let what = match session.mode.is_race() {
            true => format!("This one is under way. You are looking at {who}"),
            false => "This one is under way".to_string(),
        };
        return banner(ctx, &what, cx, y - 20.0 * u, 12.0 * u, PAPER);
    }
    if session.hands.tilt_refused() && !session.party {
        let y = size.y * REFUSED + 82.0 * u;
        banner(ctx, "Motion is turned off", cx, y, 19.0 * u, GOLD);
        return banner(
            ctx,
            "Pick another way to steer",
            cx,
            y - 20.0 * u,
            13.0 * u,
            PAPER,
        );
    }
    if let Some(contest) = session.mode.contest() {
        // Whose side they are on, and what to do, while they find their marble.
        if session.is_own() && session.sim.state(0).clock() < 240 {
            let side = NAMES[COLORS[team(session.me)]];
            let how = match contest {
                Contest::Heist => "Touch their gold core, drag it to your ring. First to 3",
                _ => "Knock the big ball into the other net. Burst to shoot",
            };
            let y = size.y * if size.x > size.y { 0.13 } else { 0.80 };
            banner(ctx, &format!("You are {side}"), cx, y, 19.0 * u, GOLD);
            let fit = (size.x / 32.0).min(12.0 * u);
            banner(ctx, how, cx, y - 20.0 * u, fit, PAPER);
        }
    } else if matches!(session.mode, Mode::Big(_)) {
        if session.sim.state(0).clock() < 300 {
            let y = size.y * if size.x > size.y { 0.13 } else { 0.80 };
            banner(ctx, "Push the big one to the top", cx, y, 19.0 * u, GOLD);
            let how = match session.is_solo() {
                true => "It rolls back on a slope. Shut bridge? Take the plank to the button",
                false => "It rolls back: some hold it, some guard, one runs ahead to the button",
            };
            let big = fit(ctx, how, 12.0 * u, size.x * 0.94);
            banner(ctx, how, cx, y - 20.0 * u, big, PAPER);
        }
    } else if matches!(session.mode, Mode::Tether(_)) {
        if session.sim.state(0).clock() < 260 {
            let y = size.y * if size.x > size.y { 0.13 } else { 0.80 };
            banner(ctx, "You are on one cord", cx, y, 19.0 * u, GOLD);
            let how = match session.is_solo() {
                true => "You steer both. If one goes over, the other can hold it",
                false => "If one goes over, brake and hold them. All cross, or all go back",
            };
            let big = fit(ctx, how, 12.0 * u, size.x * 0.94);
            banner(ctx, how, cx, y - 20.0 * u, big, PAPER);
        }
    } else if session.mode == Mode::Paint {
        if session.is_own() && session.sim.state(0).clock() < 240 {
            let y = size.y * if size.x > size.y { 0.13 } else { 0.80 };
            let who = format!("You are {}", NAMES[session.seats[session.me].color % 8]);
            banner(ctx, &who, cx, y, 19.0 * u, GOLD);
            let how = "Your paint is fast, theirs is sticky. Burst to splash";
            banner(
                ctx,
                how,
                cx,
                y - 20.0 * u,
                (size.x / 32.0).min(12.0 * u),
                PAPER,
            );
        }
    } else if session.mode.is_arena() {
        if !session.party && session.gremlin(session.me).is_some() {
            let y = size.y * if size.x > size.y { 0.10 } else { 0.80 };
            let how = "Steer your gremlin, press for its trick";
            banner(ctx, how, cx, y, (size.x / 26.0).min(15.0 * u), PAPER);
        }
        if let Some(power) = new_power(session) {
            let y = size.y * if size.x > size.y { 0.10 } else { 0.80 };
            let fit = (size.x / 26.0).min(15.0 * u);
            banner(ctx, power.how(), cx, y, fit, GOLD);
        }
        // Which marble is theirs, while they find it.
        if session.is_own()
            && session.sim.state(0).clock() < 90
            && session.bout.scores[session.me] == 0
        {
            let who = format!("You are {}", NAMES[session.seats[session.me].color % 8]);
            let how = match session.mode {
                Mode::Fuse => format!("Lit? Touch someone before it goes off. First to {FIRST_TO}"),
                _ => format!("Knock them off: 1 point. Last one rolling: 2. First to {FIRST_TO}"),
            };
            // Under the arena, or on a tall screen over it, clear of the button.
            let y = size.y * if size.x > size.y { 0.13 } else { 0.80 };
            banner(ctx, &who, cx, y, 19.0 * u, GOLD);
            banner(
                ctx,
                &how,
                cx,
                y - 20.0 * u,
                (size.x / 32.0).min(12.0 * u),
                PAPER,
            );
        }
    } else if session.party {
        if session.sim.state(0).started.is_none() && session.seats.len() == 1 {
            banner(
                ctx,
                "Roll when you are ready",
                cx,
                size.y * 0.2,
                19.0 * u,
                PAPER,
            );
        }
    } else if session.hands.tilt_silent() {
        let y = size.y * 0.30;
        banner(ctx, "Tap once to turn tilt on", cx, y, 17.0 * u, GOLD);
        let why = "Allow motion if the phone asks. Needs a phone and an https page.";
        let fit = (size.x / 32.0).min(12.0 * u);
        banner(ctx, why, cx, y - 20.0 * u, fit, PAPER);
    } else if session.sim.state(session.me).started.is_none()
        && session.seats[session.me].word.is_none()
    {
        let y = size.y * 0.27;
        banner(ctx, session.hands.steer.how(), cx, y, 19.0 * u, PAPER);
        let button = match session.hands.steer {
            Steer::Tilt => "Hold anywhere to brake, let go to burst",
            _ => "Hold the button to brake, let go to burst",
        };
        banner(ctx, button, cx, y - 22.0 * u, 13.0 * u, PAPER);
        if session.hands.steer == Steer::Tilt {
            let how = "Tap the dial to recenter";
            banner(ctx, how, cx, y - 42.0 * u, 13.0 * u, PAPER);
        }
    }
}

/// What the only person here has just become, while they read what it is for.
fn new_power(session: &Session) -> Option<Power> {
    let reading = session.sim.power_left(session.me) + 3 * HZ > LASTS;
    (session.sim.power(session.me)).filter(|_| !session.party && reading)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_stage_of_a_level_has_its_buttons_on_the_screen_and_apart() {
        let mut session = Session::new();
        session.music = Some(true);
        session.act(Action::Mode(Mode::Level(0)));
        for (stage, refused) in [
            (Stage::Choose, false),
            (Stage::Play, false),
            (Stage::Play, true),
            (Stage::Done, false),
        ] {
            session.stage = stage;
            session.hands.use_steer(Steer::Tilt);
            session.hands.refused = refused;
            let uses = buttons(&session, Vec2::new(780.0, 390.0));
            let uses = uses.iter().filter(|b| matches!(b.action, Action::Use(_)));
            assert_eq!(uses.count(), if refused { 2 } else { 0 });
            for size in [(390.0, 780.0), (780.0, 390.0), (1280.0, 720.0)].map(Vec2::from) {
                let all = buttons(&session, size);
                for (i, a) in all.iter().enumerate() {
                    let on = a.at.cmpge(Vec2::ZERO) & (a.at + a.size).cmple(size);
                    assert!(on.all(), "{stage:?} at {size}: {a:?} is off it");
                    for b in &all[..i] {
                        let apart = (a.at + a.size).cmple(b.at) | (b.at + b.size).cmple(a.at);
                        assert!(apart.any(), "{stage:?} at {size}: {a:?} on {b:?}");
                    }
                }
            }
        }
    }
}
