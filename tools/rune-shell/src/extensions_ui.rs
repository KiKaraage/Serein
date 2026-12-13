//! Extensions UI glue stub (RFC section 9, owner Q11: port the glue,
//! Wasm core stays as-is; no Psychoscript).
//!
//! `crates/extensions` is egui-free (manifests, capabilities, wasmi
//! runtime, themes, validation — 6,172 LOC) and links unchanged. This
//! module is the Rune-side presentation of that catalog: extension rows
//! (name/version/author/kind/capabilities/actions) for the settings
//! surface, and theme palette → Rune colour mapping for the design-token
//! seam. Enable/disable execution stays with the desktop shell's
//! extension host; the shell only renders the catalog (read-only here).

use rune::{Color, El, col, el, text};

/// One extension row bound: (manifest id, display lines).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtensionRow {
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub kind: String,
    pub capabilities: Vec<String>,
    pub actions: Vec<String>,
}

/// Map a shipped package manifest to a display row (bounded strings:
/// capability/action lists are capped at the catalog's own sizes, and
/// long fields are truncated for the row surface).
pub fn row_for(package: &extensions::Package) -> ExtensionRow {
    let cap_label = |c: &extensions::Capability| format!("{c:?}");
    ExtensionRow {
        id: truncate(&package.manifest.id, 64),
        name: truncate(&package.manifest.name, 64),
        version: truncate(&package.manifest.version, 32),
        author: truncate(&package.manifest.author, 64),
        kind: format!("{:?}", package.manifest.kind),
        capabilities: package
            .manifest
            .capabilities
            .iter()
            .take(16)
            .map(cap_label)
            .collect(),
        actions: package
            .manifest
            .actions
            .iter()
            .take(16)
            .map(|a| truncate(&a.label, 48))
            .collect(),
    }
}

fn truncate(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        return s.to_owned();
    }
    let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// Render the extensions catalog section (settings surface). Bounded:
/// at most 64 rows, each row's lists already capped by `row_for`.
pub fn catalog_section(catalog: &[extensions::Package]) -> El {
    let mut page = col().key("extensions-section").w_full();
    for (i, package) in catalog.iter().take(64).enumerate() {
        let row = row_for(package);
        let mut card = col()
            .key(format!("ext-{i}-{}", row.id))
            .w_full()
            .child(
                text(format!("{} {} ({})", row.name, row.version, row.author))
                    .key("ext-title"),
            )
            .child(text(row.kind.clone()).key("ext-kind"));
        if !row.capabilities.is_empty() {
            card = card.child(text(row.capabilities.join(", ")).key("ext-caps"));
        }
        for action in &row.actions {
            card = card.child(text(action.clone()).key("ext-action"));
        }
        page = page.child(card);
    }
    if catalog.is_empty() {
        page = page.child(text("no extensions").key("ext-empty"));
    }
    page.child(el().key("ext-spacer").w_full().h(0.0))
}

/// Map a theme palette colour ("#rrggbb") to a Rune `Color`, mirroring the
/// shipped theme application semantics (unknown/invalid → `None`, caller
/// keeps the design-token default). Palette keys are the shipped
/// `ThemePalette::colors` map.
pub fn palette_color(palette: &extensions::ThemePalette, key: &str) -> Option<Color> {
    let raw = palette.colors.get(key)?;
    rune::hex(raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> extensions::Package {
        extensions::Package {
            background_image: vec![],
            cover_image: vec![],
            manifest: extensions::Manifest {
                api_version: 1,
                id: "com.example.demo".into(),
                name: "Demo Extension".into(),
                version: "1.2.3".into(),
                author: "Example".into(),
                license: "MIT".into(),
                source: "synthetic".into(),
                kind: extensions::ExtensionKind::Theme,
                capabilities: vec![],
                actions: vec![extensions::Action {
                    id: "demo.act".into(),
                    label: "Toggle demo".into(),
                    surface: extensions::Surface::Composer,
                    icon: None,
                    placement: None,
                    menu: None,
                    toggle: false,
                    icon_on: None,
                    needs_draft: false,
                }],
            },
            theme: Some(extensions::Theme {
                light: extensions::ThemePalette::default(),
                dark: extensions::ThemePalette {
                    background: None,
                    colors: [("accent".into(), "#1a72e8".into())]
                        .into_iter()
                        .collect(),
                    backdrop: None,
                },
                style: extensions::ThemeStyle::default(),
            }),
            wasm: vec![],
        }
    }

    #[test]
    fn row_maps_manifest_and_caps_lists() {
        let row = row_for(&fixture());
        assert_eq!(row.id, "com.example.demo");
        assert_eq!(row.name, "Demo Extension");
        assert_eq!(row.actions, vec!["Toggle demo".to_owned()]);
        let long = "x".repeat(200);
        assert!(truncate(&long, 64).chars().count() <= 64);
    }

    #[test]
    fn palette_color_parses_hex() {
        let pkg = fixture();
        let theme = pkg.theme.expect("theme");
        assert!(palette_color(&theme.dark, "accent").is_some());
        assert!(palette_color(&theme.dark, "missing").is_none());
        let mut bad = extensions::ThemePalette::default();
        bad.colors.insert("accent".into(), "not-a-color".into());
        assert!(palette_color(&bad, "accent").is_none());
    }
}
