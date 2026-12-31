//! This phone as the controller for a game on a big screen: the phone's end. It reads the hands
//! exactly as the game itself does, so steering feels the same here, sends them, and shows how
//! the player's marble is doing. The game's end is `party`; what it looks like is `pad`, and the
//! buttons and small print over that are at the end of this file.

use agg_gui::draw_ctx::DrawCtx;
use gfg_pad::{Pad, State};
use gfg_toy::ease;
use gfg_toy::{upright, Overlay, Part};
use glam::{Quat, Vec2, Vec3};

use crate::hands::{Finger, Hands, Steer};
use crate::hud::{self, unit, Button, GOLD, PAPER};
use crate::pad::Shown;
use crate::picker::Board;
use crate::run::{Action, Sound, Stage, Word, HZ};
use crate::signs::{self, Frame, Line, Signs, Stand};
use crate::wire::{Face, ToGame, ToPad, Tonight};

/// Seconds between hands when nothing moves; the game counts one silent for five of these as open.
const STILL: f64 = 0.2;
/// The least between two hands, so a phone that draws 120 times a second says 60: the relay drops
/// what comes faster than 90. A little under a frame at 60, whose frames are never quite even.
const SOONEST: f64 = 1.0 / 75.0;
/// How fast a full push spins the marble in the dish when it is swiped, radians a second.
const SPIN: f32 = 14.0;

pub struct Controller {
    pad: Pad,
    pub hands: Hands,
    /// Whether the player has picked how to steer.
    pub picked: bool,
    face: Face,
    word: Option<Word>,
    hand: (Vec2, bool),
    /// What a tool holds this phone's hand to, in place of its fingers.
    pub held: Option<(Vec2, bool)>,
    sent: Vec<u8>,
    sent_at: f64,
    /// Seconds since the page opened, the game last spoke, the marble last fell off and the
    /// player was last asked how to steer.
    pub seconds: f32,
    face_age: f32,
    fall_age: f32,
    ask_age: f32,
    /// What is left of the light a knock gave, 1 to 0.
    flash: f32,
    /// The marble in the dish, as swiping has spun it.
    spin: Quat,
    foreign: bool,
    /// The board that is up on this phone, and for how long it has been.
    picking: Option<(Board, f32)>,
    /// How long a party night has waited for this phone to pick.
    offered: f32,
}

impl Controller {
    /// Joins `room` on the site at `site`; None if that is not a room.
    pub fn join(site: &str, room: &str) -> Option<Controller> {
        Some(Controller {
            pad: Pad::join(site, room)?,
            hands: Hands::for_pad(),
            picked: false,
            face: Face::default(),
            word: None,
            hand: (Vec2::ZERO, false),
            held: None,
            sent: Vec::new(),
            sent_at: 0.0,
            seconds: 0.0,
            face_age: 0.0,
            fall_age: 1e6,
            ask_age: 0.0,
            flash: 0.0,
            spin: Quat::IDENTITY,
            foreign: false,
            picking: None,
            offered: 0.0,
        })
    }

    /// The seat the game gave this phone.
    pub fn seat(&self) -> Option<usize> {
        self.pad.seat()
    }

