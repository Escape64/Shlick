//! Перехват глобального ввода.
//!
//! # Граница приватности
//!
//! Это единственное место в программе, которое вообще видит нажатия. Наружу
//! отсюда выходит только [`shlick_core::Action`] — тип действия и время.
//! Ни кода клавиши, ни символа, ни координат курсора за пределы этого модуля
//! не попадает, и добавлять их сюда нельзя: тип [`Action`] намеренно не имеет
//! места под полезную нагрузку.
//!
//! Нарушение делает Shlick кейлоггером — со всеми последствиями: реакцией
//! антивирусов и невозможностью честно объяснить пользователю, что программа
//! безопасна.
//!
//! # Что считается действием
//!
//! - **Клавиша** — одно нажатие. Автоповтор от зажатой клавиши отсеивается
//!   прямо на входе, потому что это не работа, а удерживаемый палец.
//! - **Клик** — нажал и отпустил, не двигая мышью.
//! - **Драг** — нажал, подвигал, отпустил. Один жест даёт ровно одно действие,
//!   а не сотню событий движения.
//! - **Скролл** — одно движение по колесу. Сплошная очередь событий колеса
//!   схлопывается в одно действие, иначе прокрутка страницы весила бы как
//!   сотня осмысленных нажатий.
//!
//! Клик и драг различаются в момент отпускания кнопки: до этого неизвестно,
//! чем жест окажется.

use shlick_core::Action;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as platform;

#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
use windows as platform;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as platform;

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
mod unsupported;
#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
use unsupported as platform;

mod gesture;
mod scroll;
pub use gesture::GestureTracker;
pub use scroll::{ScrollCoalescer, SCROLL_GAP_MS};

/// Состояние разрешения на чтение ввода.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permission {
    /// Разрешение есть, можно начинать.
    Granted,
    /// Разрешения нет. Пользователю надо объяснить, зачем оно, и попросить.
    Denied,
    /// На этой системе перехват пока не реализован.
    Unavailable,
}

#[derive(Debug)]
pub enum CaptureError {
    /// Нет разрешения. Молча не работать нельзя — это надо показать.
    PermissionDenied,
    /// Система не дала поставить перехватчик.
    TapFailed(String),
    /// Платформа не поддерживается.
    Unsupported(&'static str),
}

impl std::fmt::Display for CaptureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CaptureError::PermissionDenied => {
                write!(f, "нет разрешения на чтение ввода")
            }
            CaptureError::TapFailed(why) => {
                write!(f, "не удалось поставить перехватчик: {why}")
            }
            CaptureError::Unsupported(what) => write!(f, "{what}"),
        }
    }
}

impl std::error::Error for CaptureError {}

/// Есть ли разрешение на чтение ввода.
pub fn permission() -> Permission {
    platform::permission()
}

/// Попросить разрешение у системы.
///
/// На macOS показывает системное окно со ссылкой на нужный раздел настроек.
/// Разрешение выдаётся не мгновенно: пользователь уходит в настройки, поэтому
/// результат надо перепроверять через [`permission`].
pub fn request_permission() {
    platform::request_permission()
}

/// Запустить перехват. Действия уходят в `sink` из отдельного потока.
///
/// Приёмник вызывается часто, поэтому он обязан быть быстрым: любая тяжёлая
/// работа в нём тормозит обработку ввода во всей системе.
pub fn start<F>(sink: F) -> Result<Capture, CaptureError>
where
    F: Fn(Action) + Send + 'static,
{
    platform::start(sink)
}

/// Живой перехватчик. Останавливается при уничтожении.
pub struct Capture {
    inner: platform::Handle,
}

impl Capture {
    pub(crate) fn new(inner: platform::Handle) -> Self {
        Self { inner }
    }

    /// Остановить перехват и дождаться завершения потока.
    pub fn stop(self) {
        self.inner.stop();
    }
}
