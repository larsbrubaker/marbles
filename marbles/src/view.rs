//! The one widget: the course filling the window, the overlay on it, and every finger, mouse
//! button and key handed to the session; or, on a phone that joined someone's game, the
//! controller. The window or browser around it calls `State::advance` once a frame and plays the
//! `Sound` it answers with.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use agg_gui::draw_ctx::DrawCtx;
use agg_gui::event::{Event, EventResult, Key, MouseButton};
use agg_gui::geometry::{Point, Rect};
use agg_gui::text::Font;
use agg_gui::widget::Widget;
use agg_gui::{Color, Size};
use gfg_net::online::Online;
use gfg_toy::{paint_toys, Pace, Quality, ToyRenderer, View};
use glam::Vec2;

use web_time::Instant;

use crate::controller::Controller;
use crate::hands::{Finger, Steer};
use crate::party::Party;
use crate::run::{Action, Session, Sound, Stage};
use crate::{hud, lobby, look, night_look, pad, picker};

/// The mouse's button, among the fingers.
const MOUSE: u64 = u64::MAX;

/// What one screen shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Screen {
    /// The whole screen for one player: a phone's own view.
    Of(usize),
    /// One player's phone as their controller, for a game on a TV.
    Pad(usize),
    /// Every player side by side: the TV.
    #[default]
    Split,
}

impl Screen {
    /// The last place of a split that no player takes, if there is one.
    pub fn spare(self, players: usize) -> Option<[f32; 4]> {
        let places = self.places(players);
        let [x, y, w, h] = places.last()?.1;
        (x + w < 0.99).then_some([x + w, y, w, h])
    }

    /// Each seat shown and its place, as shares of the screen from the top left. Two are side by
    /// side, three or four take quarters, more take three or four to a row.
    pub fn places(self, players: usize) -> Vec<(usize, [f32; 4])> {
        let players = match self {
            Screen::Of(who) | Screen::Pad(who) => {
                return vec![(who.min(players.max(1) - 1), [0.0, 0.0, 1.0, 1.0])]
            }
            Screen::Split => players,
        };
        let across = match players {
            0 | 1 => 1,
            2..=4 => 2,
            5 | 6 => 3,
            _ => 4,
        };
        let down = players.div_ceil(across);
        let (w, h) = (1.0 / across as f32, 1.0 / down as f32);
        (0..players)
            .map(|i| (i, [(i % across) as f32 * w, (i / across) as f32 * h, w, h]))
            .collect()
    }
}

/// Where phones find this game: a site with the relay on it, and the game's page there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Site {
    /// `https://greatfriendsgames.com`.
    pub origin: String,
    /// `/play/marbles/`.
    pub path: String,
}

pub struct State {
    pub session: Session,
    /// Where a party's phones go; the shell knows.
    pub site: Option<Site>,
    party: Option<Party>,
    /// The friends' game they are on their way to, once they have picked how to steer.
    bound: Option<Bound>,
    /// A game with friends on their own screens.
    online: Option<Online<Session>>,
    /// An address the player wants to send someone: the shell knows how.
    pub to_send: Option<String>,
    /// This is a phone that joined someone else's game, and only a controller for it.
    pub controller: Option<Controller>,
    started: Instant,
    size: Vec2,
    /// Whose eyes this screen is.
    pub screen: Screen,
    /// How well it is drawn, and what finds out how many pixels a phone has time for.
    pub quality: Quality,
    pub pace: Option<Pace>,
    mouse: Option<Vec2>,
    /// Fingers already looked at, and those of them that came down on a button or a menu: they
    /// steer nothing until they lift.
    seen: Vec<u64>,
    spent: Vec<u64>,
    /// Where the last finger came down, until agg-gui reports the same touch as a mouse press.
    landed: Option<Vec2>,
}

/// Where someone who wants to play with friends is going.
enum Bound {
    /// Their own room.
    Open,
    /// The room a friend sent them.
    Join(String),
}

pub type Shared = Rc<RefCell<State>>;

impl State {
    pub fn share() -> Shared {
        Rc::new(RefCell::new(State {
            session: Session::new(),
            site: None,
            party: None,
            bound: None,
            online: None,
            to_send: None,
            controller: None,
            started: Instant::now(),
            size: Vec2::new(1280.0, 720.0),
            screen: Screen::default(),
            quality: Quality::FULL,
            pace: None,
            mouse: None,
            seen: Vec::new(),
            spent: Vec::new(),
            landed: None,
        }))
    }

