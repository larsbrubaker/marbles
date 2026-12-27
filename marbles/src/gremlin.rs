//! What a player does once they are out of a round of Knockout: they steer a gremlin over the
//! arena with the same stick, and the same button plays the trick it holds, wherever it hovers.
//! The tricks come round in turn, each after a rest. A marble that falls soon after one is that
//! player's doing, as if theirs had hit it. All of it runs in `sim`'s ticks, by its rules.

use box3d_rust::world::World;
use glam::{Vec2, Vec3};

use crate::arena::{self, Tile};
use crate::course::Toy;
use crate::sim::{Command, Event, Sim, DT, HZ};

/// Ticks a gremlin rests between tricks, and before its first.
pub const REST: u32 = HZ * 7 / 2;
const FIRST: u32 = HZ;
/// How fast it flies, m/s, and how far from the middle.
const FAST: f32 = 6.5;
const FAR: f32 = 6.2;
/// How far a bump reaches, and the speed it gives a marble right under it, m/s.
pub const BUMP: f32 = 1.7;
const THUMP: f32 = 5.0;
/// How many ticks grease lasts, and the share of its push a marble has there.
pub const SLICK: u32 = HZ * 6;
pub(crate) const GRIP: f32 = 0.2;
/// How many ticks a crab scuttles about, how far to each side, and for one round of it.
pub const WOUND: u32 = HZ * 9;
const REACH: f32 = 0.95;
const SCUTTLE: u32 = HZ * 5 / 2;
/// Ticks from a tile being picked to its fall.
const DROP: u32 = 75;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trick {
    Bump,
    Grease,
    Crab,
    Drop,
    /// Nothing but a din, and everyone's picture shaken.
    Bell,
}

impl Trick {
    pub const ALL: [Trick; 5] = [
        Trick::Bump,
        Trick::Grease,
        Trick::Crab,
        Trick::Drop,
        Trick::Bell,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Trick::Bump => "BUMP",
            Trick::Grease => "GREASE",
            Trick::Crab => "CRAB",
            Trick::Drop => "DROP",
            Trick::Bell => "BELL",
        }
    }

    fn next(self) -> Trick {
        Trick::ALL[(self as usize + 1) % Trick::ALL.len()]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gremlin {
    pub at: Vec2,
    pub trick: Trick,
    /// Ticks rested, up to `REST`: then the trick may be played.
    pub rested: u32,
    /// The button has been down since before it could be, or since the last trick.
    held: bool,
}

impl Gremlin {
    /// One for a marble that went off at `at`; `who` says which trick it has first.
    fn new(at: Vec2, who: usize) -> Gremlin {
        Gremlin {
            at: at.clamp_length_max(FAR),
            trick: Trick::ALL[who % Trick::ALL.len()],
            rested: REST - FIRST,
            held: true,
        }
    }

    pub fn is_ready(&self) -> bool {
        self.rested >= REST
    }
}

/// How many tiles one pot of grease covers.
const SPILL: usize = 3;

/// Greased tiles: whole ones, so what looks slippery is just what is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Patch {
    pub tiles: [Option<Tile>; SPILL],
    pub by: usize,
    /// The tick it was laid.
    pub laid: u32,
}

/// A wind-up crab let loose: it goes from side to side where it was put, and nips.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Nipper {
    pub toy: Toy,
    pub by: usize,
    /// The tick it was let loose.
    pub laid: u32,
}

/// What gremlins have left in the arena.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Mischief {
    pub patches: Vec<Patch>,
    pub crabs: Vec<Nipper>,
    /// Tiles picked to fall early: which, on what tick, and by whom.
    pub drops: Vec<(Tile, u32, usize)>,
}

impl Sim {
    /// The gremlin of a player who is out.
    pub fn gremlin(&self, who: usize) -> Option<&Gremlin> {
        self.state(who).gremlin.as_ref()
    }

