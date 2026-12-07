use std::time::Duration;

use gpui_kit::component::{
    StyledExt, WindowExt,
    input::{Input, InputState},
};
use gpui_kit::{Animation, AnimationExt, ease_out_quint, *};

use crate::capture::{self, CaptureTarget};
use crate::platform::clipboard::copy_image;
use crate::platform::windowing::list_windows;
use crate::ui::assets::icon;
use crate::ui::components;
use crate::ui::shell::{self, OverlaySpec, SurfaceKind};
use crate::ui::state::capture::{
    CaptureActionKind, CaptureFlowState, CaptureStage, commit_saved_file,
};
use crate::ui::state::recording::RecordingHudState;
use crate::ui::theme::{self, ANIM_FAST_MS, ANIM_STANDARD_MS, CARD_RADIUS, WINDOW_RADIUS};
use crate::ui::views::recording_hud::RecordingHudView;

pub struct CaptureFlowView {
    state: CaptureFlowState,
    filename_input: Entity<InputState>,
    countdown_task: Option<Task<()>>,
    /// 驱动分段 Tab 滑块动画（记录上次位置与递增 epoch）。
    prev_tab_idx: usize,
    tab_anim_epoch: usize,
    /// 驱动三联目标选块滑块动画。
    prev_target_idx: usize,
    target_anim_epoch: usize,
    /// 驱动阶段切换转场动画。
    stage_anim_epoch: usize,
    /// 驱动延时数字切换微弹动画。
    delay_anim_epoch: usize,
}