    /// Runs on by a frame of `dt` seconds.
    pub fn advance(&mut self, dt: f32) -> Sound {
        if let Some(pace) = &mut self.pace {
            pace.frame(dt);
            self.quality.share = pace.share();
        }
        let mut fingers: Vec<Finger> = agg_gui::touch_points::active()
            .iter()
            .map(|t| Finger {
                id: t.id,
                at: vec(t.pos),
            })
            .collect();
        // A touch screen's first finger also arrives as a mouse; count it once.
        if !agg_gui::touch_state::touch_seen_this_session() {
            fingers.extend(self.mouse.map(|at| Finger { id: MOUSE, at }));
        }
        for f in &fingers {
            if !self.seen.contains(&f.id) {
                self.landed = Some(f.at);
                self.came_down(*f);
            }
        }
        self.seen = fingers.iter().map(|f| f.id).collect();
        self.spent.retain(|id| fingers.iter().any(|f| f.id == *id));
        fingers.retain(|f| !self.spent.contains(&f.id));
        self.hands().refused = agg_gui::tilt::is_refused();
        let (tilt, now) = (agg_gui::tilt::reading(), self.now());
        if let Some(c) = &mut self.controller {
            return c.advance(dt, now, &fingers, tilt, self.size);
        }
        if let Some(party) = &mut self.party {
            party.listen(&mut self.session, now);
        }
        if let Some(online) = &mut self.online {
            let ticks = self.session.read(dt, &fingers, tilt, self.size);
            let mut sound = online.advance(&mut self.session, ticks, now);
            self.session.look_on(dt.clamp(0.0, 0.1), &mut sound);
            self.session.notice = online.notice();
            return sound;
        }
        let sound = self.session.advance(dt, &fingers, tilt, self.size);
        if let Some(party) = &mut self.party {
            party.tell(&mut self.session, now);
        }
        sound
    }

    fn now(&self) -> f64 {
        self.started.elapsed().as_secs_f64()
    }

    /// The party's room, while there is one.
    pub fn room(&self) -> Option<&str> {
        self.party.as_ref().map(Party::room)
    }

    /// Where friends can be met.
    pub fn meet(&mut self, site: Site) {
        self.site = Some(site);
        self.session.meets = true;
    }

    /// This device is about to go, or to sleep: with friends in a game it hosts, one of them goes
    /// on with it.
    pub fn leave(&mut self) {
        if let Some(online) = &mut self.online {
            online.leave(&mut self.session);
        }
    }

    /// Goes to a friend's game in `room`, once the player has picked how to steer.
    pub fn join(&mut self, room: &str) {
        self.set_out(Bound::Join(room.to_string()));
    }

    fn set_out(&mut self, bound: Bound) {
        self.bound = Some(bound);
        self.session.bound = true;
        self.session.stage_age = 0.0;
    }

    /// They steer this way: in they go.
    fn arrive(&mut self, bound: &Bound, steer: Steer) {
        self.session.bound = false;
        let Some(Site { origin, path }) = &self.site else {
            return;
        };
        self.session.hands.use_steer(steer);
        self.session.picking = None;
        self.online = match bound {
            Bound::Open => Online::open(&mut self.session, origin, path),
            Bound::Join(room) => Online::join(&mut self.session, origin, path, room),
        };
        self.session.notice = self.online.as_ref().and_then(Online::notice);
    }

    /// The game with friends, while there is one.
    pub fn online(&self) -> Option<&Online<Session>> {
        self.online.as_ref()
    }

    /// Lets phones join this screen, from the page at `site`.
    pub fn invite(&mut self, site: Site) {
        self.meet(site);
        self.session.phones = true;
    }

