//! Приложение: тонкая оболочка вокруг [`shlick_core`].
//!
//! Правила игры сюда не переезжают. Здесь только связь с интерфейсом,
//! операционной системой и хранилищем.

mod session;
mod tray;

use serde::Serialize;
use session::{
    permission_label, CharacterView, ChoiceView, JournalEntry, OutcomeView, RoutePointView,
    Session, Snapshot,
};
use shlick_core::{
    class::{CharacterDraft, Class, CREATION_POINTS},
    stats::Stat,
};
use tauri::Manager;

/// Класс в том виде, в каком его показывает экран создания героя.
#[derive(Serialize)]
pub struct ClassCard {
    id: String,
    name: String,
    hint: String,
    intellect: u8,
    agility: u8,
    strength: u8,
    endurance: u8,
    /// Короткие названия опорных характеристик — для подсветки в списке.
    primary: Vec<String>,
}

pub(crate) fn class_id(class: Class) -> &'static str {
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

fn class_by_id(id: &str) -> Option<Class> {
    session::class_from_id(id)
}

/// Список классов с базовыми характеристиками.
///
/// Характеристики показываются игроку **до** выбора: класс необратим, и
/// выбирать вслепую он не должен.
#[tauri::command]
fn classes() -> Vec<ClassCard> {
    Class::ALL
        .into_iter()
        .map(|class| {
            let s = class.base_stats();
            ClassCard {
                id: class_id(class).to_string(),
                name: class.name_ru().to_string(),
                hint: class.hint_ru().to_string(),
                intellect: s.intellect,
                agility: s.agility,
                strength: s.strength,
                endurance: s.endurance,
                primary: class
                    .primary()
                    .iter()
                    .map(|st| st.short_ru().to_string())
                    .collect(),
            }
        })
        .collect()
}

/// Сколько свободных очков раздаётся при создании.
#[tauri::command]
fn creation_points() -> u8 {
    CREATION_POINTS
}

#[derive(Serialize)]
pub struct DraftPreview {
    intellect: u8,
    agility: u8,
    strength: u8,
    endurance: u8,
    spent: u8,
    /// Пусто, если заготовку можно подтверждать.
    error: Option<String>,
}

/// Пересчитать заготовку персонажа: итоговые характеристики и что мешает
/// нажать «Создать».
#[tauri::command]
fn preview_draft(
    name: String,
    class_id: String,
    intellect: u8,
    agility: u8,
    strength: u8,
    endurance: u8,
) -> Result<DraftPreview, String> {
    let class = class_by_id(&class_id).ok_or_else(|| format!("неизвестный класс: {class_id}"))?;
    let draft = CharacterDraft {
        name,
        class,
        spent_intellect: intellect,
        spent_agility: agility,
        spent_strength: strength,
        spent_endurance: endurance,
    };
    let stats = draft.stats();
    Ok(DraftPreview {
        intellect: stats.get(Stat::Intellect),
        agility: stats.get(Stat::Agility),
        strength: stats.get(Stat::Strength),
        endurance: stats.get(Stat::Endurance),
        spent: draft.spent(),
        error: draft.validate().err().map(|e| e.message_ru()),
    })
}

/// Состояние разрешения на чтение ввода.
#[tauri::command]
fn input_permission() -> &'static str {
    permission_label(shlick_input::permission())
}

/// Показать системное окно с просьбой о разрешении.
#[tauri::command]
fn request_input_permission() {
    shlick_input::request_permission()
}

/// Запустить перехват ввода и прокачку.
#[tauri::command]
fn start_input(state: tauri::State<'_, Session>) -> Result<(), String> {
    state.start()
}

/// Текущие показатели — интерфейс опрашивает их раз в секунду.
#[tauri::command]
fn snapshot(state: tauri::State<'_, Session>) -> Snapshot {
    state.snapshot()
}

#[tauri::command]
fn is_running(state: tauri::State<'_, Session>) -> bool {
    state.is_running()
}

/// Все персонажи, включая архивных.
#[tauri::command]
fn characters(state: tauri::State<'_, Session>) -> Result<Vec<CharacterView>, String> {
    state.characters()
}

/// Заготовка героя целиком — так команда принимает один аргумент вместо восьми.
///
/// Имена полей приводятся к camelCase: Tauri переименовывает только аргументы
/// самой команды, а внутрь структуры не заглядывает — без этого интерфейсу
/// пришлось бы слать `class_id`, ломая стиль остального кода.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewCharacter {
    name: String,
    class_id: String,
    intellect: u8,
    agility: u8,
    strength: u8,
    endurance: u8,
    /// Внешность списком деталей, а не картинкой.
    appearance: String,
}

