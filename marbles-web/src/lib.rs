//! Marbles in a browser. The canvas, the frame loop, touches, keys and the tilt sensor are
//! agg-gui-web-shell's; the game is `roll`'s. Here are the sound (`sound`) and the one thing a
//! phone's browser wants done inside a tap: starting sound, and asking iOS for the motion
//! sensor. `web/build.sh` builds this into `web/pkg`, which `web/index.html` loads.

#[cfg(target_arch = "wasm32")]
mod sound;

#[cfg(target_arch = "wasm32")]
mod browser {
    use std::cell::RefCell;
    use std::rc::Rc;

    use agg_gui::App;
    use agg_gui_web_shell::{
        start, Frame, RedrawPolicy, WebShellConfig, WebShellError, WebShellHost,
    };
    use marbles::view::{RollView, Shared, State};
    use wasm_bindgen::prelude::*;
    use web_time::Instant;

    use crate::sound::Speaker;

    /// The canvas in `web/index.html`.
    const CANVAS_ID: &str = "game";

    struct Host {
        state: Shared,
        speaker: Rc<RefCell<Option<Speaker>>>,
        last: Option<Instant>,
    }

    impl WebShellHost for Host {
        fn on_frame(&mut self, _app: &mut App, _frame: &Frame) {
            let now = Instant::now();
            let dt = self
                .last
                .map_or(0.0, |l| now.duration_since(l).as_secs_f32());
            self.last = Some(now);
            let heard = self.state.borrow_mut().advance(dt);
            if let Some(speaker) = self.speaker.borrow().as_ref() {
                speaker.play(&heard);
            }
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
        let state = State::share();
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
            // Only for someone who chose tilt, or it asks everyone for a sensor they won't use.
            if wanted.borrow().session.hands.tilt_silent() {
                ask_for_tilt();
            }
        });
        let window = web_sys::window().ok_or("no window")?;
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
                state,
                speaker,
                last: None,
            };
            Ok::<_, WebShellError>((app, host))
        })
        .map_err(|e| JsValue::from_str(&e.to_string()))
    }
}
