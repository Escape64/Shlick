//! Классы персонажей.
//!
//! Характеристик всего три, поэтому на голых цифрах классы ощущались бы
//! одинаковыми. Разницу делает механика: у каждого класса своя особенность,
//! влияющая либо на прокачку, либо на бой.

use crate::stats::{Stat, Stats};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Class {
    Warrior,
    Wizard,
    Rogue,
    Paladin,
    Bard,
}

/// Свободные очки, которые игрок распределяет при создании персонажа.
pub const CREATION_POINTS: u8 = 3;

impl Class {
    pub const ALL: [Class; 5] = [
        Class::Warrior,
        Class::Wizard,
        Class::Rogue,
        Class::Paladin,
        Class::Bard,
    ];

    pub fn name_ru(self) -> &'static str {
        match self {
            Class::Warrior => "воин",
            Class::Wizard => "волшебник",
            Class::Rogue => "вор",
            Class::Paladin => "паладин",
            Class::Bard => "бард",
        }
    }

    /// Стартовые характеристики. Сумма у всех классов одинаковая — различие
    /// в распределении, а не в щедрости.
    pub fn base_stats(self) -> Stats {
        match self {
            Class::Wizard => Stats::new(6, 3, 2),
            Class::Rogue => Stats::new(3, 6, 2),
            Class::Warrior => Stats::new(2, 3, 6),
            Class::Paladin => Stats::new(4, 2, 5),
            Class::Bard => Stats::new(4, 5, 2),
        }
    }

    /// Характеристики, на которые класс опирается. Используется в подсказке
    /// «кому какой класс подходит по стилю работы».
    pub fn primary(self) -> &'static [Stat] {
        match self {
            Class::Wizard => &[Stat::Intellect],
            Class::Rogue => &[Stat::Agility],
            Class::Warrior => &[Stat::Strength],
            Class::Paladin => &[Stat::Strength, Stat::Intellect],
            Class::Bard => &[Stat::Intellect, Stat::Agility],
        }
    }

    /// Короткая подсказка на экране создания. Класс необратим, поэтому игрок
    /// должен понимать, какой ему подходит, ещё до выбора.
    pub fn hint_ru(self) -> &'static str {
        match self {
            Class::Wizard => "Много печатает — много знает.",
            Class::Rogue => "Живёт на кликах и находит то, что плохо лежит.",
            Class::Warrior => "Таскает мышью — таскает и врагов.",
            Class::Paladin => "Ровный и живучий, но растёт неспешно.",
            Class::Bard => "Ценит разнообразие больше, чем усердие.",
        }
    }

    /// Множитель опыта. У паладина он ниже: он берёт живучестью, а не темпом.
    pub fn xp_rate(self) -> f64 {
        match self {
            Class::Paladin => 0.85,
            _ => 1.0,
        }
    }
}

/// Заготовка персонажа на экране создания: имя, класс и распределённые очки.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CharacterDraft {
    pub name: String,
    pub class: Class,
    pub spent_intellect: u8,
    pub spent_agility: u8,
    pub spent_strength: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DraftError {
    EmptyName,
    NameTooLong,
    TooManyPoints { spent: u8 },
    PointsLeft { left: u8 },
}

impl DraftError {
    pub fn message_ru(self) -> String {
        match self {
            DraftError::EmptyName => "У героя должно быть имя.".into(),
            DraftError::NameTooLong => "Имя слишком длинное.".into(),
            DraftError::TooManyPoints { spent } => {
                format!("Распределено {spent} очков вместо {CREATION_POINTS}.")
            }
            DraftError::PointsLeft { left } => {
                format!("Осталось нераспределённых очков: {left}.")
            }
        }
    }
}

pub const MAX_NAME_LEN: usize = 24;

impl CharacterDraft {
    pub fn new(name: impl Into<String>, class: Class) -> Self {
        Self {
            name: name.into(),
            class,
            spent_intellect: 0,
            spent_agility: 0,
            spent_strength: 0,
        }
    }

    pub fn spent(&self) -> u8 {
        self.spent_intellect + self.spent_agility + self.spent_strength
    }

    /// Итоговые характеристики: классовая база плюс распределённые очки.
    pub fn stats(&self) -> Stats {
        let mut s = self.class.base_stats();
        s.add(Stat::Intellect, self.spent_intellect);
        s.add(Stat::Agility, self.spent_agility);
        s.add(Stat::Strength, self.spent_strength);
        s
    }

    pub fn validate(&self) -> Result<(), DraftError> {
        let name = self.name.trim();
        if name.is_empty() {
            return Err(DraftError::EmptyName);
        }
        if name.chars().count() > MAX_NAME_LEN {
            return Err(DraftError::NameTooLong);
        }
        let spent = self.spent();
        if spent > CREATION_POINTS {
            return Err(DraftError::TooManyPoints { spent });
        }
        if spent < CREATION_POINTS {
            return Err(DraftError::PointsLeft {
                left: CREATION_POINTS - spent,
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn у_всех_классов_одинаковая_сумма_характеристик() {
        let totals: Vec<u32> = Class::ALL.iter().map(|c| c.base_stats().total()).collect();
        assert!(
            totals.windows(2).all(|w| w[0] == w[1]),
            "классы стартуют с разной суммой: {totals:?}"
        );
    }

    #[test]
    fn каждый_класс_опирается_на_свою_сильную_характеристику() {
        for class in Class::ALL {
            let stats = class.base_stats();
            for stat in class.primary() {
                let value = stats.get(*stat);
                let others = Stat::ALL
                    .iter()
                    .filter(|s| !class.primary().contains(s))
                    .map(|s| stats.get(*s))
                    .max()
                    .unwrap_or(0);
                assert!(
                    value > others,
                    "{}: опорная {} = {value} не выше прочих ({others})",
                    class.name_ru(),
                    stat.name_ru()
                );
            }
        }
    }

    #[test]
    fn три_чистых_класса_покрывают_три_характеристики() {
        let pure: Vec<Stat> = Class::ALL
            .iter()
            .filter(|c| c.primary().len() == 1)
            .map(|c| c.primary()[0])
            .collect();
        assert_eq!(pure.len(), 3);
        for stat in Stat::ALL {
            assert!(
                pure.contains(&stat),
                "{} без чистого класса",
                stat.name_ru()
            );
        }
    }

    #[test]
    fn заготовка_требует_ровно_три_очка() {
        let mut d = CharacterDraft::new("Артём", Class::Wizard);
        assert_eq!(d.validate(), Err(DraftError::PointsLeft { left: 3 }));
        d.spent_intellect = 2;
        assert_eq!(d.validate(), Err(DraftError::PointsLeft { left: 1 }));
        d.spent_intellect = 4;
        assert_eq!(d.validate(), Err(DraftError::TooManyPoints { spent: 4 }));
        d.spent_intellect = 3;
        assert_eq!(d.validate(), Ok(()));
    }

    #[test]
    fn заготовка_проверяет_имя() {
        let mut d = CharacterDraft::new("   ", Class::Bard);
        d.spent_agility = 3;
        assert_eq!(d.validate(), Err(DraftError::EmptyName));
        d.name = "я".repeat(MAX_NAME_LEN + 1);
        assert_eq!(d.validate(), Err(DraftError::NameTooLong));
    }

    #[test]
    fn очки_ложатся_поверх_классовой_базы() {
        let mut d = CharacterDraft::new("Артём", Class::Wizard);
        d.spent_intellect = 3;
        let s = d.stats();
        assert_eq!(s.intellect, Class::Wizard.base_stats().intellect + 3);
        assert_eq!(s.agility, Class::Wizard.base_stats().agility);
    }
}