/// Создать героя. Класс после этого не сменить — только завести нового.
#[tauri::command]
fn create_character(state: tauri::State<'_, Session>, hero: NewCharacter) -> Result<i64, String> {
    let class = class_by_id(&hero.class_id)
        .ok_or_else(|| format!("неизвестный класс: {}", hero.class_id))?;
    let draft = CharacterDraft {
        name: hero.name,
        class,
        spent_intellect: hero.intellect,
        spent_agility: hero.agility,
        spent_strength: hero.strength,
        spent_endurance: hero.endurance,
    };
    state.create_character(&draft, &hero.appearance)
}

/// Переключиться на другого героя. Прежний замирает, прогресс сохраняется.
#[tauri::command]
fn switch_character(state: tauri::State<'_, Session>, id: i64) -> Result<(), String> {
    state.switch_character(id)
}

#[tauri::command]
fn archive_character(state: tauri::State<'_, Session>, id: i64) -> Result<(), String> {
    state.archive_character(id)
}

/// Пройденный путь активного героя — для карты.
#[tauri::command]
fn route(state: tauri::State<'_, Session>) -> Result<Vec<RoutePointView>, String> {
    state.route()
}

/// Выгрузить накопленное в файл, выбранный человеком.
///
/// Путь спрашивает интерфейс: складывать выгрузку в служебную папку рядом
/// с базой бессмысленно — она скрыта, и файл там никто не найдёт.
#[tauri::command]
fn export_data(state: tauri::State<'_, Session>, path: String) -> Result<String, String> {
    state.export(std::path::Path::new(&path))
}

/// Стереть всё накопленное. Обратного хода нет — интерфейс обязан спросить.
#[tauri::command]
fn wipe_data(state: tauri::State<'_, Session>) -> Result<(), String> {
    state.wipe()
}

/// Показать выгрузку в проводнике.
#[tauri::command]
fn reveal(path: String) -> Result<(), String> {
    tauri_plugin_opener::reveal_item_in_dir(std::path::PathBuf::from(path))
        .map_err(|e| e.to_string())
}

/// Включён ли запуск при входе в систему.
#[tauri::command]
fn autostart_enabled(app: tauri::AppHandle) -> Result<bool, String> {
    use tauri_plugin_autostart::ManagerExt;
    app.autolaunch().is_enabled().map_err(|e| e.to_string())
}

/// Переключить запуск при входе в систему.
///
/// По умолчанию выключен и включается только руками: программа читает ввод,
/// и прописываться в автозапуск без спроса ей не пристало.
#[tauri::command]
fn set_autostart(app: tauri::AppHandle, on: bool) -> Result<(), String> {
    use tauri_plugin_autostart::ManagerExt;
    let launcher = app.autolaunch();
    if on {
        launcher.enable().map_err(|e| e.to_string())
    } else {
        launcher.disable().map_err(|e| e.to_string())
    }
}

/// Игрок открыл окно.
///
/// Единственный момент, когда может появиться событие с выбором. В фоне
/// программа молчит: всё, что перехватывает фокус, противоречит замыслу.
#[tauri::command]
fn on_open(state: tauri::State<'_, Session>) -> Result<(), String> {
    state.on_open()
}

/// Событие, ожидающее решения. Ждёт сколько угодно долго.
#[tauri::command]
fn pending_choice(state: tauri::State<'_, Session>) -> Result<Option<ChoiceView>, String> {
    state.pending_choice()
}

/// Ответить на событие.
#[tauri::command]
fn answer_choice(state: tauri::State<'_, Session>, option: usize) -> Result<OutcomeView, String> {
    state.answer_choice(option)
}

/// Дневник путешествия, свежие записи первыми.
#[tauri::command]
fn journal(state: tauri::State<'_, Session>, limit: u32) -> Result<Vec<JournalEntry>, String> {
    state.journal(limit)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_os::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            app.manage(Session::open(&dir.join("shlick.db"))?);
            tray::setup(app.handle())?;
            app.state::<Session>().attach(app.handle().clone());

            // На macOS программа живёт в строке меню, а не в доке: она фоновая
            // и не должна занимать место среди рабочих окон.
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            Ok(())
        })
        .on_window_event(tray::on_window_event)
        .invoke_handler(tauri::generate_handler![
            classes,
            creation_points,
            preview_draft,
            input_permission,
            request_input_permission,
            start_input,
            snapshot,
            is_running,
            characters,
            create_character,
            switch_character,
            archive_character,
            on_open,
            pending_choice,
            answer_choice,
            journal,
            route,
            export_data,
            wipe_data,
            reveal,
            autostart_enabled,
            set_autostart
        ])
        .run(tauri::generate_context!())
        .expect("не удалось запустить приложение");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn идентификаторы_классов_взаимно_однозначны() {
        for class in Class::ALL {
            assert_eq!(class_by_id(class_id(class)), Some(class));
        }
        assert_eq!(class_by_id("нет такого"), None);
    }

    #[test]
    fn карточки_классов_отдают_все_пять() {
        let cards = classes();
        assert_eq!(cards.len(), Class::ALL.len());
        assert!(cards.iter().all(|c| !c.primary.is_empty()));
    }
}
