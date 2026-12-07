use gpui_kit::component::StyledExt;
use gpui_kit::*;

use crate::ui::theme::{AdwTokens, BTN_RADIUS, CARD_RADIUS, CTA_HEIGHT, WINDOW_RADIUS};

/// 扁平 Libadwaita 1.4+ HeaderBar：居中粗体标题 + 可选副标题 + 左右操作插槽。
/// 顶部显式应用 `WINDOW_RADIUS` 圆角，防止 GPUI 矩形裁剪导致四角小三角。
pub fn header_bar(
    title: impl Into<SharedString>,
    subtitle: Option<SharedString>,
    left: impl IntoElement,
    right: impl IntoElement,
    t: &AdwTokens,
) -> Div {
    let mut center = div().v_flex().items_center().justify_center().child(
        div()
            .text_sm()
            .font_bold()
            .text_color(t.text)
            .child(title.into()),
    );

    if let Some(sub) = subtitle {
        center = center.child(div().text_xs().text_color(t.muted).child(sub));
    }

    div()
        .h_flex()
        .w_full()
        .h(px(48.0))
        .px(px(14.0))
        .rounded_t(WINDOW_RADIUS)
        .bg(t.window_bg)
        .items_center()
        .justify_between()
        .child(
            div()
                .h_flex()
                .w(px(76.0))
                .items_center()
                .gap_1()
                .child(left),
        )
        .child(center)
        .child(
            div()
                .h_flex()
                .w(px(76.0))
                .items_center()
                .justify_end()
                .gap_1()
                .child(right),
        )
}

/// 渲染单色 GNOME Symbolic 矢量图标（自动跟随文字/主题色着色）。
pub fn symbolic_icon(path: &'static str, size: Pixels, color: Hsla) -> Svg {
    svg().path(path).size(size).text_color(color)
}

/// Libadwaita 圆形平级图标按钮（28×28px，用于关闭 `×`、返回 `‹` 等）。
pub fn circular_icon_button(
    id: impl Into<ElementId>,
    icon_path: &'static str,
    t: &AdwTokens,
) -> Stateful<Div> {
    let bg = t.tile_bg;
    let hover = t.tile_hover;
    div()
        .id(id)
        .size(px(28.0))
        .rounded_full()
        .bg(bg)
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .child(symbolic_icon(icon_path, px(14.0), t.text))
}

/// Kooha 风格无框符号按钮（用于顶栏左侧返回/菜单/主题）。
pub fn flat_icon_button(
    id: impl Into<ElementId>,
    icon_path: &'static str,
    t: &AdwTokens,
) -> Stateful<Div> {
    let hover = t.tile_bg;
    div()
        .id(id)
        .size(px(30.0))
        .rounded(px(8.0))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .child(symbolic_icon(icon_path, px(16.0), t.text))
}

/// Libadwaita `.suggested-action` 通栏/主要蓝色按钮（42px 高）。
pub fn primary_cta(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    t: &AdwTokens,
) -> Stateful<Div> {
    let bg = t.accent;
    let hover = t.accent_hover;
    div()
        .id(id)
        .h(CTA_HEIGHT)
        .px(px(18.0))
        .rounded(BTN_RADIUS)
        .bg(bg)
        .text_color(t.accent_fg)
        .text_sm()
        .font_semibold()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .child(label.into())
}

/// Kooha 标志性的淡红底深红字 `.destructive-action` 按钮（用于停止/取消）。
pub fn destructive_cta(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    t: &AdwTokens,
) -> Stateful<Div> {
    let bg = t.destructive_bg;
    let hover = t.destructive_hover;
    div()
        .id(id)
        .h(CTA_HEIGHT)
        .px(px(18.0))
        .rounded(BTN_RADIUS)
        .bg(bg)
        .text_color(t.destructive_fg)
        .text_sm()
        .font_semibold()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .child(label.into())
}

/// 纯净明度阶梯次按钮（36px 高，零 1px 边框）。
pub fn tonal_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    t: &AdwTokens,
) -> Stateful<Div> {
    let bg = t.tile_bg;
    let hover = t.tile_hover;
    div()
        .id(id)
        .h(px(36.0))
        .px(px(14.0))
        .rounded(BTN_RADIUS)
        .bg(bg)
        .text_color(t.text)
        .text_sm()
        .font_medium()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .child(label.into())
}

