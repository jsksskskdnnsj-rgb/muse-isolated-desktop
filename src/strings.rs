use std::sync::atomic::{AtomicU8, Ordering};

/// Language mode: 0 = auto, 1 = zh, 2 = en
static LANG_MODE: AtomicU8 = AtomicU8::new(0);
static SYS_IS_ENGLISH: AtomicU8 = AtomicU8::new(255);

pub fn init_system_language(sys_is_en: bool) {
    SYS_IS_ENGLISH.store(u8::from(sys_is_en), Ordering::Relaxed);
}

pub fn set_mode_str(mode: &str) {
    let v = if mode.eq_ignore_ascii_case("en") { 2 } else if mode.eq_ignore_ascii_case("zh") { 1 } else { 0 };
    LANG_MODE.store(v, Ordering::Relaxed);
}

pub fn is_english() -> bool {
    match LANG_MODE.load(Ordering::Relaxed) {
        1 => false,
        2 => true,
        _ => SYS_IS_ENGLISH.load(Ordering::Relaxed) == 1,
    }
}

#[inline]
pub fn t<'a>(zh: &'a str, en: &'a str) -> &'a str { if is_english() { en } else { zh } }
