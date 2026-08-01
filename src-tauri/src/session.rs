//! Живая сессия: перехват ввода, копилка действий, тик прокачки и запись
//! результата в хранилище.
//!
//! Прокачка идёт **только активному персонажу**. Остальные замирают: это
//! прямое следствие того, что класс необратим и «начать заново» означает
//! завести нового героя, не потеряв прежнего.

use shlick_core::{
    activity::{resolve_tick, TICK_MS},
    class::CharacterDraft,
    journey, progress_within_level, route,
    stats::Stat,
    Action, ActivityPool, Class, Rng,
};
use shlick_input::{Capture, Permission};
use shlick_store::{ActivityRecord, Character, Store};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Сколько дней держим подробный журнал активности.
const KEEP_ACTIVITY_DAYS: u32 = 90;

/// Сколько пустых интервалов подряд считается паузой в работе.
/// Девять интервалов — это полторы минуты без единого действия.
const IDLE_TICKS_TO_CLOSE: u32 = 9;

/// Если между интервалами прошло больше стольких длительностей тика, значит
/// компьютер спал. Такой промежуток работой не считается.
const SLEEP_GAP_TICKS: u128 = 3;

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
    pub endurance: u8,
    pub appearance: String,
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
            endurance: c.stats.endurance,
            appearance: c.appearance.clone(),
            archived: c.archived,
        }
    }
}

#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct Snapshot {
    /// Ждёт ли решения событие путешествия.
    pub has_choice: bool,
    /// Пусто, если персонажа ещё не создали.
    pub character: Option<CharacterView>,
    pub keys: u64,
    pub clicks: u64,
    pub drags: u64,
    pub scrolls: u64,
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
    scrolls: u64,
    rejected: u64,
    ticks: u64,
    recent: Vec<String>,
}

/// Одно событие с выбором, ожидающее ответа игрока.
#[derive(Clone, Debug, serde::Serialize)]
pub struct ChoiceView {
    pub id: String,
    pub prompt: String,
    pub options: Vec<String>,
}

/// Запись дневника.
#[derive(Clone, Debug, serde::Serialize)]
pub struct JournalEntry {
    pub at: i64,
    pub kind: String,
    pub text: String,
}

/// Точка пройденного пути для карты.
#[derive(Clone, Debug, serde::Serialize)]
pub struct RoutePointView {
    pub at: i64,
    pub x: f64,
    pub y: f64,
    pub steps: u64,
    /// Что случилось на привале здесь. Пусто — привал прошёл тихо.
    pub note: Option<String>,
}

/// Чем закончилось событие.
#[derive(Clone, Debug, serde::Serialize)]
pub struct OutcomeView {
    pub prompt: String,
    pub text: String,
    pub roll: u32,
    pub modifier: i32,
    pub dc: i32,
    pub success: bool,
    pub xp: u64,
}

pub struct Session {
    /// Нужен, чтобы обновлять подсказку в трее из фонового потока: окно может
    /// быть закрыто, а игра при этом идёт.
    app: Arc<Mutex<Option<tauri::AppHandle>>>,
    store: Arc<Mutex<Store>>,
    pool: Arc<Mutex<ActivityPool>>,
    counters: Arc<Mutex<Counters>>,
    rng: Arc<Mutex<Rng>>,
    capture: Mutex<Option<Capture>>,
    ticking: Arc<AtomicBool>,
}

