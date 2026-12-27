//! The whole simulation at one tick, to go back to, and its fingerprint. Everything a tick can
//! change must be in all three of `hash`, `save` and `restore`.

use box3d_rust::recording::hash_world_state;
use box3d_rust::recording::snapshot::{deserialize_into_shell, serialize_world};
use box3d_rust::recording::{GeometryRegistry, RecBuffer};
use box3d_rust::types::default_world_def;
use box3d_rust::world::World;

use crate::climb::Climb;
use crate::course::Course;
use crate::floor::Floor;
use crate::fuse::Fuse;
use crate::pack::Pack;
use crate::paint::Paint;
use crate::pitch::Pitch;
use crate::sim::{Sim, State};

/// The whole simulation at one tick.
pub struct Saved {
    tick: u32,
    /// Where it was: a tick of one course means nothing on another.
    course: Option<&'static Course>,
    states: Vec<State>,
    set_off: Vec<Option<u32>>,
    floor: Option<Floor>,
    pitch: Option<Pitch>,
    fuse: Option<Fuse>,
    paint: Option<Paint>,
    tied: bool,
    climb: Option<Climb>,
    pack: Option<Pack>,
    world: Vec<u8>,
    shapes: GeometryRegistry,
}

impl Saved {
    pub fn bytes(&self) -> usize {
        self.world.len()
    }
}

impl Sim {
    /// The same number wherever the same commands were run.
    pub fn hash(&self) -> u64 {
        let hash = self.hash_windups(hash_world_state(&self.world));
        let hash = self.hash_pack(self.hash_mischief(hash));
        let hash = self.hash_pitch(self.hash_powers(hash));
        self.hash_climb(self.hash_paint(self.hash_fuse(hash)))
    }

    /// The whole simulation as it is now.
    pub fn save(&self) -> Saved {
        let mut shapes = GeometryRegistry::new();
        let mut buffer = RecBuffer::new();
        serialize_world(&self.world, &mut buffer, &mut shapes);
        Saved {
            tick: self.tick,
            course: self.course,
            states: self.marbles.iter().map(|m| m.state).collect(),
            set_off: self.set_off.clone(),
            floor: self.floor.clone(),
            pitch: self.pitch.clone(),
            fuse: self.fuse.clone(),
            paint: self.paint.clone(),
            tied: self.tied,
            climb: self.climb.clone(),
            pack: self.pack.clone(),
            world: buffer.data,
            shapes,
        }
    }

    /// Goes back to `saved`. False, with nothing changed, if it cannot be read.
    pub fn restore(&mut self, saved: &Saved) -> bool {
        let place = |c: Option<&'static Course>| c.map(std::ptr::from_ref);
        let kind = |s: &Option<Pitch>| s.as_ref().map(|p| p.contest);
        let same = saved.states.len() == self.marbles.len()
            && place(saved.course) == place(self.course)
            && saved.floor.is_some() == self.floor.is_some()
            && saved.tied == self.tied
            && saved.pack.is_some() == self.pack.is_some()
            && saved.climb.is_some() == self.climb.is_some()
            && saved.fuse.is_some() == self.fuse.is_some()
            && kind(&saved.pitch) == kind(&self.pitch);
        if !same {
            return false;
        }
        let mut slots = saved.shapes.to_slots();
        let mut world = World::new(&default_world_def());
        if !deserialize_into_shell(&saved.world, &mut world, &mut slots) {
            return false;
        }
        self.world = world;
        self.tick = saved.tick;
        self.set_off.clone_from(&saved.set_off);
        self.floor.clone_from(&saved.floor);
        self.pitch.clone_from(&saved.pitch);
        self.fuse.clone_from(&saved.fuse);
        self.paint.clone_from(&saved.paint);
        self.climb.clone_from(&saved.climb);
        self.pack.clone_from(&saved.pack);
        for (marble, state) in self.marbles.iter_mut().zip(&saved.states) {
            marble.state = *state;
        }
        self.events.clear();
        true
    }
}
