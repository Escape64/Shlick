//! Жизнь в фоне: иконка в строке меню и поведение окна.
//!
//! Без этого игра ломается в самом главном. Замысел — приложение работает
//! весь рабочий день и не мешает; но по умолчанию Tauri завершает программу,
//! когда закрыто последнее окно. То есть закрыл окно — и путешествие
//! остановилось. Здесь это исправляется: окно прячется, а не закрывает игру.
//!
//! Иконка в трее заодно решает вторую задачу — ненавязчиво показывать, что
//! происходит. Уведомлений мы не шлём принципиально, но состояние «герой
//! ждёт решения» человек должен как-то замечать, иначе о молчаливой программе
//! просто забудут.

use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager, WindowEvent,
};

/// Что показывать в подсказке к иконке.
pub fn tooltip(has_choice: bool, level: u32, name: &str) -> String {
    if has_choice {
        format!("{name} — ждёт вашего решения")
    } else {
        format!("{name} · уровень {level} — в пути")
    }
}

/// Показать окно и вывести его вперёд.
fn show_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

pub fn setup(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Открыть Shlick", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Выйти", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &quit])?;

    let icon = tauri::image::Image::from_bytes(include_bytes!("../icons/tray.png"))?;

    TrayIconBuilder::with_id("main")
        .icon(icon)
        // Система сама перекрасит силуэт под светлую или тёмную строку меню.
        .icon_as_template(true)
        .menu(&menu)
        // Меню только по правой кнопке: левая должна просто открывать окно,
        // как у всех прочих программ в строке меню.
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_window(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_window(tray.app_handle());
            }
        })
        .build(app)?;

    Ok(())
}

/// Закрытие окна прячет его, а не завершает игру.
pub fn on_window_event(window: &tauri::Window, event: &WindowEvent) {
    if let WindowEvent::CloseRequested { api, .. } = event {
        api.prevent_close();
        let _ = window.hide();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn подсказка_различает_ожидание_решения() {
        let waiting = tooltip(true, 3, "Артём");
        let walking = tooltip(false, 3, "Артём");
        assert_ne!(waiting, walking);
        assert!(waiting.contains("решения"));
        assert!(walking.contains("уровень 3"));
    }

    #[test]
    fn в_подсказке_всегда_есть_имя_героя() {
        for has_choice in [true, false] {
            assert!(tooltip(has_choice, 1, "Бродяга").contains("Бродяга"));
        }
    }
}