fn seed_from_clock() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x5D1C4)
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
            app: Arc::new(Mutex::new(None)),
            store: Arc::new(Mutex::new(store)),
            pool: Arc::new(Mutex::new(ActivityPool::new())),
            counters: Arc::new(Mutex::new(Counters::default())),
            // Зерно от часов: воспроизводимость по зерну нужна тестам и
            // разбору боёв, а живой сессии — наоборот, неповторимость.
            rng: Arc::new(Mutex::new(Rng::from_seed(seed_from_clock()))),
            capture: Mutex::new(None),
            ticking: Arc::new(AtomicBool::new(false)),
        })
    }

    /// Запомнить приложение, чтобы обновлять трей из фонового потока.
    pub fn attach(&self, app: tauri::AppHandle) {
        if let Ok(mut slot) = self.app.lock() {
            *slot = Some(app);
        }
        self.refresh_tray();
    }

    /// Обновить подсказку в трее по текущему состоянию.
    pub fn refresh_tray(&self) {
        update_tray(&self.app, &self.store);
    }

    /// Игрок открыл окно.
    ///
    /// Здесь и только здесь может появиться событие с выбором. Вероятность
    /// зависит от пройденных шагов, поэтому открывать окно подряд бесполезно:
    /// пока персонаж стоит, счётчик не растёт.
    pub fn on_open(&self) -> Result<(), String> {
        let store = self.store.lock().map_err(|_| "хранилище занято")?;
        let Some(character) = store.active_character().map_err(|e| e.to_string())? else {
            return Ok(());
        };
        if store
            .pending_choice(character.id)
            .map_err(|e| e.to_string())?
            .is_some()
        {
            return Ok(()); // одно ожидающее событие за раз
        }
        // Герои, заведённые до появления стартовой записи, остались с пустым
        // дневником. Дописываем её задним числом, чтобы окно не встречало
        // пустотой.
        if store
            .journal(character.id, 1)
            .map_err(|e| e.to_string())?
            .is_empty()
        {
            store
                .add_journal(character.id, "start", journey::JOURNEY_START)
                .map_err(|e| e.to_string())?;
        }

        let steps = store
            .steps_since_choice(character.id)
            .map_err(|e| e.to_string())?;

        let mut rng = self.rng.lock().map_err(|_| "генератор занят")?;
        if journey::should_offer_choice(&mut rng, steps, character.choices_seen) {
            let event = journey::pick_choice(&mut rng);
            store
                .set_pending_choice(character.id, event.id)
                .map_err(|e| e.to_string())?;
            drop(store);
            drop(rng);
            self.refresh_tray();
        }
        Ok(())
    }

    pub fn pending_choice(&self) -> Result<Option<ChoiceView>, String> {
        let store = self.store.lock().map_err(|_| "хранилище занято")?;
        let Some(character) = store.active_character().map_err(|e| e.to_string())? else {
            return Ok(None);
        };
        let Some(id) = store
            .pending_choice(character.id)
            .map_err(|e| e.to_string())?
        else {
            return Ok(None);
        };
        Ok(journey::choice_by_id(&id).map(|e| ChoiceView {
            id: e.id.to_string(),
            prompt: e.prompt.to_string(),
            options: e.options.iter().map(|o| o.label.to_string()).collect(),
        }))
    }

    /// Игрок ответил на событие.
    pub fn answer_choice(&self, option: usize) -> Result<OutcomeView, String> {
        let store = self.store.lock().map_err(|_| "хранилище занято")?;
        let character = store
            .active_character()
            .map_err(|e| e.to_string())?
            .ok_or("персонажа нет")?;
        let id = store
            .pending_choice(character.id)
            .map_err(|e| e.to_string())?
            .ok_or("нечего решать")?;
        let event = journey::choice_by_id(&id).ok_or("событие не найдено")?;

        let outcome = {
            let mut rng = self.rng.lock().map_err(|_| "генератор занят")?;
            journey::resolve_choice(&mut rng, event, option, character.stats)
                .ok_or("такого варианта нет")?
        };

        store
            .add_xp(character.id, outcome.xp)
            .map_err(|e| e.to_string())?;
        store
            .add_journal(
                character.id,
                "choice",
                &format!("{} {}", outcome.prompt, outcome.text),
            )
            .map_err(|e| e.to_string())?;
        store
            .clear_pending_choice(character.id)
            .map_err(|e| e.to_string())?;
        drop(store);
        self.refresh_tray();

        Ok(OutcomeView {
            prompt: outcome.prompt,
            text: outcome.text,
            roll: outcome.check.roll,
            modifier: outcome.check.modifier,
            dc: outcome.check.dc,
            success: outcome.check.success,
            xp: outcome.xp,
        })
    }

    /// Выгрузить накопленное в указанный файл и вернуть путь к нему.
    pub fn export(&self, path: &Path) -> Result<String, String> {
        let json = self.with_store(|s| s.export_json())?;
        std::fs::write(path, json).map_err(|e| e.to_string())?;
        Ok(path.to_string_lossy().into_owned())
    }

    /// Стереть всё накопленное.
    pub fn wipe(&self) -> Result<(), String> {
        self.with_store(|s| s.wipe())?;
        self.reset_counters();
        if let Ok(mut p) = self.pool.lock() {
            p.close_tick();
        }
        self.refresh_tray();
        Ok(())
    }

    /// Пройденный путь активного героя.
    pub fn route(&self) -> Result<Vec<RoutePointView>, String> {
        let store = self.store.lock().map_err(|_| "хранилище занято")?;
        let Some(character) = store.active_character().map_err(|e| e.to_string())? else {
            return Ok(Vec::new());
        };
        let points = store.route(character.id).map_err(|e| e.to_string())?;
        Ok(points
            .into_iter()
            .map(|p| RoutePointView {
                at: p.at,
                x: p.point.x,
                y: p.point.y,
                steps: p.steps,
                note: p.note,
            })
            .collect())
    }

    pub fn journal(&self, limit: u32) -> Result<Vec<JournalEntry>, String> {
        let store = self.store.lock().map_err(|_| "хранилище занято")?;
        let Some(character) = store.active_character().map_err(|e| e.to_string())? else {
            return Ok(Vec::new());
        };
        let rows = store
            .journal(character.id, limit)
            .map_err(|e| e.to_string())?;
        Ok(rows
            .into_iter()
            .map(|(at, kind, text)| JournalEntry { at, kind, text })
            .collect())
    }

    /// Доступ к хранилищу для тестов сессии: иначе путешествие не проверить
    /// без живого ввода и получаса ожидания.
    #[cfg(test)]
    pub(crate) fn store_for_test(&self) -> &Mutex<Store> {
        &self.store
    }

    fn with_store<T>(
        &self,
        f: impl FnOnce(&Store) -> shlick_store::Result<T>,
    ) -> Result<T, String> {
        let store = self.store.lock().map_err(|_| "хранилище занято")?;
        f(&store).map_err(|e| e.to_string())
    }

    pub fn snapshot(&self) -> Snapshot {
        let character = self
            .with_store(|s| s.active_character())
            .ok()
            .flatten()
            .map(|c| CharacterView::of(&c));
        let has_choice = self
            .with_store(|s| match s.active_character()? {
                Some(ch) => s.pending_choice(ch.id).map(|p| p.is_some()),
                None => Ok(false),
            })
            .unwrap_or(false);
        let c = self.counters.lock().expect("счётчики заняты");
        Snapshot {
            character,
            has_choice,
            keys: c.keys,
            clicks: c.clicks,
            drags: c.drags,
            scrolls: c.scrolls,
            rejected: c.rejected,
            ticks: c.ticks,
            recent: c.recent.clone(),
        }
    }

    pub fn characters(&self) -> Result<Vec<CharacterView>, String> {
        let list = self.with_store(|s| s.characters())?;
        Ok(list.iter().map(CharacterView::of).collect())
    }

    pub fn create_character(
        &self,
        draft: &CharacterDraft,
        appearance: &str,
    ) -> Result<i64, String> {
        let id = self.with_store(|s| {
            let id = s.create_character(draft)?;
            s.set_appearance(id, appearance)?;
            // Дневник не должен встречать нового игрока пустотой.
            s.add_journal(id, "start", journey::JOURNEY_START)?;
            Ok(id)
        })?;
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
        let rng = Arc::clone(&self.rng);
        let ticking = Arc::clone(&self.ticking);
        let app = Arc::clone(&self.app);

        std::thread::Builder::new()
            .name("shlick-tick".into())
            .spawn(move || {
                let mut journey = JourneyState::default();
                let mut last_tick = SystemTime::now();

                while ticking.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(TICK_MS));

                    // Если компьютер спал, между итерациями пройдёт куда больше
                    // времени, чем длится интервал. Считать это работой нельзя,
                    // а вот путь — закрыть надо: человек отходил.
                    let slept = last_tick
                        .elapsed()
                        .map(|d| d.as_millis() > TICK_MS as u128 * SLEEP_GAP_TICKS)
                        .unwrap_or(false);
                    last_tick = SystemTime::now();
                    if slept {
                        if let Ok(mut p) = pool.lock() {
                            p.close_tick();
                        }
                        close_segment(&store, &rng, &mut journey);
                        continue;
                    }

                    tick_once(&pool, &store, &counters, &rng, &mut journey);
                    update_tray(&app, &store);
                }
            })
            .expect("не удалось запустить поток прокачки");
    }
}

