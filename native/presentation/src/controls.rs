use gpui::{App, Div, ElementId, Window, div, prelude::*};
use gpui_component::{
    Disableable, Selectable,
    button::{Button, ButtonGroup, ButtonVariants},
    switch::Switch,
};

pub fn toggle(id: impl Into<ElementId>, checked: bool, enabled: bool) -> Switch {
    Switch::new(id).checked(checked).disabled(!enabled)
}

pub fn group<T: Copy + PartialEq + 'static>(
    id: &'static str,
    choices: &[(T, &'static str)],
    selected: T,
    enabled: bool,
    change: impl Fn(&T, &mut Window, &mut App) + 'static,
) -> Div {
    let choices = choices.to_vec();
    let buttons = ButtonGroup::new(id)
        .disabled(!enabled)
        .children(choices.iter().enumerate().map(|(i, &(value, label))| {
            Button::new((id, i))
                .label(label)
                .when(value == selected, |b| b.primary())
                .selected(value == selected)
                .disabled(!enabled)
        }))
        .on_click(move |indices, window, cx| {
            if enabled && let Some(&(value, _)) = indices.first().and_then(|&i| choices.get(i)) {
                change(&value, window, cx);
            }
        });
    div().flex().max_w_full().child(buttons)
}

pub fn spinner() -> impl IntoElement {
    gpui_component::spinner::Spinner::new().color(gpui::rgb(0xffffff).into())
}

pub fn waiting(label: impl Into<gpui::SharedString>) -> Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(spinner())
        .child(crate::overview::muted(label))
}

pub fn progress(elapsed: u32, total: u32) -> impl IntoElement {
    gpui_component::progress::Progress::new()
        .bg(gpui::rgb(0xffffff))
        .value(100. * elapsed as f32 / total.max(1) as f32)
}

pub fn disclosure(
    id: &'static str,
    label: impl Into<String>,
    open: bool,
    enabled: bool,
) -> gpui::Stateful<Div> {
    crate::config::button(id.into(), label.into(), false, enabled)
        .flex()
        .items_center()
        .gap_2()
        .child(
            gpui::svg()
                .path(if open { "up" } else { "down" })
                .size_4()
                .text_color(gpui::rgb(0xcccccc)),
        )
}

pub fn fold(open: bool, header: impl IntoElement, content: impl IntoElement) -> impl IntoElement {
    gpui_component::collapsible::Collapsible::new()
        .open(open)
        .w_full()
        .flex_none()
        .gap_3()
        .child(header)
        .content(content)
}

pub fn tip(
    text: impl Into<gpui::SharedString>,
) -> impl Fn(&mut Window, &mut App) -> gpui::AnyView + 'static {
    let text = text.into();
    move |window, cx| {
        gpui_component::tooltip::Tooltip::element({
            let text = text.clone();
            move |_, _| {
                div()
                    .max_w(gpui::px(316.))
                    .whitespace_normal()
                    .text_color(gpui::rgb(0xf5f5f5))
                    .child(text.clone())
            }
        })
        .bg(gpui::rgb(0x262626))
        .border_color(gpui::rgb(0x505050))
        .max_w(gpui::px(340.))
        .whitespace_normal()
        .px_3()
        .py_2()
        .build(window, cx)
    }
}