    /// What a button does, whoever pressed it.
    pub fn act(&mut self, action: Action) {
        if let Some(c) = &mut self.controller {
            return c.act(action);
        }
        let now = self.now();
        if let Some(online) = &mut self.online {
            match action {
                Action::Pick(steer) => {
                    self.session.hands.use_steer(steer);
                    online.ask(&mut self.session, Action::Go, now);
                }
                Action::Go | Action::Restart | Action::Next | Action::Night => {
                    online.ask(&mut self.session, action, now);
                }
                Action::Mode(_) => {
                    self.session.picking = None;
                    online.ask(&mut self.session, action, now);
                }
                Action::Invite => self.to_send = Some(online.invitation.page.clone()),
                Action::Games
                | Action::Levels
                | Action::Page(_)
                | Action::Use(_)
                | Action::Steer => {
                    self.session.act(action);
                }
                Action::Menu => {
                    online.leave(&mut self.session);
                    self.online = None;
                    self.session.act(action);
                }
                Action::Together
                | Action::Friends
                | Action::Measure
                | Action::Timing
                | Action::Music => {}
            }
            return;
        }
        match (action, &mut self.party) {
            (Action::Friends, _) => {
                if self.site.is_some() {
                    self.set_out(Bound::Open);
                }
                return;
            }
            (Action::Pick(steer), _) if let Some(bound) = self.bound.take() => {
                return self.arrive(&bound, steer);
            }
            (Action::Together, _) => {
                let site = self.site.as_ref();
                self.party = site.and_then(|s| Party::open(&s.origin, &s.path));
                if self.party.is_none() {
                    return;
                }
            }
            // The phones here now race, whoever they were last time.
            (Action::Go | Action::Restart, Some(party)) => return party.go(&mut self.session),
            (Action::Night, Some(party)) => return party.night(&mut self.session, now),
            (Action::Invite, Some(party)) => {
                self.to_send = Some(party.invitation.page.clone());
                return;
            }
            (Action::Next, Some(party)) => return party.next(&mut self.session),
            (Action::Menu, _) => {
                self.party = None;
                self.bound = None;
            }
            _ => {}
        }
        self.session.act(action);
    }

