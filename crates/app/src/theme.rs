//! The two Nenrin palettes (UI plan section 6.2), written as toolkit theme JSON.
//! Dark is the default; light is the second theme.

use gpui_kit::{
    App, Hsla,
    component::theme::{Theme, ThemeMode, ThemeRegistry},
    rgb,
};

use crate::assets::{MONO_FAMILY, SANS_FAMILY};

/// One complete colour palette; the JSON writer maps it to toolkit theme keys.
pub struct Palette {
    pub name: &'static str,
    pub mode: &'static str,
    pub base: u32,
    pub chrome: u32,
    pub raised: u32,
    pub stripe: u32,
    pub hover: u32,
    pub selected: u32,
    pub line: u32,
    pub control_line: u32,
    /// Underline of a filled filter field; non-text, so 3:1 on every surface.
    pub field_underline: u32,
    /// Border of a field holding invalid input.
    pub error_border: u32,
    pub text: u32,
    pub text2: u32,
    pub muted: u32,
    /// Focus ring and accent text; amber on dark, dark brown on light.
    pub ring: u32,
    /// Bar on the left edge of the selected row; non-text state marker, 3:1 on every surface.
    #[allow(dead_code, reason = "read by table.rs once the app agent wires it")]
    pub selection_bar: u32,
    pub critical: u32,
    pub error: u32,
    pub warning: u32,
    pub information: u32,
    pub verbose: u32,
    /// Histogram strip bar; non-text, 3:1 on every surface and on the brush fill.
    #[allow(dead_code, reason = "read by the strip once the app agent wires it")]
    pub strip_bar: u32,
    /// Fill behind the brushed range of the strip.
    #[allow(dead_code, reason = "read by the strip once the app agent wires it")]
    pub brush_fill: u32,
    /// 2 px edges of the brushed range; non-text, 3:1 on every surface and on the brush fill.
    #[allow(dead_code, reason = "read by the strip once the app agent wires it")]
    pub brush_edge: u32,
    /// "N events without a usable time" line next to the strip.
    #[allow(dead_code, reason = "read by the strip once the app agent wires it")]
    pub unknown_time_text: u32,
    /// Count bar of a group row, drawn beside the label, never behind text.
    #[allow(
        dead_code,
        reason = "read by the groups panel once the app agent wires it"
    )]
    pub group_bar: u32,
    /// Background of a hovered group row on the raised panel.
    #[allow(
        dead_code,
        reason = "read by the groups panel once the app agent wires it"
    )]
    pub group_row_hover: u32,
}

/// Amber fill of the primary button and the selection bar, same in both themes.
pub const AMBER: u32 = 0xe8b04b;
/// Text on an amber fill.
pub const ON_AMBER: u32 = 0x1c1814;
/// Opacity of the table while a filter runs (UI plan section 4.2).
pub const DIMMED_TABLE_OPACITY: f32 = 0.6;

pub const DARK: Palette = Palette {
    name: "Nenrin Dark",
    mode: "dark",
    base: 0x1c1814,
    chrome: 0x24201a,
    raised: 0x2b251e,
    stripe: 0x211c17,
    hover: 0x2a231c,
    selected: 0x43331d,
    line: 0x3b3228,
    control_line: 0x908068,
    field_underline: AMBER,
    error_border: 0xff7b6b,
    text: 0xf3e7d1,
    text2: 0xcdb089,
    muted: 0xb09f86,
    ring: AMBER,
    selection_bar: AMBER,
    critical: 0xff7b6b,
    error: 0xf09a55,
    warning: 0xd9c25a,
    information: 0x7fb3d5,
    verbose: 0xb09f86,
    strip_bar: 0x9c8664,
    brush_fill: 0x43331d,
    brush_edge: AMBER,
    unknown_time_text: 0xb09f86,
    group_bar: 0x9c8664,
    group_row_hover: 0x3a2f22,
};

pub const LIGHT: Palette = Palette {
    name: "Nenrin Light",
    mode: "light",
    base: 0xfbf6ec,
    chrome: 0xefe6d4,
    raised: 0xfffdf8,
    stripe: 0xf5eee0,
    hover: 0xece2cd,
    selected: 0xf7e8c4,
    line: 0xd8c9ac,
    control_line: 0x8c775a,
    field_underline: 0x7d4f12,
    error_border: 0xb3261e,
    text: 0x2a2118,
    text2: 0x5a4630,
    muted: 0x6f5b40,
    ring: 0x7d4f12,
    selection_bar: 0x7d4f12,
    critical: 0xb3261e,
    error: 0x964200,
    warning: 0x6e5600,
    information: 0x1f5f8b,
    verbose: 0x6f5b40,
    strip_bar: 0x7d6a4c,
    brush_fill: 0xf1dca6,
    brush_edge: 0x7d4f12,
    unknown_time_text: 0x6f5b40,
    group_bar: 0x7d6a4c,
    group_row_hover: 0xe8dcc3,
};

