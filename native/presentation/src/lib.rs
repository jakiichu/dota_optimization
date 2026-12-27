mod capture;
mod charts;
mod compare;
mod config;
mod controls;
mod feedback;
mod hotkeys;
mod icons;
mod tables;
mod tray;
use application::Services;
mod monitor;
mod optimization;
mod overview;
mod preferences;
mod sidebar;

use gpui::{prelude::*, *};
use gpui_query::{QueryClient, QueryResource, use_query};
use sidebar::Section;

struct Workspace {
    detailed: bool,
    history_page: compare::HistoryPage,
    steam_store: application::steam::Store,
    launching: bool,
    launch_status: String,
    summary: Option<optimization::Summary>,
    summary_task: Option<Task<()>>,
    config_source: (application::LoadConfig, application::video::VideoStore),
    autostart: fn(Option<bool>) -> std::io::Result<bool>,
    login_enabled: Option<bool>,
    login_error: Option<String>,
    tray: Option<async_channel::Sender<tray::Command>>,
    preferences: domain::Preferences,
    sidebar_motion: Option<sidebar::Motion>,
    binding: Option<usize>,
    binding_error: Option<String>,
    preference_error: Option<String>,
    save_preferences: fn(&domain::Preferences) -> std::io::Result<()>,
    compare_frames: Option<bool>,
    capture: Entity<capture::Capture>,
    active: Section,
    editor: Entity<config::Editor>,
    monitor: Entity<monitor::Monitor>,
    machine: Entity<QueryResource<domain::Machine, ()>>,
    _machine_subscription: Subscription,
}

fn skeleton(width: f32, height: f32) -> impl IntoElement {
    gpui_component::skeleton::Skeleton::new()
        .flex_none()
        .w(relative(width))
        .h(px(height))
        .rounded_md()
}

impl Workspace {
    fn new(services: Services, window: &Window, cx: &mut Context<Self>) -> Self {
        let (preferences, preference_error) = match (services.load_preferences)() {
            Ok(p) => (p, None),
            Err(e) => (
                domain::Preferences::default(),
                Some(format!("Не удалось прочитать настройки: {e}")),
            ),
        };
        let executor = cx.background_executor().clone();
        let (machine, subscription) = use_query(
            "machine",
            move |_| executor.spawn(async move { (services.detect_machine)().ok_or(()) }),
            cx,
        );
        let editor = cx.new(|cx| {
            config::Editor::new(
                services.load_config,
                services.video,
                services.steam,
                services.minimap,
                cx,
            )
        });
        cx.subscribe_in(
            &editor,
            window,
            |_, _, notice: &feedback::Notice, window, cx| {
                feedback::notify(notice.0.clone(), window, cx)
            },
        )
        .detach();
        let monitor =
            cx.new(|cx| monitor::Monitor::new((services.open_sensors)(), preferences.period, cx));
        cx.observe(&monitor, Self::refresh_overview).detach();
        cx.observe(&editor, Self::refresh_overview).detach();
        let capture = cx.new(|cx| {
            capture::Capture::new(
                &monitor,
                services.read_frames,
                #[cfg(any(target_os = "linux", windows))]
                services.benchmark,
                #[cfg(any(target_os = "linux", windows))]
                editor.clone(),
                services.recordings,
                preferences,
                cx,
            )
        });
        hotkeys::install(cx);
        cx.observe(&capture, |_, _, cx| {
            cx.notify();
        })
        .detach();
        let mut workspace = Self {
            detailed: preferences.start == domain::StartPage::Monitor,
            history_page: compare::HistoryPage::List,
            steam_store: services.steam,
            launching: false,
            launch_status: String::new(),
            summary: None,
            summary_task: None,
            config_source: (services.load_config, services.video),
            autostart: services.autostart,
            login_enabled: None,
            login_error: None,
            binding: None,
            binding_error: None,
            active: preferences.start.into(),
            sidebar_motion: None,
            tray: None,
            preferences,
            preference_error,
            save_preferences: services.save_preferences,
            compare_frames: None,
            capture,
            editor,
            monitor,
            machine,
            _machine_subscription: subscription,
        };
        if workspace.active == Section::Audit {
            workspace.read_summary(cx);
        }
        workspace
    }

