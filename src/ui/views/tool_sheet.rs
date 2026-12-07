use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

use anyhow::bail;
use gpui_kit::component::{
    StyledExt, WindowExt,
    input::{Input, InputEvent, InputState, Textarea, TextareaState},
};
use gpui_kit::{Animation, AnimationExt, ease_out_quint, pulsating_between, *};

use crate::ocr::{PaddleOcrEngine, has_cached_models};
use crate::platform::clipboard::copy_text;
use crate::translate::default_translator;
use crate::ui::assets::icon;
use crate::ui::components;
use crate::ui::shell;
use crate::ui::state::tool::{AsyncResult, TaskProgress, ToolMode, ToolSheetState};
use crate::ui::theme::{self, ANIM_PULSE_MS, ANIM_STANDARD_MS, CARD_RADIUS, WINDOW_RADIUS};

pub struct ToolSheetView {
    state: ToolSheetState,
    quick_input: Entity<InputState>,
    source_editor: Entity<TextareaState>,
    mode_anim_epoch: usize,
    result_anim_epoch: usize,
    _subscriptions: Vec<Subscription>,
}

impl ToolSheetView {
    pub fn new(
        mode: ToolMode,
        initial_source: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let quick_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("输入待翻译文本，回车翻译…"));

        let source_editor = cx.new(|cx| {
            let editor = TextareaState::new(window, cx).placeholder("输入或编辑原文…");
            if let Some(ref text) = initial_source {
                editor.default_value(text.clone())
            } else {
                editor
            }
        });

