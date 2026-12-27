//! The Knockout arena's floor in the physics: one mesh of the tiles that stand, made again each
//! time some fall, and the posts on it. `arena` says which tiles there are and when they go;
//! `sim` owns one of these and runs it.

use box3d_rust::body::create_body;
use box3d_rust::mesh::{create_mesh, MeshDef};
use box3d_rust::shape::{create_mesh_shape, destroy_shape};
use box3d_rust::types::default_body_def;
use box3d_rust::world::World;
use box3d_rust::{BodyId, ShapeId};
use glam::Vec3;

use crate::arena::{self, Tile};
use crate::gremlin::Mischief;
use crate::physics::{add_post, bv, wood};
use crate::power::Tokens;
use crate::roads::TOUCHING;

#[derive(Clone)]
pub(crate) struct Floor {
    body: BodyId,
    /// None once the last tile has gone.
    shape: Option<ShapeId>,
    /// The posts still standing.
    posts: Vec<(Tile, ShapeId)>,
    /// Whose order the tiles fall in; None to roll about on: none falls, and the fallen come back.
    round: Option<u32>,
    /// When each falls, in ticks after GO, by its `cell`: asked for all day, so worked out once.
    goes: [u32; arena::CELLS],
    /// The tick of GO.
    live: Option<u32>,
    pub mischief: Mischief,
    pub tokens: Tokens,
}

/// The arena's floor as one mesh, of the tiles that stand.
fn floor_shape(world: &mut World, body: BodyId, stands: impl Fn(Tile) -> bool) -> ShapeId {
    let mut def = MeshDef {
        weld_vertices: true,
        weld_tolerance: TOUCHING,
        identify_edges: true,
        ..MeshDef::default()
    };
    for (i, t) in arena::floor(stands).iter().enumerate() {
        def.vertices.extend(t.map(bv));
        def.indices.extend([0, 1, 2].map(|k| 3 * i as i32 + k));
    }
    let mesh = create_mesh(&def, None).expect("the tiles make a mesh");
    create_mesh_shape(world, body, &wood(), &mesh, bv(Vec3::ONE))
}

impl Floor {
    pub fn new(world: &mut World, round: Option<u32>) -> Floor {
        let body = create_body(world, &default_body_def());
        let mut goes = [0; arena::CELLS];
        for tile in arena::tiles() {
            goes[tile.cell()] = round.map_or(0, |r| tile.goes(r));
        }
        Floor {
            goes,
            body,
            shape: Some(floor_shape(world, body, |_| true)),
            posts: arena::posts()
                .map(|t| {
                    let foot = t.middle().extend(arena::TOP);
                    (t, add_post(world, body, foot, 0.9))
                })
                .collect(),
            round,
            live: None,
            mischief: Mischief::default(),
            tokens: Tokens::default(),
        }
    }

    /// Whether a marble that falls is out.
    pub fn is_round(&self) -> bool {
        self.round.is_some()
    }

    pub fn round(&self) -> Option<u32> {
        self.round
    }

    /// The tick of GO, once it has come.
    pub fn live(&self) -> Option<u32> {
        self.live
    }

    pub fn go(&mut self, tick: u32) {
        self.live.get_or_insert(tick);
    }

    /// Ticks until `tile` falls: 0 as it goes, less after; far off while none does. With no
    /// round only a gremlin takes one.
    pub fn left(&self, tile: Tile, tick: u32) -> i32 {
        let own = match (self.round, self.live) {
            (Some(_), Some(live)) => self.goes[tile.cell()] as i32 - (tick - live) as i32,
            _ => i32::MAX,
        };
        let picked = self.mischief.drops.iter().filter(|(t, ..)| *t == tile);
        let picked = picked.map(|(_, at, _)| *at as i32 - tick as i32);
        picked.fold(own, i32::min)
    }

    /// Whose hole is at `tile`: open early, by a gremlin's trick.
    pub fn hole_by(&self, tile: Tile, tick: u32) -> Option<usize> {
        let mut drops = self.mischief.drops.iter();
        let hole = drops.find(|(t, at, _)| *t == tile && *at <= tick);
        hole.map(|(.., by)| *by)
    }

    /// Takes away the tiles whose time has come.
    pub fn crumble(&mut self, world: &mut World, tick: u32) {
        if !arena::tiles().any(|t| self.left(t, tick) == 0) {
            return;
        }
        let stands: Vec<Tile> = arena::tiles().filter(|t| self.left(*t, tick) > 0).collect();
        if let Some(old) = self.shape.take() {
            destroy_shape(world, old, false);
        }
        if !stands.is_empty() {
            self.shape = Some(floor_shape(world, self.body, |t| stands.contains(&t)));
        }
        for (_, post) in self.posts.iter().filter(|(t, _)| !stands.contains(t)) {
            destroy_shape(world, *post, false);
        }
        self.posts.retain(|(t, _)| stands.contains(t));
    }
}
