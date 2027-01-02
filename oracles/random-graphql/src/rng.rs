//! Deterministic, zero-dependency PRNG (`SplitMix64` + `Xoshiro256**`).

/// Deterministic pseudorandom generator keyed by a single `u64` seed.
#[derive(Clone, Debug)]
pub struct Rng {
  state: [u64; 4],
}

impl Rng {
  /// Constructs a generator from `seed`, scrambling it via SplitMix64.
  pub fn new(seed: u64) -> Self {
    Self::seeded(seed)
  }

  /// Constructs a generator from `seed`, scrambling it via SplitMix64.
  pub fn seeded(mut seed: u64) -> Self {
    let mut next = || {
      seed = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
      let mut z = seed;
      z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
      z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
      z ^ (z >> 31)
    };
    Self {
      state: [next(), next(), next(), next()],
    }
  }

  /// Returns the next `u64`.
  pub fn next_u64(&mut self) -> u64 {
    let result = self.state[1].wrapping_mul(5).rotate_left(7).wrapping_mul(9);
    let t = self.state[1] << 17;
    self.state[2] ^= self.state[0];
    self.state[3] ^= self.state[1];
    self.state[1] ^= self.state[2];
    self.state[0] ^= self.state[3];
    self.state[2] ^= t;
    self.state[3] = self.state[3].rotate_left(45);
    result
  }

  /// Returns a uniform integer in `0..upper` (panics if `upper == 0`).
  pub fn range(&mut self, upper: usize) -> usize {
    assert!(upper > 0, "range upper bound must be non-zero");
    let bound = upper as u64;
    let threshold = bound.wrapping_neg() % bound;
    loop {
      let r = self.next_u64();
      if r >= threshold {
        return (r % bound) as usize;
      }
    }
  }

  /// Returns a uniform `i32` in `low..=high`.
  pub fn i32_range(&mut self, low: i32, high: i32) -> i32 {
    let span = (i64::from(high) - i64::from(low) + 1) as usize;
    low + self.range(span) as i32
  }

  /// Returns `true` with probability `num / den`.
  pub fn chance(&mut self, num: usize, den: usize) -> bool {
    self.range(den) < num
  }

  /// Returns a uniform integer in `0..upper` (panics if `upper == 0`).
  pub fn gen_range(&mut self, upper: usize) -> usize {
    self.range(upper)
  }

  /// Returns a uniform `i32` in `low..=high`.
  pub fn gen_i32(&mut self, low: i32, high: i32) -> i32 {
    self.i32_range(low, high)
  }

  /// Returns `true` with probability `num / den`.
  pub fn gen_bool(&mut self, num: usize, den: usize) -> bool {
    self.chance(num, den)
  }

  /// Picks a random element from a non-empty slice.
  pub fn choose<'a, T>(&mut self, items: &'a [T]) -> &'a T {
    &items[self.range(items.len())]
  }
}
