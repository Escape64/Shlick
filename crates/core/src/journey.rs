//! Путешествие: шаги, тихие события и события с выбором.
//!
//! Путешествие делится надвое, и это разделение принципиально.
//!
//! **Тихая часть** идёт в фоне: копятся шаги, изредка случается мелкое
//! событие, оно разрешается само и ложится в дневник. Отвлечь не может,
//! потому что молчит — ни уведомлений, ни перехвата фокуса.
//!
//! **Привал** — это пауза в работе. Отрезок пути закрывается, и на привале
//! может случиться своё событие: одно за привал, и не обязательно. Участия
//! игрока оно не требует, как и мелкие события в дороге.
//!
//! **События с выбором** появляются, когда игрок сам открыл приложение, и не
//! каждый раз. Так у него появляется настоящее решение, правило молчания не
//! нарушено, и есть повод заглянуть. Вероятность растёт от накопленных шагов,
//! поэтому открыть окно десять раз подряд и вытрясти десять событий нельзя.
//!
//! Тон текстов — тёплый и сказочный, без мрачного фэнтези: приложение
//! сопровождает рабочий день, а не нагнетает.

use crate::class::Class;
use crate::dice::{skill_check, Check};
use crate::rng::Rng;
use crate::stats::{Stat, Stats};
use serde::{Deserialize, Serialize};

/// Опыт за удачное мелкое событие.
pub const MINOR_XP: u64 = 25;

/// Опыт за удачное событие на привале.
pub const REST_XP: u64 = 35;

/// Короче этого отрезок привалом не считается: остановка на полминуты — это
/// не привал, а просто заминка.
pub const REST_MIN_STEPS: u64 = 25;

/// Опыт за удачно разрешённое событие с выбором.
pub const CHOICE_XP: u64 = 90;

/// Верхняя граница вероятности: даже с огромным запасом остаётся шанс, что
/// в этот раз ничего не случилось. Иначе путешествие превращается в автомат.
pub const MAX_CHOICE_CHANCE: u64 = 900; // из 1000

/// Первая запись в дневнике. Появляется сразу при создании героя, чтобы
/// человек не смотрел в пустой экран, пока копится первое событие.
pub const JOURNEY_START: &str =
    "Вышел в путь на рассвете. Впереди дорога, за спиной — ничего интересного.";

/// Сколько шагов нужно, чтобы событие с выбором стало возможным.
///
/// Первое событие даётся почти сразу: игра должна показать, что она вообще
/// умеет, в первые же минуты. Дальше промежутки растут до обычных — иначе
/// путешествие превращается в поток вопросов.
pub fn min_steps_for_choice(choices_seen: u64) -> u64 {
    match choices_seen {
        0 => 20,
        1 => 90,
        2 => 180,
        _ => 300,
    }
}

/// При таком запасе шагов событие почти наверняка предложат.
pub fn steps_for_likely_choice(choices_seen: u64) -> u64 {
    match choices_seen {
        0 => 60,
        1 => 400,
        2 => 1_200,
        _ => 3_000,
    }
}

/// Один шанс из этого числа интервалов на мелкое событие.
///
/// В начале пути события идут часто, потом разрежаются до одного примерно на
/// полчаса работы. Причина та же: пустой дневник в первый день выглядит как
/// сломанная программа, а не как тихое путешествие.
pub fn minor_event_odds(minor_seen: u64) -> u64 {
    match minor_seen {
        0 => 4,
        1 => 10,
        2 => 20,
        3..=5 => 45,
        6..=10 => 90,
        _ => 150,
    }
}

/// Один шанс из этого числа привалов на событие.
///
/// Первый привал в жизни героя не пустует никогда — иначе игрок так и не
/// узнает, что на привалах вообще что-то бывает. Дальше примерно каждый
/// четвёртый: привал должен оставаться отдыхом, а не второй дорогой.
pub fn rest_event_odds(rests_seen: u64) -> u64 {
    match rests_seen {
        0 => 1,
        1 => 2,
        2 => 3,
        _ => 4,
    }
}

/// Случилось ли что-нибудь на этом привале.
pub fn rest_event_happens(rng: &mut Rng, rests_seen: u64) -> bool {
    rng.below(rest_event_odds(rests_seen)) == 0
}

