//! Кубики и проверка навыка.
//!
//! Одна и та же проверка обслуживает три сценария: прокачку от ввода, события
//! путешествия и удары в бою. Разной её делают только модификатор и сложность.

use crate::rng::Rng;
use serde::{Deserialize, Serialize};

/// Бросок одного кубика с указанным числом граней. Результат `1..=sides`.
pub fn roll(rng: &mut Rng, sides: u32) -> u32 {
    assert!(sides > 0, "у кубика должна быть хотя бы одна грань");
    (rng.below(sides as u64) + 1) as u32
}

/// Сумма нескольких одинаковых кубиков, как `3d6`.
pub fn roll_n(rng: &mut Rng, count: u32, sides: u32) -> u32 {
    (0..count).map(|_| roll(rng, sides)).sum()
}

/// Результат проверки навыка — со всеми слагаемыми, чтобы бросок можно было
/// показать игроку и пересчитать при разборе спорного боя.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Check {
    pub roll: u32,
    pub modifier: i32,
    pub total: i32,
    pub dc: i32,
    pub success: bool,
    /// Естественная 20 — успех независимо от сложности.
    pub critical: bool,
    /// Естественная 1 — провал независимо от модификатора.
    pub fumble: bool,
}

/// Проверка навыка: d20 + модификатор против сложности.
///
/// Кубик намеренно перевешивает характеристики. Это нужно для боёв между
/// игроками с разным стажем: без такого перекоса тот, кто сидит за компьютером
/// вдвое дольше, побеждал бы всегда, и биться было бы неинтересно обоим.
pub fn skill_check(rng: &mut Rng, modifier: i32, dc: i32) -> Check {
    let roll = roll(rng, 20);
    let total = roll as i32 + modifier;
    let critical = roll == 20;
    let fumble = roll == 1;
    let success = if critical {
        true
    } else if fumble {
        false
    } else {
        total >= dc
    };
    Check {
        roll,
        modifier,
        total,
        dc,
        success,
        critical,
        fumble,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn бросок_в_границах_граней() {
        let mut r = Rng::from_seed(9);
        for _ in 0..5_000 {
            let v = roll(&mut r, 20);
            assert!((1..=20).contains(&v));
        }
    }

    #[test]
    fn сумма_нескольких_кубиков_в_границах() {
        let mut r = Rng::from_seed(11);
        for _ in 0..1_000 {
            let v = roll_n(&mut r, 3, 6);
            assert!((3..=18).contains(&v));
        }
    }

    #[test]
    fn проверка_воспроизводится_по_зерну() {
        let a: Vec<_> = {
            let mut r = Rng::from_seed(2024);
            (0..50).map(|_| skill_check(&mut r, 2, 12)).collect()
        };
        let b: Vec<_> = {
            let mut r = Rng::from_seed(2024);
            (0..50).map(|_| skill_check(&mut r, 2, 12)).collect()
        };
        assert_eq!(a, b);
    }

    #[test]
    fn единица_всегда_провал_а_двадцатка_всегда_успех() {
        // Перебираем зёрна, пока не поймаем обе крайности.
        let mut seen_fumble = false;
        let mut seen_crit = false;
        for seed in 0..500u64 {
            let mut r = Rng::from_seed(seed);
            // Модификатор заведомо перекрывает сложность, а сложность заведомо
            // недостижима — так видно, что крайности решают сами за себя.
            let c = skill_check(&mut r, 100, 1);
            if c.fumble {
                assert!(!c.success, "естественная 1 обязана провалиться");
                seen_fumble = true;
            }
            let mut r = Rng::from_seed(seed);
            let c = skill_check(&mut r, -100, 1000);
            if c.critical {
                assert!(c.success, "естественная 20 обязана пройти");
                seen_crit = true;
            }
            if seen_fumble && seen_crit {
                break;
            }
        }
        assert!(
            seen_fumble && seen_crit,
            "крайности не встретились в выборке"
        );
    }

    #[test]
    fn кубик_весит_больше_характеристик() {
        // Разница в модификаторах между новичком и ветераном не должна
        // превращать бой в предрешённый.
        let mut r = Rng::from_seed(77);
        let mut strong_wins = 0;
        let rounds = 20_000;
        for _ in 0..rounds {
            let a = skill_check(&mut r, crate::stats::MAX_MODIFIER, 11);
            let b = skill_check(&mut r, crate::stats::MIN_MODIFIER, 11);
            if a.success && !b.success {
                strong_wins += 1;
            }
        }
        let share = strong_wins as f64 / rounds as f64;
        assert!(
            share < 0.45,
            "сильный выигрывает слишком часто ({share:.2}) — кубик перестал решать"
        );
    }
}
