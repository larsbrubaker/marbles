# Marbles

[![Six glass marbles on a toy-box course of maple and brass, a red hammer swinging behind them](readme_hero.jpg)](https://gf.games/play/marbles/)

**[Play it now](https://gf.games/play/marbles/)**: click the picture. Nothing to install.
Or **[download it](https://github.com/larsbrubaker/marbles/releases/latest)** for Windows, macOS or Linux.

> Part of the [rust-apps](https://github.com/larsbrubaker/rust-apps) suite — a collection of Rust graphics and geometry libraries by Lars Brubaker.

Glass marbles on toy-box courses, after Marble Madness. The games so far:

- **Levels**: forty-eight long, gentle roads through the six worlds, one to four hundred metres each,
  with a checkpoint at nearly every turn. Finished levels and best times are kept on your device.
  Each is a few hundred bytes of text in `marbles/levels/` (`marbles/src/level.rs` says what the
  lines mean), and a test rolls every one to its finish.
- **Race**, alone against the clock or up to eight against each other, on six courses, each a
  world with one rule and with a safe and a bold way round: Timber Run (wood grips), Tin Works (the
  floor moves), Flipper Alley (everything bounces you), Glasshouse (glass slides), Jelly Pier
  (jelly throws you) and Magnet Loop (steel holds you, up walls and round loops). On one big screen up
  to four have a picture each; five or more share one, and a bubble carries whoever falls far behind
  back to the pack.
- **Knockout**, up to eight in one arena whose floor falls away: a point for each marble you knock
  off, two for being the last one rolling, first to ten. Whoever falls comes back as a gremlin over the arena, with a bump, a pot of grease, a wind-up crab, a tile to drop and a bell to ring, and
  still scores. Alone, you play three bots.

Alone on a race or a level, the pale marble beside you is your own best run of it.

Steer on the phone or desktop you play on, or put the game on a big screen and use phones as the
controllers, one or many. Play it at [gf.games](https://gf.games/play/marbles/); the plan for more
is `Docs/marbles` in the GreatFriendsGames repo.

## Play it

```bash
cargo run
```

opens the desktop game. Pick **Stick** or **Swipe** and drag with the mouse, or steer with the
arrow keys or a gamepad. Hold the red button to brake; let go once it is hot to burst away.
Tilt needs a phone: play there, or use one as the controller. Each world has its own tune, written as a few lines
of text and played by plain waves, as every sound is; "Music: on" at the foot of
the opening screen turns it off, and it stays off.

In Knockout a token comes up now and then. Roll over it and your marble is steel (heavy), rubber (its
burst is a hop, even over a hole), a ghost (marbles pass through it) or a magnet (it drags the others)
for eight seconds.

In **Short Fuse** one marble is lit: touch someone and it is theirs. You hear the beat quicken but
never see how long is left. When it goes off, everyone still in gets a point; the last one in gets two
more. First to ten.

In **Wet Paint** your marble leaves its colour wherever it rolls. Your own paint is fast, everyone
else's is sticky, and a burst splashes wide. The most floor after ninety seconds wins.

In **Tethered** everyone is on one elastic cord (more than four are on two). If one goes over the edge, the others brake and hold
them; if one is lost, all go back to the last checkpoint. The clock stops when the last is through the
ring. Alone you steer both ends. It has three courses of its own (`marbles/levels/tether.txt`).

In **The Big One** everyone pushes one enormous ball up a hill to its cradle. It rolls back on a slope,
so some hold it, but once it is on a flat deck posts come up behind it. Where a bridge is shut, someone
runs ahead over the plank and rolls on the button. Down some climbs come wooden balls to be met before
they knock it back. The fewer push it the lighter it is, so one can do it alone. It has three hills
(`marbles/src/hill.rs`).

In **Core Heist** two teams each have a golden core. Touch theirs and it hangs on you by a beam: drag
it to your own ring for a point, first to three. A hard hit breaks the beam, and touching your own
loose core sends it home. In **Football** the big ball goes in their net, and a burst is a shot. Both
last three minutes, bots make up the teams, and the marble is your team's colour with a band in yours.

Once you are out of a round of Knockout, steer your gremlin the same way; the button plays the trick
it names whenever it is gold.

**Games** on the menu (or M) opens the board of every game.

**Use phones** (or T) opens a room and shows a code, for one player or eight. Each points their
phone's camera at it, picks tilt, swipe or stick, and rolls about until someone presses START. The
phones can change the game there too, and a player alone can start over from theirs at any time. On
the big screen Enter starts too, R starts over, M changes the game and Escape leaves. The phones join through the
relay on greatfriendsgames.com. If the marbles feel heavy there, press **Test the TV** in the room: everyone
taps along with a lamp, and it says how late the picture is. `MARBLES_SITE=http://localhost:8787` names another relay, such as the
site's own `wrangler dev`. `web/serve.py` has no relay, so there it stays at "Opening a room".

**With friends** (or F) is for people who are not in the room: each plays on their own screen, from
anywhere. Pick how you steer, then send the link or show the code; up to eight can come in, and any
of them can start or change the game. Every device runs the whole game itself and is sent only what
everyone pressed, so your own marble answers at once and a match is about 2 KB a second. What is
lost on the way is sent again, and whoever drops out or loads the page again catches up with the
game they were in; someone new looks on, and plays from the next one. If whoever opened the game
leaves, or their phone is locked, a friend's device goes on with it after a count of three.

The two go together: FRIENDS AFAR in a big screen's lobby is a link for people who are not in the
room, and they play along with the phones there. Then the big screen has to stay.

**Party night** (PARTY on a phone, or P on the big screen, with two or more in) is five rounds of
different games. A card says what is next, everyone gets points for their place, and whoever is last
picks the next round from three. The last round counts double. Friends online have it too.

In a browser, or on a phone on the same Wi-Fi (needs `wasm-pack` and `bun`):

```bash
web/build.sh
python3 web/serve.py
```

It prints the two addresses. A phone gives its tilt sensor only to an https page, so the server
makes its own certificate and the phone warns about it once. "Time this device" on the menu says
how many frames a second it draws and what the physics costs. Add `?webgl` to the address to run
without WebGPU, as older phones do.

## Play it from an AI client

```bash
cargo run -p marbles-mcp
```

serves the game over the Model Context Protocol at `http://127.0.0.1:47810/mcp` (`.mcp.json`
names it). Time stands still between calls: a client steers up to eight marbles, runs any number
of ticks, and gets back any player's screen, the split screen, or a player's phone controller
(`pad0`...) as pictures. `party` does the same with real phones: it opens a room through a site's
relay, brings controllers and friends into it, and shows what each one shows (`phone0`...).
`friend` brings one more, late.

## What is where

| Crate | What it is |
| --- | --- |
| `marbles` | The game: course and arena, simulation, bots, steering, camera, lettering, and both ends of a party: the big screen (`party`, `lobby`) and the phone (`controller`). No window, no browser. |
| `marbles-sound` | What every sound is made of, and the synthesiser that makes them on a desktop. |
| `marbles-native` | A desktop window round it, with sound; it keeps times, ghosts and the music's switch in a `marbles` folder among your own application data. |
| `marbles-web`, `web/` | A browser round it, with sound; the page, its build and its server. |
| `marbles-mcp` | The game with no window, for AI clients. |

It is drawn by `gfg-toy`, and its phones joined by `gfg-pad` ([GFG-Engine](https://github.com/larsbrubaker/GFG-Engine)), and simulated
by [box3d-rust](https://github.com/larsbrubaker/box3d-rust). Clone these beside this repository,
all in one folder:

```bash
for r in marbles GFG-Engine box3d-rust agg-gui agg-rust tess2-rust; do git clone https://github.com/larsbrubaker/$r.git; done
```

`scripts/gates.sh` is every check; it needs `node` too, to see that a browser's wasm plays every
game to the same last bit as this machine, which friends online depend on. The lettering is Titan One (SIL Open Font License, beside it).
The first prototype (Rapier, a phone tilt controller over WebRTC and peerjs) is in this
repository's history up to `715289d`.
