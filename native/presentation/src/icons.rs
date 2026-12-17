use gpui::{AssetSource, Result, SharedString};
use std::borrow::Cow;

pub struct Icons;

const ICONS: &[(&str, &[u8])] = &[
    ("overview", include_bytes!("../icons/overview.svg")),
    ("capture", include_bytes!("../icons/capture.svg")),
    ("settings", include_bytes!("../icons/settings.svg")),
    ("compare", include_bytes!("../icons/compare.svg")),
    ("activity", include_bytes!("../icons/activity.svg")),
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
