//! The game the tools play: the real widget tree with no window, and what each player's hands were
//! last told to do. In a party every player is a phone: the same widget tree again, joined
//! through a real relay, so time runs at its own pace there. A tool's failure is a sentence the
//! client can act on.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use agg_gui::event::{Key, Modifiers, MouseButton};
use agg_gui::{App, Color, Size};
use agg_gui_wgpu::headless::{HeadlessFrame, HeadlessGpu};
use gfg_mcp::ToolResult;
use gfg_scene::Camera;
use glam::{Vec2, Vec3};
use marbles::controller::Controller;
use marbles::hands::Steer;
use marbles::mode::Mode;
use marbles::power::Power;
use marbles::run::{Action, Session, Stage};
use marbles::sim::{Saved, HZ};
use marbles::view::{RollView, Screen, Shared, Site, State};
use serde_json::{json, Value};

type Said<T> = Result<T, String>;

/// Where a hand is steering for, and how fast to arrive.
type Aim = Option<(Vec2, f32)>;

pub struct Game {
    state: Shared,
    app: App,
    frame: Option<HeadlessFrame>,
    aims: Vec<Aim>,
    /// What each hand is held to.
    held: Vec<(Vec2, bool)>,
    /// The phones of a party, by player, and the friends who play along on their own screens.
    phones: Vec<End>,
    kept: HashMap<String, Saved>,
    /// Where the room now open is, and its code.
    room: Option<(Site, String)>,
}

/// A widget tree and what it shows.
struct End {
    state: Shared,
    app: App,
    player: usize,
}

impl End {
    fn new() -> End {
        let state = State::share();
        let mut app = App::new(Box::new(RollView::new(state.clone())));
        app.layout(Size::new(1280.0, 720.0));
        app.focus_first();
        End {
            state,
            app,
            player: 0,
        }
    }
}

/// A screen to picture or press: the game's own, or a party's phone.
#[derive(Clone, Copy)]
enum Seen {
    Game(Screen),
    Phone(usize),
}

struct Picture {
    size: [u32; 2],
    rgba: Vec<u8>,
}

fn numbers<const N: usize>(v: &Value, name: &str) -> Said<Option<[f32; N]>> {
    let Some(list) = v.get(name).filter(|v| !v.is_null()) else {
        return Ok(None);
    };
    let wrong = || format!("`{name}` must be {N} numbers");
    let list = list.as_array().filter(|l| l.len() == N).ok_or_else(wrong)?;
    let mut out = [0.0; N];
    for (to, from) in out.iter_mut().zip(list) {
        *to = from.as_f64().ok_or_else(wrong)? as f32;
    }
    Ok(Some(out))
}

fn whole(v: &Value, name: &str) -> Option<usize> {
    v.get(name).and_then(Value::as_u64).map(|n| n as usize)
}

fn size_of(v: &Value) -> Said<[u32; 2]> {
    let [w, h] = numbers::<2>(v, "size")?.unwrap_or([1280.0, 720.0]);
    Ok([w, h].map(|n| (n as u32).clamp(64, 4096)))
}

fn screens_of(v: &Value, players: usize, phones: usize) -> Said<Vec<Seen>> {
    let Some(list) = v.get("screens").and_then(Value::as_array) else {
        return Ok(vec![Seen::Game(Screen::Split)]);
    };
    list.iter()
        .map(|s| match (s.as_u64(), s.as_str()) {
            (Some(n), _) if (n as usize) < players => Ok(Seen::Game(Screen::Of(n as usize))),
            (_, Some("tv")) => Ok(Seen::Game(Screen::Split)),
            (_, Some(name)) if name.starts_with("phone") => name[5..]
                .parse()
                .ok()
                .filter(|n| *n < phones)
                .map(Seen::Phone)
                .ok_or(format!("no phone {name:?}: `party` brings them")),
            (_, Some(name)) if name.starts_with("pad") => name[3..]
                .parse()
                .ok()
                .filter(|n| *n < players)
                .map(|n| Seen::Game(Screen::Pad(n)))
                .ok_or(format!("no controller {name:?}")),
            _ => Err(format!(
                "no screen {s}: players are 0 to {}, or \"tv\"",
                players - 1
            )),
        })
        .collect()
}