    /// Runs on by a frame; `now` is any clock's seconds. Says what should be heard and felt.
    pub fn advance(
        &mut self,
        dt: f32,
        now: f64,
        fingers: &[Finger],
        tilt: Option<(f64, f64)>,
        size: Vec2,
    ) -> Sound {
        let mut sound = Sound::default();
        self.seconds += dt;
        self.face_age += dt;
        self.fall_age += dt;
        self.ask_age += dt;
        self.flash = (self.flash - 3.5 * dt).max(0.0);
        // The game began without this phone: its board is no use now.
        self.picking = self
            .picking
            .filter(|(board, _)| self.is_between() && !matches!(board, Board::Night(_)))
            .map(|(board, age)| (board, age + dt));
        // The next round of a party night is theirs to pick.
        if let Some(Tonight::Pick(offer)) = self.face.night {
            self.offered += dt;
            self.picking = Some((Board::Night(offer), self.offered));
        } else {
            self.offered = 0.0;
        }
        if let Some(word) = &mut self.word {
            word.age += dt;
            if word.age >= word.life {
                self.word = None;
            }
        }
        for bytes in self.pad.poll(now) {
            self.foreign |= ToPad::is_foreign(&bytes);
            match ToPad::read(&bytes) {
                Some(ToPad::Face(f)) => {
                    if f.falling && !self.face.falling {
                        self.fall_age = 0.0;
                    }
                    if self.face.falling && !f.falling {
                        self.hands.level();
                    }
                    if f.run != self.face.run {
                        // Level is however the phone is held as each run begins.
                        self.hands.let_go();
                    }
                    self.face = f;
                    self.face_age = 0.0;
                }
                Some(ToPad::Word(w)) => self.word = Word::new(w, 1.2),
                Some(ToPad::Hit(h)) => {
                    self.flash = self.flash.max(h.hard());
                    sound.hits.push(h);
                }
                None => {}
            }
        }
        if self.picked && self.hands.tilt_refused() {
            // Waiting for it would wait for ever: they pick again.
            self.act(Action::Menu);
        }
        self.hands.dome = Some(crate::pad::dome(size));
        self.hands.dish = Some(crate::pad::dish(size));
        self.hand = match (self.picked, self.held) {
            // A thumb on the board steers nothing.
            (true, None) if self.picking.is_some() => (Vec2::ZERO, false),
            (true, Some(held)) => held,
            (true, None) => self.hands.read(fingers, tilt, size, dt.min(0.1)),
            (false, _) => (Vec2::ZERO, false),
        };
        let push = self.hand.0 * SPIN * dt.min(0.1);
        self.spin =
            (Quat::from_scaled_axis(Vec3::new(-push.y, push.x, 0.0)) * self.spin).normalize();

        let hand = ToGame::Hand(self.hand.0, self.hand.1, self.face.run).bytes();
        let since = now - self.sent_at;
        let due = since > STILL || (hand != self.sent && since > SOONEST);
        if due && self.pad.say(&hand) {
            self.sent = hand;
            self.sent_at = now;
        }
        sound
    }

    pub fn act(&mut self, action: Action) {
        match action {
            Action::Pick(steer) => {
                self.hands.use_steer(steer);
                self.picked = true;
            }
            Action::Menu => {
                self.picked = false;
                self.ask_age = 0.0;
            }
            Action::Go => {
                self.pad.say(&ToGame::Go.bytes());
            }
            Action::Next => {
                self.pad.say(&ToGame::Next.bytes());
            }
            Action::Night => {
                self.pad.say(&ToGame::Night.bytes());
            }
            Action::Games | Action::Levels | Action::Page(_) => {
                let was = self.picking.map(|(board, _)| board);
                self.picking = Board::after(was, action, self.face.mode, 0).map(|b| (b, 0.0));
            }
            Action::Mode(mode) => {
                self.picking = None;
                self.pad.say(&ToGame::Mode(mode).bytes());
            }
            _ => {}
        }
    }

    /// The buttons on a screen of `size`: how to steer, side by side, the stick a smaller third;
    /// then one to change it and, between races, one to start.
    pub fn buttons(&self, size: Vec2) -> Vec<Button> {
        let u = unit(size);
        if !self.picked {
            let gap = 14.0 * u;
            let wide = ((size.x - 3.0 * gap) / 2.0).min(230.0 * u);
            let big = Vec2::new(wide, (wide * 0.56).min(size.y * 0.32));
            let small = Vec2::new(wide * 0.66, big.y * 0.56);
            let middle = size.x / 2.0;
            // Lower on a phone held sideways, to leave the marble its room.
            let low = size.y * if size.x > size.y { 0.24 } else { 0.34 };
            let button = |x: f32, y: f32, size: Vec2, steer| Button {
                at: Vec2::new(x, y),
                size,
                action: Action::Pick(steer),
            };
            return vec![
                button(middle - gap / 2.0 - wide, low, big, Steer::Tilt),
                button(middle + gap / 2.0, low, big, Steer::Swipe),
                button(
                    middle - small.x / 2.0,
                    low - gap - small.y,
                    small,
                    Steer::Stick,
                ),
            ];
        }
        if let Some((board, _)) = self.picking {
            return crate::picker::buttons(size, board);
        }
        let small = Vec2::new(92.0, 40.0) * u;
        let y = size.y - small.y - 12.0 * u;
        let mut out = vec![Button {
            at: Vec2::new(12.0 * u, y),
            size: small,
            action: Action::Menu,
        }];
        if self.may_start() {
            out.push(Button {
                at: Vec2::new(size.x - small.x - 12.0 * u, y),
                size: small,
                action: Action::Go,
            });
        }
        if self.face.stage == Stage::Done && self.face.mode.next_level().is_some() {
            out.push(Button {
                at: Vec2::new(size.x - small.x - 12.0 * u, y - small.y - 10.0 * u),
                size: small,
                action: Action::Next,
            });
        }
        if self.is_between() && self.face.crowd && size.x > size.y {
            let up =
                f32::from(self.face.stage == Stage::Done && self.face.mode.next_level().is_some());
            out.push(Button {
                at: Vec2::new(
                    size.x - small.x - 12.0 * u,
                    y - (small.y + 10.0 * u) * (1.0 + up),
                ),
                size: small,
                action: Action::Night,
            });
        }
        if self.is_between() {
            let wide = (size.x - 2.0 * small.x - 48.0 * u).min(150.0 * u);
            // On an upright phone a party night has half of it.
            let party = self.face.crowd && size.x < size.y;
            let wide = if party { (wide - 6.0 * u) / 2.0 } else { wide };
            if party {
                out.push(Button {
                    at: Vec2::new((size.x + 6.0 * u) / 2.0, y),
                    size: Vec2::new(wide, small.y),
                    action: Action::Night,
                });
            }
            // Held sideways, the player's plaque has the middle.
            let x = match size.x > size.y {
                true => small.x + 20.0 * u,
                false if party => (size.x - 6.0 * u) / 2.0 - wide,
                false => (size.x - wide) / 2.0,
            };
            let wide = if size.x > size.y { small.x } else { wide };
            out.push(Button {
                at: Vec2::new(x, y),
                size: Vec2::new(wide, small.y),
                action: Action::Games,
            });
        }
        out
    }

