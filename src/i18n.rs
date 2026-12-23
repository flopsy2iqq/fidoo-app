//! Two interface languages. Texts sit next to the code that shows them.

use std::sync::atomic::{AtomicBool, Ordering};

static RUSSIAN: AtomicBool = AtomicBool::new(true);

pub fn set_russian(on: bool) {
    RUSSIAN.store(on, Ordering::Relaxed);
}

pub fn is_russian() -> bool {
    RUSSIAN.load(Ordering::Relaxed)
}

pub fn tr(ru: &'static str, en: &'static str) -> &'static str {
    if is_russian() { ru } else { en }
}

/// Russian plural form: 1 клавиша, 2 клавиши, 5 клавиш.
pub fn plural(n: usize, one: &'static str, few: &'static str, many: &'static str) -> &'static str {
    match (n % 10, n % 100) {
        (_, 11..=14) => many,
        (1, _) => one,
        (2..=4, _) => few,
        _ => many,
    }
}

#[cfg(test)]
mod tests {
    use super::plural;

    #[test]
    fn russian_plurals() {
        let f = |n| plural(n, "клавиша", "клавиши", "клавиш");
        assert_eq!([f(1), f(2), f(5), f(11), f(21), f(112)], ["клавиша", "клавиши", "клавиш", "клавиш", "клавиша", "клавиш"]);
    }
}
