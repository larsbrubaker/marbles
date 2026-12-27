//! The Knockout arena as data: a floor of maple hexagons that falls away from the rim inward.
//! When each tile goes is worked out from the round's number alone, so every machine drops the
//! same tiles on the same ticks, and nothing about the floor has to be saved or sent.

use glam::{Vec2, Vec3};

/// The height of the floor's top.
pub const TOP: f32 = 5.0;
/// A tile's middle to its corner.
pub const TILE: f32 = 0.76;
pub const THICK: f32 = 0.5;
/// Rings of tiles round the middle one.
pub const RINGS: i32 = 4;
/// Ticks a tile shows red and shakes before it goes.
pub const WARNING: u32 = 120;
/// Below this a marble is out.
pub const OUT: f32 = TOP - 1.6;

/// cos 30°: written out, so no machine's own trigonometry is asked.
const C30: f32 = 0.866_025_4;
/// Middle to middle of two tiles that touch.
pub const ACROSS: f32 = 2.0 * C30 * TILE;
/// For each ring from the middle out: when its first tile goes and its last, seconds after GO.
const GOES: [(u32, u32); RINGS as usize + 1] = [(48, 48), (39, 43), (29, 35), (17, 26), (5, 14)];

/// The way to each neighbour: `SIDES[k]` is over the edge from corner `k` to the next.
const SIDES: [(i32, i32); 6] = [(0, 1), (-1, 1), (-1, 0), (0, -1), (1, -1), (1, 0)];

pub const CELLS: usize = ((2 * RINGS + 1) * (2 * RINGS + 1)) as usize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tile {
    pub q: i32,
    pub r: i32,
}

impl Tile {
    pub fn ring(self) -> i32 {
        self.q.abs().max(self.r.abs()).max((self.q + self.r).abs())
    }

    pub fn middle(self) -> Vec2 {
        Vec2::new(
            ACROSS * (self.q as f32 + self.r as f32 / 2.0),
            1.5 * TILE * self.r as f32,
        )
    }

    /// The tick after GO at which it falls.
    pub fn goes(self, round: u32) -> u32 {
        let ring = self.ring();
        let (first, last) = GOES[ring as usize];
        let many = (ring * 6).max(1) as u32;
        // Its place in its ring's shuffled order: how many of the ring come before it.
        let own = self.lot(round);
        let before = tiles()
            .filter(|t| t.ring() == ring && (t.lot(round), t.q, t.r) < (own, self.q, self.r))
            .count() as u32;
        60 * first + 60 * (last - first) * before / (many - 1).max(1)
    }

    /// Its own number, for a table of them all: below `CELLS`.
    pub fn cell(self) -> usize {
        ((self.q + RINGS) * (2 * RINGS + 1) + self.r + RINGS) as usize
    }

    /// A number drawn for it this round.
    fn lot(self, round: u32) -> u32 {
        let mut x =
            round.wrapping_mul(0x9E37_79B9) ^ ((self.q + 8) as u32 * 31 + (self.r + 8) as u32);
        for _ in 0..3 {
            x = (x ^ (x >> 15)).wrapping_mul(0x2C1B_3C6D);
        }
        x ^ (x >> 13)
    }
}

pub fn tiles() -> impl Iterator<Item = Tile> {
    let all = -RINGS..=RINGS;
    all.clone()
        .flat_map(move |r| all.clone().map(move |q| Tile { q, r }))
        .filter(|t| t.ring() <= RINGS)
}

/// A tile's corners about its middle, counter-clockwise.
pub fn corners() -> [Vec2; 6] {
    [
        (C30, 0.5),
        (0.0, 1.0),
        (-C30, 0.5),
        (-C30, -0.5),
        (0.0, -1.0),
        (C30, -0.5),
    ]
    .map(|(x, y)| Vec2::new(x, y) * TILE)
}

/// Its `k`th corner.
pub fn corner(k: usize) -> Vec2 {
    corners()[k % 6]
}

/// The tile under a point, if any is.
pub fn under(at: Vec2) -> Option<Tile> {
    let far = |t: &Tile| t.middle().distance_squared(at);
    // Only the two tiles either side of it, in the two rows either side, can be near enough.
    let row = (at.y / (1.5 * TILE)).floor() as i32;
    let near = [row, row + 1].into_iter().flat_map(|r| {
        let q = (at.x / ACROSS - r as f32 / 2.0).floor() as i32;
        [Tile { q, r }, Tile { q: q + 1, r }]
    });
    near.filter(|t| t.ring() <= RINGS)
        .min_by(|a, b| far(a).total_cmp(&far(b)))
        .filter(|t| far(t) < TILE * TILE)
}

