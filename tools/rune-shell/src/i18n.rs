//! Fluent loader for the Rune shell (RFC section 9: stay on Fluent).
//!
//! Mirrors the shipped `crates/ui/src/i18n.rs` shape in miniature: all 15
//! shipped catalogs are embedded with `include_str!` and parsed at first
//! use, so an invalid key fails loudly instead of silently degrading.
//! Active language is English in this milestone (system detection + the
//! settings surface land with milestone 4's settings page); the loader
//! already accepts any shipped catalog tag via `from_tag`.

use fluent_templates::{
    FluentBundle, LanguageIdentifier,
    fluent_bundle::{FluentArgs, FluentResource},
};
use std::sync::LazyLock;

const CATALOGS: &[(&str, &str)] = &[
    ("en-US", include_str!("../../../crates/ui/locales/en-US/main.ftl")),
    ("es", include_str!("../../../crates/ui/locales/es/main.ftl")),
    ("fr", include_str!("../../../crates/ui/locales/fr/main.ftl")),
    ("de", include_str!("../../../crates/ui/locales/de/main.ftl")),
    ("ru", include_str!("../../../crates/ui/locales/ru/main.ftl")),
    ("pt-BR", include_str!("../../../crates/ui/locales/pt-BR/main.ftl")),
    ("tr", include_str!("../../../crates/ui/locales/tr/main.ftl")),
    ("ja", include_str!("../../../crates/ui/locales/ja/main.ftl")),
    ("ko", include_str!("../../../crates/ui/locales/ko/main.ftl")),
    ("pl", include_str!("../../../crates/ui/locales/pl/main.ftl")),
    ("it", include_str!("../../../crates/ui/locales/it/main.ftl")),
    ("cs", include_str!("../../../crates/ui/locales/cs/main.ftl")),
    ("zh-TW", include_str!("../../../crates/ui/locales/zh-TW/main.ftl")),
    ("zh-CN", include_str!("../../../crates/ui/locales/zh-CN/main.ftl")),
    ("vi", include_str!("../../../crates/ui/locales/vi/main.ftl")),
];

// One bundle per language (the shipped loader's shape): Fluent treats
// later resources in one bundle as overrides, so a multi-catalog bundle
// errors on every message. The active bundle is en-US in this milestone;
// `bundle_for` builds any shipped catalog the same way (settings surface
// picks the active language; tests validate every catalog parses).
fn bundle_for(tag: &str, source: &str) -> FluentBundle<FluentResource> {
    let id: LanguageIdentifier = tag.parse().expect("catalog tag");
    let resource = FluentResource::try_new(source.to_owned())
        .unwrap_or_else(|(_, errors)| panic!("invalid Fluent catalog {tag}: {errors:?}"));
    let mut bundle = FluentBundle::new_concurrent(vec![id]);
    bundle
        .add_resource(resource)
        .unwrap_or_else(|errors| panic!("invalid Fluent messages in {tag}: {errors:?}"));
    bundle
}

static ACTIVE_TAG: LazyLock<std::sync::Mutex<String>> =
    LazyLock::new(|| std::sync::Mutex::new("en-US".to_owned()));

pub fn active_tag() -> String {
    ACTIVE_TAG.lock().expect("language lock").clone()
}

/// Set the active language (settings page selection). The active bundle
/// rebuilds lazily on the next lookup. Returns the tag in effect.
pub fn set_language(tag: &str) -> String {
    let tag = from_tag(tag);
    let mut guard = ACTIVE_TAG.lock().expect("language lock");
    *guard = tag.to_owned();
    tag.to_owned()
}

static BUNDLE: LazyLock<std::sync::Mutex<(String, FluentBundle<FluentResource>)>> =
    LazyLock::new(|| {
        std::sync::Mutex::new((
            active_tag(),
            bundle_for(&active_tag(), source_for(&active_tag())),
        ))
    });

fn source_for(tag: &str) -> &'static str {
    CATALOGS
        .iter()
        .find(|(t, _)| *t == tag)
        .map(|(_, s)| *s)
        .unwrap_or(CATALOGS[0].1)
}

/// Active bundle, rebuilt when the language selection changed.
fn active_bundle() -> std::sync::MutexGuard<'static, (String, FluentBundle<FluentResource>)> {
    let mut guard = BUNDLE.lock().expect("i18n bundle lock");
    let tag = active_tag();
    if guard.0 != tag {
        *guard = (tag.clone(), bundle_for(&tag, source_for(&tag)));
    }
    guard
}

/// Negotiate a BCP-47-ish tag to a bundled catalog tag (en-US fallback),
/// mirroring the shipped `language_from_tag` posture.
pub fn from_tag(tag: &str) -> &'static str {
    let lower = tag.to_ascii_lowercase();
    for &(t, _) in CATALOGS {
        if lower == t.to_ascii_lowercase() || lower.starts_with(&format!("{}-", t.to_ascii_lowercase())) {
            return t;
        }
    }
    if lower.starts_with("zh-tw") || lower.starts_with("zh-hant") || lower.starts_with("zh-hk") {
        return "zh-TW";
    }
    if lower.starts_with("zh") {
        return "zh-CN";
    }
    "en-US"
}

