use gpui::{App, ClickEvent, Window, prelude::*};
use gpui_component::{
    WindowExt, button::ButtonVariant, dialog::DialogButtonProps, notification::Notification,
};
use std::rc::Rc;

pub struct Notice(pub Result<String, String>);
impl gpui::EventEmitter<Notice> for crate::config::Editor {}

pub fn notify(result: Result<String, String>, window: &mut Window, cx: &mut App) {
    let note = match result {
        Ok(message) => Notification::success(message),
        Err(message) => Notification::error(message).autohide(false),
    };
    window.push_notification(note, cx);
}

pub fn confirm(
    window: &mut Window,
    cx: &mut App,
    title: &'static str,
    text: String,
    action: &'static str,
    accept: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) {
    let accept = Rc::new(accept);
    window.open_dialog(cx, move |dialog, _, _| {
        let accept = accept.clone();
        dialog
            .confirm()
            .title(title)
            .child(text.clone())
            .button_props(
                DialogButtonProps::default()
                    .cancel_text("Отмена")
                    .ok_text(action)
                    .ok_variant(ButtonVariant::Danger),
            )
            .on_ok(move |e, w, cx| {
                accept(e, w, cx);
                true
            })
    });
}