/// How far the tiles that stay at least `ticks` more reach from the middle, at tick `since`.
pub fn reach(round: u32, since: u32, ticks: u32) -> f32 {
    tiles()
        .filter(|t| t.goes(round) > since + ticks)
        .map(|t| t.middle().length())
        .fold(0.0, f32::max)
}

/// The posts' feet, on six tiles of the second ring; each goes with its tile.
pub fn posts() -> impl Iterator<Item = Tile> {
    SIDES.into_iter().enumerate().map(|(k, (q, r))| {
        let (q2, r2) = SIDES[(k + 1) % 6];
        Tile {
            q: q + q2,
            r: r + r2,
        }
    })
}

/// The floor's triangles while `stands` says which tiles are there. Tiles share corners, and only
/// an edge with nothing beyond it has a wall, so a marble crosses the joints without a knock.
pub fn floor(stands: impl Fn(Tile) -> bool) -> Vec<[Vec3; 3]> {
    let mut out = Vec::new();
    let down = Vec3::Z * THICK;
    for t in tiles().filter(|t| stands(*t)) {
        let middle = t.middle().extend(TOP);
        let around = corners().map(|c| (t.middle() + c).extend(TOP));
        for (k, (q, r)) in SIDES.into_iter().enumerate() {
            let (a, b) = (around[k], around[(k + 1) % 6]);
            out.push([middle, a, b]);
            let beyond = Tile {
                q: t.q + q,
                r: t.r + r,
            };
            if beyond.ring() > RINGS || !stands(beyond) {
                out.push([a, a - down, b - down]);
                out.push([a, b - down, b]);
            }
        }
    }
    out
}

/// Where marble `i` of `players` starts: evenly round the third ring, clear of the posts.
pub fn start(i: usize, players: usize) -> Vec2 {
    // The eighths of a circle, from the diagonal nearest the camera's left.
    const D: f32 = std::f32::consts::FRAC_1_SQRT_2;
    const WAYS: [(f32, f32); 8] = [
        (-D, D),
        (D, -D),
        (-D, -D),
        (D, D),
        (0.0, 1.0),
        (0.0, -1.0),
        (-1.0, 0.0),
        (1.0, 0.0),
    ];
    const THIRDS: [(f32, f32); 3] = [(-1.0, 0.0), (0.5, C30), (0.5, -C30)];
    const SIXTHS: [(f32, f32); 6] = [
        (-1.0, 0.0),
        (1.0, 0.0),
        (0.5, C30),
        (-0.5, -C30),
        (-0.5, C30),
        (0.5, -C30),
    ];
    let way = match players {
        3 => THIRDS[i % 3],
        5 | 6 => SIXTHS[i % 6],
        _ => WAYS[i % 8],
    };
    Vec2::from(way) * 3.6
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tile_goes_once_from_the_rim_inward() {
        assert_eq!(tiles().count(), 61);
        for round in 0..20 {
            for t in tiles() {
                let (first, last) = GOES[t.ring() as usize];
                assert!((60 * first..=60 * last).contains(&t.goes(round)));
            }
        }
        let order = |round| tiles().map(|t| t.goes(round)).collect::<Vec<_>>();
        assert_ne!(order(0), order(1), "each round falls its own way");
        // Nobody hides on the last tile.
        assert_eq!(reach(3, 60 * 48, 0), 0.0);
        assert!(reach(3, 0, 0) > 5.0);
    }

    #[test]
    fn the_tile_under_a_point_is_the_nearest() {
        for i in 0..140 * 140 {
            let at = Vec2::new((i % 140) as f32, (i / 140) as f32) * 0.1031 - Vec2::splat(7.2);
            let far = |t: &Tile| t.middle().distance(at);
            let nearest = tiles().min_by(|a, b| far(a).total_cmp(&far(b)));
            assert_eq!(under(at), nearest.filter(|t| far(t) < TILE), "{at}");
        }
    }

    #[test]
    fn nobody_starts_on_a_post_or_another_marble() {
        for players in 1..=8 {
            for i in 0..players {
                let at = start(i, players);
                assert!(
                    under(at).is_some_and(|t| t.ring() <= 3),
                    "{players}: {i} at {at}"
                );
                assert!(posts().all(|p| p.middle().distance(at) > 0.75));
                assert!((0..i).all(|k| start(k, players).distance(at) > 1.0));
            }
        }
    }
}
