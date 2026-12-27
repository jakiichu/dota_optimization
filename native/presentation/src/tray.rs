use crate::Workspace;
use async_channel::Sender;
use gpui::{App, Window, WindowHandle};

#[derive(Clone, Copy, Debug)]
pub(super) enum Command {
    Show,
    Hide,
    Quit,
    Offline,
}

fn icon() -> Vec<u8> {
    use resvg::{tiny_skia, usvg};
    let tree =
        usvg::Tree::from_data(include_bytes!("../icons/brand.svg"), &Default::default()).unwrap();
    let mut image = tiny_skia::Pixmap::new(32, 32).unwrap();
    image.fill(tiny_skia::Color::WHITE);
    resvg::render(&tree, tiny_skia::Transform::identity(), &mut image.as_mut());
    image.take()
}

pub(super) fn restore(window: &mut Window) {
    platform::visible(window, true);
}

pub fn install(main: WindowHandle<gpui_component::Root>, autostart: bool, cx: &mut App) {
    let (tx, rx) = async_channel::unbounded();
    let Some(handle) = platform::create(tx.clone()) else {
        if autostart {
            let _ = main.update(cx, |_, window, _| platform::visible(window, true));
        }
        return;
    };
    let _ = main.update(cx, |root, window, cx| {
        let workspace = root
            .view()
            .clone()
            .downcast::<Workspace>()
            .expect("workspace");
        workspace.update(cx, |view, cx| {
            view.tray = Some(tx.clone());
            // KWin can only manage the Wayland surface after the first frame.
            #[cfg(not(windows))]
            if autostart {
                let sender = tx.clone();
                window.on_next_frame(move |_, _| {
                    let _ = sender.try_send(Command::Hide);
                });
            }
            // Allow a normal close if the tray listener has gone away.
            let workspace = cx.weak_entity();
            window.on_window_should_close(cx, move |_, cx| {
                let Some(workspace) = workspace.upgrade() else {
                    return true;
                };
                let view = workspace.read(cx);
                !view.preferences.close_to_tray
                    || view.tray.is_none()
                    || tx.try_send(Command::Hide).is_err()
            });
            cx.notify();
        });
    });
    cx.spawn(async move |cx| {
        let _handle = handle;
        while let Ok(command) = rx.recv().await {
            if main
                .update(cx, |view, window, cx| match command {
                    Command::Quit => cx.quit(),
                    Command::Hide => platform::visible(window, false),
                    Command::Show | Command::Offline => {
                        platform::visible(window, true);
                        if matches!(command, Command::Offline) {
                            if let Ok(workspace) = view.view().clone().downcast::<Workspace>() {
                                workspace.update(cx, |view, cx| {
                                    view.tray = None;
                                    cx.notify();
                                });
                            }
                            cx.notify();
                        }
                    }
                })
                .is_err()
                || matches!(command, Command::Quit | Command::Offline)
            {
                break;
            }
        }
    })
    .detach();
}

#[cfg(target_os = "linux")]
mod platform {
    use super::*;
    use ksni::blocking::TrayMethods;
    use std::{io::Write, process::Command as Process};

