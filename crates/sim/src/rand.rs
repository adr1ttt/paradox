/// Randomness addressed by place and time instead of drawn from a stream.
///
/// With a stream, removing one fault shifts every later draw and the rest of
/// the run becomes a different run, which makes shrinking hopeless. Here a draw
/// depends only on the seed and on the coordinates given to it, so two runs
/// that reach the same situation at the same moment get the same luck.
#[derive(Clone, Copy, Debug)]
pub struct Dice {
    seed: u64,
}

impl Dice {
    pub fn new(seed: u64) -> Self {
        Dice {
            seed: mix(seed ^ 0x9e37_79b9_7f4a_7c15),
        }
    }

    pub fn at(&self, coordinates: &[u64]) -> u64 {
        coordinates.iter().fold(self.seed, |hash, &c| {
            mix(hash.rotate_left(23) ^ c.wrapping_mul(0x9e37_79b9_7f4a_7c15))
        })
    }

    /// Uniform in `low..=high`.
    pub fn range(&self, coordinates: &[u64], low: u64, high: u64) -> u64 {
        low + self.at(coordinates) % (high - low + 1)
    }

    pub fn percent(&self, coordinates: &[u64], chance: u8) -> bool {
        self.at(coordinates) % 100 < u64::from(chance)
    }
}

/// The finalizer of SplitMix64.
fn mix(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}