        let sub = cx.subscribe_in(&quick_input, window, |this, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.submit_quick_input(window, cx);
            }
        });

        let mut view = Self {
            state: ToolSheetState::new(mode.clone()),
            quick_input,
            source_editor,
            mode_anim_epoch: 0,
            result_anim_epoch: 0,
            _subscriptions: vec![sub],
        };

        if !matches!(mode, ToolMode::TranslateInput) {
            view.dispatch_task(cx);
        }

        view
    }

    fn submit_quick_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.quick_input.read(cx).value().trim().to_string();
        if text.is_empty() {
            return;
        }
        self.source_editor.update(cx, |editor, cx| {
            editor.set_value(text, window, cx);
        });
        // 原地变形为双栏翻译，不销毁重建窗口
        self.state.mode = ToolMode::TranslateText;
        self.mode_anim_epoch = self.mode_anim_epoch.wrapping_add(1);
        self.dispatch_task(cx);
        cx.notify();
    }

    fn morph_ocr_to_translate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(text) = self.state.ready_text().map(str::to_string) else {
            return;
        };
        self.source_editor.update(cx, |editor, cx| {
            editor.set_value(text, window, cx);
        });
        self.state.mode = ToolMode::TranslateText;
        self.mode_anim_epoch = self.mode_anim_epoch.wrapping_add(1);
        self.dispatch_task(cx);
        cx.notify();
    }

    fn swap_source_and_result(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.state.supports_swap() {
            return;
        }
        let Some(result) = self.state.ready_text().map(str::to_string) else {
            return;
        };
        self.source_editor.update(cx, |editor, cx| {
            editor.set_value(result, window, cx);
        });
        self.dispatch_task(cx);
        cx.notify();
    }

    fn cycle_language(&mut self, cx: &mut Context<Self>) {
        self.state.cycle_language();
        if !matches!(self.state.mode, ToolMode::TranslateInput) {
            self.dispatch_task(cx);
        }
        cx.notify();
    }

    fn strip_line_breaks(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.strip_result_line_breaks() {
            window.push_notification("已去除换行", cx);
            cx.notify();
        }
    }

    fn copy_result(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(text) = self.state.ready_text().map(str::to_string) else {
            return;
        };
        match copy_text(&text) {
            Ok(()) => window.push_notification("已复制到剪贴板", cx),
            Err(_) => {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                window.push_notification("已复制到剪贴板", cx);
            }
        }
    }

    fn dispatch_task(&mut self, cx: &mut Context<Self>) {
        let generation = self.state.begin_request();
        let mode = self.state.mode.clone();
        let target_lang = self.state.target_lang_code();
        let source_text = self.source_editor.read(cx).value().trim().to_string();

        let (tx, rx) = mpsc::channel::<ToolTaskEvent>();
        std::thread::spawn(move || {
            let progress_tx = tx.clone();
            let outcome = run_tool_task(mode, source_text, target_lang, move |progress| {
                let _ = progress_tx.send(ToolTaskEvent::Progress(progress));
            })
            .map_err(|err| format!("{err:#}"));
            let _ = tx.send(ToolTaskEvent::Finished(outcome));
        });

        cx.spawn(async move |this, cx| {
            loop {
                let mut finished = false;
                let mut latest_progress = None;
                let mut outcome = None;

                loop {
                    match rx.try_recv() {
                        Ok(ToolTaskEvent::Progress(progress)) => {
                            latest_progress = Some(progress);
                        }
                        Ok(ToolTaskEvent::Finished(result)) => {
                            outcome = Some(result);
                            finished = true;
                            break;
                        }
                        Err(mpsc::TryRecvError::Empty) => break,
                        Err(mpsc::TryRecvError::Disconnected) => {
                            finished = true;
                            break;
                        }
                    }
                }

                if let Some(result) = outcome {
                    let _ = this.update(cx, |view, cx| {
                        if view.state.apply_response(generation, result) {
                            view.result_anim_epoch = view.result_anim_epoch.wrapping_add(1);
                            cx.notify();
                        }
                    });
                } else if let Some(progress) = latest_progress {
                    let _ = this.update(cx, |view, cx| {
                        if view.state.apply_progress(generation, progress) {
                            cx.notify();
                        }
                    });
                }

                if finished {
                    break;
                }

                cx.background_executor()
                    .timer(Duration::from_millis(30))
                    .await;
            }
        })
        .detach();
    }

    fn render_quick_input(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::tokens(cx);
        shell::window_shell(&t)
            .child(components::header_bar(
                "输入翻译",
                None,
                components::flat_icon_button(
                    "theme-toggle",
                    if t.is_dark { icon::SUN } else { icon::MOON },
                    &t,
                )
                .on_click(|_, window, cx| theme::toggle_theme(window, cx)),
                components::circular_icon_button("close-btn", icon::CLOSE, &t)
                    .on_click(|_, _, cx| cx.quit()),
                &t,
            ))
            .child(
                div()
                    .v_flex()
                    .flex_1()
                    .px(px(16.0))
                    .pb(px(16.0))
                    .gap(px(12.0))
                    .justify_center()
                    .child(
                        div()
                            .h_flex()
                            .w_full()
                            .gap(px(8.0))
                            .items_center()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .rounded(CARD_RADIUS)
                                    .bg(t.surface_subtle)
                                    .px(px(10.0))
                                    .py(px(6.0))
                                    .child(Input::new(&self.quick_input).appearance(false)),
                            )
                            .child(
                                components::tonal_button(
                                    "quick-lang",
                                    format!("→ {}", self.state.target_lang_label()),
                                    &t,
                                )
                                .on_click(cx.listener(|this, _, _, cx| this.cycle_language(cx))),
                            )
                            .child(
                                components::primary_cta("quick-go", "翻译", &t)
                                    .h(px(36.0))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.submit_quick_input(window, cx);
                                    })),
                            ),
                    ),
            )
    }

    fn render_left_pane(&mut self, cx: &mut Context<Self>) -> Div {
        let t = theme::tokens(cx);
        let body: AnyElement = match &self.state.mode {
            ToolMode::OcrImage(path) | ToolMode::TranslateImage(path) => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .overflow_hidden()
                .child(img(path.clone()).max_w_full().max_h_full())
                .into_any_element(),
            ToolMode::TranslateText | ToolMode::TranslateInput => {
                Textarea::new(&self.source_editor)
                    .h_full()
                    .appearance(false)
                    .into_any_element()
            }
        };

        div()
            .v_flex()
            .flex_1()
            .min_w(px(0.0))
            .h_full()
            .rounded(CARD_RADIUS)
            .bg(t.surface_subtle)
            .p(px(14.0))
            .gap(px(8.0))
            .child(
                div()
                    .text_xs()
                    .font_semibold()
                    .text_color(t.muted)
                    .child(self.state.left_label()),
            )
            .child(div().flex_1().min_h(px(0.0)).child(body))
    }

    fn render_right_pane(&mut self, cx: &mut Context<Self>) -> Div {
        let t = theme::tokens(cx);
        let content: AnyElement = match &self.state.status {
            AsyncResult::Loading(Some(progress)) => {
                if let Some(fraction) = progress.fraction {
                    components::progress_card(
                        progress.title.clone(),
                        progress.detail.clone(),
                        fraction,
                        &t,
                    )
                    .into_any_element()
                } else {
                    components::status_card(
                        progress.title.clone(),
                        progress.detail.clone(),
                        None,
                        &t,
                    )
                    .with_animation(
                        "tool-loading-pulse",
                        Animation::new(Duration::from_millis(ANIM_PULSE_MS))
                            .repeat()
                            .with_easing(pulsating_between(0.45, 1.0)),
                        |el, delta| el.opacity(delta),
                    )
                    .into_any_element()
                }
            }
            AsyncResult::Idle | AsyncResult::Loading(None) => {
                components::status_card(self.state.loading_label(), "请稍候", None, &t)
                    .with_animation(
                        "tool-loading-pulse",
                        Animation::new(Duration::from_millis(ANIM_PULSE_MS))
                            .repeat()
                            .with_easing(pulsating_between(0.45, 1.0)),
                        |el, delta| el.opacity(delta),
                    )
                    .into_any_element()
            }
            AsyncResult::Error(err) => {
                let retry = components::primary_cta("retry-err", "重试", &t)
                    .h(px(36.0))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.dispatch_task(cx);
                        cx.notify();
                    }))
                    .into_any_element();
                components::status_card(self.state.error_title(), err.clone(), Some(retry), &t)
                    .into_any_element()
            }
            AsyncResult::Ready(text) => div()
                .flex_1()
                .min_h(px(0.0))
                .text_sm()
                .line_height(px(22.0))
                .text_color(t.text)
                .child(text.clone())
                .with_animation(
                    ("tool-result-fade", self.result_anim_epoch),
                    Animation::new(Duration::from_millis(ANIM_STANDARD_MS))
                        .with_easing(ease_out_quint()),
                    |el, delta| el.opacity(delta).mt(px((1.0 - delta) * 6.0)),
                )
                .into_any_element(),
        };

        div()
            .v_flex()
            .flex_1()
            .min_w(px(0.0))
            .h_full()
            .rounded(CARD_RADIUS)
            .bg(t.surface_subtle)
            .p(px(14.0))
            .gap(px(8.0))
            .child(
                div()
                    .text_xs()
                    .font_semibold()
                    .text_color(t.muted)
                    .child(self.state.right_label()),
            )
            .child(div().flex_1().min_h(px(0.0)).child(content))
    }
}

