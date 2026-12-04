//! 앱 문구 언어 — 현재 언어 하나를 두고 `tr(한국어, English)` 로 고른다.
//!
//! 운영에서는 전역 값이고, 테스트에서는 스레드별 값이다 (병렬 테스트끼리 언어가 섞이지 않게).

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    Ko,
    En,
}

impl Lang {
    fn to_u8(self) -> u8 {
        match self {
            Lang::Ko => 0,
            Lang::En => 1,
        }
    }

    fn from_u8(v: u8) -> Lang {
        if v == 1 { Lang::En } else { Lang::Ko }
    }
}

#[cfg(not(test))]
static CURRENT: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

#[cfg(test)]
thread_local! {
    static CURRENT: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
}

pub fn set_lang(lang: Lang) {
    #[cfg(not(test))]
    CURRENT.store(lang.to_u8(), std::sync::atomic::Ordering::Relaxed);
    #[cfg(test)]
    CURRENT.with(|c| c.set(lang.to_u8()));
}

pub fn lang() -> Lang {
    #[cfg(not(test))]
    let v = CURRENT.load(std::sync::atomic::Ordering::Relaxed);
    #[cfg(test)]
    let v = CURRENT.with(|c| c.get());
    Lang::from_u8(v)
}

/// `format!` 판 `tr` — 두 문구에 같은 인자를 쓴다: `trf!("포트 {p} 사용 중", "Port {p} in use")`
macro_rules! trf {
    ($ko:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        $crate::i18n::tr(&format!($ko $(, $arg)*), &format!($en $(, $arg)*))
    };
}
pub(crate) use trf;

/// 현재 언어 쪽 문구
pub fn tr(ko: &str, en: &str) -> String {
    match lang() {
        Lang::Ko => ko.to_string(),
        Lang::En => en.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tr_follows_current_language() {
        assert_eq!(lang(), Lang::Ko);
        assert_eq!(tr("안녕", "hello"), "안녕");
        set_lang(Lang::En);
        assert_eq!(tr("안녕", "hello"), "hello");
        set_lang(Lang::Ko);
    }

    #[test]
    fn lang_serializes_lowercase() {
        assert_eq!(serde_json::to_string(&Lang::En).unwrap(), "\"en\"");
    }
}
