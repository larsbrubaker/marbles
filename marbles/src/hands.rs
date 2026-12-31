//! The player's hands. Three ways to steer, one answer: a push as the screen shows it (x right,
//! y up, no longer than 1) and whether the button is held, so the simulation never knows which
//! way was used and the three can be compared fairly.
//!
//! - **Tilt**: leaning the phone rolls the marble. However the phone is held as a run
//!   begins, or as the marble comes back from a fall, counts as level, until a tap on what shows
//!   its lean says it is as it is held then. Touching anywhere else is the button.
//! - **Stick**: a stick appears under a thumb on the left; the right side is the button.
//! - **Swipe**: the screen is a trackball. Swiping spins the marble along, and it runs on for a
//!   moment after the finger lifts. The button is in the corner.
//!
//! Keys (WASD or arrows, space) and a gamepad always work as well, for a desktop. A held mouse
//! button is one more finger.

use agg_gui::event::Key;
use agg_gui::gamepad::{self, buttons};
use gfg_drive::stick::{FloatingStick, StickPose, StickSettings, Zone};
use gfg_drive::Lean;
use glam::Vec2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Steer {
    Tilt,
    Stick,
    Swipe,
}

impl Steer {
    pub const ALL: [Steer; 3] = [Steer::Tilt, Steer::Stick, Steer::Swipe];

    pub fn name(self) -> &'static str {
        match self {
            Steer::Tilt => "TILT",
            Steer::Stick => "STICK",
            Steer::Swipe => "SWIPE",
        }
    }

    /// How to, in the fewest words.
    pub fn how(self) -> &'static str {
        match self {
            Steer::Tilt => "Lean the phone",
            Steer::Stick => "Drag a thumb on the left",
            Steer::Swipe => "Spin it with a finger",
        }
    }
}

/// A finger on the screen, y up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Finger {
    pub id: u64,
    pub at: Vec2,
}

/// Degrees of lean for a full push, and those that count as level.
const TILT_FULL: f32 = 16.0;
const TILT_LEVEL: f32 = 1.2;
/// A reading this many degrees from the last is the sensor's angles flipping over near upright,
/// not a hand; it is ignored unless it lasts.
const TILT_FLIP: f32 = 60.0;
const TILT_FLIP_FRAMES: u32 = 30;

/// Swiping this many of the screen's shorter side a second is a full push.
const SWIPE_FULL: f32 = 1.4;
/// Seconds the marble's spin takes to fade: under a finger, and once it has lifted.
const SWIPE_HELD: f32 = 0.08;
const SWIPE_FREE: f32 = 0.35;

pub struct Hands {
    pub steer: Steer,
    /// Where the button is and how big, when this phone is only a controller: `pad` draws it, and
    /// the rest of the screen steers.
    pub dome: Option<(Vec2, f32)>,
    /// The marble's dish on such a phone, its middle and how far out the marble reaches.
    pub dish: Option<(Vec2, f32)>,
    /// Whether the player, or a setting of theirs, refused this page the motion sensor.
    pub refused: bool,
    keys: Vec<Key>,
    /// Fingers seen last time, and those of them holding the button.
    seen: Vec<u64>,
    pressing: Vec<u64>,
    stick: FloatingStick,
    /// The swiping finger where it was, and the spin it has given.
    swiping: Option<Finger>,
    spin: Vec2,
    /// The lean that counts as level, the last good reading, and how long readings have
    /// disagreed with it.
    level: Option<Vec2>,
    lean: Option<Vec2>,
    flipped: u32,
}

impl Hands {
    pub fn new(steer: Steer) -> Hands {
        Hands {
            steer,
            dome: None,
            dish: None,
            refused: false,
            keys: Vec::new(),
            seen: Vec::new(),
            pressing: Vec::new(),
            stick: FloatingStick::new(StickSettings {
                zone: Zone {
                    left: 0.0,
                    bottom: 0.0,
                    right: 0.6,
                    top: 0.85,
                },
                radius: 0.15,
                dead_zone: 0.08,
            }),
            swiping: None,
            spin: Vec2::ZERO,
            level: None,
            lean: None,
            flipped: 0,
        }
    }