/// All bundled catalog tags (settings picker source).
pub fn tags() -> impl Iterator<Item = &'static str> {
    CATALOGS.iter().map(|(t, _)| *t)
}

/// Endonym for a catalog tag (mirrors shipped `Language::name`; rendered
/// in its own language regardless of the active bundle, like egui's).
pub fn endonym(tag: &str) -> &'static str {
    match tag {
        "en-US" => "English",
        "es" => "Español",
        "fr" => "Français",
        "de" => "Deutsch",
        "ru" => "Русский",
        "pt-BR" => "Português (Brasil)",
        "tr" => "Türkçe",
        "ja" => "日本語",
        "ko" => "한국어",
        "pl" => "Polski",
        "it" => "Italiano",
        "cs" => "Čeština",
        "zh-TW" => "繁體中文",
        "zh-CN" => "简体中文",
        "vi" => "Tiếng Việt",
        _ => "English",
    }
}

/// Translate `key` (en-US active bundle). Unknown keys return a visible
/// marker rather than empty text, matching the shipped loader's posture.
pub fn translate(key: &str) -> String {
    translate_args(key, &[])
}

pub fn translate_args(key: &str, values: &[(&str, &str)]) -> String {
    let guard = active_bundle();
    let bundle = &guard.1;
    let mut args = FluentArgs::new();
    for &(name, value) in values {
        args.set(name, value);
    }
    let pattern = bundle
        .get_message(key)
        .and_then(|m| m.value())
        .unwrap_or_else(|| panic!("unknown Fluent key: {key}"));
    let mut errors = Vec::new();
    let value = bundle.format_pattern(pattern, Some(&args), &mut errors);
    assert!(errors.is_empty(), "Fluent format errors for {key}: {errors:?}");
    value.into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_switching_rebuilds_bundle() {
        // Default en-US.
        assert_eq!(translate("page-general"), "General");
        set_language("de");
        assert_eq!(translate("page-general"), "Allgemein");
        // Unknown tags fall back to en-US rather than panicking.
        assert_eq!(set_language("xx-YY"), "en-US");
        assert_eq!(translate("page-general"), "General");
    }

    #[test]
    fn endonyms_are_distinct_per_catalog() {
        // Regression: the settings page once labelled every language
        // row "System". Each tag must render its own endonym.
        let mut seen: Vec<&str> = Vec::new();
        for tag in tags() {
            let name = endonym(tag);
            assert_ne!(name, tag, "{tag} has no endonym");
            assert!(!seen.contains(&name), "duplicate endonym {name:?}");
            seen.push(name);
        }
        assert_eq!(seen.len(), CATALOGS.len());
        assert_eq!(endonym("de"), "Deutsch");
        assert_eq!(endonym("zh-CN"), "简体中文");
    }

    #[test]
    fn rune_font_keys_resolve() {
        assert_eq!(translate("rune-font-default-hanken"), "Hanken Grotesk (default)");
        assert_eq!(translate("rune-font-inter-variable"), "Inter Variable");
        assert_eq!(translate("rune-font-custom-label"), "Custom installed font");
        // Fluent isolates interpolated args; strip the markers to compare text.
        let current = translate_args("rune-font-current", &[("family", "Menlo")]);
        let current: String = current.chars().filter(|c| !matches!(c, '\u{2068}' | '\u{2069}')).collect();
        assert_eq!(current, "Current: Menlo");
        // Reused egui picker keys the shell draws with.
        assert_eq!(translate("fonts-show-interface-font"), "Interface font");
        assert_eq!(translate("fonts-show-reset"), "Reset");
    }

    #[test]
    fn rune_nav_keys_resolve() {
        assert_eq!(translate("rune-nav-servers"), "Servers");
        assert_eq!(translate("rune-nav-chat"), "Chat");
        assert_eq!(translate("rune-nav-settings"), "Settings");
        assert_eq!(translate("rune-nav-reveal-spoiler"), "Reveal spoiler");
    }

    #[test]
    fn all_catalogs_carry_the_keys() {
        // Every embedded catalog must parse into its own bundle and carry
        // the shell's keys (the shipped loader's completeness test covers
        // the full catalog upstream; this guards the shell's additions).
        for (tag, source) in CATALOGS {
            let bundle = bundle_for(tag, source);
            for key in [
                "rune-nav-servers",
                "rune-nav-chat",
                "rune-nav-settings",
                "rune-nav-message-placeholder",
                "rune-nav-reveal-spoiler",
                "rune-font-default-hanken",
                "rune-font-inter-variable",
                "rune-font-custom-label",
                "rune-font-current",
            ] {
                assert!(
                    bundle.get_message(key).is_some(),
                    "{tag} missing {key}"
                );
            }
        }
    }
}
