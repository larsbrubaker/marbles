//! Party night: what it deals, how the points add up, whose pick it is, and a whole one played by
//! the real session.

use marbles::mode::Mode;
use marbles::night::{Part, ROUNDS};
use marbles::run::{Action, Session, Stage};

const DT: f32 = 1.0 / 60.0;

fn begin(here: &[usize], seed: u64) -> Session {
    let mut s = Session::new();
    s.act(Action::Together);
    s.gather(here);
    s.start_night(here, seed);
    s
}

/// Waits out the card and gives everyone these places.
fn play(s: &mut Session, here: &[usize], places: &[usize]) {
    let mut frames = 0;
    while s.night.as_ref().unwrap().part == Part::Card {
        s.night_on(DT, here);
        frames += 1;
        assert!(frames < 600, "the card never goes");
    }
    assert_eq!(s.stage, Stage::Play);
    for (seat, place) in s.seats.iter_mut().filter(|x| !x.bot).zip(places) {
        seat.place = Some(*place);
    }
    s.stage = Stage::Done;
    s.stage_age = 60.0;
    s.night_on(DT, here);
}

fn points(s: &Session) -> Vec<(usize, u32)> {
    s.night.as_ref().unwrap().points.clone()
}

#[test]
fn whoever_is_last_picks_and_the_last_round_counts_double() {
    let here = [0, 1, 4];
    let mut s = begin(&here, 7);
    let night = s.night.as_ref().unwrap();
    assert_eq!((night.part, night.round()), (Part::Card, 1));
    assert_eq!(s.stage, Stage::Lobby);
    play(&mut s, &here, &[0, 2, 1]);
    assert_eq!(points(&s), [(0, 3), (1, 1), (4, 2)]);
    for round in 2..=ROUNDS {
        let Part::Pick(who, offer) = s.night.as_ref().unwrap().part else {
            panic!("nobody picks round {round}")
        };
        assert_eq!(who, 1);
        // Nobody else may, nor anything that is not on offer.
        assert!(!s.pick_round(0, offer[0], &here));
        assert!(!s.pick_round(1, Mode::Level(3), &here));
        assert!(s.pick_round(1, offer[1], &here));
        assert_eq!(s.mode, offer[1]);
        play(&mut s, &here, &[0, 2, 1]);
    }
    let night = s.night.as_ref().unwrap();
    assert_eq!(night.part, Part::Over);
    // Six rounds' worth: the last counted twice.
    assert_eq!(points(&s), [(0, 18), (1, 6), (4, 12)]);
    assert_eq!(night.best(), [0]);
}

#[test]
fn the_same_place_is_the_same_points_and_the_unfinished_are_last() {
    let here = [0, 1, 2, 3];
    let mut s = begin(&here, 1);
    // Two teams.
    play(&mut s, &here, &[0, 1, 0, 1]);
    assert_eq!(points(&s), [(0, 4), (1, 2), (2, 4), (3, 2)]);
}

#[test]
fn it_never_deals_a_game_twice_or_one_that_does_not_fit() {
    for seed in 0..200 {
        for here in [&[0, 1][..], &[0, 1, 2]] {
            let mut s = begin(here, seed);
            for _ in 1..ROUNDS {
                play(&mut s, here, &[0, 1, 2]);
                let night = s.night.as_ref().unwrap();
                let Part::Pick(who, offer) = night.part else {
                    panic!("no pick")
                };
                for (i, mode) in offer.iter().enumerate() {
                    assert!(!night.played.contains(mode) && !offer[..i].contains(mode));
                    assert!(here.len() > 2 || *mode != Mode::Fuse);
                }
                assert!(s.pick_round(who, offer[seed as usize % 3], here));
            }
        }
    }
}

#[test]
fn a_night_goes_on_without_whoever_leaves() {
    let here = [0, 1, 2];
    let mut s = begin(&here, 3);
    play(&mut s, &here, &[0, 1, 2]);
    let pick = |s: &Session| match s.night.as_ref().unwrap().part {
        Part::Pick(who, _) => who,
        other => panic!("{other:?}"),
    };
    assert_eq!(pick(&s), 2);
    // It is the next one's to pick; and if they never do, it is dealt.
    s.night_on(DT, &here[..2]);
    assert_eq!(pick(&s), 1);
    for _ in 0..60 * 30 {
        s.night_on(DT, &here[..2]);
        if s.night.as_ref().unwrap().part == Part::Card {
            break;
        }
    }
    assert_eq!(s.night.as_ref().unwrap().round(), 2);
    // With nobody here it waits.
    for _ in 0..60 * 30 {
        s.night_on(DT, &[]);
    }
    assert_eq!(s.night.as_ref().unwrap().part, Part::Card);
    // Someone who came late has points from then on, and choosing a game ends the night.
    play(&mut s, &[0, 1, 5], &[2, 1, 0]);
    assert_eq!(points(&s), [(0, 4), (1, 4), (2, 1), (5, 3)]);
    s.act(Action::Mode(Mode::Knockout));
    assert!(s.night.is_none());
}

/// A night whose first round is a race, under way.
fn racing(here: &[usize]) -> Session {
    let mut s = (0..99)
        .map(|seed| begin(here, seed))
        .find(|s| s.mode.is_race())
        .unwrap();
    while s.night.as_ref().unwrap().part == Part::Card {
        s.night_on(DT, here);
    }
    s
}

/// Frames until the round is over, two minutes at the most.
fn frames(s: &mut Session, here: &[usize], most: f32) -> bool {
    (0..(most / DT) as u32).any(|_| {
        s.advance(DT, &[], None, glam::Vec2::new(800.0, 400.0));
        s.night_on(DT, here);
        s.night.as_ref().unwrap().part != Part::Round
    })
}

#[test]
fn a_race_does_not_wait_for_ever_for_whoever_is_idle() {
    let here = [0, 1, 2];
    let mut s = racing(&here);
    assert!(!frames(&mut s, &here, 10.0));
    s.seats[1].place = Some(0);
    assert!(
        !frames(&mut s, &here, 10.0),
        "the rest had no time to come in"
    );
    assert!(frames(&mut s, &here, 40.0));
    // First is first, and the two who never came in share the rest.
    assert_eq!(points(&s), [(0, 2), (1, 3), (2, 2)]);
    // And if nobody ever comes in.
    let mut s = racing(&here);
    assert!(frames(&mut s, &here, 300.0));
}

#[test]
fn a_round_everybody_in_it_has_left_is_over() {
    let here = [0, 1];
    let mut s = racing(&here);
    for seat in &mut s.seats {
        seat.away = true;
    }
    assert!(frames(&mut s, &[5], 10.0));
}

#[test]
fn a_night_under_way_is_not_begun_again() {
    let here = [0, 1, 2];
    let mut s = begin(&here, 3);
    play(&mut s, &here, &[0, 1, 2]);
    let was = points(&s);
    s.start_night(&here, 9);
    assert_eq!(points(&s), was);
}

#[test]
fn it_takes_two() {
    assert!(begin(&[0], 1).night.is_none());
}
