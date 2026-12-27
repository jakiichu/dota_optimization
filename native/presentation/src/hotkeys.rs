use crate::Workspace;
use domain::Shortcut;
use gpui::{Context, Keystroke};
use gpui_component::WindowExt;
pub enum Event {
    Start,
    Stop,
    Ready(String),
    Failed(String),
}

fn shortcut(key: &Keystroke) -> Option<Shortcut> {
    let m = key.modifiers;
    if m.platform || m.function {
        return None;
    }
    let code = match key.key.as_bytes() {
        [c] if c.is_ascii_alphanumeric() => c.to_ascii_uppercase(),
        _ => {
            111 + key
                .key
                .strip_prefix('f')?
                .parse::<u8>()
                .ok()
                .filter(|n| (1..=12).contains(n))?
        }
    };
    let k = Shortcut {
        code,
        ctrl: m.control,
        shift: m.shift,
        alt: m.alt,
    };
    k.valid().then_some(k)
}

pub fn install(cx: &mut Context<Workspace>) {
    let weak = cx.weak_entity();
    cx.intercept_keystrokes(move |event, window, cx| {
        if window.has_active_dialog(cx) || window.focused_input(cx).is_some() {
            return;
        }
        let key = &event.keystroke;
        let Some(view) = weak.upgrade() else { return };
        let state = view.read(cx);
        if key.key == "escape" && state.history_page != crate::compare::HistoryPage::List {
            cx.stop_propagation();
            view.update(cx, Workspace::history_back);
            return;
        }
        let keys = state.preferences.shortcuts;
        if let Some(side) = state.binding {
            cx.stop_propagation();
            view.update(cx, |view, cx| {
                view.binding_error = None;
                match shortcut(key) {
                    _ if key.key == "escape" => view.binding = None,
                    Some(k) if k == keys[1 - side] => {
                        view.binding_error =
                            Some("Это сочетание уже назначено другому действию.".into())
                    }
                    Some(k) => {
                        view.binding = None;
                        view.change_preferences(|p| p.shortcuts[side] = k, cx);
                    }
                    None => {
                        view.binding_error =
                            Some("Используйте F1–F12 или букву A–Z / цифру с Ctrl или Alt.".into())
                    }
                }
                cx.notify();
            });
        } else if let Some(k) = shortcut(key)
            && let Some(i) = keys.iter().position(|v| *v == k)
        {
            let capture = state.capture.clone();
            cx.stop_propagation();
            capture.update(cx, |view, cx| {
                view.hotkey(if i == 0 { Event::Start } else { Event::Stop }, cx)
            });
        }
    })
    .detach();
}

#[cfg(target_os = "linux")]
pub async fn listen(tx: async_channel::Sender<Event>, keys: [Shortcut; 2]) -> Result<(), String> {
    use ashpd::desktop::global_shortcuts::{GlobalShortcuts, NewShortcut};
    use futures_lite::StreamExt;
    let run = async {
        let portal = GlobalShortcuts::new().await?;
        let session = portal.create_session().await?;
        let events = portal.receive_activated().await?;
        let updates = portal.receive_shortcuts_changed().await?;
        let triggers = keys.map(|k| k.label().to_ascii_uppercase());
        let shortcuts = [
            NewShortcut::new("kadroskop-start", "Начать запись нагрузки")
                .preferred_trigger(triggers[0].as_str()),
            NewShortcut::new("kadroskop-stop", "Остановить запись нагрузки")
                .preferred_trigger(triggers[1].as_str()),
        ];
        let existing = portal.list_shortcuts(&session).await?.response()?;
        let names = |items: &[ashpd::desktop::global_shortcuts::Shortcut]| {
            let name = |id: &str| {
                items
                    .iter()
                    .find(|s| s.id() == id)
                    .map(|s| s.trigger_description().to_owned())
                    .filter(|s| !s.is_empty())
            };
            Some(format!(
                "Старт: {} · Стоп: {}",
                name("kadroskop-start")?,
                name("kadroskop-stop")?
            ))
        };
        let description = match names(existing.shortcuts()) {
            Some(text) => Some(text),
            None => names(
                portal
                    .bind_shortcuts(&session, &shortcuts, None)
                    .await?
                    .response()?
                    .shortcuts(),
            ),
        };
        let Some(text) = description else {
            session.close().await?;
            return Ok::<_, ashpd::Error>("Назначьте обе клавиши в настройках KDE.");
        };
        let _ = tx.send(Event::Ready(text)).await;
        let mut events = futures_lite::stream::or(events.map(Ok), updates.map(Err));
        while let Some(signal) = events.next().await {
            let event = match signal {
                Ok(event) => event,
                Err(update) => {
                    let text = names(update.shortcuts())
                        .unwrap_or_else(|| "Назначьте обе клавиши в настройках системы".into());
                    if tx.send(Event::Ready(text)).await.is_err() {
                        break;
                    }
                    continue;
                }
            };
            let action = match event.shortcut_id() {
                "kadroskop-start" => Event::Start,
                "kadroskop-stop" => Event::Stop,
                _ => continue,
            };
            if tx.send(action).await.is_err() {
                break;
            }
        }
        session.close().await?;
        Ok("Сеанс сочетаний завершён.")
    };
    Err(run.await.map_err(|e| e.to_string())?.to_owned())
}

