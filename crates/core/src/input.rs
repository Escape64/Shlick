//! Граница приватности.
//!
//! Это единственный тип, в котором действия пользователя попадают из слоя
//! перехвата в остальную программу. В нём намеренно нет и не может быть поля
//! под то, какая именно клавиша нажата: инвариант закреплён формой типа, а не
//! обещанием в комментарии.
//!
//! Нарушение этого правила превращает Shlick в кейлоггер — со всеми
//! последствиями: реакцией антивирусов и невозможностью честно объяснить
//! пользователю, что программа безопасна.

use crate::stats::Stat;
use serde::{Deserialize, Serialize};

/// Тип действия. Полезной нагрузки нет.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ActionKind {
    /// Нажатие клавиши — любой.
    Key,
    /// Щелчок мышью.
    Click,
    /// Перетаскивание: зажал, двинул, отпустил.
    Drag,
    /// Прокрутка колесом. Одно движение пальца — одно действие, а не
    /// полсотни событий колеса.
    Scroll,
}

impl ActionKind {
    pub const ALL: [ActionKind; 4] = [
        ActionKind::Key,
        ActionKind::Click,
        ActionKind::Drag,
        ActionKind::Scroll,
    ];

    /// Какую характеристику качает этот тип действия.
    pub fn stat(self) -> Stat {
        match self {
            ActionKind::Key => Stat::Intellect,
            ActionKind::Click => Stat::Agility,
            ActionKind::Drag => Stat::Strength,
            ActionKind::Scroll => Stat::Endurance,
        }
    }

    pub fn index(self) -> usize {
        match self {
            ActionKind::Key => 0,
            ActionKind::Click => 1,
            ActionKind::Drag => 2,
            ActionKind::Scroll => 3,
        }
    }
}

/// Одно действие: только тип и момент времени в миллисекундах.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Action {
    pub kind: ActionKind,
    pub at_ms: u64,
}

impl Action {
    pub fn new(kind: ActionKind, at_ms: u64) -> Self {
        Self { kind, at_ms }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn типы_действий_разведены_по_характеристикам() {
        let stats: Vec<Stat> = ActionKind::ALL.iter().map(|k| k.stat()).collect();
        for stat in Stat::ALL {
            assert_eq!(
                stats.iter().filter(|s| **s == stat).count(),
                1,
                "{} должна качаться ровно одним типом действий",
                stat.name_ru()
            );
        }
    }
}
