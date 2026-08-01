use super::*;
use shlick_core::class::CharacterDraft;
use shlick_core::Waypoint;

fn draft(name: &str, class: Class) -> CharacterDraft {
    let mut d = CharacterDraft::new(name, class);
    d.spent_intellect = 3;
    d
}

fn store() -> Store {
    Store::in_memory().expect("база в памяти")
}

#[test]
fn миграции_доводят_базу_до_последней_версии() {
    let s = store();
    assert_eq!(s.schema_version().unwrap(), latest_version());
}

#[test]
fn повторная_миграция_ничего_не_ломает() {
    let dir = std::env::temp_dir().join(format!("shlick-test-{}", now_ms()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("shlick.db");

    let s = Store::open(&path).unwrap();
    let id = s.create_character(&draft("Артём", Class::Wizard)).unwrap();
    drop(s);

    // Второе открытие того же файла: схема уже свежая, данные на месте.
    let s = Store::open(&path).unwrap();
    assert_eq!(s.schema_version().unwrap(), latest_version());
    assert_eq!(s.character(id).unwrap().name, "Артём");

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn идентификатор_игрока_создаётся_один_раз() {
    let s = store();
    let a = s.player_id().unwrap();
    let b = s.player_id().unwrap();
    assert_eq!(a, b, "идентификатор не должен меняться между вызовами");
    assert_eq!(a.len(), 32);
}

#[test]
fn созданный_персонаж_становится_активным() {
    let s = store();
    assert!(s.active_character().unwrap().is_none());
    let id = s.create_character(&draft("Артём", Class::Wizard)).unwrap();
    let active = s.active_character().unwrap().expect("активный есть");
    assert_eq!(active.id, id);
    assert_eq!(active.class, Class::Wizard);
}

#[test]
fn очки_создания_попадают_в_характеристики() {
    let s = store();
    let id = s.create_character(&draft("Артём", Class::Wizard)).unwrap();
    let c = s.character(id).unwrap();
    assert_eq!(c.stats.intellect, Class::Wizard.base_stats().intellect + 3);
    assert_eq!(c.stats.agility, Class::Wizard.base_stats().agility);
}

#[test]
fn негодная_заготовка_не_сохраняется() {
    let s = store();
    // Очки не распределены.
    let bad = CharacterDraft::new("Артём", Class::Wizard);
    assert!(matches!(
        s.create_character(&bad),
        Err(Error::InvalidDraft(_))
    ));
    assert!(s.characters().unwrap().is_empty());
}

#[test]
fn персонажей_может_быть_несколько_а_активный_один() {
    let s = store();
    let a = s.create_character(&draft("Первый", Class::Wizard)).unwrap();
    let b = s
        .create_character(&draft("Второй", Class::Warrior))
        .unwrap();

    assert_eq!(s.characters().unwrap().len(), 2);
    assert_eq!(s.active_character().unwrap().unwrap().id, b);

    s.set_active(a).unwrap();
    assert_eq!(s.active_character().unwrap().unwrap().id, a);

    // Ровно одна строка активности — второго активного завести нельзя.
    let rows: i64 = s
        .conn
        .query_row("SELECT COUNT(*) FROM active_character", [], |r| r.get(0))
        .unwrap();
    assert_eq!(rows, 1);
}

#[test]
fn переключение_на_несуществующего_отклоняется() {
    let s = store();
    s.create_character(&draft("Артём", Class::Wizard)).unwrap();
    assert!(matches!(
        s.set_active(999),
        Err(Error::NoSuchCharacter(999))
    ));
}

#[test]
fn неактивный_персонаж_замирает() {
    let s = store();
    let a = s.create_character(&draft("Первый", Class::Wizard)).unwrap();
    let b = s
        .create_character(&draft("Второй", Class::Warrior))
        .unwrap();

    // Активен второй; опыт капает ему.
    s.record_activity(
        b,
        ActivityRecord {
            xp: 50,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(s.character(a).unwrap().total_xp, 0);
    assert_eq!(s.character(b).unwrap().total_xp, 50);

    // Переключились — прогресс первого на месте, второго тоже.
    s.set_active(a).unwrap();
    s.record_activity(
        a,
        ActivityRecord {
            xp: 30,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(s.character(a).unwrap().total_xp, 30);
    assert_eq!(s.character(b).unwrap().total_xp, 50);
}

#[test]
fn архивный_персонаж_не_удаляется() {
    let s = store();
    let id = s.create_character(&draft("Артём", Class::Wizard)).unwrap();
    s.record_activity(
        id,
        ActivityRecord {
            xp: 700,
            ..Default::default()
        },
    )
    .unwrap();
    s.archive(id).unwrap();

    let c = s.character(id).unwrap();
    assert!(c.archived, "персонаж должен быть помечен архивным");
    assert_eq!(c.total_xp, 700, "прогресс архивного сохраняется");
    assert_eq!(s.characters().unwrap().len(), 1);
}

#[test]
fn опыт_накапливается_и_даёт_уровень() {
    let s = store();
    let id = s.create_character(&draft("Артём", Class::Wizard)).unwrap();
    assert_eq!(s.character(id).unwrap().level(), 1);

    for _ in 0..10 {
        s.record_activity(
            id,
            ActivityRecord {
                keys: 30,
                xp: 50,
                ..Default::default()
            },
        )
        .unwrap();
    }
    let c = s.character(id).unwrap();
    assert_eq!(c.total_xp, 500);
    assert_eq!(c.level(), 2, "400 опыта — это второй уровень");
    assert_eq!(s.activity_count(id).unwrap(), 10);
}

#[test]
fn прореживание_журнала_не_трогает_опыт() {
    let s = store();
    let id = s.create_character(&draft("Артём", Class::Wizard)).unwrap();
    for _ in 0..5 {
        s.record_activity(
            id,
            ActivityRecord {
                xp: 100,
                ..Default::default()
            },
        )
        .unwrap();
    }
    // Записи только что созданы, поэтому старше суток ничего нет.
    assert_eq!(s.prune_activity(1).unwrap(), 0);
    assert_eq!(s.activity_count(id).unwrap(), 5);

    // «Старше нуля дней» — это строго раньше текущего момента, поэтому даём
    // времени сдвинуться: записи, сделанные в ту же миллисекунду, не старые.
    std::thread::sleep(std::time::Duration::from_millis(3));
    assert_eq!(s.prune_activity(0).unwrap(), 5);
    assert_eq!(s.activity_count(id).unwrap(), 0);
    assert_eq!(
        s.character(id).unwrap().total_xp,
        500,
        "опыт хранится у персонажа, а не считается из журнала"
    );
}

#[test]
fn шаги_накапливаются() {
    let s = store();
    let id = s.create_character(&draft("Артём", Class::Rogue)).unwrap();
    s.add_steps(id, 120).unwrap();
    s.add_steps(id, 80).unwrap();
    assert_eq!(s.character(id).unwrap().steps, 200);
}

#[test]
fn дневник_отдаёт_свежие_записи_первыми() {
    let s = store();
    let id = s.create_character(&draft("Артём", Class::Bard)).unwrap();
    s.add_journal(id, "event", "Перешёл реку вброд").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(2));
    s.add_journal(id, "event", "Нашёл шляпу").unwrap();

    let rows = s.journal(id, 10).unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].2, "Нашёл шляпу");
}

#[test]
fn все_классы_переживают_запись_и_чтение() {
    let s = store();
    for class in Class::ALL {
        let mut d = CharacterDraft::new(class.name_ru(), class);
        d.spent_strength = 3;
        let id = s.create_character(&d).unwrap();
        assert_eq!(s.character(id).unwrap().class, class);
    }
}

#[test]
fn внешность_по_умолчанию_пустой_список() {
    let s = store();
    let id = s.create_character(&draft("Артём", Class::Wizard)).unwrap();
    assert_eq!(s.character(id).unwrap().appearance, "[]");
}

#[test]
fn шаги_двигают_и_общий_путь_и_счётчик_до_события() {
    let s = store();
    let id = s.create_character(&draft("Артём", Class::Rogue)).unwrap();
    s.add_steps(id, 250).unwrap();
    assert_eq!(s.character(id).unwrap().steps, 250);
    assert_eq!(s.steps_since_choice(id).unwrap(), 250);
}

#[test]
fn отложенное_событие_обнуляет_счётчик_шагов() {
    let s = store();
    let id = s.create_character(&draft("Артём", Class::Rogue)).unwrap();
    s.add_steps(id, 900).unwrap();
    s.set_pending_choice(id, "river").unwrap();

    assert_eq!(s.pending_choice(id).unwrap().as_deref(), Some("river"));
    assert_eq!(s.steps_since_choice(id).unwrap(), 0, "счётчик сбрасывается");
    assert_eq!(s.character(id).unwrap().steps, 900, "общий путь не трогаем");
}

#[test]
fn ожидающее_событие_на_персонажа_не_больше_одного() {
    let s = store();
    let id = s.create_character(&draft("Артём", Class::Bard)).unwrap();
    s.set_pending_choice(id, "river").unwrap();
    s.set_pending_choice(id, "chest").unwrap();

    // Очередь не копится: вернувшийся из отпуска не должен получить десяток
    // вопросов подряд.
    let rows: i64 = s
        .conn
        .query_row("SELECT COUNT(*) FROM pending_choice", [], |r| r.get(0))
        .unwrap();
    assert_eq!(rows, 1);
    assert_eq!(s.pending_choice(id).unwrap().as_deref(), Some("chest"));
}

#[test]
fn событие_ждёт_пока_его_не_разрешат() {
    let s = store();
    let id = s.create_character(&draft("Артём", Class::Warrior)).unwrap();
    s.set_pending_choice(id, "cart").unwrap();
    assert!(s.pending_choice(id).unwrap().is_some());

    s.clear_pending_choice(id).unwrap();
    assert!(s.pending_choice(id).unwrap().is_none());
}

#[test]
fn у_разных_персонажей_свои_ожидающие_события() {
    let s = store();
    let a = s.create_character(&draft("Первый", Class::Wizard)).unwrap();
    let b = s
        .create_character(&draft("Второй", Class::Warrior))
        .unwrap();
    s.set_pending_choice(a, "river").unwrap();

    assert_eq!(s.pending_choice(a).unwrap().as_deref(), Some("river"));
    assert!(s.pending_choice(b).unwrap().is_none());
}

#[test]
fn опыт_за_событие_начисляется_отдельно_от_интервалов() {
    let s = store();
    let id = s.create_character(&draft("Артём", Class::Wizard)).unwrap();
    s.add_xp(id, 90).unwrap();
    assert_eq!(s.character(id).unwrap().total_xp, 90);
    // В журнал активности при этом ничего не легло: событие — не работа.
    assert_eq!(s.activity_count(id).unwrap(), 0);
}

#[test]
fn старая_база_доезжает_до_новой_схемы() {
    // Заводим базу так, как её создала бы первая версия программы, и
    // проверяем, что миграции доводят её до текущей, не потеряв данные.
    let dir = std::env::temp_dir().join(format!("shlick-migrate-{}", now_ms()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("shlick.db");

    {
        let c = rusqlite::Connection::open(&path).unwrap();
        c.execute_batch(
            "CREATE TABLE characters (
                 id INTEGER PRIMARY KEY, name TEXT NOT NULL, class TEXT NOT NULL,
                 intellect INTEGER NOT NULL, agility INTEGER NOT NULL,
                 strength INTEGER NOT NULL, total_xp INTEGER NOT NULL DEFAULT 0,
                 steps INTEGER NOT NULL DEFAULT 0,
                 appearance TEXT NOT NULL DEFAULT '[]',
                 created_at INTEGER NOT NULL, archived_at INTEGER);
             CREATE TABLE player (only_one INTEGER PRIMARY KEY CHECK (only_one = 1),
                 id TEXT NOT NULL, created_at INTEGER NOT NULL);
             CREATE TABLE active_character (only_one INTEGER PRIMARY KEY CHECK (only_one = 1),
                 character_id INTEGER NOT NULL REFERENCES characters(id));
             CREATE TABLE activity (id INTEGER PRIMARY KEY, character_id INTEGER NOT NULL,
                 at INTEGER NOT NULL, keys INTEGER NOT NULL, clicks INTEGER NOT NULL,
                 drags INTEGER NOT NULL, rejected INTEGER NOT NULL, xp INTEGER NOT NULL);
             CREATE TABLE journal (id INTEGER PRIMARY KEY, character_id INTEGER NOT NULL,
                 at INTEGER NOT NULL, kind TEXT NOT NULL, text TEXT NOT NULL);
             INSERT INTO characters (name, class, intellect, agility, strength, total_xp, created_at)
                 VALUES ('Старый', 'wizard', 9, 3, 2, 1234, 1);
             PRAGMA user_version = 1;",
        )
        .unwrap();
    }

    let s = Store::open(&path).unwrap();
    assert_eq!(s.schema_version().unwrap(), latest_version());
    let c = s.character(1).unwrap();
    assert_eq!(c.name, "Старый");
    assert_eq!(c.total_xp, 1234, "прогресс пережил миграцию");
    assert_eq!(
        s.steps_since_choice(1).unwrap(),
        0,
        "новая колонка со значением по умолчанию"
    );

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn привалы_считаются_отдельно_от_событий() {
    let s = store();
    let id = s.create_character(&draft("Артём", Class::Warrior)).unwrap();
    assert_eq!(s.character(id).unwrap().rests_seen, 0);

    s.count_rest(id).unwrap();
    s.count_rest(id).unwrap();
    let c = s.character(id).unwrap();
    assert_eq!(c.rests_seen, 2);
    assert_eq!(c.minor_seen, 0, "привалы не путаются с дорожными событиями");
    assert_eq!(c.choices_seen, 0);
}

#[test]
fn выносливость_сохраняется_и_читается() {
    let s = store();
    let mut d = CharacterDraft::new("Артём", Class::Paladin);
    d.spent_endurance = 3;
    let id = s.create_character(&d).unwrap();
    let c = s.character(id).unwrap();
    assert_eq!(c.stats.endurance, Class::Paladin.base_stats().endurance + 3);
}

#[test]
fn прокрутки_попадают_в_журнал_активности() {
    let s = store();
    let id = s.create_character(&draft("Артём", Class::Wizard)).unwrap();
    s.record_activity(
        id,
        ActivityRecord {
            scrolls: 7,
            xp: 5,
            ..Default::default()
        },
    )
    .unwrap();
    let n: i64 = s
        .conn
        .query_row(
            "SELECT scrolls FROM activity WHERE character_id = ?1",
            [id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(n, 7);
}

#[test]
fn возвращение_к_архивному_герою_достаёт_его_из_архива() {
    let s = store();
    let a = s.create_character(&draft("Первый", Class::Wizard)).unwrap();
    let b = s
        .create_character(&draft("Второй", Class::Warrior))
        .unwrap();
    s.archive(a).unwrap();
    assert!(s.character(a).unwrap().archived);

    s.set_active(a).unwrap();
    let c = s.character(a).unwrap();
    assert!(!c.archived, "снова играем им — значит он не в архиве");
    assert_eq!(s.active_character().unwrap().unwrap().id, a);
    // Второй при этом в архив не уехал: он просто перестал быть активным.
    assert!(!s.character(b).unwrap().archived);
}

#[test]
fn выгрузка_содержит_героев_и_дневник() {
    let s = store();
    let id = s.create_character(&draft("Артём", Class::Wizard)).unwrap();
    s.add_journal(id, "start", "Вышел в путь").unwrap();
    s.record_activity(
        id,
        ActivityRecord {
            keys: 12,
            scrolls: 3,
            xp: 7,
            ..Default::default()
        },
    )
    .unwrap();

    let json = s.export_json().unwrap();
    assert!(json.contains("Артём"));
    assert!(json.contains("волшебник"));
    assert!(json.contains("Вышел в путь"));
    assert!(json.contains("\"прокруток\": 3"));
}

#[test]
fn выгрузка_переживает_кавычки_в_имени() {
    // Имя вводит человек, и кавычка не должна ломать файл.
    let s = store();
    let mut d = CharacterDraft::new("Он \"Тихий\"", Class::Rogue);
    d.spent_agility = 3;
    s.create_character(&d).unwrap();

    let json = s.export_json().unwrap();
    assert!(
        json.contains(r#"\"Тихий\""#),
        "кавычки должны быть экранированы"
    );
}

#[test]
fn удаление_стирает_всё_включая_игрока() {
    let s = store();
    let id = s.create_character(&draft("Артём", Class::Wizard)).unwrap();
    s.add_journal(id, "start", "Вышел в путь").unwrap();
    s.record_activity(
        id,
        ActivityRecord {
            xp: 5,
            ..Default::default()
        },
    )
    .unwrap();
    s.set_pending_choice(id, "river").unwrap();
    let before = s.player_id().unwrap();

    s.wipe().unwrap();

    assert!(s.characters().unwrap().is_empty());
    assert!(s.active_character().unwrap().is_none());
    assert_eq!(s.schema_version().unwrap(), latest_version(), "схема цела");

    // Идентификатор игрока тоже стёрт: заводится новый.
    let after = s.player_id().unwrap();
    assert_ne!(before, after);
}

#[test]
fn после_удаления_можно_начать_заново() {
    let s = store();
    s.create_character(&draft("Первый", Class::Wizard)).unwrap();
    s.wipe().unwrap();

    let id = s.create_character(&draft("Новый", Class::Monk)).unwrap();
    assert_eq!(s.active_character().unwrap().unwrap().id, id);
    assert_eq!(s.character(id).unwrap().name, "Новый");
}

#[test]
fn маршрут_сохраняется_по_порядку() {
    let s = store();
    let id = s.create_character(&draft("Артём", Class::Monk)).unwrap();
    for i in 0..3 {
        s.add_waypoint(
            id,
            Waypoint {
                x: i as f64,
                y: (i * 2) as f64,
            },
            100 + i as u64,
            if i == 1 {
                Some("Костёр не занялся")
            } else {
                None
            },
        )
        .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(2));
    }

    let route = s.route(id).unwrap();
    assert_eq!(route.len(), 3);
    assert_eq!(route[0].point.x, 0.0);
    assert_eq!(route[2].point.y, 4.0);
    assert_eq!(route[1].note.as_deref(), Some("Костёр не занялся"));
    assert!(route[0].note.is_none(), "тихий привал остаётся без записи");
}

#[test]
fn у_каждого_героя_свой_путь() {
    let s = store();
    let a = s.create_character(&draft("Первый", Class::Wizard)).unwrap();
    let b = s
        .create_character(&draft("Второй", Class::Warrior))
        .unwrap();
    s.add_waypoint(a, Waypoint { x: 5.0, y: 5.0 }, 50, None)
        .unwrap();

    assert_eq!(s.route(a).unwrap().len(), 1);
    assert!(s.route(b).unwrap().is_empty());
}

#[test]
fn удаление_стирает_и_маршрут() {
    let s = store();
    let id = s.create_character(&draft("Артём", Class::Ranger)).unwrap();
    s.add_waypoint(id, Waypoint { x: 1.0, y: 1.0 }, 30, None)
        .unwrap();
    s.wipe().unwrap();

    let n: i64 = s
        .conn
        .query_row("SELECT COUNT(*) FROM route", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 0);
}