impl Game {
    pub fn new() -> Game {
        let End { state, app, .. } = End::new();
        Game {
            state,
            app,
            frame: None,
            aims: vec![None],
            held: vec![Default::default()],
            phones: Vec::new(),
            kept: HashMap::new(),
            room: None,
        }
    }

    pub fn call(&mut self, name: &str, v: &Value) -> Said<ToolResult> {
        match name {
            "new_game" => {
                let players = whole(v, "players").unwrap_or(1).clamp(1, 8);
                let mut session = Session::with(players);
                let mode = text(v, "mode").to_uppercase();
                if !mode.is_empty() {
                    let found = (0..).map_while(Mode::of).find(|m| m.name() == mode);
                    session.act(Action::Mode(found.ok_or(format!("no game {mode:?}"))?));
                }
                if v.get("menu").and_then(Value::as_bool) != Some(true) {
                    session.act(Action::Pick(Steer::Stick));
                }
                let mut state = self.state.borrow_mut();
                state.act(Action::Menu);
                state.session = session;
                drop(state);
                self.phones.clear();
                self.aims = vec![None; players];
                self.held = vec![Default::default(); players];
                self.kept.clear();
                Ok(ToolResult::json(self.report()))
            }
            "party" => self.party(v),
            "friend" => {
                self.friend()?;
                Ok(ToolResult::json(self.report()))
            }
            "play" => self.play(v),
            "screens" => {
                let shots = self.shoot(v)?;
                self.answer(shots, whole(v, "sheet"))
            }
            "state" => Ok(ToolResult::json(self.report())),
            "place" => {
                let at = numbers::<3>(v, "at")?.ok_or("`at` is needed")?;
                if v.get("big").and_then(Value::as_bool) == Some(true) {
                    self.state.borrow_mut().session.sim.place_big(at.into());
                    return Ok(ToolResult::json(self.report()));
                }
                let who = self.player(v)?;
                let velocity = numbers::<3>(v, "velocity")?.unwrap_or_default();
                let power = match text(v, "power").to_uppercase() {
                    name if name.is_empty() => None,
                    name => {
                        let mut all = Power::ALL.into_iter();
                        let found = all.find(|p| p.name().trim_end_matches('!') == name);
                        Some(found.ok_or(format!("no power {name:?}"))?)
                    }
                };
                let mut state = self.state.borrow_mut();
                state.session.place(who, at.into(), velocity.into());
                if let Some(power) = power {
                    state.session.sim.become_power(who, power);
                }
                drop(state);
                Ok(ToolResult::json(self.report()))
            }
            "eye" => {
                let eye = match (numbers::<3>(v, "from")?, numbers::<3>(v, "to")?) {
                    (Some(from), Some(to)) => {
                        let (eye, target) = (Vec3::from(from), Vec3::from(to));
                        let fov = v.get("fov").and_then(Value::as_f64).unwrap_or(32.0) as f32;
                        Some(Camera {
                            eye,
                            target,
                            fov_y: fov.to_radians(),
                            near: 0.2,
                            far: eye.distance(target) + 80.0,
                        })
                    }
                    (None, None) => None,
                    _ => return Err("`from` and `to` go together".into()),
                };
                self.state.borrow_mut().session.eye = eye;
                Ok(ToolResult::text("looking"))
            }
            "keep" => {
                let saved = self.state.borrow().session.sim.save();
                self.kept.insert(text(v, "name"), saved);
                Ok(ToolResult::text("kept"))
            }
            "back" => {
                let name = text(v, "name");
                let saved = self
                    .kept
                    .get(&name)
                    .ok_or(format!("nothing kept as {name:?}"))?;
                if !self.state.borrow_mut().session.restore(saved) {
                    return Err("that tick cannot be read back".into());
                }
                Ok(ToolResult::json(self.report()))
            }
            "press" => self.press(v),
            _ => Err(format!("no tool {name:?}")),
        }
    }

    fn player(&self, v: &Value) -> Said<usize> {
        let players = self.aims.len();
        whole(v, "player")
            .filter(|p| *p < players)
            .ok_or(format!("`player` must be 0 to {}", players - 1))
    }