/// Состояние путешествия между интервалами.
///
/// Шаги уходят в базу сразу на каждом интервале: от них зависит, когда придёт
/// событие с выбором, и ждать полутора минут простоя ради этого нельзя.
/// Отрезок работы нужен для другого — записи в дневник и будущего ребра
/// маршрута на карте.
#[derive(Default)]
struct JourneyState {
    segment_steps: u64,
    idle_ticks: u32,
    /// Сколько интервалов подряд человек листал. От этого, а не от объёма
    /// прокрутки, растёт выносливость.
    scroll_streak: u32,
}

/// Пауза в работе — это привал в путешествии.
///
/// Отрезок пути закрывается, и на привале может случиться своё событие: одно
/// за привал, и не обязательно. Участия игрока оно не требует — человек как
/// раз отошёл от компьютера, спрашивать его некому и незачем.
/// Обновить подсказку в трее.
///
/// Это единственный способ, которым программа сообщает о себе: уведомлений мы
/// не шлём принципиально, но «герой ждёт решения» человек должен как-то
/// замечать. Вызывается и из фонового потока — окно может быть закрыто, а
/// игра при этом идёт.
fn update_tray(app: &Mutex<Option<tauri::AppHandle>>, store: &Mutex<Store>) {
    let Ok(slot) = app.lock() else { return };
    let Some(app) = slot.as_ref() else { return };
    let Ok(store) = store.lock() else { return };
    let Ok(Some(character)) = store.active_character() else {
        return;
    };
    let has_choice = store
        .pending_choice(character.id)
        .map(|p| p.is_some())
        .unwrap_or(false);
    let text = crate::tray::tooltip(has_choice, character.level(), &character.name);
    if let Some(tray) = app.tray_by_id("main") {
        let _ = tray.set_tooltip(Some(text));
    }
}