    /// Between games, when any phone may start one or change which.
    fn is_between(&self) -> bool {
        self.pad.is_heard() && self.face.stage != Stage::Play && self.face.night.is_none()
    }

    fn may_start(&self) -> bool {
        self.is_between() || (self.pad.is_heard() && self.face.free)
    }

    /// Why this phone is not steering a marble, and what to do about it.
    fn trouble(&self) -> Option<(&'static str, &'static str)> {
        Some(match self.pad.state() {
            State::Elsewhere => ("This player moved", "The game is open in another tab"),
            State::Full => ("Every seat is taken", "Eight can play. Load again to retry"),
            State::Taken => ("That game has gone", "Scan the code on the big screen"),
            State::LetGo => ("You left the game", "Scan the code to come back"),
            State::Opening if self.seconds < 1.0 => return None,
            State::Opening => ("Finding the game...", "Check that you are online"),
            State::Open if self.foreign => ("This game is another version", "Update the game"),
            State::Open if !self.pad.is_heard() => (
                "Waiting for the big screen",
                "Is the game still open there?",
            ),
            State::Open => return None,
        })
    }

    /// What `pad` draws.
    pub fn shown(&self) -> Shown<'_> {
        let seat = self.pad.seat().unwrap_or(0);
        let on = match self.face.running {
            true => (self.face_age.min(1.0) * HZ as f32) as u32,
            false => 0,
        };
        Shown {
            color: seat,
            hand: self.hand,
            word: self.word.as_ref(),
            place: self.face.place,
            team: self.face.team,
            score: self.face.score,
            clock: (self.face.mode.is_race()
                && self.face.stage != Stage::Lobby
                && self.face.playing)
                .then_some(self.face.clock + on),
            wound: self.face.wound,
            falling: self.face.falling,
            trick: self.face.trick,
            fall_age: self.fall_age,
            flash: self.flash,
            seconds: self.seconds,
            spin: (self.hands.steer == Steer::Swipe).then_some(self.spin),
            level: self.hands.lean().map(|l| l.level as f32),
            asking: !self.picked,
        }
    }

    /// The solid buttons.
    pub fn over(&self, signs: &Signs, size: Vec2) -> Overlay {
        let f = Frame { size };
        let mut parts: Vec<Part> = Vec::new();
        let camera = Overlay::facing(f.wide(), size.x / size.y.max(1.0), 0.0);
        if let (true, Some((board, age))) = (self.picked, self.picking) {
            crate::picker::over(
                signs,
                &mut parts,
                size,
                board,
                self.face.mode,
                age,
                size.y > size.x,
            );
            return Overlay { camera, parts };
        }
        for (i, b) in self.buttons(size).iter().enumerate() {
            let (text, tint) = match b.action {
                Action::Pick(steer) => (steer.name(), signs::steer_tint(steer)),
                Action::Go if self.face.stage == Stage::Play && self.face.playing => {
                    ("AGAIN", signs::RED)
                }
                Action::Go if self.face.stage == Stage::Done => ("AGAIN", signs::GOLD),
                Action::Next => ("NEXT", signs::TEAL),
                Action::Night => ("PARTY", signs::RED),
                Action::Games => ("GAMES", signs::CREAM),
                Action::Go => ("START", signs::GOLD),
                _ => (self.hands.steer.name(), signs::steer_tint(self.hands.steer)),
            };
            let asked = matches!(b.action, Action::Pick(_));
            let t = (self.ask_age - 0.1 - i as f32 * 0.08) / 0.45;
            let grow = if asked { ease::pop(t) } else { 1.0 };
            if grow < 0.01 {
                continue;
            }
            // The one to press to begin asks for it.
            let beat = match b.action {
                Action::Go if self.is_between() => 1.0 + 0.045 * (self.seconds * 5.0).sin(),
                _ => 1.0,
            };
            let sway = f32::from(asked) * 0.08 * (self.seconds * 1.3 + i as f32 * 1.1).sin();
            let turn = Quat::from_rotation_y(sway);
            signs.tile(&mut parts, b, &f, tint, turn, grow * beat);
            let high = b.size.y * f.unit();
            let big = (high * if asked && i < 2 { 0.34 } else { 0.40 })
                .min(b.size.x * f.unit() * 0.74 / signs.wide(text));
            let up = if asked && i < 2 {
                high * 0.02
            } else {
                -big * 0.36
            };
            let at = f.toward(f.at(b.at + b.size / 2.0) + Vec3::Z * up, 0.3);
            let line = Line {
                at,
                size: big * grow * beat,
                turn: upright(),
                face: gfg_scene::srgb(tint),
                back: gfg_scene::srgb(signs::PLUM),
            };
            signs.write(&mut parts, text, &line, |_| Stand::STILL);
        }
        Overlay { camera, parts }
    }

    /// The small print.
    pub fn print(&self, ctx: &mut dyn DrawCtx, size: Vec2) {
        let u = unit(size);
        let cx = size.x / 2.0;
        let fit = |most: f32, share: f32| (size.x / share).min(most * u);
        if !self.picked {
            let buttons = self.buttons(size);
            for b in &buttons[..2] {
                if let Action::Pick(steer) = b.action {
                    let y = b.at.y + b.size.y * 0.24;
                    let s = (b.size.x / 14.0).min(13.5 * u);
                    hud::text(ctx, steer.how(), b.at.x + b.size.x / 2.0, y, s, hud::BARK);
                }
            }
            let y = buttons[0].at.y + buttons[0].size.y + 16.0 * u;
            // Trouble takes the heading's place: they can still pick meanwhile.
            let (what, color) = match self.trouble() {
                Some((what, _)) => (what, GOLD),
                None if self.hands.tilt_refused() => {
                    ("Motion is turned off. Pick Swipe or Stick", GOLD)
                }
                None => ("Pick how you steer", PAPER),
            };
            let big = hud::fit(ctx, what, fit(19.0, 18.0), size.x * 0.94);
            hud::banner(ctx, what, cx, y, big, color);
            return;
        }
        if let Some((board, _)) = self.picking {
            return crate::picker::print(ctx, size, board, None);
        }
        // Clear of the dish and the dome: between them, or on an upright phone over the plaque.
        let y = if size.x > size.y {
            size.y * 0.42
        } else {
            size.y - 68.0 * u
        };
        let (what, why, color) = if let Some((what, why)) = self.trouble() {
            (what, why, GOLD)
        } else if self.hands.tilt_silent() {
            (
                "Tap once to turn tilt on",
                "Allow motion if the phone asks",
                GOLD,
            )
        } else if self.face.stage == Stage::Play && !self.face.playing && self.face.free {
            ("The players have gone", "START a new game", PAPER)
        } else if self.face.stage == Stage::Play && !self.face.playing {
            ("You are in the next one", "Watch this one", PAPER)
        } else if self.face.trick.is_some() {
            (
                "You are a gremlin now",
                "Steer it, press for its trick",
                PAPER,
            )
        } else if self.face.night.is_some() && self.face.stage != Stage::Play {
            (
                "Party night",
                "Watch the big screen for what is next",
                PAPER,
            )
        } else if self.face.stage == Stage::Lobby {
            (
                "Roll about while you wait",
                match self.hands.steer {
                    Steer::Tilt => "Tap your marble to recenter the tilt",
                    _ => "START when everyone is in",
                },
                PAPER,
            )
        } else {
            return;
        };
        hud::banner(ctx, what, cx, y, fit(17.0, 20.0), color);
        hud::banner(ctx, why, cx, y - 20.0 * u, fit(12.0, 28.0), PAPER);
    }
}
