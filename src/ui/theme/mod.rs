use std::process::Command;
use std::sync::OnceLock;

use gpui_kit::component::{ActiveTheme, Theme, ThemeMode};
use gpui_kit::*;
use native_theme_gpui::apply as apply_native_theme;
use native_theme_gpui::native_theme::{Preset, Scheme, Theme as NativeTheme};

static SYSTEM_UI_FONT: OnceLock<(SharedString, f32)> = OnceLock::new();

pub const WINDOW_RADIUS: Pixels = px(16.0);
pub const CARD_RADIUS: Pixels = px(12.0);
pub const BTN_RADIUS: Pixels = px(10.0);
pub const CTA_HEIGHT: Pixels = px(42.0);

pub const ANIM_FAST_MS: u64 = 180;
pub const ANIM_STANDARD_MS: u64 = 240;
pub const ANIM_PULSE_MS: u64 = 1100;

/// Kooha / GNOME Circle Libadwaita 1.4+ 语义设计变量。
#[derive(Clone)]
pub struct AdwTokens {
    pub is_dark: bool,
    pub font_family: SharedString,
    pub font_size: Pixels,
    pub window_bg: Hsla,
    pub surface_subtle: Hsla,
    pub tile_bg: Hsla,
    pub tile_hover: Hsla,
    pub tile_active: Hsla,
    pub segmented_track: Hsla,
    pub segmented_active: Hsla,
    pub text: Hsla,
    pub muted: Hsla,
    pub disabled_text: Hsla,
    pub accent: Hsla,
    pub accent_hover: Hsla,
    pub accent_fg: Hsla,
    pub destructive_bg: Hsla,
    pub destructive_hover: Hsla,
    pub destructive_fg: Hsla,
    pub recording_red: Hsla,
    pub paused_amber: Hsla,
    pub hairline: Hsla,
    pub row_divider: Hsla,
}

impl AdwTokens {
    pub fn light() -> Self {
        let (font_family, font_size) = system_ui_font();
        Self {
            is_dark: false,
            font_family,
            font_size,
            window_bg: rgb(0xfafafa).into(),
            surface_subtle: rgb(0xf2f2f4).into(),
            tile_bg: rgb(0xeaeaea).into(),
            tile_hover: rgb(0xe0e0e2).into(),
            tile_active: rgb(0xcfcfd4).into(),
            segmented_track: rgb(0xe8e8ea).into(),
            segmented_active: rgb(0xffffff).into(),
            text: rgb(0x242424).into(),
            muted: rgb(0x5e5e64).into(),
            disabled_text: rgb(0x8e8e94).into(),
            accent: rgb(0x3584e4).into(),
            accent_hover: rgb(0x2b76d2).into(),
            accent_fg: rgb(0xffffff).into(),
            destructive_bg: rgba(0xe01b2422).into(),
            destructive_hover: rgba(0xe01b2433).into(),
            destructive_fg: rgb(0xa51d2d).into(),
            recording_red: rgb(0xe01b24).into(),
            paused_amber: rgb(0xe5a50a).into(),
            hairline: rgba(0x00000014).into(),
            row_divider: rgba(0x0000000f).into(),
        }
    }

    pub fn dark() -> Self {
        let (font_family, font_size) = system_ui_font();
        Self {
            is_dark: true,
            font_family,
            font_size,
            window_bg: rgb(0x242424).into(),
            surface_subtle: rgb(0x2e2e30).into(),
            tile_bg: rgb(0x333336).into(),
            tile_hover: rgb(0x3d3d40).into(),
            tile_active: rgb(0x4b4b50).into(),
            segmented_track: rgb(0x303033).into(),
            segmented_active: rgb(0x434348).into(),
            text: rgb(0xffffff).into(),
            muted: rgb(0xb4b4ba).into(),
            disabled_text: rgb(0x77777e).into(),
            accent: rgb(0x3584e4).into(),
            accent_hover: rgb(0x4a94ec).into(),
            accent_fg: rgb(0xffffff).into(),
            destructive_bg: rgba(0xe01b2438).into(),
            destructive_hover: rgba(0xe01b244d).into(),
            destructive_fg: rgb(0xff8c7a).into(),
            recording_red: rgb(0xf66151).into(),
            paused_amber: rgb(0xf6d32d).into(),
            hairline: rgba(0xffffff16).into(),
            row_divider: rgba(0xffffff12).into(),
        }
    }
}

