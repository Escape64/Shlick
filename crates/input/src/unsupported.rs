//! Заглушка для платформ, где перехват ещё не написан.
//!
//! Важно, что она честно отвечает «не умею», а не делает вид, что работает.
//! Приложение, которое молча не считает нажатия, — худший из вариантов:
//! пользователь неделю думает, что играет, а персонаж стоит на месте.

use crate::{Capture, CaptureError, Permission};
use shlick_core::Action;

pub struct Handle;

impl Handle {
    pub fn stop(self) {}
}

pub fn permission() -> Permission {
    Permission::Unavailable
}

pub fn request_permission() {}

pub fn start<F>(_sink: F) -> Result<Capture, CaptureError>
where
    F: Fn(Action) + Send + 'static,
{
    Err(CaptureError::Unsupported(
        "перехват ввода на этой системе пока не реализован",
    ))
}
