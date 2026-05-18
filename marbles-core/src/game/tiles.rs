//! Heightmap tile grid for the playfield.
//!
//! The playfield is divided into a regular grid of parent tiles. Each parent
//! tile is further subdivided into `sub × sub` cells (default `sub = 3`, i.e.
//! 9 sub-tiles per parent). Heights are stored at *corners* so neighbours
//! automatically share edge heights — no seams between tiles.
//!
//! Coordinate convention matches the rest of the game: world XZ plane,
//! Y is up. `(0, 0)` is the playfield centre. Corner `(0, 0)` of the grid
//! is the bottom-left of the field (most negative X and Z).
//!
//! Physics is currently flat — the grid is rendered orthographically as
//! visual relief only. A heightfield collider comes in a later pass.
//!
//! NOTE: this module exists in service of the upcoming terrain physics
//! pass; see the project plan. Random heights are seeded deterministically
//! so a save/restore cycle reproduces the same field.

/// One parent tile is `tile_size_m` meters per side.  Sub-tile spacing is
/// `tile_size_m / sub`.
pub struct TileGrid {
    pub cols: usize,
    pub rows: usize,
    pub tile_size_m: f32,
    pub sub: usize,
    /// Corner heights, row-major, indexed by (ix, iz) where
    /// `ix ∈ [0, cols*sub]` and `iz ∈ [0, rows*sub]`.
    /// Stride = `cols * sub + 1`.
    pub heights_m: Vec<f32>,
    /// Playfield half-extents in meters — convenience for the renderer.
    pub half_w_m: f32,
    pub half_h_m: f32,
}

pub struct RandomTileGridConfig {
    pub playfield_w_m: f32,
    pub playfield_h_m: f32,
    pub tile_size_m: f32,
    pub sub: usize,
    pub min_h_px: f32,
    pub max_h_px: f32,
    pub ppm: f32,
    pub seed: u64,
}

impl TileGrid {
    /// Build a grid covering the given playfield with random per-corner
    /// heights in `[min_h_px, max_h_px]` (converted to meters via `ppm`).
    /// Corner sharing makes heights continuous across tile boundaries.
    pub fn new_random(config: RandomTileGridConfig) -> Self {
        let RandomTileGridConfig {
            playfield_w_m,
            playfield_h_m,
            tile_size_m,
            sub,
            min_h_px,
            max_h_px,
            ppm,
            seed,
        } = config;

        let cols = (playfield_w_m / tile_size_m).round().max(1.0) as usize;
        let rows = (playfield_h_m / tile_size_m).round().max(1.0) as usize;
        let stride = cols * sub + 1;
        let n_rows = rows * sub + 1;
        let n = stride * n_rows;

        let mut rng_state = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut heights_m = Vec::with_capacity(n);
        let min_m = min_h_px / ppm;
        let max_m = max_h_px / ppm;
        for _ in 0..n {
            let u = next_unit(&mut rng_state);
            heights_m.push(min_m + (max_m - min_m) * u);
        }

        Self {
            cols,
            rows,
            tile_size_m,
            sub,
            heights_m,
            half_w_m: cols as f32 * tile_size_m * 0.5,
            half_h_m: rows as f32 * tile_size_m * 0.5,
        }
    }

    #[inline]
    pub fn corner_stride(&self) -> usize {
        self.cols * self.sub + 1
    }

    /// Height (meters) at corner `(ix, iz)`. Clamped to the grid edges.
    pub fn corner_height(&self, ix: usize, iz: usize) -> f32 {
        let stride = self.corner_stride();
        let ix = ix.min(stride - 1);
        let iz = iz.min(self.rows * self.sub);
        self.heights_m[iz * stride + ix]
    }

    /// World-space `(x, z)` of corner `(ix, iz)`. Grid centred on origin.
    pub fn corner_xz(&self, ix: usize, iz: usize) -> (f32, f32) {
        let step = self.tile_size_m / self.sub as f32;
        let x = -self.half_w_m + ix as f32 * step;
        let z = -self.half_h_m + iz as f32 * step;
        (x, z)
    }
}

/// xorshift64* — deterministic, fast, zero deps. Returns a value in `[0, 1)`.
fn next_unit(state: &mut u64) -> f32 {
    let mut x = *state;
    x ^= x >> 12;
    x ^= x << 25;
    x ^= x >> 27;
    *state = x;
    let mixed = x.wrapping_mul(0x2545_F491_4F6C_DD1D);
    ((mixed >> 11) as f32) / ((1u64 << 53) as f32)
}
