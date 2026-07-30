use super::*;
use shlick_core::class::CharacterDraft;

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
    let b = s.create_character(&draft("Второй", Class::Warrior)).unwrap();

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
    assert!(matches!(s.set_active(999), Err(Error::NoSuchCharacter(999))));
}

#[test]
fn неактивный_персонаж_замирает() {
    let s = store();
    let a = s.create_character(&draft("Первый", Class::Wizard)).unwrap();
    let b = s.create_character(&draft("Второй", Class::Warrior)).unwrap();

    // Активен второй; опыт капает ему.
    s.record_activity(b, ActivityRecord { xp: 50, ..Default::default() })
        .unwrap();
    assert_eq!(s.character(a).unwrap().total_xp, 0);
    assert_eq!(s.character(b).unwrap().total_xp, 50);

    // Переключились — прогресс первого на месте, второго тоже.
    s.set_active(a).unwrap();
    s.record_activity(a, ActivityRecord { xp: 30, ..Default::default() })
        .unwrap();
    assert_eq!(s.character(a).unwrap().total_xp, 30);
    assert_eq!(s.character(b).unwrap().total_xp, 50);
}

#[test]
fn архивный_персонаж_не_удаляется() {
    let s = store();
    let id = s.create_character(&draft("Артём", Class::Wizard)).unwrap();
    s.record_activity(id, ActivityRecord { xp: 700, ..Default::default() })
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
        s.record_activity(id, ActivityRecord { xp: 100, ..Default::default() })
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
