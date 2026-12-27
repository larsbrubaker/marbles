//! Playing with friends on their own screens, over the internet: the room they meet in, through
//! gfg-pad's relay, whichever end this device is. What is said and what comes of it is `friends`.
//!
//! An invitation is the game's page with `?friend=<room>` on it. A friend's device speaks first
//! and says which build of the game it is, so a phone that is only a controller for this screen's
//! last game (`party`) is never taken for a player.

use gfg_pad::qr::QrCode;
use gfg_pad::{Heard, Host, Pad, State, SEATS};
use web_time::{SystemTime, UNIX_EPOCH};

use crate::friends::{Friend, Has, Hosting, Standing, MOST};
use crate::run::{Action, Session, Sound, Stage};
use crate::turns::{ToFriend, ToHost};
use crate::wire::ToGame;

/// Seconds between a friend's greetings while the host has not answered, and between asking again
/// for what was missed.
const GREET: f64 = 2.5;
const AGAIN: f64 = 1.0;

/// What everyone in a room can hand on to one more friend.
pub struct Invitation {
    /// What a phone's camera reads to join, and the same address to send.
    pub code: QrCode,
    pub page: String,
}

impl Invitation {
    fn to(site: &str, path: &str, room: &str) -> Option<Invitation> {
        let page = format!("{}{path}?friend={room}", site.trim_end_matches('/'));
        Some(Invitation {
            code: QrCode::encode(&page).ok()?,
            page,
        })
    }
}

enum End {
    Host(Box<Host>, Box<Hosting>, Colors),
    Friend(Box<Pad>, Box<Friend>, f64),
}

/// Which colour each seat of the room plays. The room gives out all its seats before it gives one
/// again, so someone who comes by two links, or a phone that left long ago, has one for nothing.
#[derive(Default)]
struct Colors([Option<usize>; SEATS]);

impl Colors {
    /// The colour of whoever is in this seat: their own, or a free one, or else one whose player
    /// is gone; and whether it is new to them.
    fn give(&mut self, seat: usize, is_here: impl Fn(usize) -> bool) -> Option<(usize, bool)> {
        let new = self.0[seat].is_none();
        if new {
            let holds = |c: usize| self.0.iter().position(|o| *o == Some(c));
            let free = (1..MOST).find(|c| holds(*c).is_none());
            let color =
                free.or_else(|| (1..MOST).find(|c| holds(*c).is_some_and(|s| !is_here(s))))?;
            if let Some(gone) = holds(color) {
                self.0[gone] = None;
            }
            self.0[seat] = Some(color);
        }
        self.0[seat].map(|c| (c, new))
    }

    fn seat(&self, color: usize) -> Option<usize> {
        self.0.iter().position(|c| *c == Some(color))
    }
}

pub struct Online {
    end: End,
    pub invitation: Invitation,
}

/// The room in a page's address, if a friend sent it.
pub fn invited(search: &str) -> Option<String> {
    let rest = search.trim_start_matches('?');
    let room = rest.split('&').find_map(|p| p.strip_prefix("friend="))?;
    let room = room.to_ascii_uppercase();
    gfg_pad::room::is_code(&room).then_some(room)
}

impl Online {
    /// Opens a room on the site at `site`, where this game's page is at `path`, and has `session`
    /// wait in its lobby.
    pub fn open(session: &mut Session, site: &str, path: &str) -> Option<Online> {
        let host = Host::open(site)?;
        let invitation = Invitation::to(site, path, host.room())?;
        session.online = Some(0);
        session.notes.clear();
        session.wait_in_lobby();
        Some(Online {
            invitation,
            end: End::Host(
                Box::new(host),
                Box::new(Hosting::new(id())),
                Colors::default(),
            ),
        })
    }

    /// Joins a friend's room.
    pub fn join(session: &mut Session, site: &str, path: &str, room: &str) -> Option<Online> {
        let pad = Pad::join(site, room)?;
        session.online = Some(1);
        Some(Online {
            invitation: Invitation::to(site, path, room)?,
            end: End::Friend(Box::new(pad), Box::default(), f64::NEG_INFINITY),
        })
    }

    pub fn is_host(&self) -> bool {
        matches!(self.end, End::Host(..))
    }

    /// Whether others can find the room now.
    pub fn is_open(&self) -> bool {
        match &self.end {
            End::Host(host, ..) => host.state() == State::Open,
            End::Friend(pad, ..) => pad.is_heard(),
        }
    }

    /// What to say in place of the game while there is none to show: a few large words, and why.
    pub fn notice(&self) -> Option<(&'static str, &'static str)> {
        let End::Friend(_, friend, _) = &self.end else {
            return None;
        };
        match friend.standing {
            Standing::Playing if friend.is_stuck() && !self.is_open() => {
                Some(("WAITING", "Your friend's game must be open on their screen"))
            }
            Standing::Playing if friend.is_stuck() => {
                Some(("WAITING", "Your friend's game has gone quiet"))
            }
            Standing::Playing => None,
            Standing::Joining if self.is_open() => Some(("JOINING", "Finding your friend's game")),
            Standing::Joining => {
                Some(("JOINING", "Your friend's game must be open on their screen"))
            }
            Standing::Waiting => Some(("YOU ARE IN", "You play from the next game on")),
            Standing::Full => Some(("ROOM FULL", "Eight are playing already")),
            Standing::Foreign => {
                Some(("NEW VERSION", "Both of you: load this page again to get it"))
            }
        }
    }

