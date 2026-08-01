//! Перехват ввода на Linux через чтение устройств.
//!
//! # Почему не X11
//!
//! Напрашивался XRecord: он не требует настройки и работает из коробки. Но
//! он работает **только под X11**, а Wayland по умолчанию стоит в свежих
//! Ubuntu и Fedora и глобальный ввод не отдаёт принципиально — так задумано
//! из соображений безопасности, и обойти это «правильным способом» нельзя.
//!
//! Чтение устройств лежит ниже системы окон и потому работает одинаково на
//! обеих. Одна ветка кода вместо двух, и заодно ловится всё, включая работу
//! с самой системой.
//!
//! Цена — доступ к `/dev/input/*`. Терминал при этом не нужен: правило udev
//! кладётся в систему при установке пакета, а пакет и так ставится с правами
//! администратора. Подробности — в `docs/выпуск.md`.
//!
//! # Про автоповтор
//!
//! Здесь он приходит явно: у события нажатия значение 1, у отпускания 0,
//! а у повтора зажатой клавиши 2. Повторы отбрасываем — это не работа, а
//! удерживаемый палец.

use crate::{Capture, CaptureError, GestureTracker, Permission, ScrollCoalescer};
use evdev::{Device, EventSummary, EventType, KeyCode, RelativeAxisCode};
use shlick_core::{Action, ActionKind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Устройства, которые нам интересны: клавиатуры и мыши.
///
/// Всё остальное — датчики крышки, кнопки питания, виртуальные устройства —
/// пропускаем: они не про работу за компьютером.
fn is_interesting(device: &Device) -> bool {
    let events = device.supported_events();
    if !events.contains(EventType::KEY) {
        return false;
    }
    let keys = device.supported_keys();
    let has_mouse_buttons = keys.is_some_and(|k| k.contains(KeyCode::BTN_LEFT));
    // Клавиатурой считаем устройство с буквенными клавишами.
    let has_letters = keys.is_some_and(|k| k.contains(KeyCode::KEY_A));
    has_mouse_buttons || has_letters
}

/// Открыть все подходящие устройства.
fn open_devices() -> Vec<Device> {
    evdev::enumerate()
        .filter_map(|(path, _)| Device::open(path).ok())
        .filter(is_interesting)
        .collect()
}

/// Есть ли доступ к устройствам ввода.
///
/// Отдельного разрешения система не спрашивает — либо файлы читаются, либо
/// нет. Если не читаются, программа обязана сказать об этом прямо: молча не
/// работать хуже всего.
pub fn permission() -> Permission {
    if open_devices().is_empty() {
        Permission::Denied
    } else {
        Permission::Granted
    }
}

/// Просить не у кого: доступ выдаётся правилом udev при установке пакета.
pub fn request_permission() {}

pub struct Handle {
    stop: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
}

impl Handle {
    pub fn stop(mut self) {
        self.stop.store(true, Ordering::Relaxed);
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }
}

pub fn start<F>(sink: F) -> Result<Capture, CaptureError>
where
    F: Fn(Action) + Send + 'static,
{
    let devices = open_devices();
    if devices.is_empty() {
        return Err(CaptureError::PermissionDenied);
    }

    let stop = Arc::new(AtomicBool::new(false));
    let sink = Arc::new(sink);
    let started = Instant::now();
    let mut threads = Vec::new();

    // По потоку на устройство: чтение блокирующее, а сводить их в один опрос
    // ради экономии потока не стоит — устройств единицы, и спят они почти
    // всё время.
    for mut device in devices {
        let stop = Arc::clone(&stop);
        let sink = Arc::clone(&sink);
        let thread = std::thread::Builder::new()
            .name("shlick-input".into())
            .spawn(move || {
                let left = GestureTracker::new();
                let right = GestureTracker::new();
                let scroll = ScrollCoalescer::new();
                let emit = |kind: ActionKind| {
                    sink(Action::new(kind, started.elapsed().as_millis() as u64));
                };

                while !stop.load(Ordering::Relaxed) {
                    let events = match device.fetch_events() {
                        Ok(e) => e,
                        // Устройство отключили — поток просто заканчивается.
                        Err(_) => return,
                    };
                    for event in events {
                        match event.destructure() {
                            EventSummary::Key(_, code, value) => match code {
                                KeyCode::BTN_LEFT => match value {
                                    1 => left.on_press(),
                                    0 => {
                                        if let Some(kind) = left.on_release() {
                                            emit(kind);
                                        }
                                    }
                                    _ => {}
                                },
                                KeyCode::BTN_RIGHT => match value {
                                    1 => right.on_press(),
                                    0 => {
                                        if let Some(kind) = right.on_release() {
                                            emit(kind);
                                        }
                                    }
                                    _ => {}
                                },
                                // Прочие кнопки мыши не считаем: средняя и
                                // боковые к работе отношения почти не имеют.
                                c if c.0 >= KeyCode::BTN_LEFT.0 && c.0 <= 0x11F => {}
                                // Клавиша. Значение 2 — повтор зажатой,
                                // это не работа.
                                _ if value == 1 => emit(ActionKind::Key),
                                _ => {}
                            },
                            EventSummary::RelativeAxis(_, axis, _) => match axis {
                                RelativeAxisCode::REL_X | RelativeAxisCode::REL_Y => {
                                    left.on_move();
                                    right.on_move();
                                }
                                RelativeAxisCode::REL_WHEEL
                                | RelativeAxisCode::REL_HWHEEL
                                | RelativeAxisCode::REL_WHEEL_HI_RES
                                | RelativeAxisCode::REL_HWHEEL_HI_RES => {
                                    let at = started.elapsed().as_millis() as u64;
                                    if scroll.accept(at) {
                                        emit(ActionKind::Scroll);
                                    }
                                }
                                _ => {}
                            },
                            _ => {}
                        }
                    }
                }
            })
            .map_err(|e| CaptureError::TapFailed(e.to_string()))?;
        threads.push(thread);
    }

    Ok(Capture::new(Handle { stop, threads }))
}

/// Сколько ждать, прежде чем считать устройство отвалившимся.
#[allow(dead_code)]
const READ_TIMEOUT: Duration = Duration::from_millis(250);
