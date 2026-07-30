//! Локальное хранилище.
//!
//! Всё лежит в одном файле SQLite рядом с настройками приложения. В сеть
//! отсюда ничего не уходит.
//!
//! # Что здесь можно хранить, а что нельзя
//!
//! Можно: счётчики действий за интервал, характеристики, опыт, шаги, дневник.
//! Нельзя: коды клавиш, набранный текст, названия окон и программ, координаты
//! курсора. Ограничение проходит ещё выше — в [`shlick_core::Action`] просто
//! нет таких полей, — но повторить его здесь не лишне: соблазн «а давайте
//! запишем, в какой программе он работал» возникает именно на уровне схемы.
//!
//! # Про суммарный опыт
//!
//! `characters.total_xp` — источник истины, а таблица `activity` — журнал для
//! дневника и будущей карты. Пересчитывать опыт из журнала нельзя: старые
//! записи прореживаются, чтобы база не росла бесконечно.

mod schema;

use rusqlite::{params, Connection, OptionalExtension};
use shlick_core::{class::CharacterDraft, level_for_total_xp, Class, Rng, Stats};
use std::path::Path;

pub use schema::latest_version;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug)]
pub enum Error {
    Db(rusqlite::Error),
    /// Заготовка персонажа не прошла проверку.
    InvalidDraft(String),
    /// Персонажа с таким номером нет.
    NoSuchCharacter(i64),
    /// Класс в базе не распознан — база из будущей версии или повреждена.
    UnknownClass(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Db(e) => write!(f, "ошибка базы: {e}"),
            Error::InvalidDraft(m) => write!(f, "{m}"),
            Error::NoSuchCharacter(id) => write!(f, "персонажа №{id} не существует"),
            Error::UnknownClass(c) => write!(f, "неизвестный класс в базе: {c}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Error::Db(e)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Character {
    pub id: i64,
    pub name: String,
    pub class: Class,
    pub stats: Stats,
    pub total_xp: u64,
    pub steps: u64,
    pub appearance: String,
    pub created_at: i64,
    pub archived: bool,
    /// Сколько событий с выбором герой уже разрешил.
    pub choices_seen: u64,
    /// Сколько мелких событий уже случилось.
    pub minor_seen: u64,
    /// Сколько привалов герой уже сделал.
    pub rests_seen: u64,
}

impl Character {
    pub fn level(&self) -> u32 {
        level_for_total_xp(self.total_xp)
    }
}

/// Итог интервала в том виде, в каком он ложится в журнал.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ActivityRecord {
    pub keys: u32,
    pub clicks: u32,
    pub drags: u32,
    pub scrolls: u32,
    /// Сколько типов действий отброшено как машинный ритм.
    pub rejected: u32,
    pub xp: u64,
}

/// Строка таблицы `characters` как она лежит в базе: класс ещё строкой,
/// разбор — в [`Store::build`].
struct RawCharacter {
    id: i64,
    name: String,
    class: String,
    stats: Stats,
    total_xp: u64,
    steps: u64,
    appearance: String,
    created_at: i64,
    archived: bool,
    choices_seen: u64,
    minor_seen: u64,
    rests_seen: u64,
}

pub struct Store {
    conn: Connection,
}

fn class_key(class: Class) -> &'static str {
    match class {
        Class::Warrior => "warrior",
        Class::Wizard => "wizard",
        Class::Rogue => "rogue",
        Class::Paladin => "paladin",
        Class::Bard => "bard",
        Class::Monk => "monk",
        Class::Berserker => "berserker",
        Class::Ranger => "ranger",
    }
}