    /// The way into the room this screen has open, whichever kind it is.
    fn door(&self) -> Option<lobby::Door<'_>> {
        match (&self.party, &self.online) {
            (Some(p), _) => Some(lobby::Door {
                code: &p.code,
                page: &p.page,
                open: p.is_open(),
            }),
            (_, Some(o)) => Some(lobby::Door {
                code: &o.invitation.code,
                page: &o.invitation.page,
                open: o.is_open(),
            }),
            _ => None,
        }
    }

    /// Whether the screen has a button for it now.
    pub fn offers(&self, action: Action) -> bool {
        self.buttons().iter().any(|b| b.action == action)
    }

    fn in_night(&self) -> bool {
        let night = self.session.night.as_ref();
        night.is_some_and(|n| n.is_up() && (n.is_on() || self.online.is_some()))
    }

    fn buttons(&self) -> Vec<hud::Button> {
        match &self.controller {
            Some(c) => c.buttons(self.size),
            // A night's own picture is all that is up, and it goes on by itself or by whoever picks.
            None if self.in_night() => night_look::buttons(&self.session, self.size),
            // Whoever sits at the big screen has the keys: R, Enter and Escape.
            None if self.party.is_some() && !self.session.is_shared() => match self.session.stage {
                Stage::Lobby => hud::buttons(&self.session, self.size),
                _ => Vec::new(),
            },
            None => hud::buttons(&self.session, self.size),
        }
    }

    /// With friends, each on their own screen, this one is its own player's.
    fn screen(&self) -> Screen {
        match self.online {
            Some(_) => Screen::Of(self.session.me),
            None => self.screen,
        }
    }

    /// Whose view is where on this screen.
    pub fn places(&self) -> Vec<(usize, [f32; 4])> {
        let (session, screen) = (&self.session, self.screen());
        let Screen::Split = screen else {
            return screen.places(session.seats.len());
        };
        // One picture is everyone's in an arena. Friends elsewhere have a screen of their own, so
        // this one is for the rest.
        let near = session.near();
        let many = if !session.is_shared() { near.len() } else { 1 };
        let places = screen.places(many).into_iter();
        places
            .map(|(i, place)| (near.get(i).copied().unwrap_or(0), place))
            .collect()
    }

    /// Runs exactly one tick, with every hand as the session holds it, or as a party's phones do.
    pub fn step(&mut self) -> Sound {
        let now = self.now();
        if let Some(online) = &mut self.online {
            let mut sound = online.advance(&mut self.session, 1, now);
            self.session
                .look_on(1.0 / crate::run::HZ as f32, &mut sound);
            self.session.notice = online.notice();
            return sound;
        }
        if let Some(party) = &mut self.party {
            party.listen(&mut self.session, now);
        }
        let sound = self.session.step();
        if let Some(party) = &mut self.party {
            party.tell(&mut self.session, now);
        }
        sound
    }

    /// Whether the player here steers by tilt and the sensor has not spoken yet.
    pub fn wants_tilt(&self) -> bool {
        match &self.controller {
            Some(c) => c.picked && c.hands.tilt_silent(),
            None => self.session.hands.tilt_silent(),
        }
    }

    /// This device's hands, whichever game they play.
    pub fn hands(&mut self) -> &mut crate::hands::Hands {
        match &mut self.controller {
            Some(c) => &mut c.hands,
            None => &mut self.session.hands,
        }
    }

    /// A left press at `at`: the mouse's, or a touch agg-gui passes on as one. A click or a tap
    /// can be over before `advance` next looks at the fingers, so buttons answer here too.
    fn pressed(&mut self, at: Vec2) {
        let looked_at = self.landed.take().is_some_and(|l| l.distance(at) < 2.0);
        self.mouse = Some(at);
        if !looked_at {
            self.seen.push(MOUSE);
            self.came_down(Finger { id: MOUSE, at });
        }
    }

    fn came_down(&mut self, f: Finger) {
        let hit = self
            .buttons()
            .iter()
            .find(|b| b.holds(f.at))
            .map(|b| b.action);
        let steers = match &self.controller {
            Some(c) => c.picked,
            None => {
                let stage = self.session.stage;
                stage == Stage::Play || self.online.is_some() && stage == Stage::Lobby
            }
        };
        // Where the dial is drawn. The other fingers may be braking all the while.
        let shown = self.controller.is_some() || self.session.stage == Stage::Play;
        let size = self.size;
        let levels = hit.is_none() && steers && shown && self.hands().tap(f.at, size);
        if hit.is_some() || !steers || levels {
            self.spent.push(f.id);
        }
        if let Some(action) = hit {
            self.act(action);
        }
    }

    fn key(&mut self, key: &Key) {
        // On the board of games each has its number.
        if let Some(board) = self.session.picking {
            let number = match key {
                Key::Char(c) => c.to_digit(36).map(|n| n as usize),
                _ => None,
            };
            let tiles = picker::buttons(self.size, board);
            let tile = number.and_then(|n| tiles.get(n.checked_sub(1)?));
            match (key, tile) {
                (_, Some(tile)) => self.act(tile.action),
                (Key::Escape | Key::Char('m' | 'M'), _) => self.act(Action::Games),
                _ => {}
            }
            return;
        }
        if self.in_night() {
            let number = match key {
                Key::Char(c) => c.to_digit(10).map(|n| n as usize),
                Key::Enter => Some(1),
                _ => None,
            };
            // The way out comes first; what there is to pick from is numbered.
            let pick = number.and_then(|n| self.buttons().get(n.max(1)).copied());
            match (key, pick) {
                (Key::Escape, _) => self.act(Action::Menu),
                (_, Some(b)) => self.act(b.action),
                _ => {}
            }
            return;
        }
        if self.online.is_some() {
            let host = self.session.net.told;
            match (key, self.session.stage) {
                (Key::Enter, Stage::Done) if self.session.mode.next_level().is_some() => {
                    self.act(Action::Next);
                }
                (Key::Char('r' | 'R'), Stage::Play) if host => self.act(Action::Restart),
                (Key::Enter | Key::Char('r' | 'R'), Stage::Lobby | Stage::Done) => {
                    self.act(Action::Go);
                }
                (Key::Char('m' | 'M'), Stage::Lobby) => self.act(Action::Games),
                (Key::Char('t' | 'T'), Stage::Lobby) => self.act(Action::Steer),
                (Key::Escape, _) => self.act(Action::Menu),
                _ => {}
            }
            return;
        }
        if self.party.is_some() {
            match (key, self.session.stage) {
                (Key::Enter, Stage::Done) if self.session.mode.next_level().is_some() => {
                    self.act(Action::Next);
                }
                (Key::Char('r' | 'R'), _) | (Key::Enter, Stage::Lobby | Stage::Done) => {
                    self.act(Action::Go)
                }
                (Key::Char('m' | 'M'), Stage::Lobby) => self.act(Action::Games),
                (Key::Char('p' | 'P'), Stage::Lobby | Stage::Done) => self.act(Action::Night),
                (Key::Escape, _) => self.act(Action::Menu),
                _ => {}
            }
            return;
        }
        let pick = |s: &mut State, i: usize| s.act(Action::Pick(Steer::ALL[i]));
        match key {
            Key::Char('1') => pick(self, 0),
            Key::Char('2') => pick(self, 1),
            Key::Char('3') => pick(self, 2),
            Key::Char('r' | 'R') if self.session.stage != Stage::Choose => {
                self.act(Action::Restart)
            }
            Key::Char('f' | 'F') if self.offers(Action::Friends) => self.act(Action::Friends),
            Key::Char('t' | 'T') if self.offers(Action::Together) => self.act(Action::Together),
            Key::Enter if self.session.stage == Stage::Done => {
                let next = self.offers(Action::Next);
                self.act(if next { Action::Next } else { Action::Restart });
            }
            Key::Char('m' | 'M') if self.session.stage == Stage::Choose => self.act(Action::Games),
            Key::Escape => self.act(Action::Menu),
            _ => {}
        }
    }
}

