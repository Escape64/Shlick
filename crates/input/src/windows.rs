//! Перехват ввода на Windows через низкоуровневые хуки.
//!
//! Хуки ставятся в режиме наблюдения: обработчик обязан передать событие
//! дальше по цепочке нетронутым. Задержать или изменить чужое нажатие мы не
//! вправе — программа, которая мешает печатать, противоречит замыслу целиком.
//!
//! Работает в отдельном потоке с собственным циклом сообщений: Windows
//! доставляет события хуков только тому потоку, который их поставил, и только
//! пока тот качает очередь сообщений.
//!
//! # Про автоповтор
//!
//! У низкоуровневого хука клавиатуры нет признака «это повтор зажатой
//! клавиши» — в отличие от macOS, где такое поле есть. Поэтому состояние
//! клавиш приходится помнить самим: держим таблицу «нажата или нет» на 256
//! кодов и пропускаем повторные нажатия.
//!
//! Инвариант приватности при этом цел: таблица — это **состояние**, а не
//! последовательность. Из неё нельзя восстановить, что человек набирал, она
//! живёт внутри слоя перехвата и наружу не выходит.

use crate::{Capture, CaptureError, GestureTracker, Permission, ScrollCoalescer};
use shlick_core::{Action, ActionKind};
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, PeekMessageW, SetWindowsHookExW, TranslateMessage,
    UnhookWindowsHookEx, HHOOK, KBDLLHOOKSTRUCT, MSG, MSLLHOOKSTRUCT, PM_REMOVE,
    WH_KEYBOARD_LL, WH_MOUSE_LL, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

/// Состояние перехватчика для текущего потока.
///
/// Обработчик хука — обычная функция без параметров-замыканий, поэтому
/// добраться до приёмника можно только через переменную потока. Это не
/// глобальное состояние: у каждого потока своё, и живёт оно ровно столько,
/// сколько работает перехват.
struct HookState {
    sink: Box<dyn Fn(Action)>,
    started: Instant,
    left: GestureTracker,
    right: GestureTracker,
    scroll: ScrollCoalescer,
    /// Какие клавиши сейчас зажаты. Состояние, а не история набора.
    pressed: [bool; 256],
}

thread_local! {
    static STATE: RefCell<Option<HookState>> = const { RefCell::new(None) };
}

impl HookState {
    fn emit(&self, kind: ActionKind) {
        (self.sink)(Action::new(kind, self.started.elapsed().as_millis() as u64));
    }
}

/// На Windows отдельного разрешения не требуется: хуки ставятся без прав
/// администратора. Возможны только ложные срабатывания антивирусов — такие
/// хуки любят и вредоносные программы.
pub fn permission() -> Permission {
    Permission::Granted
}

pub fn request_permission() {}

unsafe extern "system" fn keyboard_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let info = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        let vk = (info.vkCode & 0xFF) as usize;
        let message = wparam.0 as u32;

        STATE.with(|s| {
            if let Some(state) = s.borrow_mut().as_mut() {
                match message {
                    WM_KEYDOWN | WM_SYSKEYDOWN => {
                        // Повторное нажатие уже зажатой клавиши — это не
                        // работа, а удерживаемый палец.
                        if !state.pressed[vk] {
                            state.pressed[vk] = true;
                            state.emit(ActionKind::Key);
                        }
                    }
                    WM_KEYUP | WM_SYSKEYUP => state.pressed[vk] = false,
                    _ => {}
                }
            }
        });
    }
    // Событие идёт дальше как есть: мы наблюдаем, а не вмешиваемся.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

unsafe extern "system" fn mouse_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let message = wparam.0 as u32;
        STATE.with(|s| {
            if let Some(state) = s.borrow().as_ref() {
                match message {
                    WM_LBUTTONDOWN => state.left.on_press(),
                    WM_RBUTTONDOWN => state.right.on_press(),
                    WM_MOUSEMOVE => {
                        state.left.on_move();
                        state.right.on_move();
                    }
                    WM_LBUTTONUP => {
                        if let Some(kind) = state.left.on_release() {
                            state.emit(kind);
                        }
                    }
                    WM_RBUTTONUP => {
                        if let Some(kind) = state.right.on_release() {
                            state.emit(kind);
                        }
                    }
                    WM_MOUSEWHEEL => {
                        // Колесо шлёт события очередью; засчитываем начало
                        // движения, а не каждый щелчок.
                        let info = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
                        let _ = info;
                        let at = state.started.elapsed().as_millis() as u64;
                        if state.scroll.accept(at) {
                            state.emit(ActionKind::Scroll);
                        }
                    }
                    _ => {}
                }
            }
        });
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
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
    let stop = Arc::new(AtomicBool::new(false));
    let stop_thread = Arc::clone(&stop);
    let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), String>>();

    let thread = std::thread::Builder::new()
        .name("shlick-input".into())
        .spawn(move || {
            STATE.with(|s| {
                *s.borrow_mut() = Some(HookState {
                    sink: Box::new(sink),
                    started: Instant::now(),
                    left: GestureTracker::new(),
                    right: GestureTracker::new(),
                    scroll: ScrollCoalescer::new(),
                    pressed: [false; 256],
                });
            });

            let hooks = unsafe {
                let keyboard = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook), None, 0);
                let mouse = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), None, 0);
                match (keyboard, mouse) {
                    (Ok(k), Ok(m)) => Ok((k, m)),
                    (k, m) => {
                        // Снимаем то, что успело встать, чтобы не оставить
                        // за собой висящий хук.
                        if let Ok(h) = k {
                            let _ = UnhookWindowsHookEx(h);
                        }
                        if let Ok(h) = m {
                            let _ = UnhookWindowsHookEx(h);
                        }
                        Err("система отказала в установке хука".to_string())
                    }
                }
            };

            let (keyboard, mouse): (HHOOK, HHOOK) = match hooks {
                Ok(pair) => {
                    let _ = ready_tx.send(Ok(()));
                    pair
                }
                Err(why) => {
                    let _ = ready_tx.send(Err(why));
                    return;
                }
            };

            // Хуки работают, только пока поток качает очередь сообщений.
            // Качаем короткими подходами, чтобы замечать просьбу остановиться.
            while !stop_thread.load(Ordering::Relaxed) {
                let mut msg = MSG::default();
                unsafe {
                    while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
                std::thread::sleep(Duration::from_millis(10));
            }

            unsafe {
                let _ = UnhookWindowsHookEx(keyboard);
                let _ = UnhookWindowsHookEx(mouse);
            }
            STATE.with(|s| *s.borrow_mut() = None);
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