fn close_segment(store: &Mutex<Store>, rng: &Mutex<Rng>, journey: &mut JourneyState) {
    let steps = std::mem::take(&mut journey.segment_steps);
    journey.idle_ticks = 0;
    if steps < journey::REST_MIN_STEPS {
        // Шаги уже в базе; отрезок просто оказался слишком коротким, чтобы
        // считать его привалом.
        return;
    }
    let Ok(store) = store.lock() else { return };
    let Ok(Some(character)) = store.active_character() else {
        return;
    };

    let _ = store.add_journal(
        character.id,
        "steps",
        &format!("Прошёл {steps} шагов и остановился на привал."),
    );

    let Ok(mut rng) = rng.lock() else { return };
    let mut note = None;
    if journey::rest_event_happens(&mut rng, character.rests_seen) {
        let event = journey::pick_rest(&mut rng);
        let outcome = journey::resolve_rest(&mut rng, event, character.stats);
        let text = format!("{} {}", outcome.prompt, outcome.text);
        let _ = store.add_journal(character.id, "rest", &text);
        let _ = store.add_xp(character.id, outcome.xp);
        note = Some(text);
    }

    // Привал закрывает отрезок пути — значит на карте появляется новая точка.
    let previous: Vec<_> = store
        .route(character.id)
        .unwrap_or_default()
        .into_iter()
        .map(|p| p.point)
        .collect();
    let from = previous.last().copied().unwrap_or(route::Waypoint::ORIGIN);
    let (next, _) = route::next_waypoint(from, route::heading_of(&previous), steps, &mut rng);
    let _ = store.add_waypoint(character.id, next, steps, note.as_deref());

    let _ = store.count_rest(character.id);
}

