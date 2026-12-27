//! Marbles in a browser: the game, or with `?pad=<room>` on its address a phone as the controller
//! for one on a big screen. The canvas, the frame loop, touches, keys and the tilt sensor are
//! agg-gui-web-shell's; the game is `roll`'s. Here are the sound (`sound`) and the one thing a
//! phone's browser wants done inside a tap: starting sound, and asking iOS for the motion
//! sensor. `web/build.sh` builds this into `web/public/pkg`, which `web/src/main.js` loads.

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
    }

    impl WebShellHost for Host {
        fn on_frame(&mut self, _app: &mut App, _frame: &Frame) {
            let now = Instant::now();
            let dt = self
                .last
                .map_or(0.0, |l| now.duration_since(l).as_secs_f32());
            self.last = Some(now);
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
            if let Some(speaker) = self.speaker.borrow().as_ref() {
                speaker.play(&heard);
            }
        }

        fn on_page_hide(&mut self, _app: &mut App) {
            self.state.borrow_mut().leave();
            self.save();
        }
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
        if longest > 0.0 {
            if let Some(window) = web_sys::window() {
                window.navigator().vibrate_with_duration(longest as u32);
            }
        }
    }

    /// Whether this is a phone: fingers only, on a screen too small to share.
    fn is_phone(window: &web_sys::Window) -> bool {
        let touch = window.match_media("(hover: none) and (pointer: coarse)");
        let touch = touch.ok().flatten().is_some_and(|m| m.matches());
        let small = window.screen().is_ok_and(|s| {
            let side = |v: Result<i32, JsValue>| v.unwrap_or(i32::MAX);
            side(s.width()).min(side(s.height())) < 600
        });
        touch && small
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
        if is_phone(window) {
            state.meet(site);
        } else {
            state.invite(site);
        }
        if let Some(room) = marbles::online::invited(&search) {
            state.join(&room);
        }
        Ok(())
    }

    /// Hands `page` to whatever this device sends things with, or puts it on the clipboard: true if
    /// it did that. Browsers allow both only inside a finished tap.
    fn send(window: &web_sys::Window, page: &str) -> bool {
        let navigator = window.navigator();
        let get = |on: &JsValue, name: &str| js_sys::Reflect::get(on, &name.into()).ok();
        let share = get(&navigator, "share").and_then(|f| f.dyn_into::<js_sys::Function>().ok());
        if let (true, Some(share)) = (is_phone(window), share) {
            let what = js_sys::Object::new();
            for (name, text) in [
                ("title", "Marbles"),
                ("text", "Play Marbles with me"),
                ("url", page),
            ] {
                let _ = js_sys::Reflect::set(&what, &name.into(), &text.into());
            }
            settled(share.call1(&navigator, &what).ok());
            return false;
        }
        let board = get(&navigator, "clipboard").filter(|b| b.is_object());
        let write = board.as_ref().and_then(|b| get(b, "writeText"));
        let write = write.and_then(|f| f.dyn_into::<js_sys::Function>().ok());
        match (board, write) {
            (Some(board), Some(write)) => {
                settled(write.call1(&board, &page.into()).ok());
                true
            }
            _ => false,
        }
    }

    /// Lets a promise end as it will: someone who shares nothing after all is not an error.
    fn settled(promise: Option<JsValue>) {
        if let Some(p) = promise.and_then(|p| p.dyn_into::<js_sys::Promise>().ok()) {
            wasm_bindgen_futures::spawn_local(async move {
                let _ = wasm_bindgen_futures::JsFuture::from(p).await;
            });
        }
    }

    /// iOS gives the motion sensor only to a page that asks for it inside a finished tap. The
    /// web shell asks as the finger comes down, which iOS may refuse; asking again as it lifts
    /// costs nothing, and once allowed the shell's own request succeeds without a prompt.
    fn ask_for_tilt() {
        if agg_gui::tilt::is_enabled() {
            return;
        }
        let get = |on: &JsValue, name: &str| js_sys::Reflect::get(on, &name.into()).ok();
        let Some(class) = get(&js_sys::global(), "DeviceOrientationEvent") else {
            return;
        };
        let Some(ask) =
            get(&class, "requestPermission").and_then(|f| f.dyn_into::<js_sys::Function>().ok())
        else {
            return;
        };
        let Some(answer) = ask
            .call0(&class)
            .ok()
            .and_then(|p| p.dyn_into::<js_sys::Promise>().ok())
        else {
            return;
        };
        wasm_bindgen_futures::spawn_local(async move {
            let granted = wasm_bindgen_futures::JsFuture::from(answer)
                .await
                .is_ok_and(|v| v.as_string().as_deref() == Some("granted"));
            if granted && !agg_gui::tilt::is_enabled() {
                agg_gui::tilt::request_enable();
            }
        });
    }

    #[wasm_bindgen(start)]
    pub fn main() -> Result<(), JsValue> {
        let window = web_sys::window().ok_or("no window")?;
        let state = State::share();
        settle(&state, &window)?;
        let (saver, kept) = SettingsAutoSave::new(LocalStorageSettings::new("marbles.record"));
        let record = kept.map_or(Record::default(), |k| Record::read(&k));
        state.borrow_mut().session.record = record.clone();
        let speaker = Rc::new(RefCell::new(None));

        let (in_tap, wanted) = (Rc::clone(&speaker), Rc::clone(&state));
        let tapped = Closure::<dyn FnMut()>::new(move || {
            let mut speaker = in_tap.borrow_mut();
            if speaker.is_none() {
                *speaker = Speaker::new().ok();
            }
            if let Some(s) = speaker.as_ref() {
                s.wake();
            }
            let page = wanted.borrow_mut().to_send.take();
            if let (Some(page), Some(window)) = (page, web_sys::window()) {
                let copied = send(&window, &page);
                wanted.borrow_mut().session.sent = copied;
            }
            // Only for someone who chose tilt, or it asks everyone for a sensor they won't use.
            if wanted.borrow().wants_tilt() {
                ask_for_tilt();
            }
        });
        for event in ["touchend", "click", "keydown"] {
            window.add_event_listener_with_callback(event, tapped.as_ref().unchecked_ref())?;
        }
        tapped.forget();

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