/// Мелкое событие: разрешается само, игрока не спрашивают.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MinorEvent {
    pub id: &'static str,
    pub prompt: &'static str,
    pub stat: Stat,
    pub dc: i32,
    pub on_success: &'static str,
    pub on_failure: &'static str,
}

/// Один из вариантов ответа в событии с выбором.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChoiceOption {
    pub label: &'static str,
    pub stat: Stat,
    pub dc: i32,
    pub on_success: &'static str,
    pub on_failure: &'static str,
}

/// Событие, которое ждёт решения игрока.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChoiceEvent {
    pub id: &'static str,
    pub prompt: &'static str,
    /// Ровно два варианта, и они проверяют **разные** характеристики —
    /// иначе выбор не выбор, а формальность.
    pub options: [ChoiceOption; 2],
}

pub const MINOR_EVENTS: &[MinorEvent] = &[
    MinorEvent {
        id: "hill",
        prompt: "Дорога пошла в гору.",
        stat: Stat::Strength,
        dc: 11,
        on_success: "Подъём дался легко, к вершине вышел даже не запыхавшись.",
        on_failure: "Пришлось сесть на камень и отдышаться.",
    },
    MinorEvent {
        id: "fallen_tree",
        prompt: "Через тропу упало дерево.",
        stat: Stat::Strength,
        dc: 12,
        on_success: "Отволок ствол в сторону — теперь пройдут и другие.",
        on_failure: "Перелез сверху, зацепившись плащом.",
    },
    MinorEvent {
        id: "fork",
        prompt: "Развилка, а указателя нет.",
        stat: Stat::Intellect,
        dc: 11,
        on_success: "По мху на камнях понял, где север, и не ошибся.",
        on_failure: "Свернул не туда и потерял полчаса.",
    },
    MinorEvent {
        id: "glint",
        prompt: "В траве у обочины что-то блеснуло.",
        stat: Stat::Agility,
        dc: 12,
        on_success: "Медная пуговица с чьего-то мундира. Пусть будет.",
        on_failure: "Пока разгребал траву, блеск пропал.",
    },
    MinorEvent {
        id: "hat",
        prompt: "Ветер сорвал шляпу и понёс по полю.",
        stat: Stat::Agility,
        dc: 10,
        on_success: "Догнал в три прыжка.",
        on_failure: "Шляпа улетела в овраг. Прощай, шляпа.",
    },
    MinorEvent {
        id: "stone",
        prompt: "На придорожном камне выбита надпись.",
        stat: Stat::Intellect,
        dc: 13,
        on_success: "Разобрал старые буквы: до города — два дня пути.",
        on_failure: "Буквы стёрлись, ничего не понять.",
    },
    MinorEvent {
        id: "ford",
        prompt: "Ручей разлился поперёк тропы.",
        stat: Stat::Agility,
        dc: 11,
        on_success: "Перескакал по камням, не намокнув.",
        on_failure: "Промочил сапоги по самый край.",
    },
    MinorEvent {
        id: "rain",
        prompt: "Ливень застал в чистом поле.",
        stat: Stat::Strength,
        dc: 12,
        on_success: "Дошёл до рощи, не сбавив шага.",
        on_failure: "Вымок насквозь и продрог.",
    },
    MinorEvent {
        id: "bees",
        prompt: "Пчёлы устроили улей прямо у тропы.",
        stat: Stat::Agility,
        dc: 13,
        on_success: "Прошёл тихо-тихо, никого не потревожив.",
        on_failure: "Одна всё-таки нашла, куда ужалить.",
    },
    MinorEvent {
        id: "long_road",
        prompt: "Дорога тянется и тянется: ни поворота, ни приметы.",
        stat: Stat::Endurance,
        dc: 11,
        on_success: "Шёл ровным шагом и не сбавил до самого вечера.",
        on_failure: "К полудню ноги стали чужими, пришлось плестись.",
    },
    MinorEvent {
        id: "heat",
        prompt: "Солнце палит, а тени нет до самого горизонта.",
        stat: Stat::Endurance,
        dc: 12,
        on_success: "Пережил пекло на одной фляге и даже не сбился с шага.",
        on_failure: "Отсиживался в канаве, пока не спало.",
    },
    MinorEvent {
        id: "mud",
        prompt: "Дорогу развезло, каждый шаг тяжелее прежнего.",
        stat: Stat::Endurance,
        dc: 12,
        on_success: "Пропахал грязь до твёрдого места и вышел засветло.",
        on_failure: "Увяз по щиколотку и потерял полдня.",
    },
    MinorEvent {
        id: "mill",
        prompt: "У дороги стоит заброшенная мельница.",
        stat: Stat::Intellect,
        dc: 12,
        on_success: "Понял, как повернуть заслонку, — колесо скрипнуло и пошло.",
        on_failure: "Механизм давно заело, разобраться не вышло.",
    },
];