#[cfg(windows)]
pub async fn listen(tx: async_channel::Sender<Event>, keys: [Shortcut; 2]) -> Result<(), String> {
    use windows_sys::Win32::UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*};
    let (done, rx) = async_channel::bounded(1);
    std::thread::spawn(move || {
        let hwnd = std::ptr::null_mut();
        let flags = |k: Shortcut| {
            let mut flags = MOD_NOREPEAT;
            if k.ctrl {
                flags |= MOD_CONTROL;
            }
            if k.shift {
                flags |= MOD_SHIFT;
            }
            if k.alt {
                flags |= MOD_ALT;
            }
            flags
        };
        // Thread-owned shortcuts are released when the message loop exits.
        unsafe {
            if RegisterHotKey(hwnd, 1, flags(keys[0]), keys[0].code.into()) == 0
                || RegisterHotKey(hwnd, 2, flags(keys[1]), keys[1].code.into()) == 0
            {
                let _ = done.send_blocking(std::io::Error::last_os_error().to_string());
                return;
            }
            let _ = tx.send_blocking(Event::Ready(format!(
                "Старт: {} · Стоп: {}",
                keys[0].label(),
                keys[1].label()
            )));
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, hwnd, 0, 0) > 0 {
                if msg.message == WM_HOTKEY
                    && tx
                        .send_blocking(if msg.wParam == 1 {
                            Event::Start
                        } else {
                            Event::Stop
                        })
                        .is_err()
                {
                    break;
                }
            }
        }
    });
    Err(rx
        .recv()
        .await
        .unwrap_or_else(|_| "Сеанс сочетаний завершён.".into()))
}

#[cfg(not(any(windows, target_os = "linux")))]
pub async fn listen(_: async_channel::Sender<Event>, _: [Shortcut; 2]) -> Result<(), String> {
    Err("Платформа не поддерживает фоновые сочетания.".into())
}

#[test]
fn parses_configurable_shortcuts() {
    let parse = |s| shortcut(&Keystroke::parse(s).unwrap()).map(|k| k.label());
    assert_eq!(parse("ctrl-shift-f8").as_deref(), Some("Ctrl+Shift+F8"));
    assert_eq!(parse("f11").as_deref(), Some("F11"));
    assert_eq!(parse("alt-r").as_deref(), Some("Alt+R"));
    assert_eq!(parse("ctrl-7").as_deref(), Some("Ctrl+7"));
    assert_eq!(parse("r"), None);
    assert_eq!(parse("escape"), None);
}

pub fn kbd(key: Shortcut) -> gpui_component::kbd::Kbd {
    gpui_component::kbd::Kbd::new(stroke(key))
}

fn stroke(key: Shortcut) -> Keystroke {
    Keystroke {
        modifiers: gpui::Modifiers {
            control: key.ctrl,
            alt: key.alt,
            shift: key.shift,
            ..Default::default()
        },
        key: if key.code >= 112 {
            format!("f{}", key.code - 111)
        } else {
            (key.code as char).to_ascii_lowercase().to_string()
        },
        key_char: None,
    }
}

#[cfg(test)]
mod display_tests {
    #[test]
    fn shortcut_round_trip() {
        for code in (112..=123).chain(b'A'..=b'Z').chain(b'0'..=b'9') {
            for bits in 0..8 {
                let key = domain::Shortcut {
                    code,
                    ctrl: bits & 1 != 0,
                    alt: bits & 2 != 0,
                    shift: bits & 4 != 0,
                };
                if key.valid() {
                    assert_eq!(super::shortcut(&super::stroke(key)), Some(key));
                }
            }
        }
    }
}