    pub struct Tray(Sender<Command>);
    impl ksni::Tray for Tray {
        fn id(&self) -> String {
            "kadroskop".into()
        }
        fn title(&self) -> String {
            "Кадроскоп".into()
        }
        fn icon_pixmap(&self) -> Vec<ksni::Icon> {
            let mut data = icon();
            for pixel in data.as_chunks_mut::<4>().0 {
                pixel.rotate_right(1);
            }
            vec![ksni::Icon {
                width: 32,
                height: 32,
                data,
            }]
        }
        fn activate(&mut self, _: i32, _: i32) {
            let _ = self.0.try_send(Command::Show);
        }
        fn watcher_offline(&self, _: ksni::OfflineReason) -> bool {
            let _ = self.0.try_send(Command::Offline);
            false
        }
        fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
            [
                ("Открыть Кадроскоп", Command::Show),
                ("Свернуть в трей", Command::Hide),
                ("Выйти", Command::Quit),
            ]
            .into_iter()
            .map(|(label, cmd)| {
                ksni::menu::StandardItem {
                    label: label.into(),
                    activate: Box::new(move |tray: &mut Self| {
                        let _ = tray.0.try_send(cmd);
                    }),
                    ..Default::default()
                }
                .into()
            })
            .collect()
        }
    }
    pub fn create(tx: Sender<Command>) -> Option<ksni::blocking::Handle<Tray>> {
        Tray(tx).spawn().ok()
    }

    // GPUI cannot hide Wayland windows. KWin can keep this process's window
    // minimized and off the taskbar without dropping the GPUI event loop.
    fn kwin(show: bool) -> Option<()> {
        if !std::env::var("XDG_CURRENT_DESKTOP").ok()?.contains("KDE") {
            return None;
        }
        let pid = std::process::id();
        let name = format!("kadroskop_visibility_{pid}");
        let mut file = tempfile::Builder::new().suffix(".js").tempfile().ok()?;
        writeln!(file,"const w=workspace.windowList().find(w=>w.pid==={pid}); if(w){{w.skipTaskbar={};w.minimized={};if({show})workspace.activeWindow=w;}}",!show,!show).ok()?;
        let call = |args: &[&str]| {
            Process::new("qdbus6")
                .arg("org.kde.KWin")
                .args(args)
                .output()
                .ok()
                .filter(|o| o.status.success())
        };
        let id = call(&[
            "/Scripting",
            "org.kde.kwin.Scripting.loadScript",
            file.path().to_str()?,
            &name,
        ])?;
        let id = String::from_utf8_lossy(&id.stdout)
            .trim()
            .parse::<u32>()
            .ok()?;
        let ran = call(&[&format!("/Scripting/Script{id}"), "org.kde.kwin.Script.run"]);
        call(&["/Scripting", "org.kde.kwin.Scripting.unloadScript", &name]);
        ran.map(|_| ())
    }
    pub fn visible(window: &mut Window, show: bool) {
        if kwin(show).is_none() {
            if show {
                window.activate_window();
            } else {
                window.minimize_window();
            }
        }
    }
}

#[cfg(windows)]
mod platform {
    use super::*;
    use tray_icon::{
        Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
        menu::{Menu, MenuEvent, MenuItem},
    };
    pub fn create(tx: Sender<Command>) -> Option<TrayIcon> {
        let menu = Menu::new();
        let open = MenuItem::new("Открыть Кадроскоп", true, None);
        let exit = MenuItem::new("Выйти", true, None);
        menu.append_items(&[&open, &exit]).ok()?;
        let tray = TrayIconBuilder::new()
            .with_tooltip("Кадроскоп")
            .with_icon(Icon::from_rgba(icon(), 32, 32).ok()?)
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build()
            .ok()?;
        let quit = exit.id().clone();
        let sender = tx.clone();
        MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
            let _ = sender.try_send(if event.id == quit {
                Command::Quit
            } else {
                Command::Show
            });
        }));
        TrayIconEvent::set_event_handler(Some(move |event| {
            if matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            ) {
                let _ = tx.try_send(Command::Show);
            }
        }));
        Some(tray)
    }
    pub fn visible(window: &mut Window, show: bool) {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use windows_sys::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_RESTORE, ShowWindow};
        if let Ok(handle) = HasWindowHandle::window_handle(window)
            && let RawWindowHandle::Win32(h) = handle.as_raw()
        {
            unsafe {
                ShowWindow(h.hwnd.get() as _, if show { SW_RESTORE } else { SW_HIDE });
            }
            if show {
                window.activate_window();
            }
        }
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod platform {
    use super::*;
    pub fn create(_: Sender<Command>) -> Option<()> {
        None
    }
    pub fn visible(_: &mut Window, _: bool) {}
}