fn tick_once(
    pool: &Mutex<ActivityPool>,
    store: &Mutex<Store>,
    counters: &Mutex<Counters>,
    rng: &Mutex<Rng>,
    journey: &mut JourneyState,
) {
    let summary = match pool.lock() {
        Ok(mut p) => p.close_tick(),
        Err(_) => return,
    };
    if summary.kinds.iter().all(|k| k.count == 0) {
        // Пауза в работе. Досчитав до порога, закрываем отрезок пути.
        journey.idle_ticks += 1;
        if journey.idle_ticks >= IDLE_TICKS_TO_CLOSE {
            close_segment(store, rng, journey);
        }
        return;
    }
    journey.idle_ticks = 0;

    let Ok(store) = store.lock() else { return };
    // Персонажа может не быть: программа запущена, а героя ещё не создали.
    let Ok(Some(character)) = store.active_character() else {
        return;
    };

    let Ok(mut rng) = rng.lock() else { return };
    // Серия прокрутки: рвётся, как только интервал прошёл без скролла.
    if summary.get(shlick_core::ActionKind::Scroll).count > 0 {
        journey.scroll_streak = journey.scroll_streak.saturating_add(1);
    } else {
        journey.scroll_streak = 0;
    }

    let outcomes = resolve_tick(
        &mut rng,
        character.class,
        character.stats,
        &summary,
        journey.scroll_streak,
    );

    let effective: f64 = summary.kinds.iter().map(|k| k.effective).sum();
    let steps = journey::steps_for_tick_of(character.class, effective);
    journey.segment_steps += steps;
    let _ = store.add_steps(character.id, steps);

    // Тихая часть путешествия: изредка что-то случается, разрешается само и
    // молча ложится в дневник. Ни уведомлений, ни перехвата фокуса.
    if journey::minor_event_happens_for(&mut rng, character.class, character.minor_seen) {
        let event = journey::pick_minor(&mut rng);
        let outcome = journey::resolve_minor(&mut rng, event, character.stats);
        let _ = store.add_journal(
            character.id,
            "minor",
            &format!("{} {}", outcome.prompt, outcome.text),
        );
        let _ = store.add_xp(character.id, outcome.xp);
        let _ = store.count_minor_event(character.id);
    }
    drop(rng);

    let mut record = ActivityRecord::default();
    for k in &summary.kinds {
        match k.kind.stat() {
            Stat::Intellect => record.keys += k.count,
            Stat::Agility => record.clicks += k.count,
            Stat::Strength => record.drags += k.count,
            Stat::Endurance => record.scrolls += k.count,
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
    c.scrolls += record.scrolls as u64;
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

#[cfg(test)]
mod tests {
    use super::*;
    use shlick_core::journey::steps_for_likely_choice;

    struct Temp {
        dir: std::path::PathBuf,
        session: Session,
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.dir).ok();
        }
    }

    fn session_with_hero() -> Temp {
        // Тесты идут параллельно, поэтому одних часов мало: у соседних
        // потоков они могут совпасть, и две сессии откроют один файл.
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = SEQ.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("shlick-journey-{}-{n}", seed_from_clock()));
        std::fs::create_dir_all(&dir).unwrap();
        let session = Session::open(&dir.join("shlick.db")).unwrap();
        let mut draft = CharacterDraft::new("Артём", Class::Wizard);
        draft.spent_intellect = 3;
        session.create_character(&draft, "{}").unwrap();
        Temp { dir, session }
    }

    fn walk(t: &Temp, steps: u64) {
        let store = t.session.store_for_test().lock().unwrap();
        let id = store.active_character().unwrap().unwrap().id;
        store.add_steps(id, steps).unwrap();
    }

    /// Открыть окно десять раз подряд и вытрясти десять событий нельзя:
    /// вероятность привязана к пройденному пути, а стоя на месте он не растёт.
    #[test]
    fn без_дороги_события_не_появляются() {
        let t = session_with_hero();
        for _ in 0..50 {
            t.session.on_open().unwrap();
        }
        assert!(t.session.pending_choice().unwrap().is_none());
    }

    #[test]
    fn после_дороги_событие_предлагают() {
        let t = session_with_hero();
        walk(&t, steps_for_likely_choice(0) * 4);
        // Вероятность высокая, но не единица — даём несколько попыток.
        for _ in 0..40 {
            t.session.on_open().unwrap();
            if t.session.pending_choice().unwrap().is_some() {
                return;
            }
        }
        panic!("событие так и не выпало при большом запасе шагов");
    }

    fn offer(t: &Temp) {
        walk(t, steps_for_likely_choice(9) * 2);
        for _ in 0..40 {
            t.session.on_open().unwrap();
            if t.session.pending_choice().unwrap().is_some() {
                return;
            }
        }
        panic!("не удалось получить событие");
    }

    /// Первое в жизни игрока событие должно наступать рано — иначе первый
    /// час выглядит как сломанная программа.
    #[test]
    fn первое_событие_приходит_после_короткой_прогулки() {
        let t = session_with_hero();
        walk(&t, journey::steps_for_likely_choice(0));
        for _ in 0..40 {
            t.session.on_open().unwrap();
            if t.session.pending_choice().unwrap().is_some() {
                return;
            }
        }
        panic!("первое событие не выпало даже после порога");
    }

    fn rest(t: &Temp, steps: u64) {
        let mut journey = JourneyState {
            segment_steps: steps,
            idle_ticks: 0,
            scroll_streak: 0,
        };
        let rng = Mutex::new(Rng::from_seed(seed_from_clock()));
        close_segment(t.session.store_for_test(), &rng, &mut journey);
    }

    fn hero(t: &Temp) -> shlick_store::Character {
        let store = t.session.store_for_test().lock().unwrap();
        store.active_character().unwrap().unwrap()
    }

    #[test]
    fn первый_привал_не_пустует() {
        let t = session_with_hero();
        rest(&t, 100);

        let journal = t.session.journal(10).unwrap();
        assert!(
            journal.iter().any(|e| e.kind == "steps"),
            "привал должен отметиться в дневнике"
        );
        assert!(
            journal.iter().any(|e| e.kind == "rest"),
            "на первом привале обязано что-то случиться"
        );
        assert_eq!(hero(&t).rests_seen, 1);
    }

    #[test]
    fn короткая_заминка_привалом_не_считается() {
        let t = session_with_hero();
        rest(&t, journey::REST_MIN_STEPS - 1);

        let journal = t.session.journal(10).unwrap();
        assert_eq!(journal.len(), 1, "в дневнике только стартовая запись");
        assert_eq!(hero(&t).rests_seen, 0);
    }

    #[test]
    fn событие_привала_бывает_не_каждый_раз() {
        let t = session_with_hero();
        for _ in 0..60 {
            rest(&t, 100);
        }
        let h = hero(&t);
        assert_eq!(h.rests_seen, 60);

        let rests = t
            .session
            .journal(300)
            .unwrap()
            .iter()
            .filter(|e| e.kind == "rest")
            .count();
        assert!(
            rests > 5 && rests < 60,
            "события на привале должны и случаться, и пропускаться: {rests} из 60"
        );
    }

    #[test]
    fn привал_идёт_в_дневник_но_не_в_журнал_работы() {
        let t = session_with_hero();
        rest(&t, 100);
        let store = t.session.store_for_test().lock().unwrap();
        let id = store.active_character().unwrap().unwrap().id;
        assert_eq!(
            store.activity_count(id).unwrap(),
            0,
            "привал — это не работа за компьютером"
        );
    }

    #[test]
    fn дневник_не_встречает_нового_игрока_пустотой() {
        let t = session_with_hero();
        let journal = t.session.journal(10).unwrap();
        assert_eq!(journal.len(), 1);
        assert_eq!(journal[0].kind, "start");
    }

    #[test]
    fn второе_событие_не_копится_поверх_первого() {
        let t = session_with_hero();
        offer(&t);
        let first = t.session.pending_choice().unwrap().unwrap();
        walk(&t, steps_for_likely_choice(9) * 5);
        for _ in 0..20 {
            t.session.on_open().unwrap();
        }
        let still = t.session.pending_choice().unwrap().unwrap();
        assert_eq!(first.id, still.id, "поверх ожидающего события легло новое");
    }

    #[test]
    fn ответ_даёт_опыт_и_запись_в_дневник() {
        let t = session_with_hero();
        offer(&t);
        let before = t.session.snapshot().character.unwrap().total_xp;

        let outcome = t.session.answer_choice(0).unwrap();
        assert!(!outcome.text.is_empty());
        assert!(outcome.xp > 0, "даже неудача оставляет немного опыта");

        let after = t.session.snapshot().character.unwrap().total_xp;
        assert_eq!(after, before + outcome.xp);

        let journal = t.session.journal(10).unwrap();
        assert!(journal.iter().any(|e| e.kind == "choice"));
        assert!(
            t.session.pending_choice().unwrap().is_none(),
            "событие должно закрыться"
        );
    }

    #[test]
    fn ответить_дважды_на_одно_событие_нельзя() {
        let t = session_with_hero();
        offer(&t);
        t.session.answer_choice(0).unwrap();
        assert!(t.session.answer_choice(0).is_err());
    }

    #[test]
    fn несуществующий_вариант_отклоняется() {
        let t = session_with_hero();
        offer(&t);
        assert!(t.session.answer_choice(5).is_err());
        // Событие при этом осталось: неверный ответ не съедает его.
        assert!(t.session.pending_choice().unwrap().is_some());
    }

    #[test]
    fn у_нового_персонажа_свой_дневник() {
        let t = session_with_hero();
        offer(&t);
        t.session.answer_choice(0).unwrap();
        assert!(!t.session.journal(10).unwrap().is_empty());

        let mut draft = CharacterDraft::new("Второй", Class::Warrior);
        draft.spent_strength = 3;
        t.session.create_character(&draft, "{}").unwrap();

        let fresh = t.session.journal(10).unwrap();
        assert_eq!(fresh.len(), 1, "новый герой не наследует чужой дневник");
        assert_eq!(fresh[0].kind, "start", "но и пустым дневник не бывает");
    }
}
