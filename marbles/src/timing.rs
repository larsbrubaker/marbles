//! How late a TV is. Some hold a picture back a good while before they show it, which makes any
//! game feel heavy, and most of those have a game mode that does not. In a party's lobby a lamp
//! flashes on a steady beat and people tap their phones along with it: how late their taps come
//! is how long the TV, and the phones' way here, take between them.

use gfg_scene::srgb;
use gfg_toy::{ease, upright, Part};
use glam::{Mat4, Vec2, Vec3};

use crate::run::{Session, Stage};
use crate::signs::{Frame, Line, Signs, Stand, CREAM, GOLD, PLUM, RED, TEAL};

/// Seconds from one flash to the next, and how many go by before taps count.
pub const BEAT: f32 = 0.9;
const FIRST: f32 = 3.0;
/// Taps that are enough, those that will do, and flashes until it stops waiting for more.
const ENOUGH: usize = 10;
const FEWEST: usize = 4;
const LAST: f32 = 18.0;
/// A tap this long before a flash still belongs to it: people run ahead of a beat they know.
const EARLY: f32 = 0.25;
/// Seconds late from which it is worth telling them.
const LATE: f32 = 0.14;
/// Seconds the answer stays up.
const STAYS: f32 = 12.0;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Timing {
    pub age: f32,
    /// Which seats' buttons are down.
    down: Vec<bool>,
    /// How late each tap was.
    taps: Vec<f32>,
    answer: Option<Answer>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Answer {
    /// Hardly anybody tapped.
    Unknown,
    /// Seconds.
    Late(f32),
}

impl Timing {
    pub fn answer(&self) -> Option<Answer> {
        self.answer
    }

    /// Goes on by `dt` seconds with these buttons down. False once its answer has been read.
    fn go_on(&mut self, dt: f32, now: Vec<bool>) -> bool {
        self.age += dt;
        if self.answer.is_some() {
            return self.age < STAYS;
        }
        let was = |i: usize| self.down.get(i).copied().unwrap_or(true);
        let pressed = now.iter().enumerate().filter(|(i, d)| **d && !was(*i));
        let pressed = pressed.count();
        self.down = now;
        if self.age > (FIRST - 0.5) * BEAT {
            let late = (self.age + EARLY).rem_euclid(BEAT) - EARLY;
            self.taps.extend(std::iter::repeat_n(late, pressed));
        }
        if self.taps.len() >= ENOUGH || self.age > LAST * BEAT {
            self.taps.sort_by(f32::total_cmp);
            self.answer = Some(match self.taps.len() {
                n if n < FEWEST => Answer::Unknown,
                n => Answer::Late(self.taps[n / 2].max(0.0)),
            });
            self.age = 0.0;
        }
        true
    }

    /// What to say, and why.
    pub fn says(&self) -> (&'static str, String) {
        let ms = |s: f32| (s * 100.0).round() as u32 * 10;
        match self.answer {
            None => (
                "TAP ON THE FLASH",
                "Tap the red button on your phone each time the lamp lights".into(),
            ),
            Some(Answer::Unknown) => ("TOO FEW TAPS", "Try it again, a tap for every flash".into()),
            Some(Answer::Late(s)) if s < LATE => (
                "ALL GOOD",
                format!("Your TV and phones answer in about {} ms", ms(s)),
            ),
            Some(Answer::Late(s)) => (
                "TURN ON GAME MODE",
                format!(
                    "About {} ms late. Look for it in your TV's picture settings",
                    ms(s)
                ),
            ),
        }
    }
}

impl Session {
    /// Begins the test, or stops it.
    pub(crate) fn time_the_tv(&mut self) {
        self.timing = match self.timing {
            None if self.stage == Stage::Lobby => Some(Timing::default()),
            _ => None,
        };
    }

    /// Its part of a frame.
    pub(crate) fn keep_time(&mut self, dt: f32) {
        let down = self.seats.iter().map(|s| s.hand.1).collect();
        if let Some(t) = &mut self.timing {
            if self.stage != Stage::Lobby || !t.go_on(dt, down) {
                self.timing = None;
            }
        }
    }
}

/// The lamp and what it says, about `at` on the screen and no wider than `wide` of its pixels.
pub fn over(t: &Timing, signs: &Signs, parts: &mut Vec<Part>, f: &Frame, at: Vec2, wide: f32) {
    let (text, _) = t.says();
    let face = match t.answer {
        None => CREAM,
        Some(Answer::Late(s)) if s < LATE => TEAL,
        Some(_) => GOLD,
    };
    let line = Line {
        at: f.toward(f.at(at), 0.4),
        size: (wide * f.unit() / signs.wide(text)).min(0.9),
        turn: upright(),
        face: srgb(face),
        back: srgb(PLUM),
    };
    signs.write(parts, text, &line, |_| Stand::STILL);
    if t.answer.is_some() {
        return;
    }
    // It is lit in a frame, not faded in: that would be late by itself.
    let since = t.age.rem_euclid(BEAT);
    let lit = 1.0 - ease::smooth((since - 0.05) / 0.2);
    let r = 0.62 + 0.14 * lit;
    let lamp = |mesh, r: f32| {
        let at = f.toward(f.at(at), 0.4) + Vec3::Z * 1.75;
        Part::new(
            mesh,
            Mat4::from_scale_rotation_translation(Vec3::splat(r), upright(), at),
        )
    };
    parts.push(lamp(signs.ring, 0.95));
    let mut knob = lamp(signs.knob, r);
    knob.tint = srgb(RED).lerp(srgb(GOLD), lit) * (0.35 + 0.65 * lit);
    knob.glow = 1.6 * lit;
    parts.push(knob);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two people tapping `late` seconds after each flash, give or take.
    fn tapped(late: f32) -> Answer {
        let mut t = Timing::default();
        let mut n = 0;
        loop {
            n += 1;
            let at = n as f32 / 60.0;
            let down = |who: f32| {
                let odd = 0.03 * ((at / BEAT).floor() * 2.3 + who).sin();
                (at - late - odd).rem_euclid(BEAT) < 0.12
            };
            assert!(t.go_on(1.0 / 60.0, vec![down(0.0), down(1.0)]));
            if let Some(a) = t.answer() {
                return a;
            }
        }
    }

    #[test]
    fn it_finds_how_late_the_taps_are() {
        for late in [0.0, 0.06, 0.12, 0.2, 0.3, 0.45] {
            let Answer::Late(s) = tapped(late) else {
                panic!("no answer at {late}");
            };
            assert!((s - late).abs() < 0.035, "{s} for {late}");
        }
        // Those who run ahead of the beat are not early: nothing is.
        assert!(matches!(tapped(-0.05), Answer::Late(s) if s < 0.02));
    }

    #[test]
    fn it_gives_up_when_nobody_taps_and_goes_away() {
        let mut t = Timing::default();
        let mut seconds = 0.0;
        while t.go_on(0.1, vec![false; 2]) {
            seconds += 0.1;
            assert!(seconds < 40.0);
        }
        assert_eq!(t.answer(), Some(Answer::Unknown));
    }
}