    /// Runs a frame of `ticks` ticks. `now` is any clock's seconds.
    pub fn advance(&mut self, session: &mut Session, ticks: u32, now: f64) -> Sound {
        match &mut self.end {
            End::Host(host, hosting, colors) => {
                let mut asked = None;
                // One answer each, however many greetings waited while this page was hidden.
                let mut greeted = [None; SEATS];
                for news in host.poll(now) {
                    match news {
                        // They say who they are first.
                        Heard::Here(seat) | Heard::Away(seat) => {
                            greeted[seat] = None;
                            if let Some(color) = colors.0[seat] {
                                hosting.went(color);
                            }
                        }
                        Heard::Said(seat, bytes) => match ToHost::read(&bytes) {
                            Some(ToHost::Hi(build, has)) if build == crate::turns::build() => {
                                greeted[seat] = Some(has);
                            }
                            Some(ToHost::Hi(..)) => host.say(seat, &ToFriend::Foreign.bytes()),
                            Some(ToHost::Hands(hands)) => {
                                if let Some(color) = colors.0[seat] {
                                    hosting.heard(session, color, &hands);
                                }
                            }
                            // Anyone may start the next game; one under way is the host's to stop.
                            Some(ToHost::Ask(what)) if session.stage != Stage::Play => {
                                asked = Some(what);
                            }
                            Some(ToHost::Ask(_)) => {}
                            // A controller from this screen's last game takes a friend's place.
                            None if ToGame::read(&bytes).is_some() => host.let_go(seat),
                            None => {}
                        },
                    }
                }
                for (seat, has) in greeted.into_iter().enumerate() {
                    let Some(has) = has else { continue };
                    match colors.give(seat, |s| host.is_here(s)) {
                        // What they have is of a game they were another colour in.
                        Some((color, true)) => hosting.came(session, color, Has::Nothing),
                        Some((color, false)) => hosting.came(session, color, has),
                        None => host.say(seat, &ToFriend::Full.bytes()),
                    }
                }
                if let Some(what) = asked {
                    hosting.act(session, what);
                }
                hosting.gather(session);
                let mut sound = Sound::default();
                for seat in &mut session.seats {
                    seat.hits.clear();
                }
                for _ in 0..ticks {
                    session.tick(&mut sound);
                }
                for (color, what) in hosting.tell(session, ticks) {
                    if let Some(seat) = colors.seat(color) {
                        host.say(seat, &what.bytes());
                    }
                }
                sound
            }
            End::Friend(pad, friend, greeted) => {
                let said = pad.poll(now);
                if !pad.is_heard() {
                    // What it has of the game it keeps: the host may be back with the same one.
                    *greeted = f64::NEG_INFINITY;
                }
                for what in said.iter().filter_map(|b| ToFriend::read(b)) {
                    friend.told(session, what);
                }
                if let Some(has) = friend.wants() {
                    let missed = friend.is_missing() && has != Has::Nothing;
                    let wait = if missed { AGAIN } else { GREET };
                    let hi = ToHost::Hi(crate::turns::build(), has);
                    if now - *greeted > wait && pad.say(&hi.bytes()) {
                        *greeted = now;
                        friend.asked();
                    }
                }
                let sound = friend.run_on(session, ticks);
                for hands in friend.say(session) {
                    pad.say(&ToHost::Hands(hands).bytes());
                }
                sound
            }
        }
    }

    /// A button that is for everyone: the host does it, a friend asks.
    pub fn act(&mut self, session: &mut Session, action: Action) {
        match &mut self.end {
            End::Host(_, hosting, _) => hosting.act(session, action),
            End::Friend(pad, ..) => {
                pad.say(&ToHost::Ask(action).bytes());
            }
        }
    }
}

/// A number no other host is likely to have.
fn id() -> u16 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.map_or(0, |d| (d.as_micros() >> 4) as u16)
}

impl Hosting {
    fn act(&mut self, session: &mut Session, action: Action) {
        match action {
            Action::Mode(_) => session.act(action),
            Action::Go | Action::Restart => {
                session.seat(&self.colors());
                session.act(Action::Go);
            }
            Action::Next => {
                if let Some(next) = session.mode.next_level() {
                    session.mode = next;
                    self.act(session, Action::Go);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_seat_left_behind_is_not_a_player() {
        let mut colors = Colors::default();
        // One friend, by eight links one after another.
        for seat in 0..SEATS {
            assert!(colors.give(seat, |s| s == seat).is_some(), "{seat}");
        }
        // Seven who stay fill it, and each keeps their own.
        let mut colors = Colors::default();
        let given: Vec<_> = (0..7).map(|s| colors.give(s, |_| true)).collect();
        assert_eq!(given, (1..8).map(|c| Some((c, true))).collect::<Vec<_>>());
        assert_eq!(colors.give(7, |_| true), None);
        assert_eq!(colors.give(3, |_| true), Some((4, false)));
        assert_eq!((colors.seat(4), colors.seat(0)), (Some(3), None));
    }

    #[test]
    fn a_friends_invitation_is_not_a_controllers() {
        assert_eq!(invited("?friend=abc234").as_deref(), Some("ABC234"));
        assert_eq!(invited("?webgl&friend=ABC234").as_deref(), Some("ABC234"));
        for none in ["", "?pad=ABC234", "?friend=", "?friend=ABC10O"] {
            assert_eq!(invited(none), None, "{none}");
        }
        let there = Invitation::to("https://a.example/", "/play/marbles/", "ABC234").unwrap();
        assert_eq!(there.page, "https://a.example/play/marbles/?friend=ABC234");
        assert_eq!(gfg_pad::invited("?friend=ABC234"), None);
    }
}