    fn play(&mut self, v: &Value) -> Said<ToolResult> {
        let ticks = whole(v, "ticks").ok_or("`ticks` is needed")?.min(7200);
        for h in v
            .get("hands")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let who = self.player(h)?;
            let hand = &mut self.held[who];
            if let Some(push) = numbers::<2>(h, "push")? {
                hand.0 = Vec2::from(push).clamp_length_max(1.0);
                self.aims[who] = None;
            }
            if let Some(to) = numbers::<2>(h, "to")? {
                let speed = h.get("speed").and_then(Value::as_f64).unwrap_or(3.0);
                self.aims[who] = Some((to.into(), speed as f32));
            }
            if let Some(b) = h.get("button").and_then(Value::as_bool) {
                hand.1 = b;
            }
        }
        let every = whole(v, "every").filter(|n| *n > 0);
        let to_finish = v.get("until_finish").and_then(Value::as_bool) == Some(true);
        let mut shots = Vec::new();
        for i in 1..=ticks {
            self.tick();
            if every.is_some_and(|n| i % n == 0) {
                shots.extend(self.shoot(v)?);
                if shots.len() > 240 {
                    return Err("too many pictures: ask for fewer ticks or a bigger `every`".into());
                }
            }
            let state = self.state.borrow();
            let s = &state.session;
            if to_finish && s.stage == Stage::Done {
                break;
            }
            if to_finish && (0..s.seats.len()).all(|i| s.sim.state(i).finished.is_some()) {
                break;
            }
        }
        if every.is_none() && v.get("screens").is_some() {
            shots = self.shoot(v)?;
        }
        self.answer(shots, whole(v, "sheet"))
    }

    /// Opens a room on a site and brings phones and friends into it.
    fn party(&mut self, v: &Value) -> Said<ToolResult> {
        let phones = whole(v, "phones").unwrap_or(2).min(8);
        let friends = whole(v, "friends").unwrap_or(0).min(8 - phones.max(1));
        let origin = text(v, "site");
        if !origin.starts_with("http") {
            return Err("`site` is needed: where the relay is, like http://localhost:8787".into());
        }
        let site = Site {
            origin: origin.clone(),
            path: "/play/marbles/".into(),
        };
        self.phones.clear();
        let mut state = self.state.borrow_mut();
        state.act(Action::Menu);
        state.meet(site.clone());
        if phones > 0 {
            state.act(Action::Together);
        } else {
            state.act(Action::Friends);
            state.act(Action::Pick(Steer::Swipe));
        }
        let online = state
            .online()
            .and_then(|o| o.invitation.page.split_once('='));
        let room = state.room().or(online.map(|(_, room)| room));
        let room = room.ok_or("no room could be opened")?.to_string();
        drop(state);
        self.room = Some((site, room.clone()));
        let own = usize::from(phones == 0);
        let count = own + phones + friends;
        self.aims = vec![None; own + phones];
        self.held = vec![Default::default(); own + phones];
        for i in own..count {
            if i >= phones {
                self.friend()?;
            } else {
                let mut end = End::new();
                end.player = i;
                let mut state = end.state.borrow_mut();
                let steer = [Steer::Tilt, Steer::Swipe, Steer::Stick][i % 3];
                let mut c = Controller::join(&origin, &room).ok_or("that room cannot be joined")?;
                c.held = Some(Default::default());
                if v.get("pick").and_then(Value::as_bool) != Some(false) {
                    c.act(Action::Pick(steer));
                }
                state.controller = Some(c);
                drop(state);
                self.phones.push(end);
            }
            // One at a time, so player and seat are the same number.
            let start = Instant::now();
            while self.state.borrow().session.seats.len() <= i {
                if start.elapsed() > Duration::from_secs(10) {
                    return Err(format!("player {i} did not get through to {origin}"));
                }
                self.tick();
            }
        }
        Ok(ToolResult::json(self.report()))
    }

    /// One more friend with the link.
    fn friend(&mut self) -> Said<()> {
        let (site, room) = self.room.clone().ok_or("`party` opens a room first")?;
        let mut end = End::new();
        end.player = self.aims.len();
        self.aims.push(None);
        self.held.push(Default::default());
        let mut state = end.state.borrow_mut();
        state.meet(site);
        state.join(&room);
        state.act(Action::Pick(Steer::Swipe));
        drop(state);
        self.phones.push(end);
        Ok(())
    }

    fn tick(&mut self) {
        let mut state = self.state.borrow_mut();
        let session = &mut state.session;
        for (player, aim) in self.aims.iter().enumerate() {
            let who = session.seats.iter().position(|s| s.color == player);
            if let (Some((to, speed)), Some(who)) = (aim, who) {
                let at = session.sim.marble(who).at.truncate();
                let v = session.sim.velocity(who).truncate();
                let left = *to - at;
                let want = left.normalize_or_zero() * speed.min(left.length() * 3.0);
                // Cancels the drag, then closes on the wanted speed; turned to the screen's axes.
                let push = (want * 1.2 + (want - v) * 6.0) / 9.0;
                let (right, up) = (session.way(Vec2::X), session.way(Vec2::Y));
                self.held[player].0 =
                    Vec2::new(push.dot(right), push.dot(up)).clamp_length_max(1.0);
            }
        }
        if self.phones.is_empty() {
            for (seat, held) in session.seats.iter_mut().zip(&self.held) {
                seat.hand = *held;
            }
        } else if session.net.online.is_some() {
            hold(session, self.held[0]);
        }
        state.step();
        for phone in &self.phones {
            let held = self.held[phone.player];
            let mut phone = phone.state.borrow_mut();
            if let Some(c) = &mut phone.controller {
                c.held = Some(held);
                phone.advance(1.0 / HZ as f32);
            } else {
                hold(&mut phone.session, held);
                phone.step();
            }
        }
        if !self.phones.is_empty() {
            std::thread::sleep(Duration::from_secs(1) / HZ);
        }
    }

    fn report(&self) -> Value {
        let state = self.state.borrow();
        let s = &state.session;
        let round = |v: Vec3| v.to_array().map(|n| (f64::from(n) * 100.0).round() / 100.0);
        let players: Vec<Value> = (0..s.seats.len())
            .map(|i| {
                let st = s.sim.state(i);
                json!({
                    "player": s.seats[i].color,
                    "bot": s.seats[i].bot,
                    "score": s.bout.scores.get(i),
                    "out": st.out,
                    "gremlin": s.sim.gremlin(i).map(|g| json!({
                        "at": g.at.to_array(), "trick": g.trick.name(), "ready": g.is_ready(),
                    })),
                    "away": s.seats[i].away,
                    "at": round(s.sim.marble(i).at),
                    "velocity": round(s.sim.velocity(i)),
                    "grounded": st.grounded,
                    "falling": st.falling(),
                    "checkpoint": st.checkpoint,
                    "falls": st.falls,
                    "wound": s.wound(i),
                    "seconds": f64::from(st.clock()) / f64::from(HZ),
                    "finished": st.finished.is_some(),
                })
            })
            .collect();
        json!({
            "room": state.room(),
            "tick": s.sim.state(0).tick,
            "stage": match s.stage { Stage::Choose => "menu", Stage::Lobby => "lobby", Stage::Play => "play", Stage::Done => "done" },
            "mode": s.mode.name(),
            "round": s.bout.round,
            "things": s.sim.things().iter().map(|t| t.at.to_array()).collect::<Vec<_>>(),
            "hash": format!("{:016x}", s.sim.hash()),
            "players": players,
        })
    }

    fn press(&mut self, v: &Value) -> Said<ToolResult> {
        let [w, h] = size_of(v)?;
        let phone = whole(v, "phone");
        if phone.is_some_and(|p| p >= self.phones.len()) {
            return Err("no such phone: `party` brings them".into());
        }
        // The view learns its size as it paints.
        let seen = phone.map_or(Seen::Game(Screen::Split), Seen::Phone);
        self.paint(seen, [w, h])?;
        let app = match phone {
            Some(p) => &mut self.phones[p].app,
            None => &mut self.app,
        };
        if let Some([x, y]) = numbers::<2>(v, "at")? {
            let (x, y) = (f64::from(x), f64::from(y));
            app.on_mouse_move(x, y);
            app.on_mouse_down(x, y, MouseButton::Left, Modifiers::default());
            app.on_mouse_up(x, y, MouseButton::Left, Modifiers::default());
        }
        let name = text(v, "key");
        let key = match name.as_str() {
            "" => None,
            "Enter" => Some(Key::Enter),
            "Escape" => Some(Key::Escape),
            one => one.chars().next().map(Key::Char),
        };
        if let Some(key) = key {
            app.on_key_down(key.clone(), Modifiers::default());
            app.on_key_up(key, Modifiers::default());
        }
        Ok(ToolResult::json(self.report()))
    }

    fn shoot(&mut self, v: &Value) -> Said<Vec<Picture>> {
        let size = size_of(v)?;
        screens_of(v, self.aims.len(), self.phones.len())?
            .into_iter()
            .map(|screen| self.paint(screen, size))
            .collect()
    }

    fn paint(&mut self, seen: Seen, size: [u32; 2]) -> Said<Picture> {
        let app = match seen {
            Seen::Game(screen) => {
                self.state.borrow_mut().screen = screen;
                &mut self.app
            }
            Seen::Phone(i) => &mut self.phones[i].app,
        };
        app.layout(Size::new(f64::from(size[0]), f64::from(size[1])));
        if self
            .frame
            .as_ref()
            .is_none_or(|f| f.size() != (size[0], size[1]))
        {
            let gpu = HeadlessGpu::shared().map_err(|e| format!("no GPU to paint on: {e}"))?;
            match &mut self.frame {
                Some(f) => f.resize(size[0], size[1]),
                None => self.frame = Some(HeadlessFrame::new(gpu, size[0], size[1])),
            }
        }
        let frame = self.frame.as_mut().ok_or("no frame")?;
        frame
            .try_render_app(Color::rgb(0.0, 0.0, 0.0), app)
            .map_err(|e| format!("the GPU did not paint: {e}"))?;
        let rgba = frame
            .target()
            .read_rgba()
            .map_err(|e| format!("the picture could not be read back: {e}"))?;
        Ok(Picture { size, rgba })
    }

    /// The report, and the pictures one by one or on a sheet.
    fn answer(&self, shots: Vec<Picture>, across: Option<usize>) -> Said<ToolResult> {
        let shots = match across.filter(|n| *n > 0) {
            Some(across) if shots.len() > 1 => vec![sheet(&shots, across)],
            _ => shots,
        };
        let mut out = ToolResult::json(self.report());
        for s in &shots {
            out = out.with_image_png(png_of(s)?);
        }
        Ok(out)
    }
}

