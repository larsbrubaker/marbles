//! The least relay that speaks the site's frames (Docs/PLATFORM.md, section 5b, in
//! GreatFriendsGames), on this machine, for tests of both kinds of room; the site has its own
//! tests of the real one.

use std::collections::HashMap;
use std::io::ErrorKind;
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use tungstenite::handshake::server::{Request, Response};
use tungstenite::protocol::CloseFrame;
use tungstenite::{Error, Message, WebSocket};

/// A game that has said nothing for this long is as good as gone.
const SILENT: Duration = Duration::from_secs(2);

/// Someone at a socket, by its number.
struct Caller {
    number: usize,
    room: String,
    key: String,
    is_host: bool,
}

enum To {
    Came(Caller, Sender<Out>),
    /// From this socket.
    Frame(usize, Vec<u8>),
    Left(usize),
}

enum Out {
    Frame(Vec<u8>),
    Close(u16),
}

/// Starts the relay and gives its address.
pub fn relay() -> String {
    slow_relay(Duration::ZERO)
}

/// One whose first word to whoever takes a room over is this long on its way.
pub fn slow_relay(late: Duration) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let site = format!("http://{}", listener.local_addr().unwrap());
    let (tell, told) = channel();
    thread::spawn(move || rooms(&told, late));
    thread::spawn(move || {
        for (number, stream) in listener.incoming().flatten().enumerate() {
            let mut address = String::new();
            #[allow(clippy::result_large_err)] // tungstenite's own signature
            let look = |r: &Request, response: Response| {
                address = r.uri().to_string();
                Ok(response)
            };
            let Ok(socket) = tungstenite::accept_hdr(stream, look) else {
                continue;
            };
            let (room, asks) = address.split_once('?').unwrap();
            let caller = Caller {
                number,
                room: room.to_string(),
                key: asks.split_once("key=").unwrap().1.to_string(),
                is_host: asks.contains("role=host"),
            };
            let tell = tell.clone();
            thread::spawn(move || end(socket, caller, &tell));
        }
    });
    site
}

/// A phone's, by its number.
type Socket = (usize, Sender<Out>);

#[derive(Default)]
struct Room {
    owner: Option<String>,
    heirs: bool,
    /// How late the first to take it over hears that it is theirs.
    late: Duration,
    /// The game's socket, and when it last spoke.
    host: Option<(usize, Sender<Out>, Instant)>,
    /// Whose each seat is, and their socket if they are here.
    seats: Vec<(String, Option<Socket>)>,
}

impl Room {
    fn to_host(&self, frame: Vec<u8>) {
        if let Some((_, end, _)) = &self.host {
            let _ = end.send(Out::Frame(frame));
        }
    }

    fn to_seat(&self, seat: usize, frame: Vec<u8>) {
        if let Some((_, Some((_, end)))) = self.seats.get(seat) {
            let _ = end.send(Out::Frame(frame));
        }
    }

    fn to_all(&self, frame: &[u8]) {
        (0..self.seats.len()).for_each(|s| self.to_seat(s, frame.to_vec()));
    }