    /// The greased patches, and how old each is in ticks.
    pub fn patches(&self) -> impl Iterator<Item = (Patch, u32)> + '_ {
        let floor = self.floor.as_ref();
        let all = floor.into_iter().flat_map(|f| &f.mischief.patches);
        all.map(|p| (*p, self.tick - p.laid))
    }

    /// The crabs let loose, and how old each is in ticks.
    pub fn crabs(&self) -> impl Iterator<Item = (Nipper, u32)> + '_ {
        let floor = self.floor.as_ref();
        let all = floor.into_iter().flat_map(|f| &f.mischief.crabs);
        all.map(|c| (*c, self.tick - c.laid))
    }

    /// Whether the floor is still there under the whole of a crab's round.
    fn has_room(&self, toy: &Toy) -> bool {
        let Toy::Crab {
            at, side, reach, ..
        } = *toy
        else {
            return false;
        };
        [-reach, 0.0, reach].into_iter().all(|out| {
            let under = arena::under(at.truncate() + side * out);
            under.is_some_and(|t| self.tile_left(t) > 0)
        })
    }

    /// A crab at the nearest spot to `at` with room for it.
    fn crab_near(&self, at: Vec2) -> Option<Toy> {
        let crab = |at: Vec2| Toy::Crab {
            at: at.extend(arena::TOP),
            side: Vec2::new(1.0, -1.0) * std::f32::consts::FRAC_1_SQRT_2,
            reach: REACH,
            ticks: SCUTTLE,
            // It begins in the middle.
            phase: SCUTTLE * 4 / 25,
        };
        let far = |spot: &Vec2| spot.distance_squared(at);
        let mut spots: Vec<Vec2> = arena::tiles().map(|t| t.middle()).collect();
        spots.sort_by(|a, b| far(a).total_cmp(&far(b)));
        let mut near = [at].into_iter().chain(spots).map(crab);
        near.find(|c| self.has_room(c))
    }

    /// Runs the crabs into whoever is in their way. One runs down, or goes once
    /// there is no floor for all of its round.
    fn nip(&mut self) {
        let crabs: Vec<(Nipper, u32)> = self.crabs().collect();
        let mut left = Vec::new();
        for (crab, age) in crabs {
            if age >= WOUND || !self.has_room(&crab.toy) {
                continue;
            }
            left.push(crab);
            for who in self.walloped(&crab.toy, age, None) {
                self.blame(who, crab.by);
            }
        }
        if let Some(floor) = &mut self.floor {
            floor.mischief.crabs = left;
        }
    }

    /// Whose grease a point is on.
    pub(crate) fn greased(&self, at: Vec2) -> Option<usize> {
        let tile = Some(arena::under(at)?);
        let mut on = self.patches().filter(|(p, _)| p.tiles.contains(&tile));
        on.next().map(|(p, _)| p.by)
    }

    /// Runs the arena's own part of a tick: old grease dries, and tiles whose time has come go.
    pub(crate) fn crumble(&mut self) {
        let tick = self.tick;
        self.nip();
        let Some(floor) = &mut self.floor else { return };
        floor.mischief.patches.retain(|p| tick - p.laid < SLICK);
        let going = floor.mischief.drops.iter().filter(|(_, at, _)| *at == tick);
        let going: Vec<(Tile, usize)> = going.map(|(t, _, by)| (*t, *by)).collect();
        for (tile, by) in going {
            for who in 0..self.players() {
                if arena::under(self.marble(who).at.truncate()) == Some(tile) {
                    self.blame(who, by);
                }
            }
        }
        let world: &mut World = &mut self.world;
        if let Some(floor) = &mut self.floor {
            floor.crumble(world, tick);
        }
        // Whoever rolls into a hole later fell to it too, unless they were knocked there.
        for who in 0..self.players() {
            let at = self.marble(who).at;
            if at.z >= arena::TOP || self.state(who).falling() || self.is_blamed(who) {
                continue;
            }
            let hole = arena::under(at.truncate())
                .and_then(|tile| self.floor.as_ref()?.hole_by(tile, tick));
            if let Some(by) = hole {
                self.blame(who, by);
            }
        }
    }

    /// Calls off what gremlins have begun, once a round is won: no more tiles go by their doing,
    /// and the floor is dry. On a pitch nothing more counts.
    pub fn settle(&mut self) {
        let tick = self.tick;
        if let Some(pitch) = &mut self.pitch {
            pitch.live = None;
        }
        if let Some(paint) = &mut self.paint {
            paint.live = false;
        }
        if let Some(fuse) = &mut self.fuse {
            fuse.settle();
        }
        if let Some(floor) = &mut self.floor {
            floor.mischief.patches.clear();
            floor.mischief.crabs.clear();
            floor.tokens.close();
            floor.mischief.drops.retain(|(_, at, _)| *at <= tick);
        }
    }

    /// `hash` with what the physics does not know of: gremlins and what they have left.
    pub(crate) fn hash_mischief(&self, mut hash: u64) -> u64 {
        let mut add = |n: u32| hash = (hash ^ u64::from(n)).wrapping_mul(0x0100_0000_01B3);
        let place = |t: Tile| (t.q + 8) as u32 * 32 + (t.r + 8) as u32;
        for (who, marble) in self.marbles.iter().enumerate() {
            if let Some(g) = &marble.state.gremlin {
                let now = [who as u32, g.trick as u32, g.rested, u32::from(g.held)];
                now.into_iter().for_each(&mut add);
                add(g.at.x.to_bits());
                add(g.at.y.to_bits());
            }
        }
        if let Some(floor) = &self.floor {
            for (tile, at, by) in &floor.mischief.drops {
                [place(*tile), *at, *by as u32]
                    .into_iter()
                    .for_each(&mut add);
            }
            for c in &floor.mischief.crabs {
                if let Toy::Crab { at, .. } = c.toy {
                    add(at.x.to_bits());
                    add(at.y.to_bits());
                }
                add(c.laid);
                add(c.by as u32);
            }
            for p in &floor.mischief.patches {
                p.tiles.iter().flatten().for_each(|t| add(place(*t)));
                add(p.laid);
                add(p.by as u32);
            }
        }
        hash
    }

    /// One tick of a player who is out and out of sight.
    pub(crate) fn haunt(&mut self, who: usize, command: Command) {
        let at = self.marble(who).at.truncate();
        let state = &mut self.marbles[who].state;
        let g = state.gremlin.get_or_insert(Gremlin::new(at, who));
        g.at = (g.at + command.vector() * FAST * DT).clamp_length_max(FAR);
        g.rested = (g.rested + 1).min(REST);
        let press = command.button && !g.held;
        // A press that comes too soon counts when it can: nobody should have to time it.
        g.held = command.button && (g.held || g.is_ready());
        if !press || !g.is_ready() {
            return;
        }
        let (at, trick) = (g.at, g.trick);
        g.rested = 0;
        g.trick = trick.next();
        self.play(who, trick, at);
        let place = at.extend(arena::TOP);
        self.events.push((who, Event::Trick(trick, place)));
    }

    fn play(&mut self, by: usize, trick: Trick, at: Vec2) {
        match trick {
            Trick::Bump => {
                for who in 0..self.players() {
                    let away = self.marble(who).at.truncate() - at;
                    let far = away.length();
                    // One already on its way down is somebody else's doing.
                    let off = self.marble(who).at.z < arena::TOP;
                    if off || self.state(who).falling() || far >= BUMP {
                        continue;
                    }
                    // Dead under it, a marble goes the way it is rolling, or outward.
                    let way = [away, self.velocity(who).truncate(), at, Vec2::X]
                        .into_iter()
                        .find(|v| v.length() > 0.05)
                        .map_or(Vec2::X, Vec2::normalize);
                    self.kick(who, way * THUMP * (1.0 - 0.5 * far / BUMP));
                    self.blame(who, by);
                }
            }
            Trick::Grease => {
                let mut near: Vec<Tile> =
                    arena::tiles().filter(|t| self.tile_left(*t) > 0).collect();
                near.sort_by(|a, b| {
                    let far = |t: &Tile| t.middle().distance_squared(at);
                    far(a).total_cmp(&far(b))
                });
                let patch = Patch {
                    tiles: std::array::from_fn(|i| near.get(i).copied()),
                    by,
                    laid: self.tick,
                };
                if let Some(floor) = &mut self.floor {
                    floor.mischief.patches.push(patch);
                }
            }
            Trick::Crab => {
                let Some(toy) = self.crab_near(at) else {
                    return;
                };
                let laid = self.tick;
                if let Some(floor) = &mut self.floor {
                    floor.mischief.crabs.push(Nipper { toy, by, laid });
                }
            }
            // It is all in the event: a sound, and the picture.
            Trick::Bell => {}
            Trick::Drop => {
                let far = |t: &Tile| t.middle().distance_squared(at);
                let tile = arena::tiles()
                    .filter(|t| self.tile_left(*t) > DROP as i32)
                    .min_by(|a, b| far(a).total_cmp(&far(b)));
                let when = self.tick + DROP;
                if let (Some(tile), Some(floor)) = (tile, &mut self.floor) {
                    floor.mischief.drops.push((tile, when, by));
                }
            }
        }
    }

    /// Where a gremlin hovers, for drawing.
    pub fn gremlin_at(&self, who: usize) -> Option<Vec3> {
        self.gremlin(who).map(|g| g.at.extend(arena::TOP))
    }
}