/// What the player of this screen does in a game with friends, if they have a marble in it.
fn hold(session: &mut Session, held: (Vec2, bool)) {
    let own = session.me;
    let color = session.net.online;
    if let Some(seat) = session.seats.get_mut(own) {
        if Some(seat.color) == color {
            seat.hand = held;
        }
    }
}

fn text(v: &Value, name: &str) -> String {
    v.get(name)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// Pictures of one size, in rows, a dark line between.
fn sheet(shots: &[Picture], across: usize) -> Picture {
    const GAP: usize = 4;
    let [w, h] = shots[0].size.map(|n| n as usize);
    let across = across.min(shots.len());
    let down = shots.len().div_ceil(across);
    let (wide, high) = (across * (w + GAP) - GAP, down * (h + GAP) - GAP);
    let mut rgba = [20u8, 22, 28, 255].repeat(wide * high);
    for (i, s) in shots.iter().enumerate() {
        let (x, y) = ((i % across) * (w + GAP), (i / across) * (h + GAP));
        for row in 0..h {
            let to = ((y + row) * wide + x) * 4;
            rgba[to..to + w * 4].copy_from_slice(&s.rgba[row * w * 4..(row + 1) * w * 4]);
        }
    }
    Picture {
        size: [wide as u32, high as u32],
        rgba,
    }
}

fn png_of(p: &Picture) -> Said<Vec<u8>> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, p.size[0], p.size[1]);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header()
        .and_then(|mut w| w.write_image_data(&p.rgba))
        .map_err(|e| format!("the picture could not be written: {e}"))?;
    Ok(out)
}