    fn came(&mut self, who: Caller, end: Sender<Out>) {
        if !who.is_host {
            let old = self.seats.iter().position(|(key, _)| *key == who.key);
            let seat = old.unwrap_or(self.seats.len());
            if old.is_none() {
                self.seats.push((who.key, None));
            }
            let _ = end.send(Out::Frame(vec![1, seat as u8, self.host.is_some().into()]));
            self.seats[seat].1 = Some((who.number, end));
            return self.to_host(vec![1, seat as u8]);
        }
        let owner = self.owner.get_or_insert_with(|| who.key.clone());
        if *owner != who.key {
            let gone = (self.host.as_ref()).is_none_or(|(_, _, last)| last.elapsed() > SILENT);
            let seat = self.seats.iter().position(|(key, _)| *key == who.key);
            let Some(seat) = seat.filter(|_| gone && self.heirs) else {
                let _ = end.send(Out::Close(4003));
                return;
            };
            self.owner = Some(who.key);
            if let Some((_, old, _)) = self.host.take() {
                let _ = old.send(Out::Close(4003));
            }
            // A seat's key is nobody's from now on.
            let (_, theirs) = std::mem::take(&mut self.seats[seat]);
            if let Some((_, end)) = theirs {
                let _ = end.send(Out::Close(4004));
            }
        }
        let late = match self.heirs {
            true => std::mem::take(&mut self.late),
            false => Duration::ZERO,
        };
        let first = end.clone();
        let say = move || first.send(Out::Frame(vec![3]));
        if late.is_zero() {
            let _ = say();
        } else {
            thread::spawn(move || {
                thread::sleep(late);
                let _ = say();
            });
        }
        for (seat, (_, there)) in self.seats.iter().enumerate() {
            if there.is_some() {
                let _ = end.send(Out::Frame(vec![1, seat as u8]));
            }
        }
        self.host = Some((who.number, end, Instant::now()));
        self.to_all(&[2, 1]);
    }

    fn frame(&mut self, number: usize, f: &[u8]) {
        if let Some((_, _, last)) = self.host.as_mut().filter(|h| h.0 == number) {
            *last = Instant::now();
            match f {
                [0, seat, body @ ..] => {
                    self.to_seat(usize::from(*seat), [&[0], body].concat());
                }
                [2] => self.heirs = true,
                _ => {}
            }
        } else if let Some(seat) = self.seat(number) {
            assert!(f.len() <= 65, "{} bytes", f.len());
            self.to_host([&[0, seat as u8], &f[1..]].concat());
        }
    }

    fn seat(&self, number: usize) -> Option<usize> {
        let sockets = self.seats.iter().map(|(_, there)| there.as_ref());
        let mut numbers = sockets.map(|s| s.map(|(n, _)| *n));
        numbers.position(|n| n == Some(number))
    }

    fn left(&mut self, number: usize) {
        if self.host.as_ref().is_some_and(|h| h.0 == number) {
            self.host = None;
            self.to_all(&[2, 0]);
        } else if let Some(seat) = self.seat(number) {
            self.seats[seat].1 = None;
            self.to_host(vec![2, seat as u8]);
        }
    }
}

fn rooms(told: &Receiver<To>, late: Duration) {
    let mut rooms: HashMap<String, Room> = HashMap::new();
    let mut at: HashMap<usize, String> = HashMap::new();
    for news in told {
        let number = match &news {
            To::Came(who, _) => {
                at.insert(who.number, who.room.clone());
                who.number
            }
            To::Frame(number, _) | To::Left(number) => *number,
        };
        let room = rooms.entry(at[&number].clone()).or_insert_with(|| Room {
            late,
            ..Room::default()
        });
        match news {
            To::Came(who, end) => room.came(who, end),
            To::Frame(number, f) => room.frame(number, &f),
            To::Left(number) => room.left(number),
        }
    }
}

fn end(mut socket: WebSocket<TcpStream>, who: Caller, tell: &Sender<To>) {
    let (out, to_send) = channel();
    let turn = Some(Duration::from_millis(1));
    socket.get_ref().set_read_timeout(turn).unwrap();
    let number = who.number;
    tell.send(To::Came(who, out)).unwrap();
    loop {
        for f in to_send.try_iter() {
            let _ = match f {
                Out::Frame(f) => socket.send(Message::binary(f)),
                Out::Close(code) => socket.close(Some(CloseFrame {
                    code: code.into(),
                    reason: "".into(),
                })),
            };
        }
        match socket.read() {
            Ok(Message::Binary(b)) => tell.send(To::Frame(number, b.to_vec())).unwrap(),
            Ok(Message::Text(_)) => {
                let _ = socket.send(Message::text("pong"));
            }
            Err(Error::Io(e))
                if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Ok(_) => {}
            Err(_) => break,
        }
    }
    let _ = tell.send(To::Left(number));
}
