//! A tiny deterministic random number generator (SplitMix64).
//!
//! The rules never touch a global RNG: every caller owns an [`Rng`] seeded explicitly,
//! so tests are reproducible and gameplay randomness can be replayed.

/// Deterministic pseudo-random generator. Cheap, `Clone`, good enough for game rolls.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rng {
    state: u64,
}

impl Rng {
    /// Creates a generator from a seed. Equal seeds produce equal sequences.
    pub fn new(seed: u64) -> Self {
        Self {
            state: seed ^ 0x9E37_79B9_7F4A_7C15,
        }
    }

    /// Next raw 64-bit value.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform float in `[0, 1)`.
    pub fn f32(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }

    /// Uniform float in `[-1, 1)`.
    pub fn signed(&mut self) -> f32 {
        self.f32() * 2.0 - 1.0
    }

    /// Uniform float in `[lo, hi)`.
    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.f32()
    }

    /// Uniform index in `[0, n)`. Returns 0 when `n == 0`.
    pub fn index(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next_u64() % n as u64) as usize
        }
    }

    /// True with probability `p` (clamped to `[0, 1]`).
    pub fn chance(&mut self, p: f32) -> bool {
        self.f32() < p.clamp(0.0, 1.0)
    }

    /// A point uniformly distributed in the unit disc (for spread cones).
    pub fn in_disc(&mut self) -> glam::Vec2 {
        let r = self.f32().sqrt();
        let a = self.f32() * std::f32::consts::TAU;
        glam::Vec2::new(r * a.cos(), r * a.sin())
    }
}

impl Default for Rng {
    fn default() -> Self {
        Self::new(0xC0FF_EE00)
    }
}
