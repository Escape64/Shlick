//! Превращение работы за компьютером в прокачку — и защита от накрутки.
//!
//! Основной принцип: Shlick это дневник, а не цель. Награда полагается за
//! работу, которую человек и так делал. Как только становится выгодно
//! что-то делать *ради игры*, ломается главное требование — не отвлекать.
//!
//! Отсюда три слоя защиты:
//!
//! 1. Один бросок на интервал, а не на действие. Объём влияет на модификатор,
//!    а не на число бросков.
//! 2. Убывающая отдача внутри интервала: книга на клавиатуре не даёт ничего.
//! 3. Отсев машинного ритма: у человека интервалы между действиями пляшут,
//!    у автокликера ровные до миллисекунды.
//!
//! Отдельно про отвергнутый вариант — кулдаун между нажатиями. Если засчитывать
//! «первое действие после паузы в N секунд», идеальным игроком становится тот,
//! кто нажимает ровно раз в N секунд. Человек так не умеет, скрипт умеет
//! идеально. Это не просто лазейка: это делает накрутку выгоднее работы.

use crate::class::Class;
use crate::dice::{skill_check, Check};
use crate::input::{Action, ActionKind};
use crate::rng::Rng;
use crate::stats::{Stat, Stats};
use serde::{Deserialize, Serialize};

/// Длина интервала прокачки.
pub const TICK_MS: u64 = 10_000;

/// Точка перегиба отдачи. Примерно соответствует бодрому темпу набора за
/// интервал: дальше вклад каждого следующего действия быстро тает.
pub const SOFT_CAP: f64 = 40.0;

/// Жёсткий потолок зачёта за интервал. Соответствует примерно 200 действиям
/// за 10 секунд — то есть двадцати в секунду, чего человек не делает. Всё
/// сверх этого не засчитывается вовсе.
pub const HARD_CAP: f64 = 72.0;

/// Сколько действий нужно, чтобы вообще судить о ритме.
pub const MIN_SAMPLES_FOR_RHYTHM: usize = 8;

/// Порог «слишком ровно для человека» — отношение разброса интервалов
/// к их среднему. У живого ввода эта величина обычно выше 0.3.
pub const MECHANICAL_CV: f64 = 0.10;

/// Потолок вклада объёма в бросок.
pub const MAX_VOLUME_MODIFIER: i32 = 4;

/// Свой, куда более низкий потолок вклада объёма для прокрутки.
///
/// Прокрутка — единственное действие с нулевой ценой: её можно делать не
/// глядя, одним пальцем, под сериал. Платить за её объём столько же, сколько
/// за печатание, — значит поощрять безделье. Поэтому объём здесь почти ничего
/// не решает, а решает длительность (см. [`endurance_modifier`]).
pub const MAX_SCROLL_VOLUME_MODIFIER: i32 = 1;

/// Точка перегиба и потолок отдачи для прокрутки — заметно ниже общих.
pub const SCROLL_SOFT_CAP: f64 = 12.0;
pub const SCROLL_HARD_CAP: f64 = 24.0;

/// Потолок серии: дольше минуты непрерывного чтения расти уже некуда.
pub const MAX_ENDURANCE_STREAK: u32 = 6;

/// Сложность проверки при прокачке.
pub const TICK_DC: i32 = 12;

/// Сколько опыта даёт единица зачтённого объёма при успешной проверке.
pub const XP_PER_EFFECTIVE: f64 = 0.1;

/// Минимальное число действий типа, чтобы считать его «задействованным»
/// при подсчёте разнообразия.
pub const VARIETY_MIN: u32 = 3;

/// Итог одного типа действий за интервал.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct KindSummary {
    pub kind: ActionKind,
    /// Сколько действий пришло на самом деле.
    pub count: u32,
    /// Сколько зачтено после убывающей отдачи. Ноль, если ритм машинный.
    pub effective: f64,
    /// Ритм признан машинным, объём не зачтён.
    pub mechanical: bool,
}

