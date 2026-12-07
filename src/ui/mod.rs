pub mod assets;
pub mod components;
pub mod shell;
pub mod state;
pub mod theme;
pub mod views;

use std::path::PathBuf;

use gpui_kit::*;

use crate::capture::CliRecordingState;
use crate::ui::shell::{OverlaySpec, SurfaceKind};
use crate::ui::state::recording::RecordingHudState;
use crate::ui::state::tool::ToolMode;
use crate::ui::views::capture_flow::CaptureFlowView;
use crate::ui::views::recording_hud::RecordingHudView;
use crate::ui::views::tool_sheet::ToolSheetView;

/// 无参启动 `ncaptura`：进入 Kooha 风格单浮窗截图/录屏流。
pub fn run_capture_app() {
    shell::run_gpui_app(|cx| {
        let spec = OverlaySpec {
            kind: SurfaceKind::Tool,
            namespace: "ncaptura-capture",
            width: 312.0,
            height: 360.0,
        };
        if let Err(err) = shell::open_overlay_window(spec, cx, |window, cx| {
            cx.new(|cx| CaptureFlowView::new(window, cx))
        }) {
            eprintln!("启动 NCaptura 主界面失败: {err:#}");
            cx.quit();
        }
    });
}

/// `ncaptura record start`：右上角共享录屏胶囊 HUD。
pub fn run_cli_recording_hud(initial_state: CliRecordingState) {
    shell::run_gpui_app(move |cx| {
        let spec = OverlaySpec {
            kind: SurfaceKind::Hud,
            namespace: "ncaptura-cli-recording-hud",
            width: 260.0,
            height: 46.0,
        };
        let state = initial_state.clone();
        if let Err(err) = shell::open_overlay_window(spec, cx, |_, cx| {
            cx.new(|cx| RecordingHudView::new(RecordingHudState::from_cli(state.clone()), cx))
        }) {
            eprintln!("启动录屏浮窗失败: {err:#}");
            cx.quit();
        }
    });
}

/// `ncaptura ocr [图片|-]`：OCR 识别结果覆盖层（支持原地切换翻译）。
pub fn run_ocr_window(image: PathBuf) {
    run_tool_sheet(
        "ncaptura-ocr",
        ToolMode::OcrImage(image),
        None,
        920.0,
        540.0,
    );
}

/// `ncaptura translate region`：截图识别并翻译覆盖层。
pub fn run_translate_region_window(image: PathBuf) {
    run_tool_sheet(
        "ncaptura-translate",
        ToolMode::TranslateImage(image),
        None,
        920.0,
        540.0,
    );
}

/// `ncaptura translate selection`：划词翻译覆盖层（左侧原文可编辑、可互换）。
pub fn run_translate_selection_window(source: String) {
    run_tool_sheet(
        "ncaptura-translate",
        ToolMode::TranslateText,
        Some(source),
        920.0,
        540.0,
    );
}

/// `ncaptura translate input`：输入翻译浮层（回车原地展开为双栏翻译）。
pub fn run_translate_input_window() {
    run_tool_sheet(
        "ncaptura-translate-input",
        ToolMode::TranslateInput,
        None,
        680.0,
        420.0,
    );
}

fn run_tool_sheet(
    namespace: &'static str,
    mode: ToolMode,
    initial_source: Option<String>,
    width: f32,
    height: f32,
) {
    shell::run_gpui_app(move |cx| {
        let spec = OverlaySpec {
            kind: SurfaceKind::Tool,
            namespace,
            width,
            height,
        };
        if let Err(err) = shell::open_overlay_window(spec, cx, |window, cx| {
            cx.new(|cx| ToolSheetView::new(mode.clone(), initial_source.clone(), window, cx))
        }) {
            eprintln!("启动工具浮窗失败: {err:#}");
            cx.quit();
        }
    });
}
