//! Различение клика и драга.
//!
//! Вынесено из платформенного кода, потому что логика везде одна, а проверить
//! её без живой мыши можно только отдельно.
//!
//! Состояние спрятано в [`Cell`], а методы берут `&self`: обработчик событий
//! системы — это `Fn`, изменяемую ссылку в него не пронести. Трекер живёт на
//! одном потоке, поэтому внутренняя изменяемость здесь безопасна и ничего не
//! стоит.

use shlick_core::ActionKind;
use std::cell::Cell;

/// Разбирает поток «нажал / подвигал / отпустил» в готовые действия.
#[derive(Debug, Default)]
pub struct GestureTracker {
    pressed: Cell<bool>,
    moved: Cell<bool>,
}

impl GestureTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn on_press(&self) {
        self.pressed.set(true);
        self.moved.set(false);
    }

    pub fn on_move(&self) {
        if self.pressed.get() {
            self.moved.set(true);
        }
    }

    /// Чем оказался жест.
    ///
    /// Возвращает `None`, если нажатия не было: так бывает, когда перехват
    /// запустился с уже зажатой кнопкой. Придумывать действие в этом случае
    /// нельзя — его не было.
    pub fn on_release(&self) -> Option<ActionKind> {
        if !self.pressed.get() {
            return None;
        }
        let kind = if self.moved.get() {
            ActionKind::Drag
        } else {
            ActionKind::Click
        };
        self.pressed.set(false);
        self.moved.set(false);
        Some(kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn нажал_и_отпустил_это_клик() {
        let g = GestureTracker::new();
        g.on_press();
        assert_eq!(g.on_release(), Some(ActionKind::Click));
    }

    #[test]
    fn нажал_подвигал_отпустил_это_драг() {
        let g = GestureTracker::new();
        g.on_press();
        g.on_move();
        assert_eq!(g.on_release(), Some(ActionKind::Drag));
    }

    #[test]
    fn долгий_драг_даёт_одно_действие_а_не_сотню() {
        let g = GestureTracker::new();
        g.on_press();
        for _ in 0..500 {
            g.on_move();
        }
        assert_eq!(g.on_release(), Some(ActionKind::Drag));
        // Второе отпускание без нажатия ничего не даёт.
        assert_eq!(g.on_release(), None);
    }

    #[test]
    fn отпускание_без_нажатия_ничего_не_даёт() {
        let g = GestureTracker::new();
        assert_eq!(g.on_release(), None);
    }

    #[test]
    fn движение_без_нажатия_не_превращает_клик_в_драг() {
        let g = GestureTracker::new();
        g.on_move();
        g.on_press();
        assert_eq!(g.on_release(), Some(ActionKind::Click));
    }

    #[test]
    fn жесты_подряд_не_путаются() {
        let g = GestureTracker::new();
        g.on_press();
        g.on_move();
        assert_eq!(g.on_release(), Some(ActionKind::Drag));
        g.on_press();
        assert_eq!(g.on_release(), Some(ActionKind::Click));
    }
}
