//! Marbles in a browser: the game, or with `?pad=<room>` on its address a phone as the controller
//! for one on a big screen. The canvas, the frame loop, touches, keys and the tilt sensor are
//! agg-gui-web-shell's; the game is `roll`'s. Here are the sound (`sound`) and the one thing a
//! phone's browser wants done inside a tap: starting sound, and asking iOS for the motion
//! sensor. `web/build.sh` builds this into `web/public/pkg`, which `web/src/main.js` loads.

#[cfg(target_arch = "wasm32")]
mod band;
#[cfg(all(target_arch = "wasm32", feature = "lab"))]
mod lab;
#[cfg(target_arch = "wasm32")]
mod sound;

#[cfg(target_arch = "wasm32")]
mod browser {
    use std::cell::RefCell;
    use std::rc::Rc;

    use agg_gui::App;
    use agg_gui_web_shell::{
        start, Frame, LocalStorageSettings, RedrawPolicy, SettingsAutoSave, WebShellConfig,
        WebShellError, WebShellHost,
    };
    use gfg_toy::{Pace, Quality};
    use marbles::controller::Controller;
    use marbles::ghost::Trail;
    use marbles::mode::Mode;
    use marbles::record::Record;
    use marbles::run::Hit;
    use marbles::view::{RollView, Shared, Site, State};
    use wasm_bindgen::prelude::*;
    use web_time::Instant;

    use crate::sound::Speaker;

    /// The canvas in `web/index.html`.
    const CANVAS_ID: &str = "game";

    struct Host {
        state: Shared,
        speaker: Rc<RefCell<Option<Speaker>>>,
        last: Option<Instant>,
        saver: SettingsAutoSave<LocalStorageSettings>,
        /// The record as it was last read or written.
        kept: Record,
        /// Whether there was music at the last frame.
        music: Option<bool>,
    }

    impl WebShellHost for Host {
        fn on_frame(&mut self, _app: &mut App, _frame: &Frame) {
            let now = Instant::now();
            let dt = self
                .last
                .map_or(0.0, |l| now.duration_since(l).as_secs_f32());
            self.last = Some(now);
            #[cfg(feature = "lab")]
            crate::lab::drive(&mut self.state.borrow_mut());
            let mut heard = self.state.borrow_mut().advance(dt);
            self.haunt();
            if heard.hits.contains(&Hit::Finish) {
                self.save();
            }
            if self.state.borrow().controller.is_some() {
                buzz(&heard.hits);
                // Every knock from the big screen and eight phones would be a racket.
                heard.hits.retain(|h| !matches!(h, Hit::Knock(_)));
            }
            // The big screen has the music for everyone in the room.
            let state = self.state.borrow();
            let tune = (state.session.tune()).filter(|_| state.controller.is_none());
            if let Some(on) = state
                .session
                .music
                .filter(|_| state.session.music != self.music)
            {
                use agg_gui_web_shell::SettingsStore;
                self.music = Some(on);
                // With no room to keep it, it is as they left it until the page goes.
                let _ = music().save(if on { "on" } else { "off" });
            }
            if let Some(speaker) = self.speaker.borrow_mut().as_mut() {
                speaker.play(&heard, tune);
            }
        }

        fn on_page_hide(&mut self, _app: &mut App) {
            self.state.borrow_mut().leave();
            self.save();
        }
    }

    /// Where it is kept whether they want the music.
    fn music() -> LocalStorageSettings {
        LocalStorageSettings::new("marbles.music")
    }

    /// Where a course's ghost is kept.
    fn ghosts(of: Mode) -> LocalStorageSettings {
        LocalStorageSettings::new(format!("marbles.ghost.{}", of.kept_as()))
    }

    impl Host {
        /// Fetches the ghost of a course when it is come to, and keeps a new best run. Only the one
        /// being raced is ever held.
        fn haunt(&self) {
            use agg_gui_web_shell::SettingsStore;
            let session = &mut self.state.borrow_mut().session;
            if let Some((of, trail)) = session.new_ghost() {
                // Another tab may have kept a better one. With no room left the run is still the one
                // to beat until the page goes.
                let kept = ghosts(of).load().and_then(|k| Trail::read(&k));
                if kept.is_none_or(|k| trail.took < k.took) {
                    let _ = ghosts(of).save(&trail.text());
                }
            }
            if let Some(of) = session.wants_ghost() {
                let kept = ghosts(of).load();
                session.give_ghost(kept.and_then(|k| Trail::read(&k)));
            }
        }