/// Итог интервала по всем типам действий.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TickSummary {
    pub kinds: [KindSummary; 4],
}

impl TickSummary {
    pub fn get(&self, kind: ActionKind) -> &KindSummary {
        &self.kinds[kind.index()]
    }

    pub fn is_idle(&self) -> bool {
        self.kinds.iter().all(|k| k.effective <= 0.0)
    }

    /// Сколько типов действий задействовано по-настоящему.
    pub fn active_kinds(&self) -> usize {
        self.kinds
            .iter()
            .filter(|k| !k.mechanical && k.count >= VARIETY_MIN)
            .count()
    }
}

/// Копилка действий за текущий интервал.
#[derive(Clone, Debug, Default)]
pub struct ActivityPool {
    actions: Vec<Action>,
}

impl ActivityPool {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, action: Action) {
        self.actions.push(action);
    }

    pub fn len(&self) -> usize {
        self.actions.len()
    }

    pub fn is_empty(&self) -> bool {
        self.actions.is_empty()
    }

    /// Закрыть интервал: подвести итог и очистить копилку.
    pub fn close_tick(&mut self) -> TickSummary {
        let mut times: [Vec<u64>; 4] = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
        for a in self.actions.drain(..) {
            times[a.kind.index()].push(a.at_ms);
        }
        let kinds = ActionKind::ALL.map(|kind| {
            let t = &mut times[kind.index()];
            t.sort_unstable();
            let count = t.len() as u32;
            let mechanical = looks_mechanical(t);
            let effective = if mechanical {
                0.0
            } else if kind == ActionKind::Scroll {
                diminish_scroll(count)
            } else {
                diminish(count)
            };
            KindSummary {
                kind,
                count,
                effective,
                mechanical,
            }
        });
        TickSummary { kinds }
    }
}

/// Убывающая отдача.
///
/// Первые действия весят много, последующие всё меньше. Десятикратный объём
/// даёт примерно трёхкратный зачёт — поэтому зажатая клавиша или предмет,
/// положенный на клавиатуру, почти ничего не приносят.
pub fn diminish(count: u32) -> f64 {
    if count == 0 {
        return 0.0;
    }
    (SOFT_CAP * (1.0 + count as f64 / SOFT_CAP).ln()).min(HARD_CAP)
}

/// Убывающая отдача для прокрутки — со своими, низкими порогами.
pub fn diminish_scroll(count: u32) -> f64 {
    if count == 0 {
        return 0.0;
    }
    (SCROLL_SOFT_CAP * (1.0 + count as f64 / SCROLL_SOFT_CAP).ln()).min(SCROLL_HARD_CAP)
}

/// Вклад выносливости от **длительности**, а не от объёма.
///
/// Серия — это сколько интервалов подряд человек листал. Крутить быстрее
/// бессмысленно: потолок берётся минутой чтения. Крутить дольше выгодно — но
/// «дольше» здесь означает действительно сидеть и читать, а в это время
/// ничего другого не делаешь. Фарм становится неотличим от честного чтения,
/// и это лучшая из возможных защит.
pub fn endurance_modifier(streak: u32) -> i32 {
    (streak.min(MAX_ENDURANCE_STREAK) / 2) as i32
}

/// Похож ли ритм на машинный.
///
/// Считается коэффициент вариации интервалов между действиями: разброс,
/// делённый на среднее. У живого человека он велик — паузы на подумать,
/// разная длина слов, промахи. У автокликера и автоповтора клавиши он
/// практически нулевой.
pub fn looks_mechanical(times_ms: &[u64]) -> bool {
    if times_ms.len() < MIN_SAMPLES_FOR_RHYTHM {
        return false;
    }
    let gaps: Vec<f64> = times_ms
        .windows(2)
        .map(|w| w[1].saturating_sub(w[0]) as f64)
        .collect();
    let mean = gaps.iter().sum::<f64>() / gaps.len() as f64;
    if mean <= 0.0 {
        // Все действия пришли одним мгновением — живой ввод так не выглядит.
        return true;
    }
    let variance = gaps.iter().map(|g| (g - mean).powi(2)).sum::<f64>() / gaps.len() as f64;
    (variance.sqrt() / mean) < MECHANICAL_CV
}