/// События привала. Разрешаются сами, как и мелкие, но происходят на
/// стоянке, а не в дороге — отсюда другой тон и другие заботы.
pub const REST_EVENTS: &[MinorEvent] = &[
    MinorEvent {
        id: "rest_fire",
        prompt: "Привал. Хворост сырой, костёр никак не хочет заниматься.",
        stat: Stat::Intellect,
        dc: 11,
        on_success: "Настрогал щепы из сердцевины — занялось с первой искры.",
        on_failure: "Провозился до темноты и лёг спать без огня.",
    },
    MinorEvent {
        id: "rest_spring",
        prompt: "У стоянки нашёлся родник, но выход завален камнями.",
        stat: Stat::Strength,
        dc: 12,
        on_success: "Разобрал завал, и вода пошла чистая и холодная.",
        on_failure: "Камни не поддались. Пил из фляги, что осталась.",
    },
    MinorEvent {
        id: "rest_rustle",
        prompt: "Ночью в кустах кто-то завозился.",
        stat: Stat::Agility,
        dc: 12,
        on_success: "Приподнялся тихо и разглядел ежа. Пожелал ему доброй ночи.",
        on_failure: "Проворочался до рассвета, вслушиваясь в темноту.",
    },
    MinorEvent {
        id: "rest_boot",
        prompt: "На привале обнаружилось, что подошва просит починки.",
        stat: Stat::Intellect,
        dc: 12,
        on_success: "Приладил заплату из куска ремня — держит крепче прежнего.",
        on_failure: "Замотал как вышло. До первой лужи хватит.",
    },
    MinorEvent {
        id: "rest_cold",
        prompt: "К ночи похолодало, а дров осталось на пару часов.",
        stat: Stat::Strength,
        dc: 11,
        on_success: "Натаскал валежника впрок и спал в тепле.",
        on_failure: "Кутался в плащ и всё равно продрог.",
    },
    MinorEvent {
        id: "rest_trader",
        prompt: "Мимо стоянки идёт торговец и рад поболтать.",
        stat: Stat::Intellect,
        dc: 12,
        on_success: "Выменял горсть орехов на добрый совет про здешние дороги.",
        on_failure: "Торговец оказался неразговорчив и быстро ушёл.",
    },
    MinorEvent {
        id: "rest_stars",
        prompt: "Небо расчистилось, звёзды видны наперечёт.",
        stat: Stat::Intellect,
        dc: 13,
        on_success: "Нашёл нужную звезду и понял, куда идти утром.",
        on_failure: "Засмотрелся и уснул, так ничего и не высмотрев.",
    },
    MinorEvent {
        id: "rest_bird",
        prompt: "К костру подсела птица и косится на котомку.",
        stat: Stat::Agility,
        dc: 10,
        on_success: "Успел прикрыть припасы, а птице отсыпал крошек отдельно.",
        on_failure: "Пока отвернулся, половина сухаря улетела.",
    },
    MinorEvent {
        id: "rest_roots",
        prompt: "Место под ночлег попалось корявое, всё в корнях.",
        stat: Stat::Strength,
        dc: 11,
        on_success: "Наломал лапника и устроился так, что спал как дома.",
        on_failure: "Спина потом припоминала эту ночь ещё полдня.",
    },
    MinorEvent {
        id: "rest_short",
        prompt: "Привал вышел коротким: до темноты надо успеть дальше.",
        stat: Stat::Endurance,
        dc: 12,
        on_success: "Поднялся без уговоров и до сумерек прошёл ещё немало.",
        on_failure: "Раскис у костра и просидел до самой ночи.",
    },
    MinorEvent {
        id: "rest_drizzle",
        prompt: "Всю ночь моросило, толком поспать не вышло.",
        stat: Stat::Endurance,
        dc: 11,
        on_success: "Утром встал как ни в чём не бывало.",
        on_failure: "Полдня шёл, зевая на каждом шагу.",
    },
    MinorEvent {
        id: "rest_map",
        prompt: "Достал на привале дорожные заметки — и половину не разобрать.",
        stat: Stat::Intellect,
        dc: 12,
        on_success: "Переписал начисто, пока помнил, что имел в виду.",
        on_failure: "Так и не понял, что означала эта закорючка.",
    },
];

