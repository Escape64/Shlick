//! Схлопывание прокрутки.
//!
//! Одно движение пальца по колесу порождает десятки событий подряд. Считать
//! каждое отдельным действием нельзя: тогда прокрутка страницы весила бы
//! столько же, сколько сотня осмысленных нажатий, и выносливость качалась бы
//! одним щелчком колеса свободного хода.
//!
//! Поэтому события, идущие сплошной очередью, засчитываются как одно действие.
//! Новое начинается, только если человек сделал заметную паузу.

use std::cell::Cell;

/// Пауза, после которой прокрутка считается новой.
///
/// Подобрано по живому поведению: внутри одного маха колесо шлёт события
/// каждые несколько миллисекунд, а между двумя отдельными движениями руки
/// проходит заметно больше.
pub const SCROLL_GAP_MS: u64 = 250;

#[derive(Debug, Default)]
pub struct ScrollCoalescer {
    last_ms: Cell<Option<u64>>,
}

impl ScrollCoalescer {
    pub fn new() -> Self {
        Self::default()
    }

    /// Пришло событие колеса. `true` — это начало нового действия.
    pub fn accept(&self, at_ms: u64) -> bool {
        let fresh = match self.last_ms.get() {
            None => true,
            Some(prev) => at_ms.saturating_sub(prev) >= SCROLL_GAP_MS,
        };
        self.last_ms.set(Some(at_ms));
        fresh
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn одна_прокрутка_это_одно_действие() {
        let c = ScrollCoalescer::new();
        // Мах колеса: полсотни событий подряд через несколько миллисекунд.
        let counted = (0..50).filter(|i| c.accept(i * 5)).count();
        assert_eq!(counted, 1, "сплошная очередь событий — одно действие");
    }

    #[test]
    fn отдельные_движения_считаются_отдельно() {
        let c = ScrollCoalescer::new();
        let mut t = 0u64;
        let mut counted = 0;
        for _ in 0..4 {
            for _ in 0..20 {
                if c.accept(t) {
                    counted += 1;
                }
                t += 5;
            }
            t += SCROLL_GAP_MS; // рука отпустила колесо
        }
        assert_eq!(counted, 4);
    }

    #[test]
    fn первое_событие_всегда_засчитывается() {
        let c = ScrollCoalescer::new();
        assert!(c.accept(1_000_000));
    }

    #[test]
    fn пауза_ровно_в_порог_начинает_новое_действие() {
        let c = ScrollCoalescer::new();
        assert!(c.accept(0));
        assert!(!c.accept(SCROLL_GAP_MS - 1));
        assert!(c.accept(SCROLL_GAP_MS * 2));
    }

    #[test]
    fn колесо_свободного_хода_не_даёт_лишнего() {
        // Инерционное колесо крутится само и шлёт события ещё долго после
        // того, как его отпустили. Всё это — одно действие.
        let c = ScrollCoalescer::new();
        let counted = (0..2000).filter(|i| c.accept(i * 4)).count();
        assert_eq!(counted, 1);
    }
}
