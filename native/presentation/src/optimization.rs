use application::{
    LoadConfig,
    video::{VideoFile, VideoStore},
};
use domain::{settings::Optimization, video::Preset};

pub(super) struct Summary {
    pub mode: Option<Optimization>,
    pub fps: String,
    pub models: &'static str,
    pub graphics: &'static str,
    pub profile: Option<String>,
    pub error: Option<String>,
}

pub(super) fn profile(files: &[VideoFile]) -> Option<&VideoFile> {
    if let [only] = files {
        return Some(only);
    }
    let mut recent = files
        .iter()
        .filter(|file| file.profile.as_ref().is_some_and(|p| p.recent));
    let first = recent.next()?;
    recent.next().is_none().then_some(first)
}

fn models(mode: Optimization, manual: Option<&str>) -> &'static str {
    match manual.or_else(|| mode.override_for(Optimization::MODELS)) {
        Some("0") => "Отключены",
        Some("1") => "Включены",
        _ => "Как в игре",
    }
}

impl Summary {
    pub fn read(load: LoadConfig, video: VideoStore) -> Self {
        let mut summary = Self {
            mode: None,
            fps: "—".into(),
            models: "—",
            graphics: "Нет video.txt",
            profile: None,
            error: None,
        };
        match load() {
            Ok(doc) => {
                let mode = doc.optimization();
                let saved = |key: &str| doc.values().get(key).and_then(Option::as_deref);
                summary.mode = Some(mode);
                summary.fps = match saved("fps_max") {
                    Some("0") => "Без лимита".into(),
                    Some(v) => format!("{v} FPS"),
                    None => "Как в игре".into(),
                };
                summary.models = models(mode, saved(Optimization::MODELS));
            }
            Err(e) => summary.error = Some(e.to_string()),
        }
        match (video.scan)() {
            Err(_) => summary.graphics = "Ошибка чтения",
            Ok(files) => {
                if let Some(file) = profile(&files) {
                    summary.profile = Some(
                        file.profile
                            .as_ref()
                            .map(|p| &p.name)
                            .filter(|s| !s.is_empty())
                            .unwrap_or(&file.label)
                            .clone(),
                    );
                    summary.graphics = match &file.config {
                        Err(_) => "Ошибка чтения",
                        Ok(cfg) => cfg.matching_preset().map_or("Свои настройки", Preset::name),
                    };
                } else if !files.is_empty() {
                    summary.graphics = "Профиль не определён";
                }
            }
        }
        summary
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn manual_models_override_aggressive_default() {
        assert_eq!(models(Optimization::Aggressive, None), "Отключены");
        assert_eq!(models(Optimization::Aggressive, Some("1")), "Включены");
        assert_eq!(models(Optimization::Light, None), "Как в игре");
    }
}
