//! The least relay that speaks the site's frames (Docs/PLATFORM.md, section 5b, in
//! GreatFriendsGames), on this machine, for tests of both kinds of room; the site has its own
//! tests of the real one.

use std::collections::HashMap;
use std::io::ErrorKind;
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread;
use std::time::Duration;

use tungstenite::handshake::server::{Request, Response};
use tungstenite::{Error, Message, WebSocket};

enum To {
    Came(Option<usize>, Sender<Vec<u8>>),
    Frame(Option<usize>, Vec<u8>),
    Left(Option<usize>),
}

/// Starts the relay and gives its address. None is the game, Some a phone's seat.
pub fn relay() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let site = format!("http://{}", listener.local_addr().unwrap());
    let (tell, told) = channel();
    thread::spawn(move || room(&told));
    thread::spawn(move || {
        let mut seats = 0;
        for stream in listener.incoming().flatten() {
            let mut address = String::new();
            #[allow(clippy::result_large_err)] // tungstenite's own signature
            let look = |r: &Request, response: Response| {
                address = r.uri().to_string();
                Ok(response)
            };
            let socket = tungstenite::accept_hdr(stream, look).unwrap();
            let who = address.contains("role=pad").then(|| {
                seats += 1;
                seats - 1
            });
            let tell = tell.clone();
            thread::spawn(move || end(socket, who, &tell));
        }
    });
    site
}

fn room(told: &Receiver<To>) {
    let mut ends: HashMap<Option<usize>, Sender<Vec<u8>>> = HashMap::new();
    for news in told {
        let say = |to: Option<usize>, frame: Vec<u8>| {
            if let Some(end) = ends.get(&to) {
                let _ = end.send(frame);
            }
        };
        match news {
            To::Came(who, end) => {
                if let Some(seat) = who {
                    let _ = end.send(vec![1, seat as u8, u8::from(ends.contains_key(&None))]);
                    say(None, vec![1, seat as u8]);
                } else {
                    for seat in ends.keys().flatten() {
                        let _ = end.send(vec![1, *seat as u8]);
                        say(Some(*seat), vec![2, 1]);
                    }
                }
                ends.insert(who, end);
            }
            To::Frame(Some(seat), f) => say(None, [&[0, seat as u8], &f[1..]].concat()),
            To::Frame(None, f) if f[0] == 0 => {
                say(Some(usize::from(f[1])), [&[0], &f[2..]].concat());
            }
            To::Frame(None, _) => {}
            To::Left(who) => {
                ends.remove(&who);
                if let Some(seat) = who {
                    if let Some(end) = ends.get(&None) {
                        let _ = end.send(vec![2, seat as u8]);
                    }
                } else {
                    for end in ends.values() {
                        let _ = end.send(vec![2, 0]);
                    }
                }
            }
        }
    }
}

fn end(mut socket: WebSocket<TcpStream>, who: Option<usize>, tell: &Sender<To>) {
    let (out, to_send) = channel();
    let turn = Some(Duration::from_millis(1));
    socket.get_ref().set_read_timeout(turn).unwrap();
    tell.send(To::Came(who, out)).unwrap();
    loop {
        for f in to_send.try_iter() {
            let _ = socket.send(Message::binary(f));
        }
        match socket.read() {
            Ok(Message::Binary(b)) => tell.send(To::Frame(who, b.to_vec())).unwrap(),
            Ok(Message::Text(_)) => socket.send(Message::text("pong")).unwrap(),
            Err(Error::Io(e))
                if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Ok(_) => {}
            Err(_) => break,
        }
    }
    let _ = tell.send(To::Left(who));
}
