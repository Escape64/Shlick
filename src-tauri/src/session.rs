//! Живая сессия: перехват ввода, копилка действий, тик прокачки и запись
//! результата в хранилище.
//!
//! Прокачка идёт **только активному персонажу**. Остальные замирают: это
//! прямое следствие того, что класс необратим и «начать заново» означает
//! завести нового героя, не потеряв прежнего.

use shlick_core::{
    activity::{resolve_tick, TICK_MS},
    class::CharacterDraft,
    progress_within_level,
    stats::Stat,
    Action, ActivityPool, Class, Rng,
};
use shlick_input::{Capture, Permission};
use shlick_store::{ActivityRecord, Character, Store};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Сколько дней держим подробный журнал активности.
const KEEP_ACTIVITY_DAYS: u32 = 90;

#[derive(Clone, Debug, serde::Serialize)]
pub struct CharacterView {
    pub id: i64,
    pub name: String,
    pub class: String,
    pub class_name: String,
    pub level: u32,
    pub total_xp: u64,
    pub progress: f64,
    pub steps: u64,
    pub intellect: u8,
    pub agility: u8,
    pub strength: u8,
    pub archived: bool,
}

impl CharacterView {
    fn of(c: &Character) -> Self {
        Self {
            id: c.id,
            name: c.name.clone(),
            class: crate::class_id(c.class).to_string(),
            class_name: c.class.name_ru().to_string(),
            level: c.level(),
            total_xp: c.total_xp,
            progress: progress_within_level(c.total_xp),
            steps: c.steps,
            intellect: c.stats.intellect,
            agility: c.stats.agility,
            strength: c.stats.strength,
            archived: c.archived,
        }
    }
}

#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct Snapshot {
    /// Пусто, если персонажа ещё не создали.
    pub character: Option<CharacterView>,
    pub keys: u64,
    pub clicks: u64,
    pub drags: u64,
    pub rejected: u64,
    pub ticks: u64,
    pub recent: Vec<String>,
}

/// Счётчики текущего запуска. В базу идут агрегаты, а это — для показа.
#[derive(Default)]
struct Counters {
    keys: u64,
    clicks: u64,
    drags: u64,
    rejected: u64,
    ticks: u64,
    recent: Vec<String>,
}

pub struct Session {
    store: Arc<Mutex<Store>>,
    pool: Arc<Mutex<ActivityPool>>,
    counters: Arc<Mutex<Counters>>,
    capture: Mutex<Option<Capture>>,
    ticking: Arc<AtomicBool>,
}

impl Session {
    pub fn open(db_path: &Path) -> Result<Self, String> {
        let store = Store::open(db_path).map_err(|e| e.to_string())?;
        // Идентификатор игрока заводится при первом запуске: он понадобится,
        // чтобы представляться сопернику, когда появятся бои.
        store.player_id().map_err(|e| e.to_string())?;
        store
            .prune_activity(KEEP_ACTIVITY_DAYS)
            .map_err(|e| e.to_string())?;
        Ok(Self {
            store: Arc::new(Mutex::new(store)),
            pool: Arc::new(Mutex::new(ActivityPool::new())),
            counters: Arc::new(Mutex::new(Counters::default())),
            capture: Mutex::new(None),
            ticking: Arc::new(AtomicBool::new(false)),
        })
    }

    fn with_store<T>(&self, f: impl FnOnce(&Store) -> shlick_store::Result<T>) -> Result<T, String> {
        let store = self.store.lock().map_err(|_| "хранилище занято")?;
        f(&store).map_err(|e| e.to_string())
    }

    pub fn snapshot(&self) -> Snapshot {
        let character = self
            .with_store(|s| s.active_character())
            .ok()
            .flatten()
            .map(|c| CharacterView::of(&c));
        let c = self.counters.lock().expect("счётчики заняты");
        Snapshot {
            character,
            keys: c.keys,
            clicks: c.clicks,
            drags: c.drags,
            rejected: c.rejected,
            ticks: c.ticks,
            recent: c.recent.clone(),
        }
    }

    pub fn characters(&self) -> Result<Vec<CharacterView>, String> {
        let list = self.with_store(|s| s.characters())?;
        Ok(list.iter().map(CharacterView::of).collect())
    }

    pub fn create_character(&self, draft: &CharacterDraft) -> Result<i64, String> {
        let id = self.with_store(|s| s.create_character(draft))?;
        self.reset_counters();
        Ok(id)
    }

