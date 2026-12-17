mod config;
mod icons;
use application::Services;
mod monitor;
mod sidebar;

use gpui::{prelude::*, *};
use gpui_query::{QueryClient, QueryResource, use_query};
use sidebar::Section;

struct Workspace {
    services: Services,
    active: Section,
    editor: Entity<config::Editor>,
    monitor: Option<Entity<monitor::Monitor>>,
    machine: Entity<QueryResource<domain::Machine, ()>>,
    _machine_subscription: Subscription,
    expanded: bool,
}

fn skeleton(width: f32, height: f32) -> Div {
    div()
        .flex_none()
        .w(relative(width))
        .h(px(height))
        .rounded_md()
        .bg(rgb(0x282828))
}

impl Workspace {
    fn new(services: Services, cx: &mut Context<Self>) -> Self {
        let executor = cx.background_executor().clone();
        let (machine, subscription) = use_query(
            "machine",
            move |_| executor.spawn(async move { (services.detect_machine)().ok_or(()) }),
            cx,
        );
        Self {
            services,
            active: Section::Config,
            editor: cx.new(|cx| config::Editor::new(services.load_config, cx)),
            monitor: None,
            machine,
            _machine_subscription: subscription,
            expanded: false,
        }
    }

    fn select(&mut self, section: Section, cx: &mut Context<Self>) {
        self.active = section;
        self.monitor = (section == Section::Sensors)
            .then(|| cx.new(|cx| monitor::Monitor::new((self.services.open_sensors)(), cx)));
        cx.notify();
    }
}

impl Render for Workspace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .size_full()
            .bg(rgb(0x0a0a0a))
            .text_color(rgb(0xf5f5f5))
            .child(self.sidebar(cx))
            .child(
                div()
                    .id("content")
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_y_scroll()
                    .p_8()
                    .child(div().mb_3().text_2xl().child(self.active.label()))
                    .children(self.monitor.clone())
                    .when(self.active == Section::Config, |body| {
                        body.child(self.editor.clone())
                    }),
            )
    }
}

pub fn run(services: Services) {
    Application::new().with_assets(icons::Icons).run(move |cx| {
        cx.set_global(QueryClient::new());
        cx.on_window_closed(|cx| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let bounds = Bounds::centered(None, size(px(1024.), px(720.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |_, cx| cx.new(|cx| Workspace::new(services, cx)),
        )
        .expect("Не удалось открыть окно");
        cx.activate(true);
    });
}