        /// Keeps the levels finished and the best times for the next visit.
        fn save(&mut self) {
            use agg_gui_web_shell::SettingsStore;
            let mut state = self.state.borrow_mut();
            // Another tab may have written since this one last did.
            let kept = self.saver.store().load().unwrap_or_default();
            let all = state.session.record.onto(&Record::read(&kept), &self.kept);
            self.saver.flush(|| all.text());
            state.session.record = all.clone();
            self.kept = all;
        }
    }

    /// Shakes the phone for the hardest of `hits`. iPhones have no way to; it does nothing there.
    fn buzz(hits: &[Hit]) {
        let long = |h: &Hit| match *h {
            Hit::Knock(hard) => 8.0 + 40.0 * hard,
            Hit::Burst(share) => 15.0 + 25.0 * share,
            Hit::Fell => 180.0,
            Hit::Tick(near) => 8.0 + 22.0 * near,
            Hit::Checkpoint => 40.0,
            Hit::Bell => 120.0,
            Hit::Finish => 300.0,
        };
        let longest = hits.iter().map(long).fold(0.0, f32::max);
        gfg_page::buzz(longest as u32);
    }

    /// The phone's end of a game if the address asks for one, or a friend's game, or else where
    /// this page is, for phones and friends to find it. The site this page came from has the relay.
    fn settle(state: &Shared, window: &web_sys::Window) -> Result<(), JsValue> {
        let at = window.location();
        let origin = at.origin()?;
        let mut state = state.borrow_mut();
        let search = at.search()?;
        if let Some(room) = gfg_pad::invited(&search) {
            state.controller = Controller::join(&origin, &room);
            return Ok(());
        }
        let path = at.pathname()?.trim_end_matches("index.html").to_string();
        let site = Site { origin, path };
        // A phone cannot scan its own screen, nor be the one everybody watches.
        if gfg_page::is_phone(window) {
            state.meet(site);
        } else {
            state.invite(site);
        }
        if let Some(room) = marbles::online::invited(&search) {
            state.join(&room);
        }
        Ok(())
    }

    /// A phone's picture is lighter, and one whose frames are slow gives up more pixels for good.
    /// Its marbles stay clear, which costs a second pass: that glass is the look of the game.
    fn draw_for_phone(state: &mut State, window: &web_sys::Window) {
        if gfg_page::is_phone(window) {
            state.quality = Quality {
                clear: true,
                ..Quality::PHONE
            };
            state.pace = Some(Pace::phone(window.device_pixel_ratio() as f32));
        }
    }

    #[wasm_bindgen(start)]
    pub fn main() -> Result<(), JsValue> {
        let window = web_sys::window().ok_or("no window")?;
        let state = State::share();
        settle(&state, &window)?;
        draw_for_phone(&mut state.borrow_mut(), &window);
        #[cfg(feature = "lab")]
        crate::lab::set(&mut state.borrow_mut(), &window.location().search()?);
        let (saver, kept) = SettingsAutoSave::new(LocalStorageSettings::new("marbles.record"));
        let record = kept.map_or(Record::default(), |k| Record::read(&k));
        state.borrow_mut().session.record = record.clone();
        let quiet = {
            use agg_gui_web_shell::SettingsStore;
            music().load().as_deref() == Some("off")
        };
        state.borrow_mut().session.music = Some(!quiet);
        let speaker = Rc::new(RefCell::new(None));

        let (in_tap, wanted) = (Rc::clone(&speaker), Rc::clone(&state));
        gfg_page::on_tap(&window, move || {
            let mut speaker = in_tap.borrow_mut();
            if speaker.is_none() {
                *speaker = Speaker::new().ok();
            }
            if let Some(s) = speaker.as_ref() {
                s.wake();
            }
            let page = wanted.borrow_mut().to_send.take();
            if let (Some(page), Some(window)) = (page, web_sys::window()) {
                let copied = gfg_page::send(&window, "Marbles", "Play Marbles with me", &page);
                wanted.borrow_mut().session.sent = copied;
            }
            // Only for someone who chose tilt, or it asks everyone for a sensor they won't use.
            if wanted.borrow().wants_tilt() {
                gfg_page::ask_for_tilt();
            }
        })?;

        let config = WebShellConfig::new(CANVAS_ID)
            .with_app_name("Marbles".to_string())
            // The hammer swings whether or not anyone touches the page.
            .with_redraw_policy(RedrawPolicy::Continuous)
            .with_device_label("marbles");
        start(config, move |_init| {
            let mut app = App::new(Box::new(RollView::new(state.clone())));
            app.focus_first();
            let host = Host {
                kept: record,
                music: Some(!quiet),
                state,
                speaker,
                last: None,
                saver,
            };
            Ok::<_, WebShellError>((app, host))
        })
        .map_err(|e| JsValue::from_str(&e.to_string()))
    }
}