impl CaptureFlowView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let filename_input = cx.new(|cx| InputState::new(window, cx).placeholder("截图文件名…"));
        let state = CaptureFlowState::new();
        let initial_target = target_index(state.target);
        Self {
            state,
            filename_input,
            countdown_task: None,
            prev_tab_idx: 0,
            tab_anim_epoch: 0,
            prev_target_idx: initial_target,
            target_anim_epoch: 0,
            stage_anim_epoch: 0,
            delay_anim_epoch: 0,
        }
    }

    fn switch_action(&mut self, action: CaptureActionKind, cx: &mut Context<Self>) {
        if self.state.action == action {
            return;
        }
        let old_tab = action_index(self.state.action);
        let old_target = target_index(self.state.target);
        self.state.set_action(action);
        let new_target = target_index(self.state.target);

        self.prev_tab_idx = old_tab;
        self.tab_anim_epoch = self.tab_anim_epoch.wrapping_add(1);
        if new_target != old_target {
            self.prev_target_idx = old_target;
            self.target_anim_epoch = self.target_anim_epoch.wrapping_add(1);
        }
        cx.notify();
    }

    fn switch_target(&mut self, target: CaptureTarget, cx: &mut Context<Self>) {
        let old_target = target_index(self.state.target);
        self.state.set_target(target);
        let new_target = target_index(self.state.target);
        if new_target != old_target {
            self.prev_target_idx = old_target;
            self.target_anim_epoch = self.target_anim_epoch.wrapping_add(1);
            cx.notify();
        }
    }

    fn bump_stage_anim(&mut self) {
        self.stage_anim_epoch = self.stage_anim_epoch.wrapping_add(1);
    }

    fn on_primary_click(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.state.action {
            CaptureActionKind::Screenshot => {
                if self.state.target == CaptureTarget::Window && self.state.list_windows_supported {
                    self.enter_window_picker(cx);
                } else {
                    self.trigger_or_countdown(None, window, cx);
                }
            }
            CaptureActionKind::Recording => {
                self.trigger_or_countdown(None, window, cx);
            }
        }
    }

    fn enter_window_picker(&mut self, cx: &mut Context<Self>) {
        match list_windows() {
            Ok(mut windows) => {
                windows.retain(|w| w.app_id != "io.ncaptura.app");
                if windows.is_empty() {
                    self.state.stage = CaptureStage::Error {
                        message: "没有可供选择的窗口".to_string(),
                    };
                } else {
                    self.state.stage = CaptureStage::WindowPicker {
                        windows,
                        selected: 0,
                    };
                }
            }
            Err(err) => {
                self.state.stage = CaptureStage::Error {
                    message: format!("读取窗口列表失败: {err}"),
                };
            }
        }
        self.bump_stage_anim();
        cx.notify();
    }

    fn trigger_or_countdown(
        &mut self,
        window_id: Option<u64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.state.delay_seconds == 0 {
            self.execute_capture(window_id, window, cx);
            return;
        }

        let total = self.state.delay_seconds;
        self.state.stage = CaptureStage::Countdown { remaining: total };
        self.bump_stage_anim();
        cx.notify();

        let task = cx.spawn_in(window, async move |this, cx| {
            for left in (1..=total).rev() {
                let alive = this
                    .update(cx, |view, cx| {
                        view.state.stage = CaptureStage::Countdown { remaining: left };
                        cx.notify();
                    })
                    .is_ok();
                if !alive {
                    return;
                }
                cx.background_executor().timer(Duration::from_secs(1)).await;
            }
            let _ = this.update_in(cx, |view, window, cx| {
                view.countdown_task = None;
                view.execute_capture(window_id, window, cx);
            });
        });
        self.countdown_task = Some(task);
    }

    fn cancel_countdown(&mut self, cx: &mut Context<Self>) {
        self.countdown_task = None;
        self.state.reset_to_configure();
        self.bump_stage_anim();
        cx.notify();
    }

    fn execute_capture(
        &mut self,
        window_id: Option<u64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match self.state.action {
            CaptureActionKind::Screenshot => {
                let result = if let Some(id) = window_id {
                    capture::take_window_screenshot(id, false)
                        .and_then(|opt| opt.ok_or_else(|| anyhow::anyhow!("已取消窗口截图")))
                } else {
                    capture::take_screenshot(self.state.target)
                };

                match result {
                    Ok(path) => {
                        self.state.open_save_preview(path);
                        if let CaptureStage::SavePreview { ref filename, .. } = self.state.stage {
                            let name = filename.clone();
                            self.filename_input.update(cx, |input, cx| {
                                input.set_value(name, window, cx);
                            });
                        }
                    }
                    Err(err) => {
                        self.state.stage = CaptureStage::Error {
                            message: format!("截图失败: {err}"),
                        };
                    }
                }
                self.bump_stage_anim();
                cx.notify();
            }
            CaptureActionKind::Recording => {
                match capture::start_recording(self.state.target, self.state.record_audio) {
                    Ok(session) => {
                        let hud_slot =
                            std::cell::RefCell::new(Some(RecordingHudState::from_gui(session)));
                        let spec = OverlaySpec {
                            kind: SurfaceKind::Hud,
                            namespace: "ncaptura-recording-hud",
                            width: 260.0,
                            height: 46.0,
                        };
                        if shell::open_overlay_window(spec, cx, |_, cx| {
                            let state = hud_slot
                                .borrow_mut()
                                .take()
                                .expect("RecordingHudState already consumed");
                            cx.new(|cx| RecordingHudView::new(state, cx))
                        })
                        .is_ok()
                        {
                            window.remove_window();
                        }
                    }
                    Err(err) => {
                        self.state.stage = CaptureStage::Error {
                            message: format!("开始录屏失败: {err}"),
                        };
                        cx.notify();
                    }
                }
            }
        }
    }

    fn render_configure(&mut self, cx: &mut Context<Self>) -> Div {
        let t = theme::tokens(cx);
        let is_record = self.state.action == CaptureActionKind::Recording;
        let region_disabled = is_record && !self.state.region_record_supported;

        shell::window_shell(&t)
            .child(components::header_bar(
                "NCaptura",
                Some(SharedString::from(self.state.subtitle())),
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
                    // 1) 截图 | 录屏 滑动分段切换（120fps ease_out_quint 滑块）
                    .child({
                        let from_x = self.prev_tab_idx as f32 * 0.5;
                        let to_x = action_index(self.state.action) as f32 * 0.5;
                        let slider_bg = t.segmented_active;
                        div()
                            .relative()
                            .h_flex()
                            .w_full()
                            .h(px(38.0))
                            .p(px(3.0))
                            .rounded(px(10.0))
                            .bg(t.segmented_track)
                            .child(
                                div()
                                    .absolute()
                                    .top(px(3.0))
                                    .bottom(px(3.0))
                                    .w(relative(0.5))
                                    .px(px(2.0))
                                    .child(div().size_full().rounded(px(8.0)).bg(slider_bg))
                                    .with_animation(
                                        ("tab-slider", self.tab_anim_epoch),
                                        Animation::new(Duration::from_millis(ANIM_STANDARD_MS))
                                            .with_easing(ease_out_quint()),
                                        move |el, delta| {
                                            let x = from_x + (to_x - from_x) * delta;
                                            el.left(relative(x))
                                        },
                                    ),
                            )
                            .child(
                                div()
                                    .id("tab-shot")
                                    .relative()
                                    .flex_1()
                                    .h_full()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_xs()
                                    .font_semibold()
                                    .text_color(if !is_record { t.text } else { t.muted })
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.switch_action(CaptureActionKind::Screenshot, cx);
                                    }))
                                    .child("截图"),
                            )
                            .child(
                                div()
                                    .id("tab-rec")
                                    .relative()
                                    .flex_1()
                                    .h_full()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_xs()
                                    .font_semibold()
                                    .text_color(if is_record { t.text } else { t.muted })
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.switch_action(CaptureActionKind::Recording, cx);
                                    }))
                                    .child("录屏"),
                            )
                    })
                    // 2) Kooha 标志性大符号联体选块（带 120fps 滑动高亮指示块）
                    .child({
                        let from_x = self.prev_target_idx as f32 / 3.0;
                        let to_x = target_index(self.state.target) as f32 / 3.0;
                        let active_bg = t.tile_active;
                        div()
                            .relative()
                            .h_flex()
                            .w_full()
                            .h(px(82.0))
                            .rounded(CARD_RADIUS)
                            .bg(t.tile_bg)
                            .overflow_hidden()
                            .child(
                                div()
                                    .absolute()
                                    .top(px(0.0))
                                    .bottom(px(0.0))
                                    .w(relative(1.0 / 3.0))
                                    .bg(active_bg)
                                    .rounded(CARD_RADIUS)
                                    .with_animation(
                                        ("target-slider", self.target_anim_epoch),
                                        Animation::new(Duration::from_millis(ANIM_STANDARD_MS))
                                            .with_easing(ease_out_quint()),
                                        move |el, delta| {
                                            let x = from_x + (to_x - from_x) * delta;
                                            el.left(relative(x))
                                        },
                                    ),
                            )
                            .child(
                                sliding_icon_tile(
                                    "tile-full",
                                    icon::DISPLAY,
                                    "全屏",
                                    self.state.target == CaptureTarget::Fullscreen,
                                    false,
                                    &t,
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.switch_target(CaptureTarget::Fullscreen, cx);
                                    },
                                )),
                            )
                            .child(
                                sliding_icon_tile(
                                    "tile-win",
                                    icon::WINDOW,
                                    "窗口",
                                    self.state.target == CaptureTarget::Window,
                                    false,
                                    &t,
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.switch_target(CaptureTarget::Window, cx);
                                    },
                                )),
                            )
                            .child(
                                sliding_icon_tile(
                                    "tile-reg",
                                    icon::SELECTION,
                                    "区域",
                                    self.state.target == CaptureTarget::Region,
                                    region_disabled,
                                    &t,
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.switch_target(CaptureTarget::Region, cx);
                                    },
                                )),
                            )
                    })
                    // 3) Kooha 等宽圆角开关行（指针 / 音频 / 延时，点击微弹反馈）
                    .child(
                        div()
                            .h_flex()
                            .w_full()
                            .gap(px(8.0))
                            .child(
                                components::toggle_tile(
                                    "opt-pointer",
                                    icon::POINTER,
                                    "指针",
                                    self.state.show_pointer && !is_record,
                                    is_record,
                                    &t,
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        if this.state.action == CaptureActionKind::Screenshot {
                                            this.state.show_pointer = !this.state.show_pointer;
                                            cx.notify();
                                        }
                                    },
                                )),
                            )
                            .child(
                                components::toggle_tile(
                                    "opt-audio",
                                    icon::AUDIO,
                                    "音频",
                                    self.state.record_audio && is_record,
                                    !is_record,
                                    &t,
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        if this.state.action == CaptureActionKind::Recording {
                                            this.state.record_audio = !this.state.record_audio;
                                            cx.notify();
                                        }
                                    },
                                )),
                            )
                            .child(
                                components::toggle_tile(
                                    "opt-delay",
                                    icon::TIMER,
                                    format!("{}s", self.state.delay_seconds),
                                    self.state.delay_seconds > 0,
                                    false,
                                    &t,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.cycle_delay();
                                    this.delay_anim_epoch = this.delay_anim_epoch.wrapping_add(1);
                                    cx.notify();
                                }))
                                .with_animation(
                                    ("delay-pop", self.delay_anim_epoch),
                                    Animation::new(Duration::from_millis(ANIM_FAST_MS))
                                        .with_easing(ease_out_quint()),
                                    |el, delta| el.opacity(0.65 + 0.35 * delta),
                                ),
                            ),
                    )
                    .child(div().flex_1())
                    // 4) 通栏 42px Adwaita 蓝主按钮
                    .child(
                        components::primary_cta("primary-go", self.state.primary_cta_label(), &t)
                            .w_full()
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.on_primary_click(window, cx);
                            })),
                    ),
            )
    }

    fn render_countdown(&mut self, remaining: u32, cx: &mut Context<Self>) -> Div {
        let t = theme::tokens(cx);
        shell::window_shell(&t)
            .child(components::header_bar(
                "NCaptura",
                Some(SharedString::from(format!(
                    "延时 · {}s",
                    self.state.delay_seconds
                ))),
                div(),
                components::circular_icon_button("close-cd", icon::CLOSE, &t)
                    .on_click(cx.listener(|this, _, _, cx| this.cancel_countdown(cx))),
                &t,
            ))
            .child(
                div()
                    .v_flex()
                    .flex_1()
                    .px(px(16.0))
                    .pb(px(16.0))
                    .items_center()
                    .justify_between()
                    .child(div().flex_1())
                    .child(
                        div()
                            .v_flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_sm()
                                    .font_bold()
                                    .text_color(t.text)
                                    .child("即将开始…"),
                            )
                            .child(
                                div()
                                    .text_size(px(64.0))
                                    .font_weight(FontWeight::LIGHT)
                                    .text_color(t.text)
                                    .child(remaining.to_string())
                                    .with_animation(
                                        ("countdown-digit", remaining as usize),
                                        Animation::new(Duration::from_millis(ANIM_STANDARD_MS))
                                            .with_easing(ease_out_quint()),
                                        |el, delta| el.opacity(delta).mt(px((1.0 - delta) * 8.0)),
                                    ),
                            ),
                    )
                    .child(div().flex_1())
                    .child(
                        components::destructive_cta("cancel-cd", "取消", &t)
                            .w_full()
                            .on_click(cx.listener(|this, _, _, cx| this.cancel_countdown(cx))),
                    ),
            )
    }

    fn render_window_picker(&mut self, cx: &mut Context<Self>) -> Div {
        let t = theme::tokens(cx);
        let (windows, selected) = match &self.state.stage {
            CaptureStage::WindowPicker { windows, selected } => (windows.clone(), *selected),
            _ => (Vec::new(), 0),
        };

        let mut list = div()
            .v_flex()
            .w_full()
            .rounded(CARD_RADIUS)
            .overflow_hidden()
            .gap(px(1.0))
            .bg(t.row_divider);

        for (idx, win) in windows.iter().enumerate() {
            let is_selected = idx == selected;
            let subtitle = format!("{} · 工作区 {}", win.app_id, win.workspace_id);
            list = list.child(
                components::boxed_row(
                    ("win-row", idx),
                    win.title.clone(),
                    Some(SharedString::from(subtitle)),
                    is_selected,
                    div().text_xs().text_color(t.muted).child("›"),
                    &t,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let CaptureStage::WindowPicker { selected, .. } = &mut this.state.stage {
                        *selected = idx;
                        cx.notify();
                    }
                })),
            );
        }

        let selected_id = windows.get(selected).map(|w| w.id);

        shell::window_shell(&t)
            .child(components::header_bar(
                "选择窗口",
                None,
                components::circular_icon_button("back-win", icon::BACK, &t).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.state.reset_to_configure();
                        cx.notify();
                    },
                )),
                components::circular_icon_button("close-win", icon::CLOSE, &t)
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
                    .child(div().flex_1().min_h(px(0.0)).child(list))
                    .child(
                        components::primary_cta("capture-win-go", "截取所选窗口", &t)
                            .w_full()
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if let Some(id) = selected_id {
                                    this.trigger_or_countdown(Some(id), window, cx);
                                }
                            })),
                    ),
            )
    }

    fn render_save_preview(&mut self, cx: &mut Context<Self>) -> Div {
        let t = theme::tokens(cx);
        let (source_path, folder) = match &self.state.stage {
            CaptureStage::SavePreview {
                source_path,
                folder,
                ..
            } => (source_path.clone(), folder.clone()),
            _ => return self.render_configure(cx),
        };

        let copy_path = source_path.clone();
        let save_source = source_path.clone();
        let save_folder = folder.clone();

        shell::window_shell(&t)
            .child(components::header_bar(
                "保存截图",
                None,
                components::circular_icon_button("back-save", icon::BACK, &t).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.state.reset_to_configure();
                        cx.notify();
                    }),
                ),
                components::circular_icon_button("close-save", icon::CLOSE, &t)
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
                    .child(
                        div()
                            .flex_1()
                            .min_h(px(120.0))
                            .rounded(CARD_RADIUS)
                            .bg(t.surface_subtle)
                            .p(px(8.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .overflow_hidden()
                            .child(img(source_path).max_w_full().max_h_full()),
                    )
                    .child(
                        div()
                            .v_flex()
                            .w_full()
                            .rounded(CARD_RADIUS)
                            .bg(t.surface_subtle)
                            .px(px(12.0))
                            .py(px(8.0))
                            .gap(px(6.0))
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(div().text_xs().text_color(t.muted).child("文件名"))
                                    .child(
                                        div().flex_1().min_w(px(0.0)).child(
                                            Input::new(&self.filename_input).appearance(false),
                                        ),
                                    ),
                            )
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .justify_between()
                                    .child(div().text_xs().text_color(t.muted).child("位置"))
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(t.text)
                                            .truncate()
                                            .child(folder.to_string_lossy().to_string()),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .w_full()
                            .gap(px(8.0))
                            .rounded_b(WINDOW_RADIUS)
                            .child(
                                components::tonal_button("copy-img", "复制", &t)
                                    .flex_1()
                                    .h(px(42.0))
                                    .on_click(cx.listener(
                                        move |_, _, window, cx| match copy_image(&copy_path) {
                                            Ok(()) => {
                                                window.push_notification("已复制截图到剪贴板", cx)
                                            }
                                            Err(err) => {
                                                window.push_notification(
                                                    format!("复制失败: {err}"),
                                                    cx,
                                                )
                                            }
                                        },
                                    )),
                            )
                            .child(
                                components::primary_cta("save-img", "保存", &t)
                                    .flex_1()
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        let name = this.filename_input.read(cx).value().to_string();
                                        match commit_saved_file(&save_source, &save_folder, &name) {
                                            Ok(_) => cx.quit(),
                                            Err(err) => window
                                                .push_notification(format!("保存失败: {err}"), cx),
                                        }
                                    })),
                            ),
                    ),
            )
    }

    fn render_error(&mut self, message: String, cx: &mut Context<Self>) -> Div {
        let t = theme::tokens(cx);
        let back_btn = components::primary_cta("err-back", "返回", &t)
            .h(px(36.0))
            .on_click(cx.listener(|this, _, _, cx| {
                this.state.reset_to_configure();
                cx.notify();
            }))
            .into_any_element();

        shell::window_shell(&t)
            .child(components::header_bar(
                "NCaptura",
                None,
                div(),
                components::circular_icon_button("close-err", icon::CLOSE, &t)
                    .on_click(|_, _, cx| cx.quit()),
                &t,
            ))
            .child(
                div()
                    .flex_1()
                    .px(px(16.0))
                    .pb(px(16.0))
                    .child(components::status_card(
                        "操作未完成",
                        message,
                        Some(back_btn),
                        &t,
                    )),
            )
    }
}

