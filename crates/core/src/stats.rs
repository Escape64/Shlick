//! Характеристики и их вклад в бросок.

use serde::{Deserialize, Serialize};

/// Характеристики, привязанные к типам ввода.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Stat {
    /// Печатание на клавиатуре.
    Intellect,
    /// Нажатия мышкой.
    Agility,
    /// Перетаскивания мышкой.
    Strength,
    /// Прокрутка колесом.
    ///
    /// Скролл — действие дешёвое и долгое: его делают не рывком, а часами.
    /// Поэтому он и растит выносливость, а не силу или ловкость.
    Endurance,
}

impl Stat {
    pub const ALL: [Stat; 4] = [
        Stat::Intellect,
        Stat::Agility,
        Stat::Strength,
        Stat::Endurance,
    ];

    pub fn name_ru(self) -> &'static str {
        match self {
            Stat::Intellect => "интеллект",
            Stat::Agility => "ловкость",
            Stat::Strength => "сила",
            Stat::Endurance => "выносливость",
        }
    }

    pub fn short_ru(self) -> &'static str {
        match self {
            Stat::Intellect => "ИНТ",
            Stat::Agility => "ЛОВ",
            Stat::Strength => "СИЛ",
            Stat::Endurance => "ВЫН",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stats {
    pub intellect: u8,
    pub agility: u8,
    pub strength: u8,
    pub endurance: u8,
}

/// Верхняя граница характеристики.
pub const MAX_STAT: u8 = 20;

/// Модификатор при характеристике на минимуме.
pub const MIN_MODIFIER: i32 = -1;
/// Модификатор при характеристике на максимуме.
pub const MAX_MODIFIER: i32 = 5;

/// Вклад характеристики в бросок.
///
/// Разброс намеренно узкий: от −1 у новичка до +5 у предельно раскачанного.
/// На двадцатигранном кубике это заметно, но не решает исход — иначе бои между
/// игроками с разным стажем превратились бы в формальность.
pub fn modifier_for(value: u8) -> i32 {
    ((value.min(MAX_STAT) as i32 - 5).div_euclid(3)).clamp(MIN_MODIFIER, MAX_MODIFIER)
}

impl Stats {
    pub const fn new(intellect: u8, agility: u8, strength: u8, endurance: u8) -> Self {
        Self {
            intellect,
            agility,
            strength,
            endurance,
        }
    }

    pub fn get(self, stat: Stat) -> u8 {
        match stat {
            Stat::Intellect => self.intellect,
            Stat::Agility => self.agility,
            Stat::Strength => self.strength,
            Stat::Endurance => self.endurance,
        }
    }

    pub fn set(&mut self, stat: Stat, value: u8) {
        let value = value.min(MAX_STAT);
        match stat {
            Stat::Intellect => self.intellect = value,
            Stat::Agility => self.agility = value,
            Stat::Strength => self.strength = value,
            Stat::Endurance => self.endurance = value,
        }
    }

    pub fn add(&mut self, stat: Stat, amount: u8) {
        let value = self.get(stat).saturating_add(amount);
        self.set(stat, value);
    }

    pub fn modifier(self, stat: Stat) -> i32 {
        modifier_for(self.get(stat))
    }

    pub fn total(self) -> u32 {
        self.intellect as u32 + self.agility as u32 + self.strength as u32 + self.endurance as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn модификатор_не_выходит_за_объявленные_границы() {
        for v in 0..=MAX_STAT {
            let m = modifier_for(v);
            assert!(
                (MIN_MODIFIER..=MAX_MODIFIER).contains(&m),
                "характеристика {v} дала модификатор {m}"
            );
        }
        assert_eq!(modifier_for(0), MIN_MODIFIER);
        assert_eq!(modifier_for(MAX_STAT), MAX_MODIFIER);
    }

    #[test]
    fn модификатор_не_убывает_с_ростом_характеристики() {
        for v in 1..=MAX_STAT {
            assert!(modifier_for(v) >= modifier_for(v - 1));
        }
    }

    #[test]
    fn характеристика_упирается_в_потолок() {
        let mut s = Stats::new(19, 1, 1, 1);
        s.add(Stat::Intellect, 50);
        assert_eq!(s.intellect, MAX_STAT);
    }
}
