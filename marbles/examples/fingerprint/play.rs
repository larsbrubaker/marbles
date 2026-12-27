//! Plays a while of every game with made-up hands and writes down what `Sim::hash` came to. Every
//! machine must write the same.

use glam::{Vec2, Vec3};
use marbles::hill;
use marbles::mode::Mode;
use marbles::run::{Action, Session};

pub fn all() -> String {
    let mut out = String::new();
    let hills = (0..hill::many()).map(|n| Mode::Big(n as u16));
    let more = [0, 14, 39, 47].map(Mode::Level);
    let more = more.into_iter().chain([Mode::Tether(1)]);
    for mode in Mode::ALL.into_iter().chain(more).chain(hills) {
        let mut session = Session::with(3);
        session.net.online = Some(0);
        session.act(Action::Mode(mode));
        session.act(Action::Go);
        let mut all = Vec::new();
        for tick in 0..1500u32 {
            for (i, seat) in session.seats.iter_mut().enumerate() {
                // Bots play for whoever is not a person here; people change their minds.
                let n = (tick / 25 + i as u32 * 977).wrapping_mul(2_654_435_761);
                let axis = |shift: u32| ((n >> shift) & 0xFF) as f32 / 127.5 - 0.7;
                seat.hand = (Vec2::new(axis(24), axis(16)), n >> 13 & 3 == 0);
            }
            session.step();
            if tick % 300 == 299 {
                // The big ball and its bridges, further up than these hands would get it.
                let (reached, _) = session.sim.climbed();
                if let Some(rest) = session.sim.hill().and_then(|h| h.rests.get(reached + 1)) {
                    let at = rest.middle + Vec3::Z * 1.15;
                    session.sim.place_big(at);
                    let gate = session
                        .sim
                        .hill()
                        .and_then(|h| h.gates.get(tick as usize / 300));
                    if let Some(gate) = gate {
                        session
                            .sim
                            .place(0, gate.button + Vec3::Z * 0.4, Vec3::ZERO);
                    }
                }
                all.push(format!("{:016x}", session.sim.hash()));
            }
        }
        out += &format!("{} {}\n", mode.name(), all.join(" "));
    }
    out
}
