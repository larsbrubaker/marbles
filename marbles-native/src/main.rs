//! Marbles in a desktop window: keys, mouse and gamepad, or phones as controllers; no sound.
//! Phones join through the games' site; `MARBLES_SITE` names another (`http://localhost:8787`).
//! `marbles-native --screenshot out.png [frames] [1|2|3]` starts a run with that way of steering
//! (or stays on the menu), draws that many frames, saves the last and quits.

use std::time::Instant;

use agg_gui::App;
use agg_gui_shell::{Frame, RedrawPolicy, ShellConfig, ShellError, ShellHost};
use marbles::hands::Steer;
use marbles::run::Action;
use marbles::view::{RollView, Shared, Site, State};

/// The site phones join through, and the game's page there.
const SITE: &str = "https://greatfriendsgames.com";
const PAGE: &str = "/play/marbles/";

struct Host {
    state: Shared,
    last: Instant,
}

impl ShellHost for Host {
    fn on_frame(&mut self, _app: &mut App, _frame: &Frame) {
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f32();
        self.last = now;
        self.state.borrow_mut().advance(dt);
    }
}

fn main() -> Result<(), ShellError> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut config = ShellConfig::new("Marbles")
        .with_logical_size(1280.0, 720.0)
        .with_redraw_policy(RedrawPolicy::Continuous)
        .with_device_label("marbles");
    let state = State::share();
    state.borrow_mut().site = Some(Site {
        origin: std::env::var("MARBLES_SITE").unwrap_or_else(|_| SITE.to_string()),
        path: PAGE.to_string(),
    });
    if let [flag, path, rest @ ..] = args.as_slice() {
        if flag == "--screenshot" {
            let number = |i: usize| rest.get(i).and_then(|n| n.parse::<u32>().ok());
            config = config.with_screenshot(path, number(0).unwrap_or(60));
            if let Some(steer) = number(1).and_then(|n| Steer::ALL.get(n as usize - 1)) {
                state.borrow_mut().session.act(Action::Pick(*steer));
            }
        }
    }
    agg_gui_shell::run(config, move |_init| {
        let mut app = App::new(Box::new(RollView::new(state.clone())));
        app.focus_first();
        let last = Instant::now();
        Ok((app, Host { state, last }))
    })
}