    /// The hands of a phone that is only a controller, whose whole screen but the button steers.
    pub fn for_pad() -> Hands {
        let all = Zone {
            left: 0.0,
            bottom: 0.0,
            right: 1.0,
            top: 1.0,
        };
        let mut hands = Hands::new(Steer::Tilt);
        let settings = *hands.stick.settings();
        hands.stick = FloatingStick::new(StickSettings {
            zone: all,
            ..settings
        });
        hands
    }

    pub fn use_steer(&mut self, steer: Steer) {
        self.steer = steer;
        // Asked anew, tilt has its answer still to come.
        self.refused = false;
        self.let_go();
        if steer == Steer::Tilt && !agg_gui::tilt::is_enabled() {
            agg_gui::tilt::request_enable();
        }
    }

    /// A new run: nothing is held, and the phone is level as it is held now.
    pub fn let_go(&mut self) {
        self.stick.release();
        self.pressing.clear();
        self.swiping = None;
        self.spin = Vec2::ZERO;
        self.level = None;
    }

    /// The phone is level as it is held now, whatever else it is doing.
    pub fn level(&mut self) {
        self.level = None;
    }

    pub fn key(&mut self, key: &Key, down: bool) {
        self.keys.retain(|k| !same(k, key));
        if down {
            self.keys.push(key.clone());
        }
    }

    pub fn drop_keys(&mut self) {
        self.keys.clear();
    }

    /// Where the stick is, while a thumb holds it.
    pub fn stick(&self) -> Option<StickPose> {
        self.stick.pose()
    }

    /// Whether tilt has been asked for and nothing has come.
    pub fn tilt_silent(&self) -> bool {
        self.steer == Steer::Tilt && self.lean.is_none()
    }

    /// Whether tilt was picked and can't be had: no tap brings it.
    pub fn tilt_refused(&self) -> bool {
        self.steer == Steer::Tilt && self.refused
    }

    /// How the phone leans from what counts as level, while tilt steers.
    pub fn lean(&self) -> Option<Lean> {
        let off = (self.lean? - self.level?).as_dvec2();
        (self.steer == Steer::Tilt).then(|| Lean::of(off.x, off.y))
    }

    /// The button's circle on a view of `size`.
    pub fn button(size: Vec2) -> (Vec2, f32) {
        let r = size.min_element() * 0.13;
        (Vec2::new(size.x - r * 1.6, r * 1.6), r)
    }

    /// The dial that shows how the phone leans, on a view of `size`: its middle and radius, in the
    /// corner a right thumb leaves clear.
    pub fn dial(size: Vec2) -> (Vec2, f32) {
        let r = 32.0 * crate::hud::unit(size);
        (Vec2::splat(r * 1.6), r)
    }

    /// A finger came down at `at`: true if it was on what shows a player who tilts how the phone
    /// leans, or a little outside it, and the phone is level as it is held now.
    pub fn tap(&mut self, at: Vec2, size: Vec2) -> bool {
        let (centre, r) = self.dish.unwrap_or_else(|| Hands::dial(size));
        // Not `lean()`: just after a tap nothing is level until the next reading.
        let tilts = self.steer == Steer::Tilt && self.lean.is_some();
        let on = tilts && at.distance(centre) < r * 1.35;
        if on {
            self.level = None;
        }
        on
    }

    /// The push and the button now, `dt` seconds after the last call. `tilt` is the phone's lean
    /// in degrees, toward the screen's right and bottom edges.
    pub fn read(
        &mut self,
        fingers: &[Finger],
        tilt: Option<(f64, f64)>,
        size: Vec2,
        dt: f32,
    ) -> (Vec2, bool) {
        let (centre, r) = self.dome.unwrap_or_else(|| Hands::button(size));
        for f in fingers.iter().filter(|f| !self.seen.contains(&f.id)) {
            let presses = match self.steer {
                Steer::Tilt => true,
                Steer::Stick if self.dome.is_some() => f.at.distance(centre) < r * 1.5,
                Steer::Stick => f.at.x > size.x * 0.6,
                Steer::Swipe => f.at.distance(centre) < r * 1.3,
            };
            if presses {
                self.pressing.push(f.id);
            }
        }
        self.pressing
            .retain(|id| fingers.iter().any(|f| f.id == *id));
        let free: Vec<Finger> = fingers
            .iter()
            .filter(|f| !self.pressing.contains(&f.id))
            .copied()
            .collect();
        self.seen = fingers.iter().map(|f| f.id).collect();

        let hand = match self.steer {
            Steer::Tilt => self.tilt(tilt),
            Steer::Stick => {
                let touches: Vec<(u64, f64, f64)> = free
                    .iter()
                    .map(|f| (f.id, f64::from(f.at.x), f64::from(f.at.y)))
                    .collect();
                self.stick
                    .update(&touches, f64::from(size.x), f64::from(size.y));
                let i = self.stick.intent();
                Vec2::new(i.x as f32, i.y as f32)
            }
            Steer::Swipe => self.swipe(&free, size, dt),
        };
        let (other, pressed) = self.desk();
        (
            (hand + other).clamp_length_max(1.0),
            pressed || !self.pressing.is_empty(),
        )
    }

