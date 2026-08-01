//! Схема базы и миграции.
//!
//! Миграции — просто список шагов. Номер применённой миграции лежит в
//! `user_version` самой SQLite, поэтому отдельная таблица под версию не нужна.
//!
//! Правило на будущее: **шаги не переписывают, только дописывают**. У людей
//! на дисках уже лежат базы, прошедшие старые шаги; правка старого шага
//! означает, что у них база окажется не такой, как у новых.

use rusqlite::{Connection, Result};

/// Шаги миграции по порядку. Индекс + 1 — это версия схемы.
const MIGRATIONS: &[&str] = &[
    // 1: первая схема
    r#"
    -- Игрок: одна запись на установку. Аккаунтов нет, идентификатор локальный
    -- и нужен только чтобы позже представляться в бою.
    CREATE TABLE player (
        only_one   INTEGER PRIMARY KEY CHECK (only_one = 1),
        id         TEXT    NOT NULL,
        created_at INTEGER NOT NULL
    );

    -- Персонажей может быть несколько: класс необратим, поэтому «начать заново»
    -- означает нового персонажа. Прежний не удаляется, а уходит в архив.
    CREATE TABLE characters (
        id          INTEGER PRIMARY KEY,
        name        TEXT    NOT NULL,
        class       TEXT    NOT NULL,
        intellect   INTEGER NOT NULL,
        agility     INTEGER NOT NULL,
        strength    INTEGER NOT NULL,
        total_xp    INTEGER NOT NULL DEFAULT 0,
        steps       INTEGER NOT NULL DEFAULT 0,
        -- Внешность: список идентификаторов деталей, а не картинка. Иначе
        -- правка стиля обнулила бы всех существующих персонажей.
        appearance  TEXT    NOT NULL DEFAULT '[]',
        created_at  INTEGER NOT NULL,
        archived_at INTEGER
    );

    -- Активный персонаж ровно один. Ограничение на первичный ключ не даёт
    -- завести второго даже по ошибке в коде.
    CREATE TABLE active_character (
        only_one     INTEGER PRIMARY KEY CHECK (only_one = 1),
        character_id INTEGER NOT NULL REFERENCES characters(id)
    );

    -- Агрегаты активности за интервал. Здесь нет и не может быть кодов клавиш:
    -- только счётчики по типам действий.
    CREATE TABLE activity (
        id           INTEGER PRIMARY KEY,
        character_id INTEGER NOT NULL REFERENCES characters(id),
        at           INTEGER NOT NULL,
        keys         INTEGER NOT NULL,
        clicks       INTEGER NOT NULL,
        drags        INTEGER NOT NULL,
        rejected     INTEGER NOT NULL,
        xp           INTEGER NOT NULL
    );
    CREATE INDEX activity_by_character ON activity (character_id, at);

    -- Дневник: события путешествия и всё, что стоит показать игроку.
    CREATE TABLE journal (
        id           INTEGER PRIMARY KEY,
        character_id INTEGER NOT NULL REFERENCES characters(id),
        at           INTEGER NOT NULL,
        kind         TEXT    NOT NULL,
        text         TEXT    NOT NULL
    );
    CREATE INDEX journal_by_character ON journal (character_id, at);
    "#,
    // 2: путешествие
    r#"
    -- Сколько шагов пройдено с прошлого события с выбором. От этого зависит
    -- вероятность, что при открытии приложения предложат новое: пока
    -- персонаж стоит на месте, счётчик не растёт.
    ALTER TABLE characters ADD COLUMN steps_since_choice INTEGER NOT NULL DEFAULT 0;

    -- Событие ждёт решения игрока сколько угодно долго. Оно не всплывает
    -- само и не забирает фокус — человек увидит его, когда сам откроет окно.
    CREATE TABLE pending_choice (
        character_id INTEGER PRIMARY KEY REFERENCES characters(id),
        at           INTEGER NOT NULL,
        template     TEXT    NOT NULL
    );
    "#,
    // 3: сколько событий герой уже повидал
    r#"
    -- От этих счётчиков зависит, как скоро придёт следующее событие. В начале
    -- пути они идут часто, потом разрежаются: пустой первый день выглядит как
    -- сломанная программа, а не как тихое путешествие.
    ALTER TABLE characters ADD COLUMN choices_seen INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE characters ADD COLUMN minor_seen   INTEGER NOT NULL DEFAULT 0;
    "#,
    // 4: привалы
    r#"
    -- Пауза в работе — это привал в путешествии. Считаем их отдельно: первый
    -- привал в жизни героя не пустует никогда, дальше события на нём редеют.
    ALTER TABLE characters ADD COLUMN rests_seen INTEGER NOT NULL DEFAULT 0;
    "#,
    // 5: выносливость
    r#"
    -- Четвёртая характеристика: её растит прокрутка колеса. Существующим
    -- героям ставим базовое значение — они не виноваты, что играли, когда
    -- скролл ещё не считался.
    ALTER TABLE characters ADD COLUMN endurance INTEGER NOT NULL DEFAULT 3;

    -- Счётчик прокруток в журнале активности.
    ALTER TABLE activity ADD COLUMN scrolls INTEGER NOT NULL DEFAULT 0;
    "#,
    // 6: маршрут
    r#"
    -- Точки пути. Каждая — закрытый привалом отрезок работы.
    --
    -- Храним готовую геометрию, а не пересчитываем её на лету: карта это
    -- дневник, и он не должен меняться от того, что мы подкрутили генератор.
    CREATE TABLE route (
        id           INTEGER PRIMARY KEY,
        character_id INTEGER NOT NULL REFERENCES characters(id),
        at           INTEGER NOT NULL,
        x            REAL    NOT NULL,
        y            REAL    NOT NULL,
        steps        INTEGER NOT NULL,
        -- Что случилось на привале в этой точке. Пусто — привал прошёл тихо.
        note         TEXT
    );
    CREATE INDEX route_by_character ON route (character_id, at);
    "#,
];

pub fn current_version(conn: &Connection) -> Result<u32> {
    conn.query_row("PRAGMA user_version", [], |r| r.get(0))
}

/// Довести базу до последней версии схемы.
pub fn migrate(conn: &Connection) -> Result<()> {
    // Внешние ключи в SQLite по умолчанию выключены — включаем явно, иначе
    // ссылки на несуществующего персонажа никто не поймает.
    conn.execute_batch("PRAGMA foreign_keys = ON;")?;

    let from = current_version(conn)?;
    for (i, step) in MIGRATIONS.iter().enumerate() {
        let version = i as u32 + 1;
        if version <= from {
            continue;
        }
        conn.execute_batch(step)?;
        conn.pragma_update(None, "user_version", version)?;
    }
    Ok(())
}

pub fn latest_version() -> u32 {
    MIGRATIONS.len() as u32
}
