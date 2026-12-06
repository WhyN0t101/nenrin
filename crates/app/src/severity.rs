//! EVTX severity words, shapes and colours (UI plan section 6.4).
//! The word is always shown beside the shape; neither shape nor colour stands alone.

use gpui_kit::{
    App, Hsla, IntoElement, ParentElement as _, Styled as _, component::theme::Theme, div, px, svg,
};
use nenrin_core::model::Severity;

use crate::theme::{Palette, color};

/// The EVTX word for a level. `Unknown` covers a missing or unrecognised level.
pub fn label(severity: Severity) -> &'static str {
    match severity {
        Severity::Critical => "Critical",
        Severity::High => "Error",
        Severity::Medium => "Warning",
        Severity::Info => "Information",
        Severity::Low => "Verbose",
        Severity::Unknown => "Unknown",
    }
}

/// Severity of a raw EVTX level. Level 0 (LogAlways) reads as Information, as Windows Event
/// Viewer shows it (owner decision 2026-12-04). Every path from a raw level to a word or shape
/// goes through here, so the table, Groups tab, pick list and chips cannot disagree.
pub fn of_level(level: Option<u8>) -> Severity {
    match level {
        Some(0) => Severity::Info,
        other => Severity::from_evtx_level(other),
    }
}

/// Bundled SVG for the severity shape.
pub fn icon_path(severity: Severity) -> &'static str {
    match severity {
        Severity::Critical => "severity/critical.svg",
        Severity::High => "severity/error.svg",
        Severity::Medium => "severity/warning.svg",
        Severity::Info => "severity/information.svg",
        Severity::Low => "severity/verbose.svg",
        Severity::Unknown => "severity/unknown.svg",
    }
}

/// Palette colour for a severity; `Unknown` uses the muted colour.
fn hex(palette: &Palette, severity: Severity, muted: u32) -> u32 {
    match severity {
        Severity::Critical => palette.critical,
        Severity::High => palette.error,
        Severity::Medium => palette.warning,
        Severity::Info => palette.information,
        Severity::Low => palette.verbose,
        Severity::Unknown => muted,
    }
}

/// The severity colour in the active mode.
pub fn tint(severity: Severity, dark: bool) -> Hsla {
    let palette = Palette::for_mode(dark);
    color(hex(palette, severity, palette.muted))
}

/// Side of the severity shape in pixels.
pub const MARKER_SHAPE_PX: f32 = 10.0;
/// Gap between the shape and the word in pixels.
pub const MARKER_GAP_PX: f32 = 6.0;

/// Shape (10 px, vertically centred) followed by the word.
pub fn marker(severity: Severity, cx: &App) -> impl IntoElement {
    let tint = tint(severity, Theme::global(cx).is_dark());
    div()
        .flex()
        .items_center()
        .gap(px(MARKER_GAP_PX))
        .child(
            svg()
                .path(icon_path(severity))
                .size(px(MARKER_SHAPE_PX))
                .flex_shrink_0()
                .text_color(tint),
        )
        .child(label(severity))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Severity; 6] = [
        Severity::Critical,
        Severity::High,
        Severity::Medium,
        Severity::Info,
        Severity::Low,
        Severity::Unknown,
    ];

    #[test]
    fn evtx_levels_map_to_the_plan_words() {
        let words: Vec<_> = [Some(1), Some(2), Some(3), Some(4), Some(5), None, Some(9)]
            .into_iter()
            .map(|level| label(Severity::from_evtx_level(level)))
            .collect();
        assert_eq!(
            words,
            [
                "Critical",
                "Error",
                "Warning",
                "Information",
                "Verbose",
                "Unknown",
                "Unknown"
            ]
        );
    }

    #[test]
    fn every_severity_has_its_own_shape_and_word() {
        let mut paths: Vec<_> = ALL.iter().map(|s| icon_path(*s)).collect();
        paths.sort();
        paths.dedup();
        assert_eq!(paths.len(), ALL.len());
        let mut words: Vec<_> = ALL.iter().map(|s| label(*s)).collect();
        words.sort();
        words.dedup();
        assert_eq!(words.len(), ALL.len());
    }

    #[test]
    fn shapes_are_bundled() {
        use gpui_kit::AssetSource as _;
        for severity in ALL {
            let loaded = crate::assets::AppAssets
                .load(icon_path(severity))
                .expect("load");
            assert!(loaded.is_some(), "{}", icon_path(severity));
        }
    }
}
