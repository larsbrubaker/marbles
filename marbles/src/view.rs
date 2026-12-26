//! The one widget: the course filling the window, the overlay on it, and every finger, mouse
//! button and key handed to the session. The window or browser around it calls
//! `State::advance` once a frame and plays the `Sound` it answers with.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use agg_gui::draw_ctx::DrawCtx;
use agg_gui::event::{Event, EventResult, Key, MouseButton};
use agg_gui::geometry::{Point, Rect};
use agg_gui::text::Font;
use agg_gui::widget::Widget;
use agg_gui::{Color, Size};
use gfg_toy::{paint_toys, ToyRenderer, View};
use glam::Vec2;

use crate::hands::{Finger, Steer};
use crate::hud;
use crate::look;
use crate::run::{Action, Session, Sound, Stage};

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
    /// Each seat shown and its place, as shares of the screen from the top left. Two are side by
    /// side, three or four take quarters, more take three or four to a row.
    pub fn places(self, players: usize) -> Vec<(usize, [f32; 4])> {
        let players = match self {
            Screen::Of(who) | Screen::Pad(who) => {
                return vec![(who.min(players - 1), [0.0, 0.0, 1.0, 1.0])]
            }
            Screen::Split => players,
        };
        let across = match players {
            1 => 1,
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

pub struct State {
    pub session: Session,
    size: Vec2,
    /// Whose eyes this screen is.
    pub screen: Screen,
    mouse: Option<Vec2>,
    /// Fingers already looked at, and those of them that came down on a button or a menu: they
    /// steer nothing until they lift.
    seen: Vec<u64>,
    spent: Vec<u64>,
    /// Where the last finger came down, until agg-gui reports the same touch as a mouse press.
    landed: Option<Vec2>,
}

pub type Shared = Rc<RefCell<State>>;

impl State {
    pub fn share() -> Shared {
        Rc::new(RefCell::new(State {
            session: Session::new(),
            size: Vec2::new(1280.0, 720.0),
            screen: Screen::default(),
            mouse: None,
            seen: Vec::new(),
            spent: Vec::new(),
            landed: None,
        }))
    }

    /// Runs on by a frame of `dt` seconds.
    pub fn advance(&mut self, dt: f32) -> Sound {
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
        self.session
            .advance(dt, &fingers, agg_gui::tilt::reading(), self.size)
    }

    /// Runs exactly one tick, with every hand as the session holds it.
    pub fn step(&mut self) -> Sound {
        self.session.step()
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
        let hit = hud::buttons(&self.session, self.size)
            .iter()
            .find(|b| b.holds(f.at))
            .map(|b| b.action);
        if hit.is_some() || self.session.stage != Stage::Play {
            self.spent.push(f.id);
        }
        if let Some(action) = hit {
            self.session.act(action);
        }
    }

    fn key(&mut self, key: &Key) {
        let pick = |s: &mut State, i: usize| s.session.act(Action::Pick(Steer::ALL[i]));
        match key {
            Key::Char('1') => pick(self, 0),
            Key::Char('2') => pick(self, 1),
            Key::Char('3') => pick(self, 2),
            Key::Char('r' | 'R') if self.session.stage != Stage::Choose => {
                self.session.act(Action::Restart)
            }
            Key::Enter if self.session.stage == Stage::Done => self.session.act(Action::Restart),
            Key::Escape => self.session.act(Action::Menu),
            _ => {}
        }
    }
}

fn vec(p: Point) -> Vec2 {
    Vec2::new(p.x as f32, p.y as f32)
}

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
        // Titan One: licence beside it.
        let font = Font::from_slice(include_bytes!("../assets/TitanOne.ttf"))
            .unwrap_or_else(|_| agg_gui::fonts::standard_ui_font());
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
        let session = &state.session;
        let alone = state.screen.places(session.seats.len()).len() == 1;
        let views = state
            .screen
            .places(session.seats.len())
            .into_iter()
            .map(|(who, place)| {
                let size = state.size * Vec2::new(place[2], place[3]);
                let toy = match state.screen {
                    Screen::Pad(_) => {
                        let aspect = size.x / size.y.max(1.0);
                        self.set.pad.toy(session, &self.set.signs, who, aspect)
                    }
                    _ => look::toy(session, &self.set, who, size, alone),
                };
                View { toy, place }
            })
            .collect();
        self.renderer.borrow_mut().set_views(views);
        if !paint_toys(ctx, &self.renderer, w, h) {
            ctx.set_fill_color(Color::rgba(0.61, 0.77, 0.84, 1.0));
            ctx.begin_path();
            ctx.rect(0.0, 0.0, w, h);
            ctx.fill();
        }
        ctx.set_font(Arc::clone(&self.font));
        if alone && !matches!(state.screen, Screen::Pad(_)) && state.session.eye.is_none() {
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
                s.session.hands.key(key, true);
            }
            Event::KeyUp { key, .. } => s.session.hands.key(key, false),
            Event::FocusLost => {
                s.session.hands.drop_keys();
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
