//! Every text of the program comes from `texts/en.json`, so another language is one more file.

use serde_json::{Map, Value};
use std::cell::Cell;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

const ENGLISH: u8 = 1;
const ARABIC: u8 = 2;
static LANGUAGE: AtomicU8 = AtomicU8::new(0);
thread_local!(static HERE: Cell<u8> = const { Cell::new(0) });

/// "en", "ar", or anything else: the same as Windows.
fn number(name: &str) -> u8 {
    match name {
        "en" => ENGLISH,
        "ar" => ARABIC,
        // the lower 10 bits are the language, without the country
        _ if crate::win::language() & 0x3FF == 1 => ARABIC,
        _ => ENGLISH,
    }
}

/// For the whole program. True if it changed.
pub fn set_language(name: &str) -> bool {
    let n = number(name);
    LANGUAGE.swap(n, Ordering::Relaxed) != n
}

/// Only for this thread: pictures and tests.
pub fn set_language_here(name: &str) {
    HERE.set(number(name));
}

fn language() -> u8 {
    match HERE.get() {
        0 => match LANGUAGE.load(Ordering::Relaxed) {
            // tests and pictures don't depend on the PC's language
            0 => ENGLISH,
            n => n,
        },
        n => n,
    }
}

/// Is the language written from right to left?
pub fn rtl() -> bool {
    language() == ARABIC
}

fn read(s: &str) -> Map<String, Value> {
    serde_json::from_str(s).expect("the texts")
}

fn english() -> &'static Map<String, Value> {
    static ALL: OnceLock<Map<String, Value>> = OnceLock::new();
    ALL.get_or_init(|| read(include_str!("../texts/en.json")))
}

fn arabic() -> &'static Map<String, Value> {
    static ALL: OnceLock<Map<String, Value>> = OnceLock::new();
    ALL.get_or_init(|| read(include_str!("../texts/ar.json")))
}

fn arabic_places() -> &'static Map<String, Value> {
    static ALL: OnceLock<Map<String, Value>> = OnceLock::new();
    ALL.get_or_init(|| read(include_str!("../texts/ar-places.json")))
}

/// This text in the chosen language, if that language has it.
fn own(name: &str) -> Option<&'static str> {
    if rtl() { arabic().get(name).and_then(Value::as_str) } else { None }
}

/// The text with this name.
pub fn t(name: &str) -> &'static str {
    match own(name).or_else(|| english().get(name).and_then(Value::as_str)) {
        Some(s) => s,
        None => {
            debug_assert!(false, "no text {name}");
            "?"
        }
    }
}

/// A name or an explanation from places.json.
pub fn place(s: &str) -> &str {
    if rtl() { arabic_places().get(s).and_then(Value::as_str).unwrap_or(s) } else { s }
}

/// The text with its `{places}` filled in.
pub fn f(name: &str, fill: &[(&str, &str)]) -> String {
    let mut s = t(name).to_string();
    debug_assert!(s.split('{').skip(1).all(|x| fill.iter().any(|(k, _)| x.split('}').next() == Some(*k))), "{name}: a place stays empty");
    for (k, v) in fill {
        // in "{app}: {n}" the number would belong to the Latin name before it, and stand on its wrong side: an invisible mark parts them
        let mark = rtl() && v.ends_with(|c: char| c.is_ascii_alphanumeric()) && v.contains(|c: char| c.is_ascii_alphabetic());
        // and the colon of "D:" belongs to the drive
        let drive = rtl() && v.len() == 2 && v.ends_with(':');
        s = s.replace(&format!("{{{k}}}"), &if mark { format!("{v}\u{200F}") } else if drive { format!("{v}\u{200E}") } else { v.to_string() });
    }
    s
}

/// `once` or `{n} times`.
pub fn times(n: u64) -> String {
    // Arabic has forms of its own for two, and for three to ten
    let few = if n == 2 { own("times-2") } else if (3..=10).contains(&(n % 100)) { own("times-few") } else { None };
    match few {
        Some(s) => s.replace("{n}", &n.to_string()),
        None if n == 1 => t("once").into(),
        None => f("times", &[("n", &n.to_string())]),
    }
}

/// "{n} places", with its own text for one.
pub fn count(name: &str, n: usize) -> String {
    if n == 1 { t(&format!("{name}-1")).into() } else { f(name, &[("n", &n.to_string())]) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every `t("x")`, `f("x"`, `count("x"` in the program has a text, and every text is used.
    #[test]
    fn texts_and_program_fit() {
        let mut code = String::new();
        for dir in ["src", "src/ui"] {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                if e.path().extension().is_some_and(|x| x == "rs") {
                    code += &std::fs::read_to_string(e.path()).unwrap();
                }
            }
        }
        code += include_str!("places.json");
        for start in ["t(\"", "f(\"", "count(\""] {
            for part in code.split(start).skip(1) {
                let name = part.split('"').next().unwrap();
                if name.is_empty() || name.contains(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')) {
                    continue;
                }
                let before_ok = english().contains_key(name);
                // other functions also end in t( or f(: only names with a text's shape count
                assert!(before_ok || !name.contains('-'), "no text for {name}");
            }
        }
        for name in english().keys() {
            // "{n} rows" and "1 row"; "documents" and "documents-what"
            let base = name.strip_suffix("-1").or(name.strip_suffix("-what")).unwrap_or(name);
            assert!(code.contains(&format!("\"{base}\"")) || code.contains(&format!("\"{name}\"")), "nobody uses the text {name}");
        }
    }

    #[test]
    fn arabic_has_everything() {
        let words = |s: &str| {
            let mut w: Vec<String> = s.split('{').skip(1).filter_map(|x| Some(x.split_once('}')?.0.to_string())).collect();
            w.sort();
            w
        };
        for (name, en) in english() {
            let ar = arabic().get(name).and_then(Value::as_str).unwrap_or_else(|| panic!("no Arabic for {name}"));
            assert_eq!(words(en.as_str().unwrap()), words(ar), "{name}");
        }
        let v: Value = serde_json::from_str(include_str!("places.json")).unwrap();
        for p in v["places"].as_array().unwrap() {
            for s in ["name", "what", "harmless"].iter().filter_map(|k| p[*k].as_str()) {
                assert!(arabic_places().contains_key(s), "no Arabic for {s}");
            }
        }
        set_language_here("ar");
        assert_eq!([times(1), times(2), times(5), times(40), times(104)], ["مرة واحدة", "مرتين", "5 مرات", "40 مرة", "104 مرات"]);
    }

    /// The log can't show that something was read, so no text may say it. Names of the choices are about what the user allows.
    #[test]
    fn texts_claim_nothing() {
        for (name, v) in english() {
            let s = v.as_str().unwrap().to_lowercase();
            for bad in ["stole", "stolen", "spied", "attack", "dangerous", "suspicious", " was read", "looked through"] {
                assert!(!s.contains(bad), "{name}: {s}");
            }
        }
    }
}
