//! Memory that may be refused.

use graphql_http_proto::{Full, Memory, Need};

use super::Rng;

/// Allows octets, and remembers how many.
pub struct Purse {
  /// How many octets it has.
  pub limit: usize,
  /// It refuses what has begun too.
  pub is_strict: bool,
  /// Out of ten that ask to begin, so many are refused by chance.
  refusals: usize,
  rng: Rng,
  /// How many the connection holds.
  pub out: usize,
  /// What it refused, by what was needed.
  pub refused: Vec<Need>,
}

impl Purse {
  pub fn new(limit: usize) -> Self {
    Self {
      limit,
      is_strict: false,
      refusals: 0,
      rng: Rng::new(0),
      out: 0,
      refused: Vec::new(),
    }
  }

  /// One that refuses by chance.
  pub fn by_chance(seed: u64) -> Self {
    Self {
      refusals: 7,
      rng: Rng::new(seed),
      ..Self::new(usize::MAX)
    }
  }

  /// Whether who was refused may get something when it asks again.
  pub fn goes_on(&self) -> bool {
    self.refusals > 0
  }
}

impl Memory for Purse {
  fn keep(&mut self, octets: usize, need: Need) -> Result<(), Full> {
    if octets > self.out {
      let is_unlucky =
        need == Need::Begin && self.refusals > 0 && self.rng.up_to(10) <= self.refusals;
      let goes_on = !self.is_strict && need == Need::GoOn;
      if is_unlucky || octets > self.limit && !goes_on {
        self.refused.push(need);
        return Err(Full);
      }
    }
    self.out = octets;
    Ok(())
  }
}