pub const CHOICE_EVENTS: &[ChoiceEvent] = &[
    ChoiceEvent {
        id: "river",
        prompt: "Впереди река. Мост виден вдалеке, но прямо здесь есть брод.",
        options: [
            ChoiceOption {
                label: "Перейти вброд",
                stat: Stat::Strength,
                dc: 12,
                on_success: "Течение сильное, но выстоял и вышел на другой берег.",
                on_failure: "Едва не снесло. Выбрался ниже по течению, мокрый и злой.",
            },
            ChoiceOption {
                label: "Дойти до моста",
                stat: Stat::Agility,
                dc: 11,
                on_success: "Обошёл по камням быстрым шагом и вышел к мосту до темноты.",
                on_failure: "Крюк оказался длиннее, чем казался. Потерял полдня.",
            },
        ],
    },
    ChoiceEvent {
        id: "stranger",
        prompt: "У костра сидит незнакомец и машет рукой: садись, погрейся.",
        options: [
            ChoiceOption {
                label: "Подсесть и разговориться",
                stat: Stat::Intellect,
                dc: 12,
                on_success: "Наслушался про здешние тропы и узнал, где срезать.",
                on_failure: "Разговор вышел ни о чём, а время ушло.",
            },
            ChoiceOption {
                label: "Обойти стороной",
                stat: Stat::Agility,
                dc: 11,
                on_success: "Прошёл в стороне тихо, тот и не заметил.",
                on_failure: "Хрустнула ветка. Пришлось долго объясняться.",
            },
        ],
    },
    ChoiceEvent {
        id: "shortcut",
        prompt: "Тропа расходится: через лес короче, по дороге спокойнее.",
        options: [
            ChoiceOption {
                label: "Через лес",
                stat: Stat::Strength,
                dc: 13,
                on_success: "Продрался через бурелом и вышел к вечеру там, куда шёл бы два дня.",
                on_failure: "Чаща оказалась глуше, чем думалось. Вернулся на дорогу.",
            },
            ChoiceOption {
                label: "По дороге",
                stat: Stat::Intellect,
                dc: 10,
                on_success: "Рассчитал переходы и дошёл без спешки, зато без потерь.",
                on_failure: "Заплутал даже на дороге. Бывает.",
            },
        ],
    },
    ChoiceEvent {
        id: "cart",
        prompt: "В деревне у телеги отвалилось колесо, хозяин просит помочь.",
        options: [
            ChoiceOption {
                label: "Подставить плечо",
                stat: Stat::Strength,
                dc: 12,
                on_success: "Приподнял телегу, пока колесо ставили на место. Накормили за это.",
                on_failure: "Телега тяжелее, чем выглядела. Помог, чем смог.",
            },
            ChoiceOption {
                label: "Придумать, как поддеть",
                stat: Stat::Intellect,
                dc: 12,
                on_success: "Соорудил рычаг из жерди — телега поднялась сама.",
                on_failure: "Жердь треснула. Ставили как есть, руками.",
            },
        ],
    },
    ChoiceEvent {
        id: "chest",
        prompt: "У корней дерева стоит сундук. Замок висит, ключа нет.",
        options: [
            ChoiceOption {
                label: "Взломать",
                stat: Stat::Agility,
                dc: 13,
                on_success: "Замок щёлкнул. Внутри — сушёные яблоки и чей-то оловянный солдатик.",
                on_failure: "Замок не поддался, зато погнулась заколка.",
            },
            ChoiceOption {
                label: "Разгадать",
                stat: Stat::Intellect,
                dc: 13,
                on_success: "На крышке выцарапан порядок цифр. Сундук открылся сам.",
                on_failure: "Цифры не сложились ни во что осмысленное.",
            },
        ],
    },
    ChoiceEvent {
        id: "night_march",
        prompt: "До города день пути. Можно идти всю ночь, а можно заночевать в поле.",
        options: [
            ChoiceOption {
                label: "Идти без остановки",
                stat: Stat::Endurance,
                dc: 13,
                on_success: "Вышел к воротам на рассвете, усталый, но целый — и первым.",
                on_failure: "Под утро свалился у обочины и проспал до полудня.",
            },
            ChoiceOption {
                label: "Заночевать и выйти на рассвете",
                stat: Stat::Intellect,
                dc: 11,
                on_success: "Выспался, рассчитал переход и пришёл ровно к открытию ворот.",
                on_failure: "Проспал дольше, чем собирался, и весь день догонял.",
            },
        ],
    },
    ChoiceEvent {
        id: "pass",
        prompt: "Впереди высокий перевал. В обход низом — целый лишний день.",
        options: [
            ChoiceOption {
                label: "Через перевал",
                stat: Stat::Endurance,
                dc: 12,
                on_success: "Тянул подъём до самого гребня и спустился уже к ужину.",
                on_failure: "Выдохся на середине и заночевал прямо на камнях.",
            },
            ChoiceOption {
                label: "В обход низом",
                stat: Stat::Agility,
                dc: 11,
                on_success: "По низу прошёл легко и нагнал упущенное время.",
                on_failure: "Низина оказалась топкой, обход вышел дольше подъёма.",
            },
        ],
    },
    ChoiceEvent {
        id: "ravine",
        prompt: "Пастух показывает на овраг: через него срежешь полдня.",
        options: [
            ChoiceOption {
                label: "Спуститься в овраг",
                stat: Stat::Strength,
                dc: 12,
                on_success: "Склон крутой, но вылез наверх с другой стороны и вправду срезал.",
                on_failure: "Съехал вниз по глине и долго выбирался обратно.",
            },
            ChoiceOption {
                label: "Обойти по краю",
                stat: Stat::Agility,
                dc: 10,
                on_success: "Прошёл по самой кромке ровным шагом.",
                on_failure: "Кромка осыпалась, пришлось идти совсем в обход.",
            },
        ],
    },
];

