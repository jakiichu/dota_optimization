use domain::video::{Changes, OptionSpec, Preset, VideoConfig};
use std::{collections::BTreeMap, io, path::PathBuf};

#[derive(Clone)]
pub struct VideoFile {
    pub profile: Option<crate::steam::Profile>,
    pub label: String,
    pub path: PathBuf,
    pub config: Result<VideoConfig, String>,
}

#[derive(Clone, Copy)]
pub struct VideoStore {
    pub scan: fn() -> io::Result<Vec<VideoFile>>,
    pub save: fn(&VideoFile, &Changes) -> io::Result<VideoConfig>,
}

pub struct PresetEntry<'a> {
    pub spec: &'static OptionSpec,
    pub target: &'static str,
    pub current: Option<&'a str>,
}

impl PresetEntry<'_> {
    pub fn differs(&self) -> bool {
        self.current
            .is_some_and(|value| !self.spec.matches(value, self.target))
    }
}

#[derive(Clone)]
pub struct VideoSession {
    store: VideoStore,
    files: Vec<VideoFile>,
    selected: Option<usize>,
    edits: Changes,
    previous: Changes,
    before_preset: BTreeMap<&'static str, Option<String>>,
}

#[derive(Clone)]
pub struct TestedVideo {
    pub path: PathBuf,
    pub original: String,
    pub preset: Option<Preset>,
}

impl VideoSession {
    pub fn save_tested(&mut self, tested: &TestedVideo, preset: Preset) -> io::Result<()> {
        self.refresh()?;
        let mut active = self
            .files
            .iter()
            .enumerate()
            .filter(|(_, f)| f.profile.as_ref().is_some_and(|p| p.recent));
        let changed = || io::Error::other("Аккаунт или графика изменились. Повторите сравнение.");
        let (index, file) = active.next().ok_or_else(changed)?;
        if active.next().is_some()
            || file.path != tested.path
            || file.config.as_ref().map_err(|_| changed())?.original() != tested.original
        {
            return Err(changed());
        }
        self.select(index);
        self.apply_preset(preset);
        self.save()
    }

    pub fn new(store: VideoStore) -> Self {
        Self {
            store,
            files: vec![],
            selected: None,
            edits: Changes::new(),
            previous: Changes::new(),
            before_preset: BTreeMap::new(),
        }
    }

    pub fn files(&self) -> &[VideoFile] {
        &self.files
    }
    pub fn current(&self) -> Option<&VideoFile> {
        self.files.get(self.selected?)
    }
    pub fn changes(&self) -> &Changes {
        &self.edits
    }
    pub fn reset(&mut self) {
        self.edits.clear();
        self.before_preset.clear();
    }
    pub fn undo(&mut self, key: &str) {
        self.edits.remove(key);
        self.before_preset.remove(key);
    }

    pub fn refresh(&mut self) -> io::Result<()> {
        if !self.edits.is_empty() {
            return Err(io::Error::other(
                "Сохраните или отмените правки видео перед поиском",
            ));
        }
        let files = (self.store.scan)()?;
        let selected = self
            .current()
            .and_then(|old| files.iter().position(|f| f.path == old.path));
        let unchanged = selected.is_some_and(|i| {
            fn text(file: &VideoFile) -> Option<&str> {
                file.config.as_ref().ok().map(VideoConfig::original)
            }
            text(&files[i]) == self.current().and_then(text)
        });
        if !unchanged {
            self.previous.clear();
        }
        self.selected = selected.or_else(|| {
            if files.len() == 1 {
                return Some(0);
            }
            let mut recent = files
                .iter()
                .enumerate()
                .filter(|(_, file)| file.profile.as_ref().is_some_and(|p| p.recent));
            let (index, _) = recent.next()?;
            recent.next().is_none().then_some(index)
        });
        self.before_preset.clear();
        self.files = files;
        Ok(())
    }

    pub fn select(&mut self, index: usize) {
        if self.edits.is_empty() && index < self.files.len() && Some(index) != self.selected {
            self.selected = Some(index);
            self.before_preset.clear();
            self.previous.clear();
        }
    }

    pub fn value(&self, key: &str) -> Option<&str> {
        self.edits
            .get(key)
            .map(String::as_str)
            .or_else(|| self.current()?.config.as_ref().ok()?.get(key))
    }

