//! Геометрия маршрута.
//!
//! Отрезок работы, закрытый привалом, превращается в шаг по карте. Из таких
//! шагов складывается ломаная — путь, который герой прошёл за всё время.
//!
//! Правила простые и намеренно скучные:
//!
//! - направление меняется понемногу, а не заново каждый раз, иначе путь
//!   выглядит не дорогой, а клубком;
//! - длина шага растёт от числа пройденных шагов, но **медленнее** их: один
//!   ударный день не должен растянуть карту так, что все прежние недели
//!   схлопнутся в точку;
//! - всё детерминировано при заданном зерне — карта не должна перерисовываться
//!   иначе при каждом открытии.

use crate::rng::Rng;
use serde::{Deserialize, Serialize};

/// Насколько сильно направление может отклониться за один отрезок, в радианах.
/// Примерно сорок градусов — дорога петляет, но остаётся дорогой.
pub const MAX_TURN: f64 = 0.7;

/// Множитель длины шага. Подобран так, чтобы обычный рабочий отрезок давал
/// заметное, но не гигантское перемещение.
pub const STEP_SCALE: f64 = 1.6;

/// Самый короткий шаг: даже крошечный отрезок должен сдвинуть героя с места,
/// иначе на карте появятся наложенные друг на друга точки.
pub const MIN_LENGTH: f64 = 2.0;

/// Точка маршрута.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Waypoint {
    pub x: f64,
    pub y: f64,
}

impl Waypoint {
    pub const ORIGIN: Waypoint = Waypoint { x: 0.0, y: 0.0 };

    pub fn distance_to(self, other: Waypoint) -> f64 {
        ((self.x - other.x).powi(2) + (self.y - other.y).powi(2)).sqrt()
    }
}

/// Длина шага по числу пройденных шагов.
///
/// Корень, а не прямая пропорция: вдесятеро больше работы — примерно втрое
/// дальше. Иначе один запойный день сплющил бы всю прежнюю карту.
pub fn segment_length(steps: u64) -> f64 {
    ((steps as f64).sqrt() * STEP_SCALE).max(MIN_LENGTH)
}

/// Следующая точка пути и новое направление.
pub fn next_waypoint(from: Waypoint, heading: f64, steps: u64, rng: &mut Rng) -> (Waypoint, f64) {
    // Поворот в пределах допустимого: rng даёт целое, переводим в дробь.
    let turn = (rng.below(2001) as f64 / 1000.0 - 1.0) * MAX_TURN;
    let heading = heading + turn;
    let len = segment_length(steps);
    let next = Waypoint {
        x: from.x + heading.cos() * len,
        y: from.y + heading.sin() * len,
    };
    (next, heading)
}

/// Направление последнего отрезка пути.
///
/// Хранить его отдельно незачем: оно однозначно выводится из двух последних
/// точек. Для пустого или одноточечного пути берём ноль — герой только вышел.
pub fn heading_of(route: &[Waypoint]) -> f64 {
    match route {
        [.., a, b] => (b.y - a.y).atan2(b.x - a.x),
        _ => 0.0,
    }
}

/// Прямоугольник, в который вписывается весь путь.
///
/// Нужен интерфейсу, чтобы вместить карту в окно любого размера.
pub fn bounds(route: &[Waypoint]) -> (Waypoint, Waypoint) {
    if route.is_empty() {
        return (Waypoint::ORIGIN, Waypoint::ORIGIN);
    }
    let mut min = route[0];
    let mut max = route[0];
    for p in route {
        min.x = min.x.min(p.x);
        min.y = min.y.min(p.y);
        max.x = max.x.max(p.x);
        max.y = max.y.max(p.y);
    }
    (min, max)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn walk(seed: u64, segments: &[u64]) -> Vec<Waypoint> {
        let mut rng = Rng::from_seed(seed);
        let mut route = vec![Waypoint::ORIGIN];
        for &steps in segments {
            let heading = heading_of(&route);
            let (next, _) = next_waypoint(*route.last().unwrap(), heading, steps, &mut rng);
            route.push(next);
        }
        route
    }

    #[test]
    fn маршрут_воспроизводится_по_зерну() {
        // Карта не должна перерисовываться иначе при каждом открытии.
        let a = walk(777, &[100, 250, 40, 900]);
        let b = walk(777, &[100, 250, 40, 900]);
        assert_eq!(a, b);
    }

    #[test]
    fn длина_шага_растёт_медленнее_работы() {
        let small = segment_length(100);
        let big = segment_length(10_000);
        assert!(big > small);
        assert!(
            big < small * 12.0,
            "стократная работа не должна давать стократную длину: {small:.1} против {big:.1}"
        );
    }

    #[test]
    fn даже_крошечный_отрезок_сдвигает_героя() {
        // Иначе на карте копятся точки одна поверх другой.
        assert!(segment_length(0) >= MIN_LENGTH);
        assert!(segment_length(1) >= MIN_LENGTH);
    }

    #[test]
    fn путь_не_прыгает() {
        let route = walk(11, &[300; 40]);
        for pair in route.windows(2) {
            let d = pair[0].distance_to(pair[1]);
            assert!(
                d <= segment_length(300) + 0.001,
                "шаг длиннее положенного: {d}"
            );
        }
    }

    #[test]
    fn направление_меняется_понемногу() {
        // Дорога должна петлять, но оставаться дорогой, а не клубком.
        let mut rng = Rng::from_seed(5);
        let mut heading = 0.0f64;
        for _ in 0..500 {
            let before = heading;
            let (_, after) = next_waypoint(Waypoint::ORIGIN, heading, 100, &mut rng);
            assert!((after - before).abs() <= MAX_TURN + 1e-9);
            heading = after;
        }
    }

    #[test]
    fn направление_выводится_из_двух_последних_точек() {
        assert_eq!(heading_of(&[]), 0.0);
        assert_eq!(heading_of(&[Waypoint::ORIGIN]), 0.0);
        let east = [Waypoint::ORIGIN, Waypoint { x: 5.0, y: 0.0 }];
        assert!(heading_of(&east).abs() < 1e-9);
        let north = [Waypoint::ORIGIN, Waypoint { x: 0.0, y: 5.0 }];
        assert!((heading_of(&north) - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
    }

    #[test]
    fn путь_разворачивается_а_не_топчется() {
        // За сорок отрезков герой должен уйти заметно дальше длины одного.
        let route = walk(3, &[400; 40]);
        let far = Waypoint::ORIGIN.distance_to(*route.last().unwrap());
        assert!(
            far > segment_length(400) * 3.0,
            "герой почти не сдвинулся: {far:.1}"
        );
    }

    #[test]
    fn границы_вмещают_весь_путь() {
        let route = walk(9, &[200; 30]);
        let (min, max) = bounds(&route);
        for p in &route {
            assert!(p.x >= min.x && p.x <= max.x);
            assert!(p.y >= min.y && p.y <= max.y);
        }
    }

    #[test]
    fn границы_пустого_пути_не_ломаются() {
        let (min, max) = bounds(&[]);
        assert_eq!(min, Waypoint::ORIGIN);
        assert_eq!(max, Waypoint::ORIGIN);
    }
}