/// 通过 `native-theme-gpui` 探测系统深浅模式并安装 Adwaita 亮/暗双主题，
/// 同时保留用户 GNOME 系统界面字体（如 `Sarasa UI SC` / `Adwaita Sans`）。
pub fn install_adwaita_theme(cx: &mut App) {
    let sys = NativeTheme::from_system_or_default();
    let os = sys.context().clone();
    let prefer_dark = detect_gnome_prefers_dark().unwrap_or(matches!(os.scheme, Scheme::Dark));
    let adwaita = NativeTheme::preset(Preset::Adwaita);

    if prefer_dark {
        let _ = apply_native_theme(&adwaita.resolve(&os.clone().with_scheme(Scheme::Light)), cx);
        let _ = apply_native_theme(&adwaita.resolve(&os.with_scheme(Scheme::Dark)), cx);
    } else {
        let _ = apply_native_theme(&adwaita.resolve(&os.clone().with_scheme(Scheme::Dark)), cx);
        let _ = apply_native_theme(&adwaita.resolve(&os.with_scheme(Scheme::Light)), cx);
    }

    let (font_family, font_size) = system_ui_font();
    let global = Theme::global_mut(cx);
    global.font_family = font_family;
    global.font_size = font_size;
}

fn detect_gnome_prefers_dark() -> Option<bool> {
    let output = Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "color-scheme"])
        .output()
        .ok()?;
    if output.status.success() {
        let raw = String::from_utf8(output.stdout).ok()?;
        let val = raw.trim().trim_matches('\'').trim_matches('"');
        if val.eq_ignore_ascii_case("prefer-dark") {
            return Some(true);
        }
        if val.eq_ignore_ascii_case("prefer-light") {
            return Some(false);
        }
    }
    None
}

pub fn system_ui_font() -> (SharedString, Pixels) {
    let (family, size_px) = SYSTEM_UI_FONT.get_or_init(|| {
        let (family, pt) =
            detect_gnome_font().unwrap_or_else(|| ("Adwaita Sans".to_string(), 11.0));
        let scale = detect_gnome_text_scale().unwrap_or(1.0);
        // 标准 Linux 96 DPI: px = pt * 96 / 72 * text_scaling_factor
        let size_px = (pt * (96.0 / 72.0) * scale).clamp(11.0, 28.0);
        (SharedString::from(family), size_px)
    });
    (family.clone(), px(*size_px))
}

fn detect_gnome_font() -> Option<(String, f32)> {
    let output = Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "font-name"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let raw = String::from_utf8(output.stdout).ok()?;
    parse_gnome_font(&raw)
}

fn detect_gnome_text_scale() -> Option<f32> {
    let output = Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "text-scaling-factor"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let raw = String::from_utf8(output.stdout).ok()?;
    raw.trim()
        .parse::<f32>()
        .ok()
        .filter(|v| *v > 0.5 && *v < 3.0)
}

fn parse_gnome_font(raw: &str) -> Option<(String, f32)> {
    let trimmed = raw.trim().trim_matches('\'').trim_matches('"').trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut parts: Vec<&str> = trimmed.split_whitespace().collect();
    let pt = if let Some(last) = parts.last().and_then(|tok| tok.parse::<f32>().ok()) {
        parts.pop();
        last
    } else {
        11.0
    };
    while parts.last().is_some_and(|tok| {
        matches!(
            tok.to_ascii_lowercase().as_str(),
            "regular" | "medium" | "bold" | "light" | "semibold" | "italic" | "oblique"
        )
    }) {
        parts.pop();
    }
    let family = parts.join(" ");
    if family.is_empty() {
        None
    } else {
        Some((family, pt))
    }
}

pub fn tokens(cx: &App) -> AdwTokens {
    if cx.theme().mode.is_dark() {
        AdwTokens::dark()
    } else {
        AdwTokens::light()
    }
}

pub fn toggle_theme(window: &mut Window, cx: &mut App) {
    let next = if cx.theme().mode.is_dark() {
        ThemeMode::Light
    } else {
        ThemeMode::Dark
    };
    Theme::change(next, Some(window), cx);
    let (font_family, font_size) = system_ui_font();
    let global = Theme::global_mut(cx);
    global.font_family = font_family;
    global.font_size = font_size;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn parses_gnome_gsettings_font_name_and_size() {
        assert_eq!(
            parse_gnome_font("'Sarasa UI SC 11'\n"),
            Some(("Sarasa UI SC".to_string(), 11.0))
        );
        assert_eq!(
            parse_gnome_font("'Adwaita Sans Regular 10.5'"),
            Some(("Adwaita Sans".to_string(), 10.5))
        );
        assert_eq!(parse_gnome_font("''"), None);
    }
}
