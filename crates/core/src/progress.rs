//! Уровни и опыт.
//!
//! Прогрессия нелинейная: каждый следующий уровень дороже предыдущего. Это не
//! только про «чтобы было чем хвастаться» — это ещё и защита от накрутки.
//! На высоких уровнях выигрыш от жульничества становится смехотворным
//! относительно затрат, и жульничать перестаёт быть выгодно само собой.

/// Опыт, нужный для второго уровня. Масштаб всей кривой задаётся отсюда.
///
/// Значение подобрано под замеренный темп: рабочий день из восьми часов даёт
/// около 1 600 опыта. Отсюда второй уровень берётся в первый же день, а
/// двадцатый — примерно за три месяца. Проверяется тестом
/// `activity::tests::темп_прокачки_соответствует_задуманному`.
pub const XP_BASE: u64 = 400;

/// Суммарный опыт, необходимый, чтобы достичь уровня.
///
/// Растёт квадратично: до второго уровня 400, до двадцатого — 144 400.
/// При типичном рабочем дне это дни на первые уровни и месяцы на двадцатый.
pub fn total_xp_for_level(level: u32) -> u64 {
    let steps = level.saturating_sub(1) as u64;
    XP_BASE * steps * steps
}

/// Сколько опыта осталось от текущего уровня до следующего.
pub fn xp_to_next(level: u32) -> u64 {
    total_xp_for_level(level + 1) - total_xp_for_level(level)
}

/// Уровень по накопленному опыту.
pub fn level_for_total_xp(total_xp: u64) -> u32 {
    1 + isqrt(total_xp / XP_BASE) as u32
}

/// Доля пути до следующего уровня, `0.0..1.0` — для полоски прогресса.
pub fn progress_within_level(total_xp: u64) -> f64 {
    let level = level_for_total_xp(total_xp);
    let floor = total_xp_for_level(level);
    let span = xp_to_next(level);
    if span == 0 {
        return 0.0;
    }
    (total_xp - floor) as f64 / span as f64
}

/// Целочисленный квадратный корень.
fn isqrt(n: u64) -> u64 {
    if n < 2 {
        return n;
    }
    let mut x = n;
    let mut y = x.div_ceil(2);
    while y < x {
        x = y;
        y = (x + n / x) / 2;
    }
    x
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn первый_уровень_бесплатный() {
        assert_eq!(total_xp_for_level(1), 0);
        assert_eq!(level_for_total_xp(0), 1);
    }

    #[test]
    fn каждый_следующий_уровень_дороже() {
        for level in 1..100 {
            assert!(
                xp_to_next(level + 1) > xp_to_next(level),
                "уровень {} не дороже предыдущего",
                level + 1
            );
        }
    }

    #[test]
    fn уровень_и_опыт_согласованы() {
        for level in 1..200u32 {
            let at = total_xp_for_level(level);
            assert_eq!(level_for_total_xp(at), level, "на границе уровня {level}");
            assert_eq!(
                level_for_total_xp(at + xp_to_next(level) - 1),
                level,
                "перед следующим уровнем {level}"
            );
        }
    }

    #[test]
    fn двадцатый_уровень_ощутимо_дороже_второго() {
        let second = total_xp_for_level(2);
        let twentieth = total_xp_for_level(20);
        assert!(
            twentieth / second >= 100,
            "разрыв между 2 и 20 уровнем слишком мал: {second} против {twentieth}"
        );
    }

    #[test]
    fn доля_внутри_уровня_в_границах() {
        for xp in (0..50_000).step_by(97) {
            let p = progress_within_level(xp);
            assert!((0.0..1.0).contains(&p), "опыт {xp} дал долю {p}");
        }
    }

    #[test]
    fn корень_считается_верно() {
        for n in 0..1000u64 {
            let r = isqrt(n);
            assert!(r * r <= n && (r + 1) * (r + 1) > n, "isqrt({n}) = {r}");
        }
    }
}