/// Вклад объёма в бросок — скромный и с потолком.
pub fn volume_modifier(effective: f64) -> i32 {
    if effective <= 0.0 {
        return 0;
    }
    ((effective / 15.0).floor() as i32).min(MAX_VOLUME_MODIFIER)
}

/// Особенность барда: он платит за разнообразие, а не за усердие.
///
/// Побочная выгода — барда невозможно накрутить однообразным действием,
/// он такое просто не замечает.
pub fn variety_bonus(class: Class, summary: &TickSummary) -> i32 {
    if class == Class::Bard && summary.active_kinds() >= 2 {
        1
    } else {
        0
    }
}

/// Что случилось с одной характеристикой за интервал.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TickOutcome {
    pub stat: Stat,
    pub check: Check,
    pub xp: u64,
}

/// Разрешить интервал: по одному броску на каждый задействованный тип действий.
pub fn resolve_tick(
    rng: &mut Rng,
    class: Class,
    stats: Stats,
    summary: &TickSummary,
    endurance_streak: u32,
) -> Vec<TickOutcome> {
    let variety = variety_bonus(class, summary);
    let mut out = Vec::new();
    for k in &summary.kinds {
        if k.effective <= 0.0 {
            continue;
        }
        let stat = k.kind.stat();
        let from_volume = if k.kind == ActionKind::Scroll {
            volume_modifier(k.effective).min(MAX_SCROLL_VOLUME_MODIFIER)
                + endurance_modifier(endurance_streak)
        } else {
            volume_modifier(k.effective)
        };
        let modifier = stats.modifier(stat) + from_volume + variety;
        let check = skill_check(rng, modifier, TICK_DC);
        let xp = if check.success {
            let raw = k.effective * XP_PER_EFFECTIVE * class.xp_rate();
            raw.round().max(1.0) as u64
        } else {
            0
        };
        out.push(TickOutcome { stat, check, xp });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::progress::level_for_total_xp;

    fn human_times(count: u32, base_gap: u64, seed: u64) -> Vec<u64> {
        // Живой ввод: интервалы пляшут в разы.
        let mut rng = Rng::from_seed(seed);
        let mut t = 0u64;
        (0..count)
            .map(|_| {
                t += base_gap / 2 + rng.below(base_gap * 2);
                t
            })
            .collect()
    }

    fn machine_times(count: u32, gap: u64) -> Vec<u64> {
        (0..count as u64).map(|i| i * gap).collect()
    }

    #[test]
    fn отдача_растёт_но_замедляется() {
        assert_eq!(diminish(0), 0.0);
        // Не убывает нигде.
        for n in 1..500u32 {
            assert!(diminish(n) >= diminish(n - 1), "отдача просела на {n}");
        }
        let a = diminish(40);
        let b = diminish(400);
        assert!(a < b, "отдача должна расти хотя бы до потолка");
        assert!(
            b / a < 3.5,
            "десятикратный объём дал слишком большой прирост: {a:.1} → {b:.1}"
        );
    }

    #[test]
    fn после_жёсткого_потолка_объём_не_даёт_ничего() {
        // Ровно то, ради чего потолок и заведён: у накрутки нет верхнего предела
        // по объёму, а у награды он есть.
        assert_eq!(diminish(400), HARD_CAP);
        assert_eq!(diminish(4_000), HARD_CAP);
        assert_eq!(diminish(1_000_000), HARD_CAP);
    }

    #[test]
    fn ровный_ритм_признаётся_машинным() {
        assert!(looks_mechanical(&machine_times(60, 100)));
        assert!(looks_mechanical(&machine_times(20, 33)));
    }

    #[test]
    fn живой_ритм_не_признаётся_машинным() {
        for seed in 0..50 {
            let t = human_times(40, 200, seed);
            assert!(
                !looks_mechanical(&t),
                "живой ввод принят за машинный, зерно {seed}"
            );
        }
    }

    #[test]
    fn короткая_серия_не_обвиняется_в_машинности() {
        // На двух-трёх действиях о ритме судить нельзя, и обвинять не за что.
        assert!(!looks_mechanical(&machine_times(3, 100)));
    }

    #[test]
    fn автоповтор_клавиши_не_приносит_опыта() {
        let mut pool = ActivityPool::new();
        for t in machine_times(120, 30) {
            pool.push(Action::new(ActionKind::Key, t));
        }
        let summary = pool.close_tick();
        let key = summary.get(ActionKind::Key);
        assert!(key.mechanical, "автоповтор должен распознаваться");
        assert_eq!(key.effective, 0.0);

        let mut rng = Rng::from_seed(1);
        let outcomes = resolve_tick(
            &mut rng,
            Class::Wizard,
            Class::Wizard.base_stats(),
            &summary,
            0,
        );
        assert!(
            outcomes.is_empty(),
            "за машинный ввод не должно быть бросков"
        );
    }

    #[test]
    fn накрутка_объёмом_окупается_плохо() {
        // Честный интервал против интервала с двадцатикратным вводом.
        let honest = diminish(30);
        let farmed = diminish(600);
        let ratio = (farmed * XP_PER_EFFECTIVE) / (honest * XP_PER_EFFECTIVE);
        assert!(
            ratio < 4.0,
            "двадцатикратный объём дал {ratio:.1}-кратную награду — накрутка выгодна"
        );
    }

    #[test]
    fn вклад_объёма_ограничен_потолком() {
        assert_eq!(volume_modifier(0.0), 0);
        assert!(volume_modifier(diminish(1_000_000)) <= MAX_VOLUME_MODIFIER);
    }

    #[test]
    fn бард_получает_бонус_за_разнообразие() {
        let mut mixed = ActivityPool::new();
        for t in human_times(20, 200, 5) {
            mixed.push(Action::new(ActionKind::Key, t));
        }
        for t in human_times(20, 300, 6) {
            mixed.push(Action::new(ActionKind::Click, t));
        }
        let mixed = mixed.close_tick();

        let mut single = ActivityPool::new();
        for t in human_times(40, 200, 7) {
            single.push(Action::new(ActionKind::Key, t));
        }
        let single = single.close_tick();

        assert_eq!(variety_bonus(Class::Bard, &mixed), 1);
        assert_eq!(variety_bonus(Class::Bard, &single), 0);
        // Остальным классам разнообразие ничего не даёт.
        assert_eq!(variety_bonus(Class::Warrior, &mixed), 0);
    }

    #[test]
    fn интервал_воспроизводится_по_зерну() {
        let mut pool = ActivityPool::new();
        for t in human_times(25, 200, 3) {
            pool.push(Action::new(ActionKind::Key, t));
        }
        let s = pool.close_tick();
        let a = resolve_tick(
            &mut Rng::from_seed(555),
            Class::Wizard,
            Class::Wizard.base_stats(),
            &s,
            0,
        );
        let b = resolve_tick(
            &mut Rng::from_seed(555),
            Class::Wizard,
            Class::Wizard.base_stats(),
            &s,
            0,
        );
        assert_eq!(a, b);
    }

    fn scroll_tick(count: u32, seed: u64) -> TickSummary {
        let mut pool = ActivityPool::new();
        for t in human_times(count, 300, seed) {
            pool.push(Action::new(ActionKind::Scroll, t));
        }
        pool.close_tick()
    }

    #[test]
    fn объём_прокрутки_почти_ничего_не_решает() {
        // Прокрутка — единственное действие с нулевой ценой. Если платить за
        // её объём как за печатание, выгоднее станет листать под сериал.
        let modest = volume_modifier(diminish_scroll(5)).min(MAX_SCROLL_VOLUME_MODIFIER);
        let frantic = volume_modifier(diminish_scroll(40)).min(MAX_SCROLL_VOLUME_MODIFIER);
        assert!(
            frantic - modest <= 1,
            "быстрая прокрутка не должна заметно обгонять спокойную"
        );
    }

    #[test]
    fn прокрутка_зачитывается_скромнее_печатания() {
        for count in [5u32, 20, 40, 200] {
            assert!(
                diminish_scroll(count) < diminish(count),
                "при {count} действиях прокрутка не должна весить как набор"
            );
        }
    }

    #[test]
    fn выносливость_растёт_от_длительности() {
        // Серия — это сколько интервалов подряд человек листал.
        assert_eq!(endurance_modifier(0), 0);
        assert!(endurance_modifier(MAX_ENDURANCE_STREAK) > endurance_modifier(1));
        for streak in 1..50u32 {
            assert!(endurance_modifier(streak) >= endurance_modifier(streak - 1));
        }
    }

    #[test]
    fn серия_упирается_в_потолок() {
        // Минута чтения берёт максимум; дальше сидеть выгодно, но не бесконечно.
        let at_cap = endurance_modifier(MAX_ENDURANCE_STREAK);
        assert_eq!(endurance_modifier(MAX_ENDURANCE_STREAK * 100), at_cap);
    }

    #[test]
    fn долгое_чтение_выгоднее_бешеной_прокрутки() {
        let stats = Class::Monk.base_stats();
        let frantic = scroll_tick(40, 1);
        let steady = scroll_tick(6, 2);

        let mut rng = Rng::from_seed(31);
        let burst = resolve_tick(&mut rng, Class::Monk, stats, &frantic, 0);
        let mut rng = Rng::from_seed(31);
        let sustained = resolve_tick(&mut rng, Class::Monk, stats, &steady, MAX_ENDURANCE_STREAK);

        assert!(
            sustained[0].check.modifier > burst[0].check.modifier,
            "спокойное долгое чтение должно давать больше, чем рывок: {} против {}",
            sustained[0].check.modifier,
            burst[0].check.modifier
        );
    }

    #[test]
    fn монах_проходит_больше_прочих() {
        let e = 30.0;
        assert!(
            crate::journey::steps_for_tick_of(Class::Monk, e)
                > crate::journey::steps_for_tick_of(Class::Wizard, e)
        );
    }

    /// Балансный тест: фиксирует задуманный темп прокачки.
    ///
    /// Задумано так: первые уровни за дни, двадцатый — за месяцы. Если кто-то
    /// подкрутит константы и темп уедет, этот тест обязан упасть.
    #[test]
    fn темп_прокачки_соответствует_задуманному() {
        let mut rng = Rng::from_seed(4242);
        let class = Class::Wizard;
        let stats = class.base_stats();

        // Рабочий день: 8 часов, интервал 10 секунд, активны примерно 55%.
        let ticks_per_day = 8 * 60 * 60 * 1000 / TICK_MS;
        let mut total_xp = 0u64;
        let mut level_after_day = 0;

        for day in 1..=90 {
            for _ in 0..ticks_per_day {
                if rng.below(100) >= 55 {
                    continue; // пауза в работе
                }
                let count = 12 + rng.below(35) as u32;
                let mut pool = ActivityPool::new();
                let mut t = 0u64;
                for _ in 0..count {
                    t += 60 + rng.below(400);
                    pool.push(Action::new(ActionKind::Key, t));
                }
                let s = pool.close_tick();
                for o in resolve_tick(&mut rng, class, stats, &s, 0) {
                    total_xp += o.xp;
                }
            }
            if day == 1 {
                level_after_day = level_for_total_xp(total_xp);
            }
        }

        let level_after_90 = level_for_total_xp(total_xp);
        assert!(
            (2..=5).contains(&level_after_day),
            "за первый день ожидались уровни 2–5, получилось {level_after_day}"
        );
        assert!(
            (14..=26).contains(&level_after_90),
            "за 90 дней ожидался уровень около 20, получилось {level_after_90}"
        );
    }
}