    fn refresh_overview<T: 'static>(&mut self, _: Entity<T>, cx: &mut Context<Self>) {
        if self.active == Section::Audit {
            cx.notify();
        }
    }

    fn select(&mut self, section: Section, cx: &mut Context<Self>) {
        self.history_page = compare::HistoryPage::List;
        self.binding = None;
        self.binding_error = None;
        if section == Section::Preferences {
            self.update_login(None);
        }
        if section == Section::Audit {
            self.read_summary(cx);
        }
        self.active = section;
        cx.notify();
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .size_full()
            .bg(rgb(0x0a0a0a))
            .text_color(rgb(0xf5f5f5))
            .child(self.sidebar(window, cx))
            .child(
                div()
                    .id(match self.history_page {
                        compare::HistoryPage::List => ("content", self.active as usize),
                        compare::HistoryPage::Report(i) => ("history-report", i),
                        compare::HistoryPage::Comparison => ("history-comparison", 0),
                    })
                    // Reflow the page once when the sidebar settles.
                    .map(|body| match &self.sidebar_motion {
                        Some(motion) => body
                            .flex_none()
                            .w((window.viewport_size().width - px(motion.initial_width))
                                .max(px(0.))),
                        None => body.flex_1(),
                    })
                    .min_w_0()
                    .h_full()
                    .p_8()
                    .when(self.active == Section::Config, |body| {
                        body.flex().flex_col()
                    })
                    .when(self.active != Section::Config, |body| {
                        body.overflow_y_scroll()
                            .child(div().mb_3().text_2xl().child(match self.history_page {
                                compare::HistoryPage::Report(_) => "Отчёт о записи",
                                compare::HistoryPage::Comparison => "Сравнение записей",
                                compare::HistoryPage::List => self.active.label(),
                            }))
                    })
                    .when(self.active == Section::Preferences, |body| {
                        body.child(self.preferences_panel(cx))
                    })
                    .when(self.active == Section::Audit, |body| {
                        body.child(self.overview(window.viewport_size().width < px(900.), cx))
                    })
                    .when(self.active == Section::Compare, |body| {
                        body.child(self.compare(window.viewport_size().width < px(940.), cx))
                    })
                    .when(self.active == Section::Capture, |body| {
                        body.child(self.capture.clone())
                    })
                    .when(self.active == Section::Config, |body| {
                        body.child(self.editor.clone())
                    }),
            )
            .children(gpui_component::Root::render_notification_layer(window, cx))
            .children(gpui_component::Root::render_dialog_layer(window, cx))
    }
}

pub fn run(services: Services, autostart: bool, activations: async_channel::Receiver<()>) {
    Application::new().with_assets(icons::Icons).run(move |cx| {
        gpui_component::init(cx);
        gpui_component::Theme::change(gpui_component::ThemeMode::Dark, None, cx);
        let theme = gpui_component::Theme::global_mut(cx);
        theme.font_size = px(16.);
        theme.skeleton = rgb(0x303030).into();
        theme.primary = rgb(0xffffff).into();
        theme.primary_active = rgb(0xf5f5f5).into();
        theme.primary_foreground = rgb(0x101010).into();
        theme.sidebar = rgb(0x111111).into();
        theme.sidebar_foreground = rgb(0xd0d0d0).into();
        theme.sidebar_border = rgb(0x252525).into();
        theme.popover = rgb(0x262626).into();
        theme.popover_foreground = rgb(0xf5f5f5).into();
        theme.table = rgb(0x151515).into();
        theme.table_head = rgb(0x212121).into();
        theme.table_head_foreground = rgb(0xbcbcbc).into();
        // GPUI paints the selection over the cells, including their action buttons.
        theme.table_active = rgba(0x88d9bd18).into();
        theme.table_active_border = rgb(0x30443d).into();
        theme.table_hover = rgb(0x242424).into();
        theme.table_row_border = rgb(0x292929).into();
        theme.border = rgb(0x303030).into();
        cx.set_global(QueryClient::new());
        cx.on_window_closed(|cx| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let bounds = Bounds::centered(None, size(px(1024.), px(720.)), cx);
        let main = cx
            .open_window(
                WindowOptions {
                    focus: !autostart,
                    show: !(autostart && cfg!(windows)),
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: Some(TitlebarOptions {
                        title: Some("".into()),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                |window, cx| {
                    window.set_app_id("kadroskop");
                    let workspace = cx.new(|cx| Workspace::new(services, window, cx));
                    cx.new(|cx| gpui_component::Root::new(workspace, window, cx))
                },
            )
            .expect("Не удалось открыть окно");
        tray::install(main, autostart, cx);
        cx.spawn(async move |cx| {
            while activations.recv().await.is_ok() {
                if main
                    .update(cx, |_, window, _| tray::restore(window))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        if !autostart {
            cx.activate(true);
        }
    });
}