    pub fn switch_character(&self, id: i64) -> Result<(), String> {
        self.with_store(|s| s.set_active(id))?;
        // Копилку текущего интервала сбрасываем: действия, сделанные до
        // переключения, принадлежат прежнему герою, а тот уже замер.
        if let Ok(mut p) = self.pool.lock() {
            p.close_tick();
        }
        self.reset_counters();
        Ok(())
    }

    pub fn archive_character(&self, id: i64) -> Result<(), String> {
        self.with_store(|s| s.archive(id))
    }

    fn reset_counters(&self) {
        if let Ok(mut c) = self.counters.lock() {
            *c = Counters::default();
        }
    }

    pub fn is_running(&self) -> bool {
        self.capture.lock().expect("перехват занят").is_some()
    }

    /// Запустить перехват и тик прокачки. Повторный вызов ничего не меняет.
    pub fn start(&self) -> Result<(), String> {
        let mut slot = self.capture.lock().map_err(|_| "перехват занят")?;
        if slot.is_some() {
            return Ok(());
        }

        let pool = Arc::clone(&self.pool);
        let capture = shlick_input::start(move |action: Action| {
            // Вызывается на каждое действие, поэтому здесь только складывание
            // в копилку. Вся математика — раз в интервал.
            if let Ok(mut p) = pool.lock() {
                p.push(action);
            }
        })
        .map_err(|e| e.to_string())?;

        *slot = Some(capture);
        self.spawn_ticker();
        Ok(())
    }

    fn spawn_ticker(&self) {
        if self.ticking.swap(true, Ordering::SeqCst) {
            return;
        }
        let pool = Arc::clone(&self.pool);
        let store = Arc::clone(&self.store);
        let counters = Arc::clone(&self.counters);
        let ticking = Arc::clone(&self.ticking);

        std::thread::Builder::new()
            .name("shlick-tick".into())
            .spawn(move || {
                // Зерно от системных часов: воспроизводимость по зерну нужна
                // тестам и разбору боёв, а живой сессии — наоборот.
                let seed = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos() as u64)
                    .unwrap_or(0x5D1C4);
                let mut rng = Rng::from_seed(seed);

                while ticking.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(TICK_MS));
                    tick_once(&pool, &store, &counters, &mut rng);
                }
            })
            .expect("не удалось запустить поток прокачки");
    }
}

fn tick_once(
    pool: &Mutex<ActivityPool>,
    store: &Mutex<Store>,
    counters: &Mutex<Counters>,
    rng: &mut Rng,
) {
    let summary = match pool.lock() {
        Ok(mut p) => p.close_tick(),
        Err(_) => return,
    };
    if summary.kinds.iter().all(|k| k.count == 0) {
        return; // пауза в работе, считать нечего
    }

    let Ok(store) = store.lock() else { return };
    // Персонажа может не быть: программа запущена, а героя ещё не создали.
    let Ok(Some(character)) = store.active_character() else {
        return;
    };

    let outcomes = resolve_tick(rng, character.class, character.stats, &summary);

    let mut record = ActivityRecord::default();
    for k in &summary.kinds {
        match k.kind.stat() {
            Stat::Intellect => record.keys += k.count,
            Stat::Agility => record.clicks += k.count,
            Stat::Strength => record.drags += k.count,
        }
        if k.mechanical {
            record.rejected += 1;
        }
    }
    record.xp = outcomes.iter().map(|o| o.xp).sum();

    if store.record_activity(character.id, record).is_err() {
        return;
    }

    let Ok(mut c) = counters.lock() else { return };
    c.ticks += 1;
    c.keys += record.keys as u64;
    c.clicks += record.clicks as u64;
    c.drags += record.drags as u64;
    c.rejected += record.rejected as u64;
    for o in outcomes {
        let verdict = if o.check.critical {
            "критический успех"
        } else if o.check.fumble {
            "провал на единице"
        } else if o.check.success {
            "успех"
        } else {
            "мимо"
        };
        c.recent.insert(
            0,
            format!(
                "{}: d20={} {:+} против {} — {} (+{} опыта)",
                o.stat.short_ru(),
                o.check.roll,
                o.check.modifier,
                o.check.dc,
                verdict,
                o.xp
            ),
        );
    }
    c.recent.truncate(12);
}

pub fn permission_label(p: Permission) -> &'static str {
    match p {
        Permission::Granted => "granted",
        Permission::Denied => "denied",
        Permission::Unavailable => "unavailable",
    }
}

pub fn class_from_id(id: &str) -> Option<Class> {
    Class::ALL.into_iter().find(|c| crate::class_id(*c) == id)
}
