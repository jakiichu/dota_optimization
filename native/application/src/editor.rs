use super::{Document, LoadConfig};
use domain::settings::{Draft, Optimization, SETTINGS};
use std::{io, sync::Arc};
#[derive(Clone)]
pub struct EditSession {
    load: LoadConfig,
    document: Option<Arc<dyn Document>>,
    changes: Draft,
    minimal: Option<bool>,
    mode: Option<Optimization>,
}

impl EditSession {
    pub fn new(load: LoadConfig) -> Self {
        Self {
            load,
            document: None,
            changes: Draft::new(),
            minimal: None,
            mode: None,
        }
    }
    pub fn saved(&self, key: &str) -> Option<&str> {
        self.document.as_ref()?.values().get(key)?.as_deref()
    }
    pub fn value(&self, key: &str) -> Option<&str> {
        self.changes
            .get(key)
            .map(|v| v.as_deref())
            .unwrap_or_else(|| self.saved(key))
    }
    pub fn set(&mut self, key: &'static str, value: Option<String>) -> Result<(), &'static str> {
        let setting = SETTINGS
            .iter()
            .find(|s| s.key == key)
            .ok_or("Неизвестная настройка")?;
        let value = value
            .map(|v| setting.parse_input(&v).ok_or("Недопустимое значение"))
            .transpose()?;
        if value.as_deref() == self.saved(key) {
            self.changes.remove(key);
        } else {
            self.changes.insert(key, value);
        }
        Ok(())
    }
    pub fn changed(&self, key: &str) -> bool {
        self.changes.contains_key(key)
    }
    pub fn optimization(&self) -> Optimization {
        self.mode.unwrap_or_else(|| self.saved_optimization())
    }
    pub fn saved_optimization(&self) -> Optimization {
        self.document
            .as_ref()
            .map(|d| d.optimization())
            .unwrap_or_default()
    }
    pub fn select_optimization(&mut self, mode: Optimization) {
        if self.loaded() {
            self.mode = (mode != self.saved_optimization()).then_some(mode);
        }
    }
    pub fn optimization_changed(&self) -> bool {
        self.mode.is_some()
    }

    pub fn minimal_effects(&self) -> bool {
        self.minimal.unwrap_or_else(|| {
            self.document
                .as_ref()
                .is_some_and(|doc| doc.minimal_effects())
        })
    }
    pub fn effects_changed(&self) -> bool {
        self.minimal.is_some()
    }
    pub fn toggle_effects(&mut self) {
        if let Some(doc) = &self.document {
            let next = !self.minimal_effects();
            self.minimal = (next != doc.minimal_effects()).then_some(next);
        }
    }
    pub fn loaded(&self) -> bool {
        self.document.is_some()
    }
    pub fn interface_count(&self) -> usize {
        self.changes
            .keys()
            .filter(|key| !matches!(**key, "fps_max" | "fps_max_ui" | Optimization::MODELS))
            .count()
            + usize::from(self.effects_changed())
    }
    pub fn count(&self) -> usize {
        self.changes.len()
            + usize::from(self.effects_changed())
            + usize::from(self.optimization_changed())
    }
    pub fn can_save(&self) -> bool {
        self.document.is_some() && self.count() > 0
    }
    pub fn undo(&mut self, key: &str) {
        self.changes.remove(key);
    }
    pub fn reset(&mut self) {
        self.changes.clear();
        self.mode = None;
        self.minimal = None;
    }
    pub fn refresh(&mut self) -> io::Result<()> {
        self.document = None;
        let doc = (self.load)()?;
        self.changes
            .retain(|key, value| doc.values().get(key).and_then(Option::as_ref) != value.as_ref());
        if self.minimal == Some(doc.minimal_effects()) {
            self.minimal = None;
        }
        if self.mode == Some(doc.optimization()) {
            self.mode = None;
        }
        self.document = Some(doc);
        Ok(())
    }
    pub fn save(&mut self) -> io::Result<()> {
        if self.count() == 0 {
            return Ok(());
        }
        let minimal = self.minimal_effects();
        let mode = self.optimization();
        let doc = self
            .document
            .take()
            .ok_or_else(|| io::Error::other("Сначала найдите игру"))?;
        self.document = Some(doc.save(self.changes.clone(), minimal, mode)?);
        self.reset();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct ReadOnly(Draft);
    impl Document for ReadOnly {
        fn values(&self) -> &Draft {
            &self.0
        }
        fn minimal_effects(&self) -> bool {
            false
        }
        fn optimization(&self) -> Optimization {
            Optimization::Off
        }
        fn save(&self, _: Draft, _: bool, _: Optimization) -> io::Result<Arc<dyn Document>> {
            Err(io::ErrorKind::PermissionDenied.into())
        }
    }

    fn session() -> EditSession {
        EditSession::new(|| {
            Ok(Arc::new(ReadOnly(Draft::from([(
                "fps_max",
                Some("120".into()),
            )]))))
        })
    }

    #[test]
    fn mode_switch_is_one_draft_edit_and_keeps_manual_settings() {
        let mut editor = session();
        editor.refresh().unwrap();
        editor.set("fps_max", Some("144".into())).unwrap();
        editor.select_optimization(Optimization::Light);
        editor.select_optimization(Optimization::Aggressive);
        assert_eq!(editor.count(), 2);
        assert_eq!(editor.value("fps_max"), Some("144"));
        editor.select_optimization(Optimization::Off);
        assert_eq!(editor.count(), 1);
        editor.select_optimization(Optimization::Light);
        editor.reset();
        assert_eq!(editor.optimization(), Optimization::Off);
        assert_eq!(editor.count(), 0);
    }
    #[test]
    fn refresh_reconciles_pending_edits() {
        let mut editor = session();
        editor.set("fps_max", Some("120".into())).unwrap();
        editor.refresh().unwrap();
        assert_eq!(editor.count(), 0);
        editor.set("fps_max", None).unwrap();
        assert_eq!(editor.value("fps_max"), None);
        assert!(editor.changed("fps_max"));
        editor.reset();
        assert!(!editor.changed("fps_max"));
        assert_eq!(editor.value("fps_max"), Some("120"));
    }

    #[test]
    fn failed_write_keeps_draft_until_reload() {
        let mut editor = session();
        editor.refresh().unwrap();
        editor.set("fps_max", Some("144".into())).unwrap();
        assert!(editor.save().is_err());
        assert!(!editor.can_save());
        editor.refresh().unwrap();
        assert!(editor.can_save());
        assert_eq!(editor.value("fps_max"), Some("144"));
    }

    #[test]
    fn legacy_setting_can_only_be_removed_or_restored() {
        let mut editor = EditSession::new(|| {
            Ok(Arc::new(ReadOnly(Draft::from([(
                "r_ssao",
                Some("1".into()),
            )]))))
        });
        editor.refresh().unwrap();
        assert!(editor.set("r_ssao", Some("0".into())).is_err());
        editor.set("fps_max", Some("120".into())).unwrap();
        editor.set("r_ssao", None).unwrap();
        assert_eq!(editor.value("r_ssao"), None);
        assert_eq!(editor.saved("r_ssao"), Some("1"));
        editor.undo("r_ssao");
        assert_eq!(editor.value("r_ssao"), Some("1"));
        assert_eq!(editor.count(), 1);
    }

    #[test]
    fn effects_toggle_is_independent_of_manual_edits() {
        let mut editor = session();
        editor.refresh().unwrap();
        editor.set("fps_max", Some("144".into())).unwrap();
        editor.toggle_effects();
        assert_eq!(editor.count(), 2);
        editor.toggle_effects();
        assert_eq!(editor.count(), 1);
        assert_eq!(editor.value("fps_max"), Some("144"));
        editor.toggle_effects();
        editor.reset();
        assert!(!editor.minimal_effects());
    }

    #[test]
    fn rejects_invalid_changes_without_ui() {
        let mut editor = session();
        assert!(editor.set("r_grass_quality", Some("9".into())).is_err());
        assert!(editor.set("unknown", None).is_err());
        assert_eq!(editor.count(), 0);
    }
}
