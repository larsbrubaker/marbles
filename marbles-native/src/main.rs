//! Marbles in a desktop window: keys, mouse and gamepad, or phones as controllers, with its sound
//! (`output`) and what is kept from one time to the next (`keep`).
//! Phones join through the games' site; `MARBLES_SITE` names another (`http://localhost:8787`).
//! `marbles --screenshot out.png [frames] [1|2|3]` starts a run with that way of steering
//! (or stays on the menu), draws that many frames, saves the last and quits; it makes no sound
//! and keeps nothing.

// No console window beside the game.
#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]

mod keep;
mod output;

use std::time::{Duration, Instant};

use agg_gui::App;
use agg_gui_shell::{Frame, RedrawPolicy, ShellConfig, ShellError, ShellHost};
use marbles::hands::Steer;
use marbles::run::{Action, Hit};
use marbles::view::{RollView, Shared, Site, State};

use keep::Keeper;
use output::Speaker;

/// The site phones join through, and the game's page there.
const SITE: &str = "https://greatfriendsgames.com";
const PAGE: &str = "/play/marbles/";

/// How long a friend's device needs to be told that the game is theirs to go on with.
const GOODBYE: Duration = Duration::from_millis(200);

struct Host {
    state: Shared,
    speaker: Option<Speaker>,
    keeper: Keeper,
    last: Instant,
}

impl ShellHost for Host {
    fn on_frame(&mut self, _app: &mut App, _frame: &Frame) {
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f32();
        self.last = now;
        let mut state = self.state.borrow_mut();
        let heard = state.advance(dt);
        // The engine's words for it are a page's.
        if let Some(("NEW VERSION", how)) = &mut state.session.notice {
            *how = "Get the newest Marbles here, and have your friend do the same";
        }
        self.keeper.look(&mut state.session);
        if heard.hits.contains(&Hit::Finish) {
            self.keeper.save(&mut state.session);
        }
        if let Some(page) = state.to_send.take() {
            agg_gui::clipboard::set_text(&page);
            state.session.sent = true;
        }
        if let Some(speaker) = &mut self.speaker {
            speaker.play(&heard, state.session.tune());
        }
    }

    fn on_exit(&mut self, _app: &mut App) {
        let mut state = self.state.borrow_mut();
        self.keeper.save(&mut state.session);
        if state.online().is_some() {
            state.leave();
            std::thread::sleep(GOODBYE);
        }
    }
}

fn main() -> Result<(), ShellError> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut config = ShellConfig::new("Marbles")
        .with_logical_size(1280.0, 720.0)
        .with_min_logical_size(480.0, 320.0)
        .with_redraw_policy(RedrawPolicy::Continuous)
        .with_device_label("marbles");
    let state = State::share();
    state.borrow_mut().invite(Site {
        origin: std::env::var("MARBLES_SITE").unwrap_or_else(|_| SITE.to_string()),
        path: PAGE.to_string(),
    });
    let mut picture = false;
    if let [flag, path, rest @ ..] = args.as_slice() {
        if flag == "--screenshot" {
            picture = true;
            let number = |i: usize| rest.get(i).and_then(|n| n.parse::<u32>().ok());
            config = config.with_screenshot(path, number(0).unwrap_or(60));
            let steer = number(1).and_then(|n| Steer::ALL.get((n as usize).checked_sub(1)?));
            if let Some(steer) = steer {
                state.borrow_mut().session.act(Action::Pick(*steer));
            }
        }
    }
    let folder = Keeper::folder().filter(|_| !picture);
    let keeper = Keeper::new(folder, &mut state.borrow_mut().session);
    agg_gui_shell::run(config, move |_init| {
        let mut app = App::new(Box::new(RollView::new(state.clone())));
        app.focus_first();
        let host = Host {
            state,
            speaker: (!picture).then(Speaker::new),
            keeper,
            last: Instant::now(),
        };
        Ok((app, host))
    })
}