fn vec(p: Point) -> Vec2 {
    Vec2::new(p.x as f32, p.y as f32)
}

/// Titan One: licence beside it.
pub(crate) const FONT: &[u8] = include_bytes!("../assets/TitanOne.ttf");

pub struct RollView {
    bounds: Rect,
    children: Vec<Box<dyn Widget>>,
    state: Shared,
    set: look::Set,
    renderer: Rc<RefCell<ToyRenderer>>,
    font: Arc<Font>,
}

impl RollView {
    pub fn new(state: Shared) -> RollView {
        let mut renderer = ToyRenderer::new();
        let font = Font::from_slice(FONT).unwrap_or_else(|_| agg_gui::fonts::standard_ui_font());
        let set = look::build(&mut renderer, &font);
        RollView {
            bounds: Rect::default(),
            children: Vec::new(),
            state,
            set,
            renderer: Rc::new(RefCell::new(renderer)),
            font: Arc::new(font),
        }
    }
}

impl Widget for RollView {
    fn type_name(&self) -> &'static str {
        "RollView"
    }
    fn bounds(&self) -> Rect {
        self.bounds
    }
    fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }
    fn children(&self) -> &[Box<dyn Widget>] {
        &self.children
    }
    fn children_mut(&mut self) -> &mut Vec<Box<dyn Widget>> {
        &mut self.children
    }
    fn layout(&mut self, available: Size) -> Size {
        available
    }
    fn needs_draw(&self) -> bool {
        true
    }
    fn is_focusable(&self) -> bool {
        true
    }

    fn paint(&mut self, ctx: &mut dyn DrawCtx) {
        let (w, h) = (self.bounds.width, self.bounds.height);
        let mut state = self.state.borrow_mut();
        state.size = Vec2::new(w as f32, h as f32);
        let size = state.size;
        state.session.turn(size);
        let session = &state.session;
        {
            let mut renderer = self.renderer.borrow_mut();
            if state.controller.is_some() || matches!(state.screen, Screen::Pad(_)) {
                self.set.hold(&mut renderer);
            }
            if state.controller.is_none() {
                self.set.go_to(session, &mut renderer);
            }
        }
        let (screen, places) = (state.screen(), state.places());
        let alone = places.len() == 1;
        let whole = |toy| {
            vec![View {
                toy,
                place: [0.0, 0.0, 1.0, 1.0],
            }]
        };
        let views = if let Some(c) = &state.controller {
            let aspect = state.size.x / state.size.y.max(1.0);
            let signs = &self.set.signs;
            let mut toys = self
                .set
                .held
                .iter()
                .map(|p| p.toy(&c.shown(), signs, aspect));
            toys.next().map_or(Vec::new(), |mut toy| {
                toy.overlay = Some(c.over(signs, state.size));
                whole(toy)
            })
        } else if let Some(night) = session.night.as_ref().filter(|n| n.is_up()) {
            whole(night_look::toy(session, &self.set, night, state.size))
        } else if session.stage == Stage::Lobby && session.notice.is_none() {
            whole(lobby::toy(session, &self.set, state.size))
        } else {
            let spare = screen.spare(places.len()).map(|place| {
                let size = state.size * Vec2::new(place[2], place[3]);
                let toy = look::overview(session, &self.set, size);
                View { toy, place }
            });
            places
                .into_iter()
                .filter_map(|(who, place)| {
                    let size = state.size * Vec2::new(place[2], place[3]);
                    let toy = match state.screen {
                        Screen::Pad(_) => {
                            let aspect = size.x / size.y.max(1.0);
                            let shown = pad::of(session, who);
                            let pad = self.set.held.as_ref();
                            pad.map(|p| p.toy(&shown, &self.set.signs, aspect))
                        }
                        _ => Some(look::toy(session, &self.set, who, size, alone)),
                    };
                    toy.map(|toy| View { toy, place })
                })
                .chain(spare)
                .collect()
        };
        {
            let mut renderer = self.renderer.borrow_mut();
            renderer.set_quality(state.quality);
            renderer.set_views(views);
        }
        if !paint_toys(ctx, &self.renderer, w, h) {
            ctx.set_fill_color(Color::rgba(0.61, 0.77, 0.84, 1.0));
            ctx.begin_path();
            ctx.rect(0.0, 0.0, w, h);
            ctx.fill();
        }
        ctx.set_font(Arc::clone(&self.font));
        if let Some(c) = &state.controller {
            c.print(ctx, state.size);
        } else if let Some(night) = state.session.night.as_ref().filter(|n| n.is_up()) {
            night_look::print(ctx, &state.session, night, state.size);
        } else if let (Some(door), Stage::Lobby, None) =
            (state.door(), state.session.stage, state.session.notice)
        {
            lobby::print(ctx, &state.session, &door, state.size);
        } else if alone && !matches!(state.screen, Screen::Pad(_)) && state.session.eye.is_none() {
            hud::draw(ctx, &state.session, state.size);
        }
    }

    fn on_event(&mut self, event: &Event) -> EventResult {
        let mut s = self.state.borrow_mut();
        match event {
            Event::MouseDown {
                pos,
                button: MouseButton::Left,
                ..
            } => s.pressed(vec(*pos)),
            Event::MouseMove { pos } => {
                if s.mouse.is_some() {
                    s.mouse = Some(vec(*pos));
                }
            }
            Event::MouseUp {
                button: MouseButton::Left,
                ..
            } => s.mouse = None,
            Event::KeyDown { key, .. } => {
                s.key(key);
                s.hands().key(key, true);
            }
            Event::KeyUp { key, .. } => s.hands().key(key, false),
            Event::FocusLost => {
                s.hands().drop_keys();
                return EventResult::Ignored;
            }
            _ => return EventResult::Ignored,
        }
        EventResult::ConsumedQuiet
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn middle(state: &State, action: Action) -> Vec2 {
        let all = hud::buttons(&state.session, state.size);
        let b = all.iter().find(|b| b.action == action).expect("the button");
        b.at + b.size / 2.0
    }

    #[test]
    fn a_tap_on_the_dial_shorter_than_a_frame_makes_level_and_never_brakes() {
        let state = State::share();
        let mut s = state.borrow_mut();
        s.size = Vec2::new(844.0, 390.0);
        let size = s.size;
        s.act(Action::Pick(Steer::Tilt));
        let lean = |s: &mut State, fingers: &[Finger], x: f64| {
            let hands = &mut s.session.hands;
            hands.read(fingers, Some((x, 40.0)), size, 1.0 / 60.0)
        };
        lean(&mut s, &[], 0.0);
        assert!(lean(&mut s, &[], 12.0).0.x > 0.5);
        let (at, _) = crate::hands::Hands::dial(size);
        s.pressed(at);
        assert!(s.spent.contains(&MOUSE), "it is no brake while it is held");
        assert_eq!(lean(&mut s, &[], 12.0), (Vec2::ZERO, false));
    }

    #[test]
    fn a_click_shorter_than_a_frame_still_counts_once() {
        let state = State::share();
        let mut s = state.borrow_mut();
        let at = middle(&s, Action::Pick(Steer::Stick));
        s.pressed(at);
        s.mouse = None;
        assert_eq!(s.session.stage, Stage::Play);
        s.advance(1.0 / 60.0);
        assert_eq!(s.session.stage, Stage::Play);
        // And one held for many frames does no more than that.
        let at = middle(&s, Action::Menu);
        s.pressed(at);
        assert_eq!(s.session.stage, Stage::Choose);
        for _ in 0..20 {
            s.advance(1.0 / 60.0);
        }
        assert_eq!(s.session.stage, Stage::Choose);
    }
}