impl Render for CaptureFlowView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = match &self.state.stage {
            CaptureStage::Configure => self.render_configure(cx),
            CaptureStage::Countdown { remaining, .. } => self.render_countdown(*remaining, cx),
            CaptureStage::WindowPicker { .. } => self.render_window_picker(cx),
            CaptureStage::SavePreview { .. } => self.render_save_preview(cx),
            CaptureStage::Error { message } => self.render_error(message.clone(), cx),
        };

        content.with_animation(
            ("capture-stage", self.stage_anim_epoch),
            Animation::new(Duration::from_millis(ANIM_STANDARD_MS)).with_easing(ease_out_quint()),
            |el, delta| el.opacity(0.4 + 0.6 * delta),
        )
    }
}

fn action_index(action: CaptureActionKind) -> usize {
    match action {
        CaptureActionKind::Screenshot => 0,
        CaptureActionKind::Recording => 1,
    }
}

fn target_index(target: CaptureTarget) -> usize {
    match target {
        CaptureTarget::Fullscreen => 0,
        CaptureTarget::Window => 1,
        CaptureTarget::Region => 2,
    }
}

fn sliding_icon_tile(
    id: impl Into<ElementId>,
    icon_path: &'static str,
    label: &'static str,
    active: bool,
    disabled: bool,
    t: &theme::AdwTokens,
) -> Stateful<Div> {
    let fg = if disabled { t.disabled_text } else { t.text };
    let hover = t.tile_hover;

    let mut el = div()
        .id(id)
        .relative()
        .flex_1()
        .h_full()
        .v_flex()
        .items_center()
        .justify_center()
        .gap(px(7.0))
        .text_color(fg)
        .child(components::symbolic_icon(icon_path, px(28.0), fg))
        .child(div().text_xs().font_medium().child(label));

    if !disabled && !active {
        el = el.cursor_pointer().hover(move |s| s.bg(hover));
    } else if !disabled {
        el = el.cursor_pointer();
    }
    el
}
