//! Наблюдение за операциями: сколько их, сколько они длятся и чем кончаются.
//!
//! Имена людей, тексты и ключи сюда не попадают: только вид операции, исход и время.

mod export;
mod operations;

pub use export::{Exporter, start as start_export};
pub use operations::{Operations, Outcome};

use std::cell::Cell;

thread_local! {
    static HAS_FAILED: Cell<bool> = const { Cell::new(false) };
}

/// Отмечает, что операция не выполнена по вине сервера, а не из-за запроса.
pub fn note_failure() {
    HAS_FAILED.set(true);
}

/// Выполняет работу и сообщает, вызывала ли она `note_failure`. Работа идет в одном потоке.
pub fn watch_failure<T>(work: impl FnOnce() -> T) -> (T, bool) {
    HAS_FAILED.set(false);
    let result = work();
    (result, HAS_FAILED.replace(false))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failure_belongs_only_to_the_work_that_caused_it() {
        assert_eq!(watch_failure(|| 1), (1, false));
        assert_eq!(watch_failure(note_failure), ((), true));
        assert_eq!(watch_failure(|| 2), (2, false), "прошлый сбой забыт");
        note_failure();
        assert_eq!(watch_failure(|| 3), (3, false), "чужой сбой не считается");
    }
}
