use std::borrow::Cow;

use gpui_kit::{AssetSource, Result, SharedString};

/// 内置 GNOME Adwaita / Kooha Symbolic 风格矢量 SVG 图标，未命中时回退 `gpui-kit` 默认资产。
pub struct NcAssets;

impl AssetSource for NcAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some(svg) = lookup_icon(path) {
            return Ok(Some(Cow::Borrowed(svg.as_bytes())));
        }
        gpui_kit::assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        gpui_kit::assets::Assets.list(path)
    }
}

pub mod icon {
    pub const DISPLAY: &str = "ncaptura/display.svg";
    pub const WINDOW: &str = "ncaptura/window.svg";
    pub const SELECTION: &str = "ncaptura/selection.svg";
    pub const POINTER: &str = "ncaptura/pointer.svg";
    pub const AUDIO: &str = "ncaptura/audio.svg";
    pub const TIMER: &str = "ncaptura/timer.svg";
    pub const SUN: &str = "ncaptura/sun.svg";
    pub const MOON: &str = "ncaptura/moon.svg";
    pub const CLOSE: &str = "ncaptura/close.svg";
    pub const BACK: &str = "ncaptura/back.svg";
    pub const PAUSE: &str = "ncaptura/pause.svg";
    pub const PLAY: &str = "ncaptura/play.svg";
}

fn lookup_icon(path: &str) -> Option<&'static str> {
    match path {
        // GNOME video-display-symbolic：圆角屏幕 + 底座支架
        icon::DISPLAY => Some(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16">
  <path fill="currentColor" d="M3 2C1.892 2 1 2.892 1 4v6c0 1.108.892 2 2 2h10c1.108 0 2-.892 2-2V4c0-1.108-.892-2-2-2H3zm0 2h10v6H3V4zm3 9c-.554 0-1 .446-1 1v1h6v-1c0-.554-.446-1-1-1H6z"/>
</svg>"##,
        ),
        // GNOME window-new / app window symbolic：厚实顶栏 + 圆角窗口框
        icon::WINDOW => Some(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16">
  <path fill="currentColor" d="M3 2C1.892 2 1 2.892 1 4v8c0 1.108.892 2 2 2h10c1.108 0 2-.892 2-2V4c0-1.108-.892-2-2-2H3zm0 4h10v6H3V6zm8.5-2.5a.75.75 0 1 1 0 1.5.75.75 0 0 1 0-1.5z"/>
</svg>"##,
        ),
        // Kooha selection-mode-symbolic：虚线框 + 右上实心叠加窗口块
        icon::SELECTION => Some(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16">
  <path fill="currentColor" d="M7 2C5.892 2 5 2.892 5 4v1h2V4h6v5h-1v2h1c1.108 0 2-.892 2-2V4c0-1.108-.892-2-2-2H7z"/>
  <rect x="2" y="6" width="8" height="8" rx="1.5" fill="none" stroke="currentColor" stroke-width="1.8" stroke-dasharray="2.4 1.6"/>
</svg>"##,
        ),
        // Kooha mouse / pointer symbolic：经典圆润鼠标符号
        icon::POINTER => Some(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16">
  <path fill="currentColor" d="M8 1C5.23 1 3 3.23 3 6v4c0 2.77 2.23 5 5 5s5-2.23 5-5V6c0-2.77-2.23-5-5-5zm0 2c1.662 0 3 1.338 3 3v4c0 1.662-1.338 3-3 3s-3-1.338-3-3V6c0-1.662 1.338-3 3-3zm-.8 1.2v2.6a.8.8 0 1 0 1.6 0V4.2a.8.8 0 1 0-1.6 0z"/>
</svg>"##,
        ),
        // Kooha audio-volume-high-symbolic：圆润喇叭 + 声波
        icon::AUDIO => Some(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16">
  <path fill="currentColor" d="M7.5 2.5L4.2 5.5H2a1 1 0 0 0-1 1v3a1 1 0 0 0 1 1h2.2l3.3 3c.62.55 1.5.12 1.5-.7V3.2c0-.82-.88-1.25-1.5-.7z"/>
  <path fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" d="M11 5.5a3.5 3.5 0 0 1 0 5M13 3.5a6.2 6.2 0 0 1 0 9"/>
</svg>"##,
        ),
        // GNOME alarm / timer symbolic：纯单色秒表
        icon::TIMER => Some(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16">
  <path fill="currentColor" d="M6 1a.75.75 0 0 0 0 1.5h4A.75.75 0 0 0 10 1H6z"/>
  <circle cx="8" cy="9" r="5.5" fill="none" stroke="currentColor" stroke-width="1.8"/>
  <path fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" d="M8 6.2V9l2 1.4"/>
</svg>"##,
        ),
        // GNOME weather-clear-symbolic
        icon::SUN => Some(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16">
  <circle cx="8" cy="8" r="3.2" fill="currentColor"/>
  <path fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" d="M8 1.5v1.6M8 12.9v1.6M1.5 8h1.6M12.9 8h1.6M3.4 3.4l1.1 1.1M11.5 11.5l1.1 1.1M12.6 3.4l-1.1 1.1M4.5 11.5l-1.1 1.1"/>
</svg>"##,
        ),
        // GNOME weather-clear-night-symbolic
        icon::MOON => Some(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16">
  <path fill="currentColor" d="M9.6 2.1a5.9 5.9 0 1 0 4.3 9.7 4.9 4.9 0 0 1-4.3-9.7z"/>
</svg>"##,
        ),
        // GNOME window-close-symbolic
        icon::CLOSE => Some(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16">
  <path fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" d="M4.5 4.5l7 7M11.5 4.5l-7 7"/>
</svg>"##,
        ),
        // GNOME go-previous-symbolic
        icon::BACK => Some(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16">
  <path fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" d="M10 3.5L5.5 8 10 12.5"/>
</svg>"##,
        ),
        // GNOME media-playback-pause-symbolic
        icon::PAUSE => Some(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16">
  <rect x="4" y="3" width="3" height="10" rx="1" fill="currentColor"/>
  <rect x="9" y="3" width="3" height="10" rx="1" fill="currentColor"/>
</svg>"##,
        ),
        // GNOME media-playback-start-symbolic
        icon::PLAY => Some(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16">
  <path fill="currentColor" d="M4.5 3.3c0-.76.83-1.22 1.48-.83l7.1 4.2a.97.97 0 0 1 0 1.66l-7.1 4.2a.97.97 0 0 1-1.48-.83V3.3z"/>
</svg>"##,
        ),
        _ => None,
    }
}