/// Итог разрешённого события — то, что ложится в дневник.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EventOutcome {
    pub prompt: String,
    pub text: String,
    pub check: Check,
    pub xp: u64,
}

pub fn pick_minor(rng: &mut Rng) -> &'static MinorEvent {
    &MINOR_EVENTS[rng.below(MINOR_EVENTS.len() as u64) as usize]
}

pub fn pick_rest(rng: &mut Rng) -> &'static MinorEvent {
    &REST_EVENTS[rng.below(REST_EVENTS.len() as u64) as usize]
}

pub fn pick_choice(rng: &mut Rng) -> &'static ChoiceEvent {
    &CHOICE_EVENTS[rng.below(CHOICE_EVENTS.len() as u64) as usize]
}

pub fn choice_by_id(id: &str) -> Option<&'static ChoiceEvent> {
    CHOICE_EVENTS.iter().find(|e| e.id == id)
}

pub fn resolve_minor(rng: &mut Rng, event: &MinorEvent, stats: Stats) -> EventOutcome {
    resolve_auto(rng, event, stats, MINOR_XP)
}

pub fn resolve_rest(rng: &mut Rng, event: &MinorEvent, stats: Stats) -> EventOutcome {
    resolve_auto(rng, event, stats, REST_XP)
}

fn resolve_auto(rng: &mut Rng, event: &MinorEvent, stats: Stats, xp: u64) -> EventOutcome {
    let check = skill_check(rng, stats.modifier(event.stat), event.dc);
    EventOutcome {
        prompt: event.prompt.to_string(),
        text: if check.success {
            event.on_success.to_string()
        } else {
            event.on_failure.to_string()
        },
        check,
        xp: if check.success { xp } else { 0 },
    }
}

