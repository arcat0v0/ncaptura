use gpui_kit::component::StyledExt;
use gpui_kit::layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions};
use gpui_kit::*;

use crate::ui::assets::NcAssets;
use crate::ui::theme::{self, AdwTokens, WINDOW_RADIUS};

actions!(ncaptura_shell, [Dismiss]);

#[derive(Clone, Copy, Debug)]
pub enum SurfaceKind {
    /// 居中工具浮层（CaptureFlow / ToolSheet）：wlr 下使用 `Layer::Top` + 独占键盘，否则回退普通窗。
    Tool,
    /// 右上角录屏胶囊 HUD：wlr 下使用 `Layer::Overlay` + `Anchor::TOP | RIGHT`。
    Hud,
}

pub struct OverlaySpec {
    pub kind: SurfaceKind,
    pub namespace: &'static str,
    pub width: f32,
    pub height: f32,
}

/// 统一应用引导：初始化 GPUI Kit、加载系统 Adwaita 主题并绑定 `Esc` 退出。
pub fn run_gpui_app(on_ready: impl FnOnce(&mut App) + 'static) {
    gpui_kit::application()
        .with_assets(NcAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            theme::install_adwaita_theme(cx);

            cx.bind_keys([KeyBinding::new("escape", Dismiss, None)]);
            cx.on_action(|_: &Dismiss, cx| cx.quit());

            on_ready(cx);
        });
}

/// 优先以 Wayland `wlr-layer-shell` 打开透明圆角窗口；不支持时优雅回退普通窗口。
pub fn open_overlay_window<V: Render>(
    spec: OverlaySpec,
    cx: &mut App,
    build: impl Fn(&mut Window, &mut App) -> Entity<V>,
) -> Result<(AnyWindowHandle, Entity<V>)> {
    let size = Size::new(px(spec.width), px(spec.height));
    let layer_opts = match spec.kind {
        SurfaceKind::Tool => LayerShellOptions {
            namespace: spec.namespace.to_string(),
            layer: Layer::Top,
            keyboard_interactivity: KeyboardInteractivity::Exclusive,
            ..Default::default()
        },
        SurfaceKind::Hud => LayerShellOptions {
            namespace: spec.namespace.to_string(),
            layer: Layer::Overlay,
            anchor: Anchor::TOP | Anchor::RIGHT,
            margin: Some((px(12.0), px(12.0), px(0.0), px(0.0))),
            keyboard_interactivity: KeyboardInteractivity::OnDemand,
            ..Default::default()
        },
    };

    let primary = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size, cx))),
        titlebar: None,
        window_background: WindowBackgroundAppearance::Transparent,
        window_decorations: Some(WindowDecorations::Client),
        kind: WindowKind::LayerShell(layer_opts),
        ..Default::default()
    };

    match gpui_kit::open_window(primary, cx, |window, cx| build(window, cx)) {
        Ok(opened) => Ok(opened),
        Err(_) => {
            let fallback = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size, cx))),
                titlebar: None,
                window_background: WindowBackgroundAppearance::Transparent,
                window_decorations: Some(WindowDecorations::Client),
                ..Default::default()
            };
            gpui_kit::open_window(fallback, cx, |window, cx| build(window, cx))
        }
    }
}

/// 统一透明圆角窗口外壳（所有子顶栏/底栏需配对 `rounded_t`/`rounded_b` 以避免四角穿出）。
pub fn window_shell(t: &AdwTokens) -> Div {
    div()
        .v_flex()
        .size_full()
        .font_family(t.font_family.clone())
        .text_size(t.font_size)
        .rounded(WINDOW_RADIUS)
        .bg(t.window_bg)
        .text_color(t.text)
        .border_1()
        .border_color(t.hairline)
}