/// Kooha 等宽圆角符号开关块（指针 / 音频 / 延时）。
pub fn toggle_tile(
    id: impl Into<ElementId>,
    icon_path: &'static str,
    label: impl Into<SharedString>,
    active: bool,
    disabled: bool,
    t: &AdwTokens,
) -> Stateful<Div> {
    let bg = if disabled {
        t.surface_subtle
    } else if active {
        t.tile_active
    } else {
        t.tile_bg
    };
    let hover = if active { t.tile_active } else { t.tile_hover };
    let fg = if disabled { t.disabled_text } else { t.text };

    let mut el = div()
        .id(id)
        .flex_1()
        .h(px(50.0))
        .rounded(BTN_RADIUS)
        .v_flex()
        .items_center()
        .justify_center()
        .gap(px(4.0))
        .bg(bg)
        .text_color(fg)
        .child(symbolic_icon(icon_path, px(18.0), fg))
        .child(div().text_xs().font_medium().child(label.into()));

    if !disabled {
        el = el.cursor_pointer().hover(move |s| s.bg(hover));
    }
    el
}

/// 纯正 Libadwaita `AdwBoxedList` 单行。
pub fn boxed_row(
    id: impl Into<ElementId>,
    title: impl Into<SharedString>,
    subtitle: Option<SharedString>,
    active: bool,
    trailing: impl IntoElement,
    t: &AdwTokens,
) -> Stateful<Div> {
    let bg = if active {
        t.tile_active
    } else {
        t.surface_subtle
    };
    let hover = if active { t.tile_active } else { t.tile_hover };

    let mut left = div().v_flex().flex_1().min_w(px(0.0)).gap(px(2.0)).child(
        div()
            .text_sm()
            .font_medium()
            .text_color(t.text)
            .truncate()
            .child(title.into()),
    );

    if let Some(sub) = subtitle {
        left = left.child(div().text_xs().text_color(t.muted).truncate().child(sub));
    }

    div()
        .id(id)
        .w_full()
        .px(px(14.0))
        .py(px(10.0))
        .bg(bg)
        .h_flex()
        .items_center()
        .justify_between()
        .gap_3()
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .child(left)
        .child(trailing)
}

/// Libadwaita 居中状态页（加载中 / 出错 / 空态）。
pub fn status_card(
    title: impl Into<SharedString>,
    detail: impl Into<SharedString>,
    action: Option<AnyElement>,
    t: &AdwTokens,
) -> Div {
    let mut col = div()
        .v_flex()
        .size_full()
        .items_center()
        .justify_center()
        .gap(px(10.0))
        .p(px(24.0))
        .rounded(CARD_RADIUS)
        .bg(t.surface_subtle)
        .child(
            div()
                .text_base()
                .font_bold()
                .text_color(t.text)
                .child(title.into()),
        )
        .child(div().text_xs().text_color(t.muted).child(detail.into()));

    if let Some(act) = action {
        col = col.child(div().pt(px(6.0)).child(act));
    }
    col
}

/// Libadwaita 居中进度页（用于 OCR 环境自动初始化等有阶段进度的任务）。
pub fn progress_card(
    title: impl Into<SharedString>,
    detail: impl Into<SharedString>,
    fraction: f32,
    t: &AdwTokens,
) -> Div {
    let clamped = fraction.clamp(0.0, 1.0);
    let fill_ratio = if clamped > 0.0 {
        clamped.max(0.03)
    } else {
        0.0
    };
    let percent = format!("{}%", (clamped * 100.0).round() as u32);

    div()
        .v_flex()
        .size_full()
        .items_center()
        .justify_center()
        .gap(px(12.0))
        .p(px(24.0))
        .rounded(CARD_RADIUS)
        .bg(t.surface_subtle)
        .child(
            div()
                .text_base()
                .font_bold()
                .text_color(t.text)
                .child(title.into()),
        )
        .child(
            div()
                .v_flex()
                .w_full()
                .max_w(px(280.0))
                .gap(px(8.0))
                .child(
                    div()
                        .w_full()
                        .h(px(6.0))
                        .rounded_full()
                        .bg(t.tile_bg)
                        .overflow_hidden()
                        .child(
                            div()
                                .h_full()
                                .w(relative(fill_ratio))
                                .rounded_full()
                                .bg(t.accent),
                        ),
                )
                .child(
                    div()
                        .h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .text_xs()
                                .text_color(t.muted)
                                .truncate()
                                .child(detail.into()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_semibold()
                                .text_color(t.accent)
                                .child(percent),
                        ),
                ),
        )
}