/// Разрешить выбор игрока.
///
/// При неудаче опыт всё равно капает, хоть и втрое меньше: игра ведёт дневник
/// работы, а не наказывает за неудачный бросок кубика.
pub fn resolve_choice(
    rng: &mut Rng,
    event: &ChoiceEvent,
    option: usize,
    stats: Stats,
) -> Option<EventOutcome> {
    let opt = event.options.get(option)?;
    let check = skill_check(rng, stats.modifier(opt.stat), opt.dc);
    Some(EventOutcome {
        prompt: event.prompt.to_string(),
        text: if check.success {
            opt.on_success.to_string()
        } else {
            opt.on_failure.to_string()
        },
        check,
        xp: if check.success {
            CHOICE_XP
        } else {
            CHOICE_XP / 3
        },
    })
}

/// Сколько шагов дал интервал работы.
///
/// Больше работы — дальше ушёл, но зависимость слабая: шаги считаются от
/// уже усечённого убывающей отдачей объёма, поэтому накрутить путь так же
/// невыгодно, как и опыт.
pub fn steps_for_tick(effective_total: f64) -> u64 {
    1 + (effective_total / 30.0).floor().max(0.0) as u64
}

/// Выпало ли мелкое событие на этом интервале.
pub fn minor_event_happens(rng: &mut Rng, minor_seen: u64) -> bool {
    rng.below(minor_event_odds(minor_seen)) == 0
}

/// То же с поправкой на класс: монах встречает события чаще прочих.
pub fn minor_event_happens_for(rng: &mut Rng, class: Class, minor_seen: u64) -> bool {
    let odds = (minor_event_odds(minor_seen) / class.event_rate()).max(1);
    rng.below(odds) == 0
}

/// Сколько шагов дал интервал с поправкой на класс.
pub fn steps_for_tick_of(class: Class, effective_total: f64) -> u64 {
    ((steps_for_tick(effective_total) as f64) * class.steps_rate())
        .round()
        .max(1.0) as u64
}

