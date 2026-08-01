//! Ядро правил Shlick.
//!
//! Здесь нет ни Tauri, ни обращений к операционной системе, ни сети — только
//! чистая логика и тесты к ней. Это сделано намеренно: правила должны быть
//! проверяемы отдельно от всего остального, а бросок — воспроизводим по зерну,
//! чтобы чужой бой можно было пересчитать и убедиться в его честности.

pub mod activity;
pub mod class;
pub mod dice;
pub mod input;
pub mod journey;
pub mod progress;
pub mod rng;
pub mod route;
pub mod stats;

pub use activity::{ActivityPool, TickOutcome, TickSummary};
pub use class::{CharacterDraft, Class, DraftError, CREATION_POINTS};
pub use dice::{skill_check, Check};
pub use input::{Action, ActionKind};
pub use journey::{ChoiceEvent, EventOutcome, MinorEvent};
pub use progress::{level_for_total_xp, progress_within_level, total_xp_for_level, xp_to_next};
pub use rng::Rng;
pub use route::Waypoint;
pub use stats::{Stat, Stats};