impl Render for ToolSheetView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if matches!(self.state.mode, ToolMode::TranslateInput) {
            return self.render_quick_input(cx).into_any_element();
        }

        let t = theme::tokens(cx);
        let subtitle = if self.state.supports_language() {
            Some(SharedString::from(format!(
                "目标：{}",
                self.state.target_lang_label()
            )))
        } else {
            None
        };

        let mut left_actions = div().h_flex().gap(px(8.0)).items_center();

        if self.state.supports_language() {
            left_actions = left_actions.child(
                components::tonal_button(
                    "lang-cycle",
                    format!("{} ▾", self.state.target_lang_label()),
                    &t,
                )
                .on_click(cx.listener(|this, _, _, cx| this.cycle_language(cx))),
            );
        }

        if self.state.supports_swap() {
            left_actions =
                left_actions.child(components::tonal_button("swap-btn", "互换", &t).on_click(
                    cx.listener(|this, _, window, cx| this.swap_source_and_result(window, cx)),
                ));
        }

        left_actions = left_actions.child(
            components::tonal_button("strip-btn", "去换行", &t)
                .on_click(cx.listener(|this, _, window, cx| this.strip_line_breaks(window, cx))),
        );

        let mut right_actions = div().h_flex().gap(px(8.0)).items_center();

        if matches!(self.state.mode, ToolMode::OcrImage(_)) {
            right_actions = right_actions.child(
                components::tonal_button("to-translate", "翻译", &t).on_click(
                    cx.listener(|this, _, window, cx| this.morph_ocr_to_translate(window, cx)),
                ),
            );
        } else {
            right_actions = right_actions.child(
                components::tonal_button("retranslate", "重新翻译", &t).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.dispatch_task(cx);
                        cx.notify();
                    },
                )),
            );
        }

        right_actions = right_actions.child(
            components::primary_cta("copy-btn", "复制", &t)
                .h(px(36.0))
                .on_click(cx.listener(|this, _, window, cx| this.copy_result(window, cx))),
        );

        shell::window_shell(&t)
            .child(components::header_bar(
                self.state.title(),
                subtitle,
                components::flat_icon_button(
                    "theme-toggle",
                    if t.is_dark { icon::SUN } else { icon::MOON },
                    &t,
                )
                .on_click(|_, window, cx| theme::toggle_theme(window, cx)),
                components::circular_icon_button("close-btn", icon::CLOSE, &t)
                    .on_click(|_, _, cx| cx.quit()),
                &t,
            ))
            .child(
                div()
                    .h_flex()
                    .flex_1()
                    .min_h(px(0.0))
                    .w_full()
                    .px(px(14.0))
                    .gap(px(12.0))
                    .child(self.render_left_pane(cx))
                    .child(self.render_right_pane(cx)),
            )
            .child(
                div()
                    .h_flex()
                    .w_full()
                    .px(px(14.0))
                    .py(px(12.0))
                    .rounded_b(WINDOW_RADIUS)
                    .bg(t.window_bg)
                    .items_center()
                    .justify_between()
                    .child(left_actions)
                    .child(right_actions),
            )
            .with_animation(
                ("tool-sheet-morph", self.mode_anim_epoch),
                Animation::new(Duration::from_millis(ANIM_STANDARD_MS))
                    .with_easing(ease_out_quint()),
                |el, delta| el.opacity(0.45 + 0.55 * delta),
            )
            .into_any_element()
    }
}

