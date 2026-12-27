//! The host goes in the middle of a game, and a friend's device goes on with it.

mod devices;

use devices::{game, play, still, wild, Game};
use gfg_net::friend::Standing;
use marbles::mode::Mode;
use marbles::night::Part;
use marbles::run::{Action, Session, Stage, HZ};

fn tick(s: &Session) -> u32 {
    s.sim.state(0).tick
}

/// Runs until the new host lets the game go on.
fn until_it_goes_on(game: &mut Game) -> u32 {
    let mut ticks = 0;
    while game.hosting.count().is_some() {
        game.run(1, wild);
        ticks += 1;
        assert!(ticks < HZ * 5, "it never goes on");
    }
    ticks
}

#[test]
fn the_game_goes_on_where_it_was_for_everyone() {
    let more = [
        Mode::Level(0),
        Mode::Level(41),
        Mode::Tether(1),
        Mode::Big(0),
    ];
    for (i, mode) in Mode::ALL.into_iter().chain(more).enumerate() {
        let mut game = game(&[1, 4, 6]);
        play(&mut game, mode);
        game.run(HZ * 7, wild);
        let before = tick(&game.host);
        let scores = game.host.bout.scores.clone();
        // Some of what the last host said never came, and more of it to some than to others.
        game.friends[i % 3].down.dead = true;
        game.run(i as u32 % 5, wild);
        game.friends[i % 3].down.dead = false;
        game.go_on_with([1, 4, 6][i % 2], i as u32 % 9);
        let paused = until_it_goes_on(&mut game);
        assert!(paused > HZ * 2, "{mode:?}: no warning");
        assert!(paused < HZ * 4, "{mode:?}: {paused} ticks");
        let now = tick(&game.host);
        assert!(now + 60 > before, "{mode:?}: {now} is long before {before}");
        assert_eq!(scores.len(), game.host.bout.scores.len());
        for _ in 0..6 {
            game.run(HZ, wild);
            assert!(game.all_along(), "{mode:?}: a device went its own way");
        }
        for d in &game.friends {
            assert!(!d.friend.is_stuck(), "{mode:?}");
            assert!(tick(&d.shown).abs_diff(tick(&game.host)) < 40, "{mode:?}");
            assert!(d.friend.count().is_none());
        }
        // Whoever left is not waited for, and the rest are.
        for s in game.host.seats.iter().filter(|s| !s.bot) {
            assert_eq!(s.away, s.color == 0, "{mode:?}: {}", s.color);
        }
    }
}

#[test]
fn whoever_goes_on_with_it_keeps_the_music_as_they_had_it() {
    for music in [None, Some(false), Some(true)] {
        let mut game = game(&[1, 2]);
        game.friends[0].shown.music = music;
        play(&mut game, Mode::default());
        game.run(HZ * 4, wild);
        game.go_on_with(1, 0);
        until_it_goes_on(&mut game);
        assert_eq!(game.host.music, music);
    }
}

#[test]
fn whoever_misses_the_end_of_the_count_plays_on() {
    let mut game = game(&[1, 2]);
    play(&mut game, Mode::default());
    game.run(HZ * 4, wild);
    game.go_on_with(1, 5);
    while game.hosting.count() != Some(1) {
        game.run(1, wild);
    }
    // Their connection drops as it ends, and comes back.
    game.run(20, wild);
    let two = |game: &mut Game, dead| {
        game.friends[0].down.dead = dead;
        game.friends[0].up.dead = dead;
        if dead {
            game.hosting.went(2);
        }
    };
    two(&mut game, true);
    game.run(HZ, wild);
    assert!(game.hosting.count().is_none());
    two(&mut game, false);
    game.run(HZ * 4, wild);
    assert_eq!(game.friends[0].friend.count(), None);
    assert!(game.host.seats.iter().all(|s| s.away == (s.color == 0)));
    assert!(tick(&game.friends[0].shown).abs_diff(tick(&game.host)) < 40);
}

#[test]
fn what_somebody_else_knew_of_it_is_not_lost() {
    let mut game = game(&[1, 2, 3]);
    play(&mut game, Mode::Knockout);
    game.run(HZ * 5, wild);
    // The next host has missed most of a second that the others have.
    game.friends[0].down.dead = true;
    game.run(50, wild);
    let most = tick(&game.friends[1].shown);
    game.go_on_with(1, 0);
    assert!(tick(&game.host) + 30 < most);
    until_it_goes_on(&mut game);
    assert!(
        tick(&game.host) + 25 > most,
        "{} of {most}",
        tick(&game.host)
    );
    game.run(HZ * 4, wild);
    assert!(game.all_along());
}

