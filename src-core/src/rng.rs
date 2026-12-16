//! Random sources for shuffling.

/// Returns floats in [0, 1).
pub type Rng = Box<dyn FnMut() -> f64 + Send>;

/// mulberry32: deterministic 32-bit PRNG returning floats in [0, 1).
pub fn create_seeded_rng(seed: u32) -> Rng {
    let mut a = seed;
    Box::new(move || {
        a = a.wrapping_add(0x6d2b_79f5);
        let mut t = a;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        f64::from(t ^ (t >> 14)) / 4_294_967_296.0
    })
}

/// Unseeded generator; runs using it cannot be reproduced.
pub fn create_random_rng() -> Rng {
    let mut rng = fastrand::Rng::new();
    Box::new(move || rng.f64())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn take(seed: u32, n: usize) -> Vec<f64> {
        let mut rng = create_seeded_rng(seed);
        (0..n).map(|_| rng()).collect()
    }

    #[test]
    fn produces_identical_sequences_for_the_same_seed() {
        assert_eq!(take(123, 100), take(123, 100));
    }

    #[test]
    fn produces_values_in_the_unit_interval() {
        for value in take(7, 1000) {
            assert!((0.0..1.0).contains(&value));
        }
    }

    #[test]
    fn produces_different_sequences_for_different_seeds() {
        assert_ne!(take(1, 10), take(2, 10));
    }

    #[test]
    fn matches_the_mulberry32_reference_values() {
        let expected: [(u32, [f64; 3]); 3] = [
            (0, [1_144_304_738.0, 1_416_247.0, 958_946_056.0]),
            (42, [2_581_720_956.0, 1_925_393_290.0, 3_661_312_704.0]),
            (u32::MAX, [3_850_105_811.0, 813_802_916.0, 3_073_704_848.0]),
        ];
        for (seed, values) in expected {
            let scaled: Vec<f64> = take(seed, 3)
                .iter()
                .map(|value| value * 4_294_967_296.0)
                .collect();
            assert_eq!(scaled, values, "seed {seed}");
        }
    }

    #[test]
    fn random_rng_produces_values_in_the_unit_interval() {
        let mut rng = create_random_rng();
        for _ in 0..1000 {
            assert!((0.0..1.0).contains(&rng()));
        }
    }
}