    pub fn fsr_available(&self) -> bool {
        self.value("setting.mat_viewportscale")
            .and_then(|v| v.parse::<f64>().ok())
            .is_some_and(|scale| scale > 0. && scale <= 1.)
            && matches!(
                self.value("setting.useadvanced"),
                None | Some("0" | "1" | "false" | "true")
            )
    }

    pub fn set(&mut self, spec: &'static OptionSpec, choice: &str) {
        let Some(old) = self
            .current()
            .and_then(|f| f.config.as_ref().ok())
            .and_then(|c| c.get(spec.key))
        else {
            return;
        };
        let enable_fsr = spec.key == "setting.r_dota_fsr_upsample" && matches!(choice, "1" | "2");
        if enable_fsr && (!self.fsr_available() || !spec.supported(old)) {
            return;
        }
        if spec.matches(old, choice) {
            self.undo(spec.key);
        } else if let Some(value) = spec.encode(old, choice) {
            self.before_preset.remove(spec.key);
            self.edits.insert(spec.key, value);
        }
        if enable_fsr {
            for option in domain::video::OPTIONS {
                match option.key {
                    "setting.mat_viewportscale"
                        if self
                            .value(option.key)
                            .is_some_and(|v| option.matches(v, "1")) =>
                    {
                        self.set(option, "0.99")
                    }
                    "setting.useadvanced"
                        if matches!(self.value(option.key), Some("0" | "false")) =>
                    {
                        self.set(option, "1")
                    }
                    _ => {}
                }
            }
        }
    }

