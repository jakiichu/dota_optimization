use super::{Document, LoadConfig};
use domain::settings::{Draft, SETTINGS};
use std::{io, sync::Arc};
#[derive(Clone)]
pub struct EditSession {
    load: LoadConfig,
    document: Option<Arc<dyn Document>>,
    changes: Draft,
}

impl EditSession {
    pub fn new(load: LoadConfig) -> Self {
        Self {
            load,
            document: None,
            changes: Draft::new(),
        }
    }
    fn base(&self, key: &str) -> Option<&str> {
        self.document.as_ref()?.values().get(key)?.as_deref()
    }
    pub fn value(&self, key: &str) -> Option<&str> {
        self.changes
            .get(key)
            .map(|v| v.as_deref())
            .unwrap_or_else(|| self.base(key))
    }
    pub fn set(&mut self, key: &'static str, value: Option<String>) -> Result<(), &'static str> {
        let setting = SETTINGS
            .iter()
            .find(|s| s.key == key)
            .ok_or("Неизвестная настройка")?;
        let value = value
            .map(|v| setting.parse_input(&v).ok_or("Недопустимое значение"))
            .transpose()?;
        if value.as_deref() == self.base(key) {
            self.changes.remove(key);
        } else {
            self.changes.insert(key, value);
        }
        Ok(())
    }
    pub fn count(&self) -> usize {
        self.changes.len()
    }
    pub fn can_save(&self) -> bool {
        self.document.is_some() && self.count() > 0
    }
    pub fn reset(&mut self) {
        self.changes.clear();
    }
    pub fn refresh(&mut self) -> io::Result<()> {
        self.document = None;
        let doc = (self.load)()?;
        self.changes
            .retain(|key, value| doc.values().get(key).and_then(Option::as_ref) != value.as_ref());
        self.document = Some(doc);
        Ok(())
    }
    pub fn save(&mut self) -> io::Result<()> {
        if self.changes.is_empty() {
            return Ok(());
        }
        let doc = self
            .document
            .take()
            .ok_or_else(|| io::Error::other("Сначала найдите игру"))?;
        self.document = Some(doc.save(self.changes.clone())?);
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
        fn save(&self, _: Draft) -> io::Result<Arc<dyn Document>> {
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
    fn refresh_reconciles_pending_edits() {
        let mut editor = session();
        editor.set("fps_max", Some("120".into())).unwrap();
        editor.refresh().unwrap();
        assert_eq!(editor.count(), 0);
        editor.set("fps_max", None).unwrap();
        assert_eq!(editor.value("fps_max"), None);
        editor.reset();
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
    fn rejects_invalid_changes_without_ui() {
        let mut editor = session();
        assert!(editor.set("r_grass_quality", Some("9".into())).is_err());
        assert!(editor.set("unknown", None).is_err());
        assert_eq!(editor.count(), 0);
    }
}