impl Palette {
    /// The dark or light palette.
    pub fn for_mode(dark: bool) -> &'static Palette {
        if dark { &DARK } else { &LIGHT }
    }

    /// Serialises this palette as one toolkit theme object.
    fn json(&self) -> String {
        let h = |c: u32| format!("#{c:06x}");
        format!(
            r##"{{
  "name": "{name}",
  "mode": "{mode}",
  "font.family": "{sans}",
  "font.size": 13,
  "mono_font.family": "{mono}",
  "mono_font.size": 13,
  "radius": 4,
  "colors": {{
    "background": "{base}",
    "foreground": "{text}",
    "border": "{line}",
    "input.border": "{control}",
    "muted.background": "{stripe}",
    "muted.foreground": "{muted}",
    "popover.background": "{raised}",
    "popover.foreground": "{text}",
    "primary.background": "{amber}",
    "primary.hover.background": "{amber}",
    "primary.active.background": "{amber}",
    "primary.foreground": "{on_amber}",
    "ring": "{ring}",
    "table.background": "{base}",
    "table.even.background": "{stripe}",
    "table.hover.background": "{hover}",
    "table.active.background": "{selected}",
    "table.active.border": "{selected}",
    "table.head.background": "{chrome}",
    "table.head.foreground": "{text2}",
    "table.row.border": "{line}",
    "title_bar.background": "{chrome}",
    "title_bar.border": "{line}",
    "status_bar.background": "{chrome}",
    "status_bar.border": "{line}",
    "window.border": "{line}"
  }}
}}"##,
            name = self.name,
            mode = self.mode,
            sans = SANS_FAMILY,
            mono = MONO_FAMILY,
            base = h(self.base),
            text = h(self.text),
            line = h(self.line),
            control = h(self.control_line),
            stripe = h(self.stripe),
            muted = h(self.muted),
            raised = h(self.raised),
            amber = h(AMBER),
            on_amber = h(ON_AMBER),
            ring = h(self.ring),
            hover = h(self.hover),
            selected = h(self.selected),
            chrome = h(self.chrome),
            text2 = h(self.text2),
        )
    }
}

/// Both themes as one toolkit theme set.
pub fn theme_set_json() -> String {
    format!(
        r#"{{"name":"Nenrin","themes":[{},{}]}}"#,
        DARK.json(),
        LIGHT.json()
    )
}

/// Converts a `0xRRGGBB` value to the toolkit's `Hsla`.
pub fn color(hex: u32) -> Hsla {
    rgb(hex).into()
}

/// Registers both palettes, makes them the toolkit's dark and light themes, and selects dark.
pub fn install(cx: &mut App) {
    if let Err(error) = ThemeRegistry::global_mut(cx).load_themes_from_str(&theme_set_json()) {
        eprintln!("nenrin: theme data rejected, keeping the toolkit default: {error}");
        return;
    }
    let registry = ThemeRegistry::global(cx);
    let (Some(dark), Some(light)) = (
        registry.themes().get(DARK.name).cloned(),
        registry.themes().get(LIGHT.name).cloned(),
    ) else {
        eprintln!("nenrin: themes missing after load");
        return;
    };
    Theme::update(cx, |theme| {
        theme.dark_theme = dark;
        theme.light_theme = light;
    });
    Theme::change(ThemeMode::Dark, None, cx);
}