    pub fn preset_preview(&self, preset: Preset) -> impl Iterator<Item = PresetEntry<'_>> {
        let config = self.current().and_then(|file| file.config.as_ref().ok());
        preset.settings().map(move |(spec, target)| {
            let current = config
                .and_then(|cfg| cfg.get(spec.key))
                .filter(|old| spec.supported(old))
                .map(|old| self.edits.get(spec.key).map_or(old, String::as_str));
            PresetEntry {
                spec,
                target,
                current,
            }
        })
    }

    pub fn apply_preset(&mut self, preset: Preset) {
        let changes: Vec<_> = self
            .preset_preview(preset)
            .filter(PresetEntry::differs)
            .map(|entry| (entry.spec, entry.target))
            .collect();
        if changes.is_empty() {
            return;
        }
        // Only roll back keys touched by this preset. Later manual choices take priority.
        self.before_preset.clear();
        for (spec, target) in changes {
            let prior = self.edits.get(spec.key).cloned();
            self.set(spec, target);
            self.before_preset.insert(spec.key, prior);
        }
    }

    pub fn can_undo_preset(&self) -> bool {
        !self.before_preset.is_empty()
    }

    pub fn undo_preset(&mut self) {
        for (key, previous) in std::mem::take(&mut self.before_preset) {
            if let Some(value) = previous {
                self.edits.insert(key, value);
            } else {
                self.edits.remove(key);
            }
        }
    }

    pub fn can_restore(&self) -> bool {
        self.edits.is_empty() && !self.previous.is_empty()
    }

    pub fn restore_draft(&mut self) {
        if self.can_restore() {
            self.before_preset.clear();
            self.edits.clone_from(&self.previous);
        }
    }

    pub fn save(&mut self) -> io::Result<()> {
        if self.edits.is_empty() {
            return Ok(());
        }
        let index = self
            .selected
            .ok_or_else(|| io::Error::other("Выберите профиль"))?;
        let file = &mut self.files[index];
        let cfg = file
            .config
            .as_ref()
            .map_err(|e| io::Error::other(e.clone()))?;
        let before = self
            .edits
            .keys()
            .filter_map(|&k| cfg.get(k).map(|v| (k, v.to_owned())))
            .collect();
        let saved = (self.store.save)(file, &self.edits)?;
        file.config = Ok(saved);
        self.previous = before;
        self.reset();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use domain::video::OPTIONS;

    fn session() -> VideoSession {
        let mut session = VideoSession::new(VideoStore {
            scan: || {
                Ok(["1", "2"]
                    .into_iter()
                    .map(|name| VideoFile {
                        profile: None,
                        label: name.into(),
                        path: name.into(),
                        config: Ok(VideoConfig::parse(
                            r#""video.cfg" { "setting.mat_viewportscale" "0.982456" }"#.into(),
                        )
                        .unwrap()),
                    })
                    .collect())
            },
            save: |file, changes| {
                file.config
                    .as_ref()
                    .unwrap()
                    .edit(changes)
                    .map_err(io::Error::other)
            },
        });
        session.refresh().unwrap();
        session
    }
    #[test]
    fn tested_preset_checks_account_file_and_draft_before_saving() {
        let mut v = session();
        v.store.scan = || {
            let mut files = session().files;
            files[1].profile = Some(crate::steam::Profile {
                recent: true,
                ..Default::default()
            });
            Ok(files)
        };
        v.refresh().unwrap();
        let file = v.current().unwrap();
        let mut tested = TestedVideo {
            path: file.path.clone(),
            original: file.config.as_ref().unwrap().original().into(),
            preset: None,
        };
        let preset = Preset::Performance;
        v.set(&OPTIONS[0], "0.85");
        assert!(v.save_tested(&tested, preset).is_err());
        assert_eq!(v.value(OPTIONS[0].key), Some("0.85"));
        v.reset();
        tested.path = "1".into();
        assert!(v.save_tested(&tested, preset).is_err());
        tested.path = "2".into();
        tested.original.push(' ');
        assert!(v.save_tested(&tested, preset).is_err());
        tested.original.pop();
        v.save_tested(&tested, preset).unwrap();
        assert_eq!(v.value(OPTIONS[0].key), Some("0.75"));
        v.restore_draft();
        assert_eq!(v.value(OPTIONS[0].key), Some("0.982456"));
    }

    #[test]
    fn fsr_enables_advanced_and_only_reduces_full_scale() {
        let mut v = session();
        let fsr = OPTIONS
            .iter()
            .find(|s| s.key == "setting.r_dota_fsr_upsample")
            .unwrap();
        let scale = "setting.mat_viewportscale";
        v.files[0].config = Ok(VideoConfig::parse(
            r#""video.cfg" {
            "setting.mat_viewportscale" "1.000000"
            "setting.useadvanced" "false"
            "setting.r_dota_fsr_upsample" "0"
            "setting.r_dota_fxaa" "true"
        }"#
            .into(),
        )
        .unwrap());
        v.select(0);
        v.set(fsr, "2");
        assert_eq!(v.value(scale), Some("0.99"));
        assert_eq!(v.value("setting.useadvanced"), Some("true"));
        assert_eq!(v.changes().len(), 3);
        v.save().unwrap();
        assert_eq!(v.value(fsr.key), Some("2"));
        v.set(&OPTIONS[0], "0.85");
        v.set(fsr, "1");
        assert_eq!(v.value(scale), Some("0.85"));
        v.set(fsr, "0");
        assert_eq!(v.value(scale), Some("0.85"));
        v.reset();
        assert_eq!(v.value(fsr.key), Some("2"));
        assert_eq!(v.value(scale), Some("0.99"));
    }

    #[test]
    fn competitive_enables_advanced_for_recent_account_only() {
        let mut v = session();
        v.store.scan = || {
            let mut files = session().files;
            files[1].profile = Some(crate::steam::Profile {
                recent: true,
                ..Default::default()
            });
            files[1].config=Ok(VideoConfig::parse(r#""video.cfg" { "setting.useadvanced" "0" "setting.mat_viewportscale" "1" "setting.cl_globallight_shadow_mode" "2" "setting.cl_particle_fallback_base" "0" }"#.into()).unwrap());
            Ok(files)
        };
        v.refresh().unwrap();
        assert_eq!(v.current().unwrap().label, "2");
        v.apply_preset(Preset::Competitive);
        v.save().unwrap();
        let cfg = v.current().unwrap().config.as_ref().unwrap();
        for (key, value) in [
            ("setting.useadvanced", "1"),
            ("setting.mat_viewportscale", "0.99"),
            ("setting.cl_globallight_shadow_mode", "0"),
            ("setting.cl_particle_fallback_base", "4"),
        ] {
            assert_eq!(cfg.get(key), Some(value));
        }
        assert_eq!(
            v.files[0]
                .config
                .as_ref()
                .unwrap()
                .get("setting.mat_viewportscale"),
            Some("0.982456")
        );
        v.restore_draft();
        assert_eq!(v.changes()["setting.useadvanced"], "0");
    }
    #[test]
    fn isolated_draft_and_precise_rollback() {
        let mut session = session();
        assert!(session.current().is_none());
        session.select(1);
        session.set(&OPTIONS[0], "0.85");
        session.select(0);
        assert!(session.refresh().is_err());
        assert_eq!(session.current().unwrap().label, "2");
        session.save().unwrap();
        session.restore_draft();
        assert_eq!(session.changes()[OPTIONS[0].key], "0.982456");
        session.save().unwrap();
        session.select(0);
        assert!(!session.can_restore());
        assert_eq!(
            session
                .current()
                .unwrap()
                .config
                .as_ref()
                .unwrap()
                .get(OPTIONS[0].key),
            Some("0.982456")
        );
    }

    #[test]
    fn preview_respects_partial_profile_and_existing_formats() {
        let mut session = session();
        session.apply_preset(Preset::Performance);
        assert!(session.changes().is_empty());
        session.files[0].config = Ok(VideoConfig::parse(
            r#""video.cfg" {
            "setting.mat_viewportscale" "1.000000"
            "setting.dota_cheap_water" "false"
            "setting.r_ssao" "true"
            "setting.r_grass_quality" "99"
            "setting.mat_vsync" "1"
            "setting.r_dota_fsr_upsample" "2"
        }"#
            .into(),
        )
        .unwrap());
        session.select(0);
        let preview = session.preset_preview(Preset::Performance);
        assert_eq!(preview.filter(PresetEntry::differs).count(), 3);
        session.apply_preset(Preset::Performance);
        assert_eq!(
            *session.changes(),
            Changes::from([
                ("setting.mat_viewportscale", "0.75".into()),
                ("setting.dota_cheap_water", "true".into()),
                ("setting.r_ssao", "false".into()),
            ])
        );
        assert_eq!(
            session
                .current()
                .unwrap()
                .config
                .as_ref()
                .unwrap()
                .get("setting.r_ssao"),
            Some("true")
        );
        assert!(
            !session
                .preset_preview(Preset::Performance)
                .any(|e| e.differs())
        );
        session.apply_preset(Preset::Quality);
        assert!(session.changes().is_empty());
        session.undo_preset();
        assert_eq!(session.changes().len(), 3);
        session.save().unwrap();
        assert!(!session.can_undo_preset());
        session.restore_draft();
        assert_eq!(session.changes()["setting.mat_viewportscale"], "1.000000");
        assert_eq!(session.changes()["setting.r_ssao"], "true");
    }

    #[test]
    fn undo_preset_restores_draft_but_keeps_later_manual_changes() {
        let mut session = session();
        session.files[0].config = Ok(VideoConfig::parse(
            r#""video.cfg" {
            "setting.mat_viewportscale" "1"
            "setting.r_grass_quality" "3"
            "setting.mat_vsync" "1"
        }"#
            .into(),
        )
        .unwrap());
        session.select(0);
        let spec = |key| OPTIONS.iter().find(|s| s.key == key).unwrap();
        session.set(spec("setting.mat_viewportscale"), "0.85");
        session.set(spec("setting.mat_vsync"), "0");
        session.apply_preset(Preset::Competitive);
        assert_eq!(session.changes()["setting.mat_vsync"], "0");
        session.apply_preset(Preset::Competitive);
        session.set(spec("setting.r_grass_quality"), "2");
        session.undo_preset();
        assert_eq!(session.changes()["setting.mat_viewportscale"], "0.85");
        assert_eq!(session.changes()["setting.r_grass_quality"], "2");
        assert_eq!(session.changes()["setting.mat_vsync"], "0");
        session.apply_preset(Preset::Performance);
        session.reset();
        session.undo_preset();
        assert!(session.changes().is_empty());
    }

    #[test]
    fn failed_write_preserves_video_draft() {
        let mut session = session();
        session.select(0);
        session.set(&OPTIONS[0], "0.75");
        session.store.save = |_, _| Err(io::ErrorKind::PermissionDenied.into());
        assert!(session.save().is_err());
        assert_eq!(session.changes().len(), 1);
        assert!(!session.can_restore());
    }
}
