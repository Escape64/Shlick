//! Генератор случайных чисел с явным зерном.
//!
//! Детерминированность здесь не роскошь, а требование: она нужна для
//! воспроизводимых тестов и для того, чтобы чужой бой можно было пересчитать
//! по логу и убедиться, что он честный.

/// SplitMix64 — маленький генератор с хорошим распределением.
#[derive(Clone, Debug)]
pub struct Rng {
    state: u64,
}

impl Rng {
    pub fn from_seed(seed: u64) -> Self {
        Self { state: seed }
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Равномерное число в диапазоне `0..n`.
    ///
    /// Наивное `next_u64() % n` даёт перекос в сторону малых значений, потому
    /// что 2^64 не делится на n нацело. Здесь лишний хвост диапазона
    /// отбраковывается, поэтому распределение ровное.
    pub fn below(&mut self, n: u64) -> u64 {
        assert!(n > 0, "диапазон должен быть непустым");
        let threshold = n.wrapping_neg() % n; // 2^64 mod n
        loop {
            let r = self.next_u64();
            if r >= threshold {
                return r % n;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn одно_зерно_даёт_одну_последовательность() {
        let mut a = Rng::from_seed(42);
        let mut b = Rng::from_seed(42);
        for _ in 0..100 {
            assert_eq!(a.next_u64(), b.next_u64());
        }
    }

    #[test]
    fn разные_зёрна_расходятся() {
        let mut a = Rng::from_seed(1);
        let mut b = Rng::from_seed(2);
        let diff = (0..50).filter(|_| a.next_u64() != b.next_u64()).count();
        assert_eq!(diff, 50);
    }

    #[test]
    fn below_держится_в_границах() {
        let mut r = Rng::from_seed(7);
        for _ in 0..10_000 {
            assert!(r.below(20) < 20);
        }
    }

    #[test]
    fn below_распределён_ровно() {
        let mut r = Rng::from_seed(123);
        let mut buckets = [0u32; 6];
        let n = 60_000;
        for _ in 0..n {
            buckets[r.below(6) as usize] += 1;
        }
        // Ожидаем по 10 000 в каждой корзине; допускаем отклонение 5%.
        for b in buckets {
            assert!(
                b > 9_500 && b < 10_500,
                "перекос распределения: {buckets:?}"
            );
        }
    }
}