/// Switches between the dark and light palettes.
pub fn toggle(cx: &mut App) {
    let next = if Theme::global(cx).is_dark() {
        ThemeMode::Light
    } else {
        ThemeMode::Dark
    };
    Theme::change(next, None, cx);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn linear(channel: u32) -> f64 {
        let c = f64::from(channel) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    }

    fn luminance(hex: u32) -> f64 {
        0.2126 * linear(hex >> 16 & 0xff)
            + 0.7152 * linear(hex >> 8 & 0xff)
            + 0.0722 * linear(hex & 0xff)
    }

    /// WCAG 2.x contrast ratio, the method of UI plan section 6.3.
    fn contrast(a: u32, b: u32) -> f64 {
        let (x, y) = (luminance(a), luminance(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    fn surfaces(p: &Palette) -> [u32; 5] {
        [p.base, p.chrome, p.raised, p.stripe, p.hover]
    }

    #[test]
    fn text_and_severity_pass_4_5_on_every_surface_and_the_selected_row() {
        for p in [&DARK, &LIGHT] {
            let mut backgrounds = surfaces(p).to_vec();
            backgrounds.push(p.selected);
            for fg in [
                p.text,
                p.text2,
                p.muted,
                p.critical,
                p.error,
                p.warning,
                p.information,
                p.verbose,
            ] {
                for bg in &backgrounds {
                    let ratio = contrast(fg, *bg);
                    assert!(ratio >= 4.5, "{} {fg:06x} on {bg:06x}: {ratio:.2}", p.name);
                }
            }
        }
    }

    #[test]
    fn ring_passes_3_on_base_and_chrome() {
        for p in [&DARK, &LIGHT] {
            for bg in [p.base, p.chrome] {
                assert!(contrast(p.ring, bg) >= 3.0, "{}", p.name);
            }
        }
    }

    #[test]
    fn ring_and_selection_bar_pass_3_on_every_surface_and_the_selected_row() {
        for p in [&DARK, &LIGHT] {
            let mut backgrounds = surfaces(p).to_vec();
            backgrounds.push(p.selected);
            for bg in backgrounds {
                for (token, fg) in [("ring", p.ring), ("selection bar", p.selection_bar)] {
                    let ratio = contrast(fg, bg);
                    assert!(ratio >= 3.0, "{} {token} on {bg:06x}: {ratio:.2}", p.name);
                }
            }
        }
    }

    #[test]
    fn control_lines_pass_3_on_base_and_chrome() {
        for p in [&DARK, &LIGHT] {
            for bg in [p.base, p.chrome] {
                assert!(contrast(p.control_line, bg) >= 3.0, "{}", p.name);
            }
        }
    }

    #[test]
    fn control_lines_pass_3_on_raised_hover_and_selected() {
        for p in [&DARK, &LIGHT] {
            for bg in [p.raised, p.hover, p.selected] {
                let ratio = contrast(p.control_line, bg);
                assert!(ratio >= 3.0, "{} {bg:06x}: {ratio:.2}", p.name);
            }
        }
    }

    #[test]
    fn field_underline_and_error_border_pass_3_on_every_surface() {
        for p in [&DARK, &LIGHT] {
            let mut backgrounds = surfaces(p).to_vec();
            backgrounds.push(p.selected);
            for bg in backgrounds {
                for (token, fg) in [("underline", p.field_underline), ("error", p.error_border)] {
                    let ratio = contrast(fg, bg);
                    assert!(ratio >= 3.0, "{} {token} on {bg:06x}: {ratio:.2}", p.name);
                }
            }
        }
    }

    #[test]
    fn strip_bar_and_brush_edge_pass_3_on_every_surface_and_the_brush_fill() {
        for p in [&DARK, &LIGHT] {
            let mut backgrounds = surfaces(p).to_vec();
            backgrounds.push(p.brush_fill);
            for bg in backgrounds {
                for (token, fg) in [("strip bar", p.strip_bar), ("brush edge", p.brush_edge)] {
                    let ratio = contrast(fg, bg);
                    assert!(ratio >= 3.0, "{} {token} on {bg:06x}: {ratio:.2}", p.name);
                }
            }
        }
    }

    #[test]
    fn brush_fill_differs_from_the_strip_surface() {
        // Fill is a secondary cue: the 2 px edges carry the 3:1 requirement; the fill only
        // has to be a visibly different tone (any change, not a contrast figure).
        for p in [&DARK, &LIGHT] {
            assert_ne!(p.brush_fill, p.chrome, "{}", p.name);
            assert_ne!(p.brush_fill, p.base, "{}", p.name);
        }
    }

    #[test]
    fn unknown_time_text_passes_4_5_on_every_surface_and_the_brush_fill() {
        for p in [&DARK, &LIGHT] {
            let mut backgrounds = surfaces(p).to_vec();
            backgrounds.push(p.brush_fill);
            for bg in backgrounds {
                let ratio = contrast(p.unknown_time_text, bg);
                assert!(ratio >= 4.5, "{} on {bg:06x}: {ratio:.2}", p.name);
            }
        }
    }

    #[test]
    fn group_bar_passes_3_on_the_panel_and_its_hovered_row() {
        for p in [&DARK, &LIGHT] {
            for bg in [p.raised, p.group_row_hover] {
                let ratio = contrast(p.group_bar, bg);
                assert!(ratio >= 3.0, "{} on {bg:06x}: {ratio:.2}", p.name);
            }
        }
    }

    #[test]
    fn panel_text_passes_4_5_on_the_hovered_group_row() {
        for p in [&DARK, &LIGHT] {
            for fg in [p.text, p.text2, p.muted] {
                let ratio = contrast(fg, p.group_row_hover);
                assert!(ratio >= 4.5, "{} {fg:06x}: {ratio:.2}", p.name);
            }
        }
    }

    #[test]
    fn on_amber_text_passes_4_5() {
        assert!(contrast(ON_AMBER, AMBER) >= 4.5);
    }

    #[test]
    fn theme_json_names_both_themes_and_the_bundled_fonts() {
        let json = theme_set_json();
        for needle in [
            // Plan 6.2 theme names and the bundled font families.
            "\"name\": \"Nenrin Dark\"",
            "\"name\": \"Nenrin Light\"",
            "\"font.family\": \"Inter\"",
            "\"mono_font.family\": \"JetBrains Mono\"",
            "#1c1814",
            "#fbf6ec",
        ] {
            assert!(json.contains(needle), "{needle}");
        }
    }
}