enum ToolTaskEvent {
    Progress(TaskProgress),
    Finished(Result<String, String>),
}

fn run_tool_task<F>(
    mode: ToolMode,
    source_text: String,
    target_lang: Option<String>,
    mut on_progress: F,
) -> anyhow::Result<String>
where
    F: FnMut(TaskProgress),
{
    match mode {
        ToolMode::OcrImage(path) => recognize_text(&path, &mut on_progress),
        ToolMode::TranslateImage(path) => {
            let text = recognize_text(&path, &mut on_progress)?;
            on_progress(TaskProgress {
                fraction: None,
                title: "正在翻译…".to_string(),
                detail: "请稍候…".to_string(),
            });
            default_translator().translate(&text, target_lang.as_deref())
        }
        ToolMode::TranslateText => {
            if source_text.is_empty() {
                bail!("原文为空");
            }
            default_translator().translate(&source_text, target_lang.as_deref())
        }
        ToolMode::TranslateInput => Ok(String::new()),
    }
}

fn recognize_text<F>(image: &PathBuf, on_progress: &mut F) -> anyhow::Result<String>
where
    F: FnMut(TaskProgress),
{
    let engine = PaddleOcrEngine::resolve_or_setup(|progress| {
        on_progress(TaskProgress {
            fraction: Some(progress.fraction),
            title: progress.stage,
            detail: progress.detail,
        });
    })?;

    let detail = if has_cached_models() {
        "请稍候…".to_string()
    } else {
        "首次识别将自动下载模型，请稍候…".to_string()
    };
    on_progress(TaskProgress {
        fraction: None,
        title: "正在本地识别文字…".to_string(),
        detail,
    });

    let text = engine.recognize(image)?.text();
    if text.trim().is_empty() {
        bail!("未识别到任何文字");
    }
    Ok(text)
}