/// Предложить ли событие с выбором при открытии приложения.
///
/// Зависит только от накопленных шагов. Пока персонаж стоит на месте, шаги не
/// растут, поэтому повторные открытия окна ничего не приносят.
pub fn should_offer_choice(rng: &mut Rng, steps_since_choice: u64, choices_seen: u64) -> bool {
    let floor = min_steps_for_choice(choices_seen);
    if steps_since_choice < floor {
        return false;
    }
    let span = steps_for_likely_choice(choices_seen) - floor;
    let over = (steps_since_choice - floor).min(span);
    let chance = over * MAX_CHOICE_CHANCE / span;
    rng.below(1000) < chance
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::class::Class;

    #[test]
    fn у_событий_уникальные_идентификаторы() {
        let mut ids: Vec<&str> = MINOR_EVENTS.iter().map(|e| e.id).collect();
        ids.extend(REST_EVENTS.iter().map(|e| e.id));
        ids.extend(CHOICE_EVENTS.iter().map(|e| e.id));
        let before = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(before, ids.len(), "идентификаторы событий повторяются");
    }

    #[test]
    fn сложности_событий_в_разумных_пределах() {
        for e in MINOR_EVENTS.iter().chain(REST_EVENTS) {
            assert!((8..=16).contains(&e.dc), "{}: сложность {}", e.id, e.dc);
        }
        for e in CHOICE_EVENTS {
            for o in &e.options {
                assert!((8..=16).contains(&o.dc), "{}: сложность {}", e.id, o.dc);
            }
        }
    }

    #[test]
    fn варианты_выбора_проверяют_разные_характеристики() {
        // Иначе выбор перестаёт быть выбором: оба пути упираются в одно и то же.
        for e in CHOICE_EVENTS {
            assert_ne!(
                e.options[0].stat, e.options[1].stat,
                "{}: оба варианта проверяют одну характеристику",
                e.id
            );
        }
    }

    #[test]
    fn все_характеристики_встречаются_в_событиях() {
        for stat in Stat::ALL {
            assert!(
                MINOR_EVENTS.iter().any(|e| e.stat == stat),
                "{} не проверяется ни одним мелким событием",
                stat.name_ru()
            );
            assert!(
                REST_EVENTS.iter().any(|e| e.stat == stat),
                "{} не встречается на привале",
                stat.name_ru()
            );
            assert!(
                CHOICE_EVENTS
                    .iter()
                    .any(|e| e.options.iter().any(|o| o.stat == stat)),
                "{} не встречается в событиях с выбором",
                stat.name_ru()
            );
        }
    }

    #[test]
    fn у_событий_непустые_тексты() {
        for e in MINOR_EVENTS.iter().chain(REST_EVENTS) {
            assert!(!e.prompt.is_empty() && !e.on_success.is_empty() && !e.on_failure.is_empty());
        }
        for e in CHOICE_EVENTS {
            assert!(!e.prompt.is_empty());
            for o in &e.options {
                assert!(
                    !o.label.is_empty() && !o.on_success.is_empty() && !o.on_failure.is_empty()
                );
            }
        }
    }

    #[test]
    fn исход_события_совпадает_с_броском() {
        let stats = Class::Wizard.base_stats();
        for seed in 0..200u64 {
            let mut rng = Rng::from_seed(seed);
            let e = pick_minor(&mut rng);
            let out = resolve_minor(&mut rng, e, stats);
            if out.check.success {
                assert_eq!(out.text, e.on_success);
                assert_eq!(out.xp, MINOR_XP);
            } else {
                assert_eq!(out.text, e.on_failure);
                assert_eq!(out.xp, 0);
            }
        }
    }

    #[test]
    fn неудачный_выбор_всё_равно_даёт_немного_опыта() {
        let stats = Class::Wizard.base_stats();
        let mut seen_failure = false;
        for seed in 0..300u64 {
            let mut rng = Rng::from_seed(seed);
            let e = pick_choice(&mut rng);
            let out = resolve_choice(&mut rng, e, 0, stats).unwrap();
            if !out.check.success {
                assert!(out.xp > 0, "неудача не должна оставлять совсем ни с чем");
                assert!(out.xp < CHOICE_XP);
                seen_failure = true;
            }
        }
        assert!(seen_failure, "в выборке не встретилось неудач");
    }

    #[test]
    fn несуществующий_вариант_отклоняется() {
        let mut rng = Rng::from_seed(1);
        let e = pick_choice(&mut rng);
        assert!(resolve_choice(&mut rng, e, 2, Class::Bard.base_stats()).is_none());
    }

    #[test]
    fn событие_ищется_по_идентификатору() {
        for e in CHOICE_EVENTS {
            assert_eq!(choice_by_id(e.id), Some(e));
        }
        assert!(choice_by_id("нет такого").is_none());
    }

    #[test]
    fn шаги_растут_но_не_пропорционально_объёму() {
        assert_eq!(steps_for_tick(0.0), 1, "даже слабый интервал даёт шаг");
        let small = steps_for_tick(20.0);
        let big = steps_for_tick(72.0);
        assert!(big > small);
        assert!(
            big < small * 4,
            "объём не должен разгонять путь: {small} против {big}"
        );
    }

    #[test]
    fn без_шагов_событие_с_выбором_не_предлагают() {
        let mut rng = Rng::from_seed(5);
        for seen in 0..5u64 {
            for steps in 0..min_steps_for_choice(seen) {
                assert!(
                    !should_offer_choice(&mut rng, steps, seen),
                    "событие предложено при {steps} шагах (событий позади: {seen})"
                );
            }
        }
    }

    #[test]
    fn повторные_открытия_без_ходьбы_ничего_не_дают() {
        // Ровно то, ради чего вероятность привязана к шагам: открыл окно
        // десять раз подряд — на десятый ничего не будет.
        let mut rng = Rng::from_seed(7);
        let offers = (0..100)
            .filter(|_| should_offer_choice(&mut rng, min_steps_for_choice(0) - 1, 0))
            .count();
        assert_eq!(offers, 0);
    }

    #[test]
    fn первое_событие_наступает_заметно_раньше_последующих() {
        // Первый час игры не должен быть пустым: игра обязана показать, что
        // она умеет, в первые минуты.
        assert!(min_steps_for_choice(0) * 5 < min_steps_for_choice(9));
        assert!(steps_for_likely_choice(0) * 5 < steps_for_likely_choice(9));
    }

    #[test]
    fn пороги_событий_только_растут() {
        for seen in 1..20u64 {
            assert!(min_steps_for_choice(seen) >= min_steps_for_choice(seen - 1));
            assert!(steps_for_likely_choice(seen) >= steps_for_likely_choice(seen - 1));
            assert!(minor_event_odds(seen) >= minor_event_odds(seen - 1));
        }
    }

    #[test]
    fn порог_вероятного_события_всегда_выше_порога_возможного() {
        for seen in 0..20u64 {
            assert!(
                steps_for_likely_choice(seen) > min_steps_for_choice(seen),
                "при {seen} событиях позади диапазон вырожден"
            );
        }
    }

    #[test]
    fn с_большим_запасом_шагов_событие_обычно_выпадает() {
        let mut rng = Rng::from_seed(11);
        let offers = (0..1000)
            .filter(|_| should_offer_choice(&mut rng, steps_for_likely_choice(9) * 2, 9))
            .count();
        assert!(
            (820..=960).contains(&offers),
            "ожидалось около 900 предложений из 1000, вышло {offers}"
        );
    }

    #[test]
    fn первое_мелкое_событие_приходит_быстро() {
        // В среднем за четыре интервала, то есть меньше минуты работы.
        let mut rng = Rng::from_seed(13);
        let mut total = 0u64;
        let runs = 500;
        for _ in 0..runs {
            let mut ticks = 0u64;
            while !minor_event_happens(&mut rng, 0) {
                ticks += 1;
                assert!(ticks < 500, "первое событие не наступило вовсе");
            }
            total += ticks;
        }
        let average = total / runs;
        assert!(
            average <= 8,
            "первое событие в среднем через {average} интервалов — слишком долго для начала игры"
        );
    }

    #[test]
    fn дальше_мелкие_события_разрежаются() {
        let mut rng = Rng::from_seed(17);
        let ticks = 100_000;
        let hits = (0..ticks)
            .filter(|_| minor_event_happens(&mut rng, 50))
            .count();
        let expected = ticks / minor_event_odds(50) as usize;
        assert!(
            hits > expected * 8 / 10 && hits < expected * 12 / 10,
            "частота мелких событий уехала: {hits} на {ticks} интервалов"
        );
    }

    #[test]
    fn первый_привал_никогда_не_пустует() {
        // Иначе игрок может так и не узнать, что на привалах вообще что-то
        // происходит.
        let mut rng = Rng::from_seed(21);
        for _ in 0..200 {
            assert!(rest_event_happens(&mut rng, 0));
        }
    }

    #[test]
    fn дальше_привал_бывает_и_пустым() {
        let mut rng = Rng::from_seed(23);
        let runs = 4_000;
        let hits = (0..runs)
            .filter(|_| rest_event_happens(&mut rng, 20))
            .count();
        assert!(
            hits > 0 && hits < runs,
            "привал должен иногда пустовать, а иногда нет: {hits} из {runs}"
        );
        let expected = runs / rest_event_odds(20) as usize;
        assert!(
            hits > expected * 8 / 10 && hits < expected * 12 / 10,
            "частота событий на привале уехала: {hits} из {runs}"
        );
    }

    #[test]
    fn события_привала_не_разрежаются_бесконечно() {
        // Привал — это отдых, а не вторая дорога: чаще одного события на
        // привал не бывает, но и совсем исчезать они не должны.
        for seen in 0..100u64 {
            assert!((1..=6).contains(&rest_event_odds(seen)));
        }
    }

    #[test]
    fn на_привале_платят_не_меньше_чем_в_дороге() {
        // Привал случается заметно реже мелких событий, поэтому и весит больше.
        // Проверка на этапе компиляции: нарушить это можно только правкой
        // констант, и тогда сборка не пройдёт вовсе.
        const { assert!(REST_XP >= MINOR_XP) };
    }

    #[test]
    fn исход_привала_совпадает_с_броском() {
        let stats = Class::Warrior.base_stats();
        for seed in 0..200u64 {
            let mut rng = Rng::from_seed(seed);
            let e = pick_rest(&mut rng);
            let out = resolve_rest(&mut rng, e, stats);
            if out.check.success {
                assert_eq!(out.text, e.on_success);
                assert_eq!(out.xp, REST_XP);
            } else {
                assert_eq!(out.text, e.on_failure);
                assert_eq!(out.xp, 0);
            }
        }
    }

    #[test]
    fn события_воспроизводятся_по_зерну() {
        let run = || {
            let mut rng = Rng::from_seed(999);
            let e = pick_minor(&mut rng);
            resolve_minor(&mut rng, e, Class::Rogue.base_stats())
        };
        assert_eq!(run(), run());
    }
}