#[test]
fn the_first_host_comes_back_as_a_friend_with_their_own_marble() {
    let mut game = game(&[1, 2]);
    play(&mut game, Mode::default());
    game.run(HZ * 5, wild);
    game.go_on_with(2, 5);
    until_it_goes_on(&mut game);
    game.run(HZ * 2, wild);
    game.join(0);
    game.run(HZ * 4, wild);
    assert!(game.all_along());
    let first = game.friends.iter().find(|d| d.color == 0).unwrap();
    assert_eq!(first.friend.standing, Standing::Playing);
    assert!(tick(&first.shown).abs_diff(tick(&game.host)) < 40);
    assert!(game.host.seats.iter().all(|s| !s.away));
    // And if the second goes too, they may well go on with it.
    game.go_on_with(0, 5);
    until_it_goes_on(&mut game);
    game.run(HZ * 3, wild);
    assert!(game.all_along());
    play(&mut game, Mode::Paint);
    game.run(HZ * 5, wild);
    assert!(game.all_along());
    assert_eq!(game.host.seats.iter().filter(|s| !s.bot).count(), 2);
}

#[test]
fn whoever_looks_on_can_go_on_with_it_too() {
    let mut game = game(&[1, 2]);
    play(&mut game, Mode::Paint);
    game.run(HZ * 3, wild);
    game.join(5);
    game.run(HZ * 3, wild);
    assert_eq!(game.friends[2].friend.standing, Standing::Watching);
    game.go_on_with(5, 5);
    until_it_goes_on(&mut game);
    game.run(HZ * 3, wild);
    assert!(game.all_along() && game.host.net.watching);
    play(&mut game, Mode::Knockout);
    game.run(HZ * 4, wild);
    assert!(game.all_along() && !game.host.net.watching);
}

#[test]
fn between_games_it_is_only_another_host() {
    let mut game = game(&[1, 2]);
    // In the lobby.
    game.go_on_with(1, 5);
    game.run(HZ * 3, |_, _| still());
    assert!(game.all_along() && game.hosting.count().is_none());
    assert_eq!(game.host.seats.len(), 2);
    // And behind a result, which stays up.
    game.join(0);
    play(&mut game, Mode::Paint);
    while game.host.stage != Stage::Done {
        game.run(10, wild);
    }
    game.run(HZ, |_, _| still());
    game.go_on_with(2, 5);
    game.run(HZ * 3, |_, _| still());
    assert_eq!(game.host.stage, Stage::Done);
    assert!(game.friends.iter().all(|d| d.shown.stage == Stage::Done));
    play(&mut game, Mode::Knockout);
    game.run(HZ * 4, wild);
    assert!(game.all_along());
}

#[test]
fn a_party_night_is_the_same_for_everyone_and_outlives_its_host() {
    let mut game = game(&[1, 2]);
    game.host.start_night(&[0, 1, 2], 5);
    let mut rounds = 0;
    let mut changed = false;
    let mut ticks = 0;
    loop {
        game.run(1, wild);
        ticks += 1;
        assert!(ticks < HZ * 60 * 40, "it never ends");
        if ticks % 50 != 0 || game.hosting.count().is_some() {
            continue;
        }
        let night = game.host.night.clone().expect("a night");
        match night.part {
            Part::Round if rounds < night.round() => {
                rounds = night.round();
                assert!(game.all_along());
            }
            Part::Round if rounds == 2 && !changed && game.host.sim.state(0).tick > 400 => {
                changed = true;
                game.go_on_with(1, 4);
            }
            Part::Pick(who, offer) if night.age > 1.0 => {
                for d in &game.friends {
                    let theirs = d.shown.night.as_ref().expect("theirs");
                    assert_eq!((theirs.part, &theirs.points), (night.part, &night.points));
                }
                let here = game.hosting.colors();
                assert!(game.host.pick_round(who, offer[0], &here));
            }
            Part::Over => break,
            _ => {}
        }
    }
    assert_eq!((rounds, changed), (5, true));
    let night = game.host.night.clone().unwrap();
    game.run(HZ, |_, _| still());
    for d in &game.friends {
        assert_eq!(d.shown.night.as_ref().unwrap().points, night.points);
    }
    // Somebody has points from before the host went.
    assert!(night.points.iter().any(|p| p.0 == 0 && p.1 > 0));
    game.host.act(Action::Mode(Mode::Paint));
    game.run(HZ, |_, _| still());
    assert!(game.friends.iter().all(|d| d.shown.night.is_none()));
}
