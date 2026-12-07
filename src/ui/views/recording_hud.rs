use std::time::Duration;

use gpui_kit::component::StyledExt;
use gpui_kit::{Animation, AnimationExt, ease_out_quint, pulsating_between, *};

use crate::ui::assets::icon;
use crate::ui::components;
use crate::ui::state::recording::RecordingHudState;
use crate::ui::theme::{self, ANIM_PULSE_MS, ANIM_STANDARD_MS};

pub struct RecordingHudView {
    state: RecordingHudState,
}

impl RecordingHudView {
    pub fn new(state: RecordingHudState, cx: &mut Context<Self>) -> Self {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(500))
                    .await;
                let keep_going = this
                    .update(cx, |view, cx| {
                        if !view.state.is_still_running() {
                            cx.quit();
                            return false;
                        }
                        view.state.tick_blink();
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
        })
        .detach();

        Self { state }
    }

    fn on_toggle_pause(&mut self, cx: &mut Context<Self>) {
        if let Err(err) = self.state.toggle_pause() {
            eprintln!("切换录屏暂停状态失败: {err}");
        }
        cx.notify();
    }

    fn on_stop(&mut self, cx: &mut Context<Self>) {
        match self.state.stop() {
            Ok(Some(path)) => eprintln!("录屏已停止，文件保存为: {}", path.display()),
            Ok(None) => {}
            Err(err) => eprintln!("停止录屏失败: {err}"),
        }
        cx.quit();
    }
}

impl Drop for RecordingHudView {
    fn drop(&mut self) {
        if !self.state.finished {
            let _ = self.state.stop();
        }
    }
}

impl Render for RecordingHudView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::tokens(cx);
        let paused = self.state.is_paused();
        let dot_el: AnyElement = if paused {
            div()
                .text_sm()
                .text_color(t.paused_amber)
                .child("●")
                .into_any_element()
        } else {
            div()
                .text_sm()
                .text_color(t.recording_red)
                .child("●")
                .with_animation(
                    "hud-rec-pulse",
                    Animation::new(Duration::from_millis(ANIM_PULSE_MS))
                        .repeat()
                        .with_easing(pulsating_between(0.22, 1.0)),
                    |el, delta| el.opacity(delta),
                )
                .into_any_element()
        };

        let timer_color = if paused { t.muted } else { t.text };
        let pause_bg = t.tile_bg;
        let pause_hover = t.tile_hover;
        let stop_bg = t.destructive_bg;
        let stop_hover = t.destructive_hover;

        div()
            .h_flex()
            .size_full()
            .font_family(t.font_family.clone())
            .px(px(14.0))
            .gap(px(10.0))
            .items_center()
            .justify_between()
            .rounded_full()
            .bg(t.window_bg)
            .border_1()
            .border_color(t.hairline)
            .child(
                div()
                    .h_flex()
                    .gap(px(8.0))
                    .items_center()
                    .child(dot_el)
                    .child(
                        div()
                            .text_sm()
                            .font_semibold()
                            .text_color(timer_color)
                            .child(self.state.formatted_timer()),
                    ),
            )
            .child(
                div()
                    .h_flex()
                    .gap(px(6.0))
                    .items_center()
                    .child(
                        div()
                            .id("hud-pause")
                            .size(px(30.0))
                            .rounded_full()
                            .bg(pause_bg)
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(move |s| s.bg(pause_hover))
                            .on_click(cx.listener(|this, _, _, cx| this.on_toggle_pause(cx)))
                            .child(components::symbolic_icon(
                                if paused { icon::PLAY } else { icon::PAUSE },
                                px(14.0),
                                t.text,
                            )),
                    )
                    .child(
                        div()
                            .id("hud-stop")
                            .h(px(30.0))
                            .px(px(14.0))
                            .rounded_full()
                            .bg(stop_bg)
                            .text_color(t.destructive_fg)
                            .text_xs()
                            .font_semibold()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(move |s| s.bg(stop_hover))
                            .on_click(cx.listener(|this, _, _, cx| this.on_stop(cx)))
                            .child("停止"),
                    ),
            )
            .with_animation(
                "hud-enter",
                Animation::new(Duration::from_millis(ANIM_STANDARD_MS))
                    .with_easing(ease_out_quint()),
                |el, delta| el.opacity(delta),
            )
    }
}
