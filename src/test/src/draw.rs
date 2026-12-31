//! Numbers drawn from a seed, for the random tests: the same seed always gives the same numbers.

/// What a seed of 0 is taken for: a xorshift from 0 gives 0 for ever.
const INSTEAD_OF_ZERO: u64 = 0x9E37_79B9_7F4A_7C15;

/// Numbers drawn from a seed, always the same for one seed, with a xorshift.
#[derive(Debug, Clone)]
pub struct Draw(u64);

impl Draw {
    /// The numbers of `seed`. A seed of 0, which would give only 0, is taken for another, so that any seed draws.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self(if seed == 0 { INSTEAD_OF_ZERO } else { seed })
    }

    /// A number under `limit`.
    ///
    /// # Panics
    ///
    /// When `limit` is 0.
    pub fn under(&mut self, limit: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % limit
    }
}
