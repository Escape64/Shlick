//! Перехват ввода на macOS через CGEventTap.
//!
//! Перехватчик ставится в режиме «только слушать»: события проходят насквозь
//! нетронутыми. Мы не имеем права ни задержать нажатие, ни изменить его —
//! программа, которая мешает печатать, противоречит замыслу целиком.
//!
//! Работает всё это в отдельном потоке со своим циклом выполнения, потому что
//! иначе перехватчик блокирует поток, в котором создан.

use crate::{Capture, CaptureError, GestureTracker, Permission, ScrollCoalescer};
use core_foundation::base::TCFType;
use core_foundation::runloop::{kCFRunLoopCommonModes, kCFRunLoopDefaultMode, CFRunLoop};
use core_foundation::string::CFString;
use core_graphics::event::{
    CGEventTap, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement, CGEventType, EventField,
};
use shlick_core::{Action, ActionKind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn AXIsProcessTrustedWithOptions(options: *const std::ffi::c_void) -> bool;
}

pub fn permission() -> Permission {
    if unsafe { AXIsProcessTrusted() } {
        Permission::Granted
    } else {
        Permission::Denied
    }
}

/// Показать системное окно с предложением выдать разрешение.
///
/// Окно только направляет в настройки — разрешение выдаётся там и не сразу.
/// Поэтому после вызова состояние надо перепроверять, а не считать выданным.
pub fn request_permission() {
    use core_foundation::boolean::CFBoolean;
    use core_foundation::dictionary::CFDictionary;

    // Ключ «показать окно с подсказкой». Объявлен в ApplicationServices как
    // kAXTrustedCheckOptionPrompt; собираем строку сами, чтобы не тянуть
    // лишнюю зависимость ради одной константы.
    let key = CFString::new("AXTrustedCheckOptionPrompt");
    let options = CFDictionary::from_CFType_pairs(&[(key, CFBoolean::true_value())]);
    unsafe {
        AXIsProcessTrustedWithOptions(options.as_CFTypeRef());
    }
}

pub struct Handle {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Handle {
    pub fn stop(mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

pub fn start<F>(sink: F) -> Result<Capture, CaptureError>
where
    F: Fn(Action) + Send + 'static,
{
    if permission() != Permission::Granted {
        return Err(CaptureError::PermissionDenied);
    }

    let stop = Arc::new(AtomicBool::new(false));
    let stop_thread = Arc::clone(&stop);
    // Через этот канал поток сообщает, удалось ли поставить перехватчик:
    // ошибку надо вернуть вызывающему, а не потерять внутри потока.
    let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), String>>();

    let thread = std::thread::Builder::new()
        .name("shlick-input".into())
        .spawn(move || {
            let started = Instant::now();
            let left = GestureTracker::new();
            let right = GestureTracker::new();
            let scroll = ScrollCoalescer::new();

            let emit = |kind: ActionKind, sink: &F| {
                let at_ms = started.elapsed().as_millis() as u64;
                sink(Action::new(kind, at_ms));
            };

            let tap = CGEventTap::new(
                CGEventTapLocation::Session,
                CGEventTapPlacement::HeadInsertEventTap,
                // Только слушать. Изменять чужой ввод мы не вправе.
                CGEventTapOptions::ListenOnly,
                vec![
                    CGEventType::KeyDown,
                    CGEventType::LeftMouseDown,
                    CGEventType::LeftMouseUp,
                    CGEventType::LeftMouseDragged,
                    CGEventType::RightMouseDown,
                    CGEventType::RightMouseUp,
                    CGEventType::RightMouseDragged,
                    CGEventType::ScrollWheel,
                ],
                move |_proxy, event_type, event| {
                    match event_type {
                        CGEventType::KeyDown => {
                            // Автоповтор от зажатой клавиши — не работа, а
                            // удерживаемый палец. Отсекаем на самом входе,
                            // чтобы он даже не попал в копилку.
                            let autorepeat = event
                                .get_integer_value_field(EventField::KEYBOARD_EVENT_AUTOREPEAT);
                            if autorepeat == 0 {
                                emit(ActionKind::Key, &sink);
                            }
                        }
                        CGEventType::LeftMouseDown => left.on_press(),
                        CGEventType::LeftMouseDragged => left.on_move(),
                        CGEventType::LeftMouseUp => {
                            if let Some(kind) = left.on_release() {
                                emit(kind, &sink);
                            }
                        }
                        CGEventType::ScrollWheel => {
                            // Колесо шлёт события очередью; засчитываем начало
                            // движения, а не каждый щелчок.
                            let at = started.elapsed().as_millis() as u64;
                            if scroll.accept(at) {
                                emit(ActionKind::Scroll, &sink);
                            }
                        }
                        CGEventType::RightMouseDown => right.on_press(),
                        CGEventType::RightMouseDragged => right.on_move(),
                        CGEventType::RightMouseUp => {
                            if let Some(kind) = right.on_release() {
                                emit(kind, &sink);
                            }
                        }
                        _ => {}
                    }
                    // Ничего не подменяем: событие идёт дальше как есть.
                    None
                },
            );

            let tap = match tap {
                Ok(t) => t,
                Err(()) => {
                    let _ = ready_tx.send(Err(
                        "система отказала в установке перехватчика событий".into()
                    ));
                    return;
                }
            };

            let source = match tap.mach_port.create_runloop_source(0) {
                Ok(s) => s,
                Err(()) => {
                    let _ = ready_tx.send(Err("не удалось подключить источник событий".into()));
                    return;
                }
            };

            let run_loop = CFRunLoop::get_current();
            unsafe {
                run_loop.add_source(&source, kCFRunLoopCommonModes);
            }
            tap.enable();
            let _ = ready_tx.send(Ok(()));

            // Крутим цикл короткими отрезками, чтобы замечать просьбу
            // остановиться. Бесконечный CFRunLoopRun остановить снаружи
            // сложнее и требует возни с указателями между потоками.
            while !stop_thread.load(Ordering::Relaxed) {
                unsafe {
                    CFRunLoop::run_in_mode(
                        kCFRunLoopDefaultMode,
                        Duration::from_millis(250),
                        false,
                    );
                }
            }
        })
        .map_err(|e| CaptureError::TapFailed(e.to_string()))?;

    match ready_rx.recv_timeout(Duration::from_secs(5)) {
        Ok(Ok(())) => Ok(Capture::new(Handle {
            stop,
            thread: Some(thread),
        })),
        Ok(Err(why)) => {
            stop.store(true, Ordering::Relaxed);
            let _ = thread.join();
            Err(CaptureError::TapFailed(why))
        }
        Err(_) => {
            stop.store(true, Ordering::Relaxed);
            Err(CaptureError::TapFailed(
                "перехватчик не запустился за отведённое время".into(),
            ))
        }
    }
}