    fn tilt(&mut self, reading: Option<(f64, f64)>) -> Vec2 {
        let Some((x, y)) = reading else {
            return Vec2::ZERO;
        };
        // y up the screen.
        let mut now = Vec2::new(x as f32, -y as f32);
        if let Some(last) = self.lean {
            if (now - last).abs().max_element() > TILT_FLIP {
                self.flipped += 1;
                if self.flipped < TILT_FLIP_FRAMES {
                    now = last;
                } else {
                    // It is held another way now.
                    self.level = None;
                }
            }
        }
        if self.lean != Some(now) {
            self.flipped = 0;
        }
        self.lean = Some(now);
        let lean = now - *self.level.get_or_insert(now);
        let past = (lean.length() - TILT_LEVEL).max(0.0) / (TILT_FULL - TILT_LEVEL);
        lean.normalize_or_zero() * past.min(1.0)
    }

    fn swipe(&mut self, free: &[Finger], size: Vec2, dt: f32) -> Vec2 {
        let held = self
            .swiping
            .and_then(|s| free.iter().find(|f| f.id == s.id).map(|f| (s, *f)));
        let dt = dt.max(1e-3);
        if let Some((was, now)) = held {
            let speed = (now.at - was.at) / size.min_element().max(1.0) / dt;
            let k = 1.0 - (-dt / SWIPE_HELD).exp();
            self.spin = self.spin.lerp(speed / SWIPE_FULL, k);
            self.swiping = Some(now);
        } else {
            self.swiping = free.first().copied();
            self.spin *= (-dt / SWIPE_FREE).exp();
        }
        self.spin.clamp_length_max(1.0)
    }

    /// The keys and the gamepad.
    fn desk(&self) -> (Vec2, bool) {
        let (mut v, mut pressed) = (Vec2::ZERO, false);
        for k in &self.keys {
            match k {
                Key::ArrowUp => v.y += 1.0,
                Key::ArrowDown => v.y -= 1.0,
                Key::ArrowLeft => v.x -= 1.0,
                Key::ArrowRight => v.x += 1.0,
                Key::Char(c) => match c.to_ascii_lowercase() {
                    'w' => v.y += 1.0,
                    's' => v.y -= 1.0,
                    'a' => v.x -= 1.0,
                    'd' => v.x += 1.0,
                    ' ' => pressed = true,
                    _ => {}
                },
                _ => {}
            }
        }
        if let Some(pad) = gamepad::state() {
            let stick = Vec2::new(pad.left_x as f32, -pad.left_y as f32);
            if stick.length() > 0.15 {
                v += stick;
            }
            pressed |= pad.pressed(buttons::SOUTH);
        }
        (v.clamp_length_max(1.0), pressed)
    }
}

