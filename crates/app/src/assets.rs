//! Embedded assets: fonts, logos, severity shapes. Icons fall through to the toolkit bundle.

use std::borrow::Cow;

use gpui_kit::{AssetSource, Result, SharedString, assets::Assets};

/// Bundled monospace family used by the table and issues panel.
pub const MONO_FAMILY: &str = "JetBrains Mono";
/// Bundled sans family used by the shell.
pub const SANS_FAMILY: &str = "Inter";

/// Embedded font files, in the order they are registered.
const FONTS: [&[u8]; 6] = [
    include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf"),
    include_bytes!("../assets/fonts/JetBrainsMono-Medium.ttf"),
    include_bytes!("../assets/fonts/JetBrainsMono-Bold.ttf"),
    include_bytes!("../assets/fonts/Inter-Regular.ttf"),
    include_bytes!("../assets/fonts/Inter-Medium.ttf"),
    include_bytes!("../assets/fonts/Inter-Bold.ttf"),
];

/// App-owned assets; anything else falls through to the toolkit bundle.
const FILES: [(&str, &[u8]); 8] = [
    ("logo.svg", include_bytes!("../assets/logo.svg")),
    ("logo-small.svg", include_bytes!("../assets/logo-small.svg")),
    (
        "severity/critical.svg",
        include_bytes!("../assets/severity/critical.svg"),
    ),
    (
        "severity/error.svg",
        include_bytes!("../assets/severity/error.svg"),
    ),
    (
        "severity/warning.svg",
        include_bytes!("../assets/severity/warning.svg"),
    ),
    (
        "severity/information.svg",
        include_bytes!("../assets/severity/information.svg"),
    ),
    (
        "severity/verbose.svg",
        include_bytes!("../assets/severity/verbose.svg"),
    ),
    (
        "severity/unknown.svg",
        include_bytes!("../assets/severity/unknown.svg"),
    ),
];

/// Font bytes for `TextSystem::add_fonts`.
pub fn fonts() -> Vec<Cow<'static, [u8]>> {
    FONTS.iter().map(|bytes| Cow::Borrowed(*bytes)).collect()
}

/// The app's own files first, then the toolkit's icon bundle.
pub struct AppAssets;

impl AssetSource for AppAssets {
    /// Returns an app asset or falls back to the toolkit bundle.
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match FILES.iter().find(|(name, _)| *name == path) {
            Some((_, bytes)) => Ok(Some(Cow::Borrowed(*bytes))),
            None => Assets.load(path),
        }
    }

    /// Lists toolkit assets; app files are not enumerable.
    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Assets.list(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_embedded_file_loads_and_is_not_empty() {
        for (name, _) in FILES {
            let bytes = AppAssets.load(name).expect("load").expect("present");
            assert!(!bytes.is_empty(), "{name}");
        }
    }
}
