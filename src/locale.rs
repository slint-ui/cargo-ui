/* SPDX-License-Identifier: MIT OR Apache-2.0 */

use std::sync::OnceLock;

const FRENCH: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/translations.rs"));

pub fn language() -> &'static str {
    static LANGUAGE: OnceLock<&str> = OnceLock::new();
    LANGUAGE.get_or_init(|| {
        sys_locale::get_locales()
            .filter_map(|locale| match locale.split(['-', '_']).next()? {
                "fr" => Some("fr"),
                "en" => Some("en"),
                _ => None,
            })
            .next()
            .unwrap_or("en")
    })
}

pub fn tr(english: &str) -> &str {
    if language() == "fr"
        && let Ok(index) = FRENCH.binary_search_by_key(&english, |(key, _)| *key)
    {
        return FRENCH[index].1;
    }
    english
}