fn class_from_key(key: &str) -> Result<Class> {
    Class::ALL
        .into_iter()
        .find(|c| class_key(*c) == key)
        .ok_or_else(|| Error::UnknownClass(key.to_string()))
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

impl Store {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let conn = Connection::open(path)?;
        schema::migrate(&conn)?;
        Ok(Self { conn })
    }

    /// База в памяти — для тестов.
    pub fn in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        schema::migrate(&conn)?;
        Ok(Self { conn })
    }

    pub fn schema_version(&self) -> Result<u32> {
        Ok(schema::current_version(&self.conn)?)
    }

    /// Локальный идентификатор игрока. Создаётся при первом обращении.
    ///
    /// Аккаунтов нет: это просто случайная строка, чтобы позже представляться
    /// сопернику в бою.
    pub fn player_id(&self) -> Result<String> {
        if let Some(id) = self
            .conn
            .query_row("SELECT id FROM player WHERE only_one = 1", [], |r| {
                r.get::<_, String>(0)
            })
            .optional()?
        {
            return Ok(id);
        }
        let mut rng = Rng::from_seed(now_ms() as u64 ^ 0x9E37_79B9_7F4A_7C15);
        let id: String = (0..4)
            .map(|_| format!("{:08x}", rng.next_u64() as u32))
            .collect();
        self.conn.execute(
            "INSERT INTO player (only_one, id, created_at) VALUES (1, ?1, ?2)",
            params![id, now_ms()],
        )?;
        Ok(id)
    }

    /// Создать персонажа из заготовки и сделать его активным.
    pub fn create_character(&self, draft: &CharacterDraft) -> Result<i64> {
        draft
            .validate()
            .map_err(|e| Error::InvalidDraft(e.message_ru()))?;
        let stats = draft.stats();
        self.conn.execute(
            "INSERT INTO characters
               (name, class, intellect, agility, strength, endurance, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                draft.name.trim(),
                class_key(draft.class),
                stats.intellect,
                stats.agility,
                stats.strength,
                stats.endurance,
                now_ms()
            ],
        )?;
        let id = self.conn.last_insert_rowid();
        self.set_active(id)?;
        Ok(id)
    }

    fn read_character(row: &rusqlite::Row<'_>) -> rusqlite::Result<RawCharacter> {
        Ok(RawCharacter {
            id: row.get(0)?,
            name: row.get(1)?,
            class: row.get(2)?,
            stats: Stats::new(row.get(3)?, row.get(4)?, row.get(5)?, row.get(14)?),
            total_xp: row.get::<_, i64>(6)? as u64,
            steps: row.get::<_, i64>(7)? as u64,
            appearance: row.get(8)?,
            created_at: row.get(9)?,
            archived: row.get::<_, Option<i64>>(10)?.is_some(),
            choices_seen: row.get::<_, i64>(11)? as u64,
            minor_seen: row.get::<_, i64>(12)? as u64,
            rests_seen: row.get::<_, i64>(13)? as u64,
        })
    }

    const SELECT_CHARACTER: &'static str = "SELECT id, name, class, intellect, agility, strength,
                total_xp, steps, appearance, created_at, archived_at,
                choices_seen, minor_seen, rests_seen, endurance
         FROM characters";

    fn build(raw: RawCharacter) -> Result<Character> {
        Ok(Character {
            id: raw.id,
            name: raw.name,
            class: class_from_key(&raw.class)?,
            stats: raw.stats,
            total_xp: raw.total_xp,
            steps: raw.steps,
            appearance: raw.appearance,
            created_at: raw.created_at,
            archived: raw.archived,
            choices_seen: raw.choices_seen,
            minor_seen: raw.minor_seen,
            rests_seen: raw.rests_seen,
        })
    }

    pub fn character(&self, id: i64) -> Result<Character> {
        let raw = self
            .conn
            .query_row(
                &format!("{} WHERE id = ?1", Self::SELECT_CHARACTER),
                params![id],
                Self::read_character,
            )
            .optional()?
            .ok_or(Error::NoSuchCharacter(id))?;
        Self::build(raw)
    }

    /// Все персонажи, новые сверху. Архивные тоже здесь — их не удаляют.
    pub fn characters(&self) -> Result<Vec<Character>> {
        let mut stmt = self.conn.prepare(&format!(
            "{} ORDER BY created_at DESC",
            Self::SELECT_CHARACTER
        ))?;
        let rows = stmt.query_map([], Self::read_character)?;
        rows.map(|r| Self::build(r?)).collect()
    }

    pub fn active_character(&self) -> Result<Option<Character>> {
        let raw = self
            .conn
            .query_row(
                &format!(
                    "{} WHERE id = (SELECT character_id FROM active_character WHERE only_one = 1)",
                    Self::SELECT_CHARACTER
                ),
                [],
                Self::read_character,
            )
            .optional()?;
        raw.map(Self::build).transpose()
    }

    /// Переключиться на персонажа. Прежний активный просто замирает:
    /// прокачка и путешествие идут только у активного.
    ///
    /// Возвращение к архивному герою достаёт его из архива: раз игрок снова
    /// им играет, держать пометку «отложен» незачем.
    pub fn set_active(&self, id: i64) -> Result<()> {
        // Проверяем существование сами, чтобы вернуть понятную ошибку вместо
        // сообщения о нарушении внешнего ключа.
        self.character(id)?;
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO active_character (only_one, character_id) VALUES (1, ?1)
             ON CONFLICT (only_one) DO UPDATE SET character_id = excluded.character_id",
            params![id],
        )?;
        tx.execute(
            "UPDATE characters SET archived_at = NULL WHERE id = ?1",
            params![id],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Убрать персонажа в архив.
    ///
    /// Не удаление: человек, начавший заново, должен иметь возможность
    /// посмотреть, кем играл раньше.
    pub fn archive(&self, id: i64) -> Result<()> {
        self.conn.execute(
            "UPDATE characters SET archived_at = ?2 WHERE id = ?1",
            params![id, now_ms()],
        )?;
        Ok(())
    }

    /// Записать итог интервала: журнал плюс прибавка опыта персонажу.
    ///
    /// Обе записи в одной транзакции: иначе при неудачном стечении
    /// обстоятельств опыт мог бы начислиться без записи в журнал или наоборот.
    pub fn record_activity(&self, character_id: i64, rec: ActivityRecord) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO activity (character_id, at, keys, clicks, drags, scrolls, rejected, xp)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                character_id,
                now_ms(),
                rec.keys,
                rec.clicks,
                rec.drags,
                rec.scrolls,
                rec.rejected,
                rec.xp as i64
            ],
        )?;
        tx.execute(
            "UPDATE characters SET total_xp = total_xp + ?2 WHERE id = ?1",
            params![character_id, rec.xp as i64],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Начислить шаги. Растёт и общий путь, и счётчик до следующего события
    /// с выбором.
    pub fn add_steps(&self, character_id: i64, steps: u64) -> Result<()> {
        self.conn.execute(
            "UPDATE characters
             SET steps = steps + ?2, steps_since_choice = steps_since_choice + ?2
             WHERE id = ?1",
            params![character_id, steps as i64],
        )?;
        Ok(())
    }

    pub fn steps_since_choice(&self, character_id: i64) -> Result<u64> {
        Ok(self.conn.query_row(
            "SELECT steps_since_choice FROM characters WHERE id = ?1",
            params![character_id],
            |r| r.get::<_, i64>(0),
        )? as u64)
    }

    /// Отложить событие до тех пор, пока игрок сам не откроет окно.
    ///
    /// На персонажа приходится не больше одного ожидающего события: копить
    /// очередь незачем, иначе вернувшийся из отпуска получит десяток вопросов
    /// подряд вместо игры.
    pub fn set_pending_choice(&self, character_id: i64, template: &str) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO pending_choice (character_id, at, template) VALUES (?1, ?2, ?3)
             ON CONFLICT (character_id) DO UPDATE
               SET at = excluded.at, template = excluded.template",
            params![character_id, now_ms(), template],
        )?;
        tx.execute(
            "UPDATE characters SET steps_since_choice = 0 WHERE id = ?1",
            params![character_id],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn pending_choice(&self, character_id: i64) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT template FROM pending_choice WHERE character_id = ?1",
                params![character_id],
                |r| r.get::<_, String>(0),
            )
            .optional()?)
    }

    /// Отметить, что герой повидал ещё одно мелкое событие.
    pub fn count_minor_event(&self, character_id: i64) -> Result<()> {
        self.conn.execute(
            "UPDATE characters SET minor_seen = minor_seen + 1 WHERE id = ?1",
            params![character_id],
        )?;
        Ok(())
    }

    /// Сохранить внешность героя.
    ///
    /// Хранится списком идентификаторов деталей, а не готовой картинкой:
    /// иначе правка стиля обнулила бы всех существующих персонажей.
    pub fn set_appearance(&self, character_id: i64, appearance: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE characters SET appearance = ?2 WHERE id = ?1",
            params![character_id, appearance],
        )?;
        Ok(())
    }

    /// Отметить сделанный привал.
    pub fn count_rest(&self, character_id: i64) -> Result<()> {
        self.conn.execute(
            "UPDATE characters SET rests_seen = rests_seen + 1 WHERE id = ?1",
            params![character_id],
        )?;
        Ok(())
    }

    pub fn clear_pending_choice(&self, character_id: i64) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "DELETE FROM pending_choice WHERE character_id = ?1",
            params![character_id],
        )?;
        tx.execute(
            "UPDATE characters SET choices_seen = choices_seen + 1 WHERE id = ?1",
            params![character_id],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Начислить опыт напрямую — за событие, а не за интервал работы.
    pub fn add_xp(&self, character_id: i64, xp: u64) -> Result<()> {
        self.conn.execute(
            "UPDATE characters SET total_xp = total_xp + ?2 WHERE id = ?1",
            params![character_id, xp as i64],
        )?;
        Ok(())
    }

    pub fn add_journal(&self, character_id: i64, kind: &str, text: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO journal (character_id, at, kind, text) VALUES (?1, ?2, ?3, ?4)",
            params![character_id, now_ms(), kind, text],
        )?;
        Ok(())
    }

    /// Последние записи дневника, новые сверху.
    pub fn journal(&self, character_id: i64, limit: u32) -> Result<Vec<(i64, String, String)>> {
        let mut stmt = self.conn.prepare(
            "SELECT at, kind, text FROM journal
             WHERE character_id = ?1 ORDER BY at DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![character_id, limit], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Проредить журнал активности.
    ///
    /// Нужно, чтобы база не росла бесконечно: интервал в десять секунд даёт
    /// порядка трёх тысяч записей за рабочий день. На опыт это не влияет —
    /// он хранится у персонажа, а не считается из журнала.
    pub fn prune_activity(&self, older_than_days: u32) -> Result<usize> {
        let cutoff = now_ms() - (older_than_days as i64) * 24 * 60 * 60 * 1000;
        Ok(self
            .conn
            .execute("DELETE FROM activity WHERE at < ?1", params![cutoff])?)
    }

    pub fn activity_count(&self, character_id: i64) -> Result<u64> {
        Ok(self.conn.query_row(
            "SELECT COUNT(*) FROM activity WHERE character_id = ?1",
            params![character_id],
            |r| r.get::<_, i64>(0),
        )? as u64)
    }
}

#[cfg(test)]
mod tests;
