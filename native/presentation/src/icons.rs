use gpui::{AssetSource, Result, SharedString};
use std::borrow::Cow;

pub struct Icons;

const ICONS: &[(&str, &[u8])] = &[
    ("icons/chevron-down.svg", z_icons::CHEVRON_DOWN.svg()),
    ("icons/check.svg", z_icons::CHECK.svg()),
    ("icons/loader.svg", z_icons::LOADER_CIRCLE.svg()),
    ("icons/close.svg", z_icons::X.svg()),
    ("icons/circle-check.svg", z_icons::CIRCLE_CHECK.svg()),
    ("icons/circle-x.svg", z_icons::CIRCLE_X.svg()),
    ("trash", z_icons::TRASH.svg()),
    ("edit", z_icons::PENCIL.svg()),
    ("eye", z_icons::EYE.svg()),
    ("close", z_icons::X.svg()),
    ("arena", include_bytes!("../icons/arena.svg")),
    ("brand", include_bytes!("../icons/brand.svg")),
    ("overview", z_icons::HOUSE.svg()),
    ("gear", z_icons::SETTINGS.svg()),
    ("tray", z_icons::MINIMIZE_2.svg()),
    ("icons/panel-left-open.svg", z_icons::PANEL_LEFT_OPEN.svg()),
    (
        "icons/panel-left-close.svg",
        z_icons::PANEL_LEFT_CLOSE.svg(),
    ),
    ("panel", z_icons::PANEL_LEFT.svg()),
    ("cpu", z_icons::CPU.svg()),
    ("gpu", z_icons::GPU.svg()),
    ("ram", z_icons::MEMORY_STICK.svg()),
    ("capture", z_icons::CHART_NO_AXES_COMBINED.svg()),
    ("keyboard", z_icons::KEYBOARD.svg()),
    ("settings", z_icons::SLIDERS_HORIZONTAL.svg()),
    ("compare", z_icons::ARROW_LEFT_RIGHT.svg()),
    ("history", z_icons::ROTATE_CCW_CLOCK.svg()),
    ("activity", z_icons::ACTIVITY.svg()),
    ("help", z_icons::CIRCLE_QUESTION_MARK.svg()),
    ("right", z_icons::ARROW_RIGHT.svg()),
    ("left", z_icons::ARROW_LEFT.svg()),
    ("down", z_icons::CHEVRON_DOWN.svg()),
    ("up", z_icons::CHEVRON_UP.svg()),
    ("save", z_icons::SAVE.svg()),
    ("refresh", z_icons::REFRESH_CW.svg()),
    ("play", z_icons::PLAY.svg()),
    ("copy", z_icons::COPY.svg()),
    ("checked", z_icons::CIRCLE_CHECK.svg()),
    ("unchecked", z_icons::CIRCLE.svg()),
    ("undo", z_icons::UNDO_2.svg()),
    ("palette", z_icons::PALETTE.svg()),
    ("monitor", z_icons::MONITOR.svg()),
];

impl AssetSource for Icons {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(ICONS
            .iter()
            .find(|(name, _)| *name == path)
            .map(|(_, data)| Cow::Borrowed(*data)))
    }
    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(ICONS
            .iter()
            .filter(|(name, _)| name.starts_with(path))
            .map(|(name, _)| (*name).into())
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use resvg::{tiny_skia, usvg};

    #[test]
    fn icons_render_at_button_size() {
        for &(name, bytes) in ICONS {
            let tree = usvg::Tree::from_data(bytes, &Default::default()).unwrap();
            let mut canvas = tiny_skia::Pixmap::new(16, 16).unwrap();
            let scale = 16. / tree.size().width();
            resvg::render(
                &tree,
                tiny_skia::Transform::from_scale(scale, scale),
                &mut canvas.as_mut(),
            );
            assert!(canvas.pixels().iter().any(|p| p.alpha() > 0), "{name}");
        }
    }
}