/// The same key, whatever Shift was doing when it went down and up.
fn same(a: &Key, b: &Key) -> bool {
    match (a, b) {
        (Key::Char(a), Key::Char(b)) => a.eq_ignore_ascii_case(b),
        _ => a == b,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: Vec2 = Vec2::new(800.0, 400.0);
    const DT: f32 = 1.0 / 60.0;

    fn finger(id: u64, x: f32, y: f32) -> Finger {
        Finger {
            id,
            at: Vec2::new(x, y),
        }
    }

    #[test]
    fn tilt_is_measured_from_how_the_phone_was_held() {
        let mut h = Hands::new(Steer::Tilt);
        // Held leaning 40 degrees back.
        assert_eq!(h.read(&[], Some((0.0, 40.0)), SIZE, DT).0, Vec2::ZERO);
        let (push, _) = h.read(&[], Some((20.0, 40.0)), SIZE, DT);
        assert!(push.distance(Vec2::X) < 1e-5, "{push}");
        // Toward the bottom edge is down the screen.
        let (push, _) = h.read(&[], Some((0.0, 60.0)), SIZE, DT);
        assert!(push.distance(-Vec2::Y) < 1e-5, "{push}");
        // A flip of the sensor's angles moves nothing.
        assert_eq!(h.read(&[], Some((0.0, -140.0)), SIZE, DT).0, push);
        // A finger anywhere is the button.
        assert!(
            h.read(&[finger(1, 9.0, 9.0)], Some((0.0, 40.0)), SIZE, DT)
                .1
        );
    }

    #[test]
    fn a_tap_on_the_dial_makes_level_what_it_is_now() {
        let (dial, _) = Hands::dial(SIZE);
        let dish = (Vec2::new(200.0, 160.0), 100.0);
        for (dish, at) in [(None, dial), (Some(dish), dish.0)] {
            let mut h = Hands::new(Steer::Tilt);
            h.dish = dish;
            assert!(!h.tap(at, SIZE), "nothing shows a lean yet");
            let now = Some((12.0, 40.0));
            h.read(&[], Some((0.0, 40.0)), SIZE, DT);
            assert!(!h.tap(Vec2::new(600.0, 300.0), SIZE));
            assert!(h.read(&[], now, SIZE, DT).0.x > 0.5);
            assert!(h.tap(at, SIZE) && h.tap(at, SIZE), "two landing together");
            assert_eq!(h.read(&[], now, SIZE, DT).0, Vec2::ZERO);
        }
        assert!(
            !Hands::new(Steer::Stick).tap(dial, SIZE),
            "a drag has no dial"
        );
    }

    #[test]
    fn only_tilt_can_be_refused_and_it_can_be_asked_for_again() {
        let mut h = Hands::new(Steer::Tilt);
        h.refused = true;
        assert!(h.tilt_refused());
        h.use_steer(Steer::Tilt);
        assert!(!h.tilt_refused(), "its answer is still to come");
        h.use_steer(Steer::Swipe);
        h.refused = true;
        assert!(!h.tilt_refused(), "a swipe needs no sensor");
    }

    #[test]
    fn a_reading_that_stays_flipped_becomes_level() {
        let mut h = Hands::new(Steer::Tilt);
        h.read(&[], Some((0.0, 40.0)), SIZE, DT);
        let mut push = Vec2::ONE;
        for _ in 0..TILT_FLIP_FRAMES + 1 {
            push = h.read(&[], Some((0.0, -140.0)), SIZE, DT).0;
        }
        assert_eq!(push, Vec2::ZERO);
        let (push, _) = h.read(&[], Some((20.0, -140.0)), SIZE, DT);
        assert!(push.x > 0.9);
    }

    #[test]
    fn a_thumb_on_the_left_steers_while_one_on_the_right_presses() {
        let mut h = Hands::new(Steer::Stick);
        h.read(&[finger(1, 100.0, 100.0)], None, SIZE, DT);
        let both = [finger(1, 100.0, 180.0), finger(2, 700.0, 60.0)];
        let (push, button) = h.read(&both, None, SIZE, DT);
        assert!(push.y > 0.9 && push.x.abs() < 1e-3 && button, "{push}");
        let (push, button) = h.read(&[], None, SIZE, DT);
        assert!(push == Vec2::ZERO && !button);
    }

    #[test]
    fn a_swipe_pushes_and_fades() {
        let mut h = Hands::new(Steer::Swipe);
        for i in 0..12 {
            h.read(&[finger(1, 200.0 + 15.0 * i as f32, 200.0)], None, SIZE, DT);
        }
        let (push, button) = h.read(&[], None, SIZE, DT);
        assert!(push.x > 0.7 && !button, "{push}");
        for _ in 0..90 {
            h.read(&[], None, SIZE, DT);
        }
        assert!(h.read(&[], None, SIZE, DT).0.length() < 0.05);
        // The corner is the button, not a swipe.
        let (centre, _) = Hands::button(SIZE);
        assert!(h.read(&[finger(2, centre.x, centre.y)], None, SIZE, DT).1);
    }
}
