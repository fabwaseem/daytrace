// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Shared state: which database is open, the recorder, and where files live.

use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLock};

use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::db::{Db, Key};
use crate::error::{AppError, Result};
use crate::recorder::Recorder;
use crate::settings::Settings;
use crate::vault::{self, Vault};
use crate::{source, tray};

const DB_FILE: &str = "daytrace.db";
const POINTER: &str = "location.json";

#[derive(Serialize, Deserialize)]
struct Pointer {
    folder: PathBuf,
}

struct Open {
    db: Arc<Db>,
    recorder: Recorder,
    path: PathBuf,
}

pub struct AppState {
    /// Fixed folder that remembers where the data is.
    home: PathBuf,
    vault: Vault,
    open: RwLock<Option<Open>>,
    /// Why the data could not be opened, if it could not.
    problem: RwLock<Option<AppError>>,
    sample: RwLock<Option<Arc<Db>>>,
    settings: RwLock<Settings>,
    /// The screen to show when the window opens next.
    pub next_view: RwLock<Option<&'static str>>,
}

pub fn now() -> i64 {
    jiff::Timestamp::now().as_millisecond()
}

fn read<T>(l: &RwLock<T>) -> std::sync::RwLockReadGuard<'_, T> {
    l.read().unwrap_or_else(PoisonError::into_inner)
}

fn write<T>(l: &RwLock<T>) -> std::sync::RwLockWriteGuard<'_, T> {
    l.write().unwrap_or_else(PoisonError::into_inner)
}

impl AppState {
    pub fn new(default_home: PathBuf) -> Self {
        // A second profile for development and tests: its own folder and key.
        let (home, scope) = match std::env::var("DAYTRACE_DATA_DIR") {
            Ok(dir) if !dir.is_empty() => (PathBuf::from(&dir), dir),
            _ => (default_home, String::new()),
        };
        Self {
            home,
            vault: Vault::new(&scope),
            open: RwLock::new(None),
            problem: RwLock::new(None),
            sample: RwLock::new(None),
            settings: RwLock::new(Settings::default()),
            next_view: RwLock::new(None),
        }
    }

    fn data_path(&self) -> PathBuf {
        std::fs::read_to_string(self.home.join(POINTER))
            .ok()
            .and_then(|t| serde_json::from_str::<Pointer>(&t).ok())
            .map_or_else(|| self.home.clone(), |p| p.folder)
            .join(DB_FILE)
    }

    /// Opens the data at start. A failure is kept and shown, not fatal.
    pub fn start(&self, app: &AppHandle) {
        if let Err(e) = self.try_start(app) {
            tracing::error!("could not open the data: {e}");
            *write(&self.problem) = Some(e);
        }
    }

    fn try_start(&self, app: &AppHandle) -> Result<()> {
        std::fs::create_dir_all(&self.home)?;
        let path = self.data_path();
        let folder_missing = path.parent().is_some_and(|p| !p.exists());
        if folder_missing {
            return Err(AppError::invalid(format!(
                "The data folder {} is not available. Connect the drive it is on, then restart Daytrace.",
                path.parent().unwrap_or(&path).display()
            )));
        }
        let key = match (self.vault.load_key()?, path.exists()) {
            (Some(k), _) => k,
            (None, true) => return Err(AppError::KeyMissing),
            (None, false) => {
                let k = vault::new_key()?;
                self.vault.save_key(&k)?;
                k
            }
        };
        self.open_with(app, path, &key)
    }

    fn open_with(&self, app: &AppHandle, path: PathBuf, key: &Key) -> Result<()> {
        let db = Arc::new(Db::open(&path, key)?);
        let settings: Settings = db.setting("settings")?.unwrap_or_default();
        let t = now();
        db.close_stale_focus(t)?;
        if settings.retention_days > 0 {
            db.apply_retention(t - settings.retention_days * 86_400_000)?;
        }
        *write(&self.settings) = settings.clone();
        let recorder = Recorder::new(
            db.clone(),
            source::from_env(),
            settings,
            TimeZone::system(),
        )?;
        let handle = app.clone();
        recorder.spawn(move |status, notices, saved| {
            tray::on_tick(&handle, status, notices);
            if saved && let Some(w) = handle.get_webview_window("main") {
                let _ = w.emit("status", status);
            }
        });
        *write(&self.open) = Some(Open { db, recorder, path });
        *write(&self.problem) = None;
        Ok(())
    }

    /// Opens the data with a typed recovery key and remembers it again.
    pub fn unlock(&self, app: &AppHandle, text: &str) -> Result<()> {
        if read(&self.open).is_some() {
            return Ok(());
        }
        let key = vault::from_recovery(text)?;
        self.open_with(app, self.data_path(), &key)?;
        self.vault.save_key(&key)
    }

    pub fn problem(&self) -> Option<(bool, String)> {
        read(&self.problem).as_ref().map(|e| {
            (
                matches!(e, AppError::KeyMissing | AppError::WrongKey),
                e.to_string(),
            )
        })
    }

    pub fn recovery_key(&self) -> Result<String> {
        let key = self.vault.load_key()?.ok_or(AppError::KeyMissing)?;
        Ok(vault::to_recovery(&key).to_string())
    }

    /// The user's own data, even while the sample is shown.
    pub fn real(&self) -> Result<Arc<Db>> {
        read(&self.open)
            .as_ref()
            .map(|o| o.db.clone())
            .ok_or(AppError::Locked)
    }

    /// What the screens show: the sample while it is open, otherwise real data
    /// with everything up to this second.
    pub fn view(&self) -> Result<Arc<Db>> {
        if let Some(s) = read(&self.sample).as_ref() {
            return Ok(s.clone());
        }
        self.recorder()?.flush()?;
        self.real()
    }

    pub fn recorder(&self) -> Result<Recorder> {
        read(&self.open)
            .as_ref()
            .map(|o| o.recorder.clone())
            .ok_or(AppError::Locked)
    }

    pub fn is_sample(&self) -> bool {
        read(&self.sample).is_some()
    }

    pub fn set_sample(&self, db: Option<Db>) {
        *write(&self.sample) = db.map(Arc::new);
    }

    pub fn settings(&self) -> Settings {
        read(&self.settings).clone()
    }

    pub fn save_settings(&self, s: Settings) -> Result<()> {
        s.check()?;
        let old = self.settings();
        self.real()?.set_setting("settings", &s)?;
        *write(&self.settings) = s.clone();
        let rec = self.recorder()?;
        if s.retention_days > 0 && s.retention_days != old.retention_days {
            rec.delete_activity(i64::MIN / 4, now() - s.retention_days * 86_400_000)?;
        }
        rec.apply_settings(s)
    }

    pub fn data_folder(&self) -> PathBuf {
        self.data_path()
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default()
    }

    /// Copies the data, checks the copy, switches over, then removes the original.
    pub fn move_data(&self, folder: &Path) -> Result<()> {
        let key = self.vault.load_key()?.ok_or(AppError::KeyMissing)?;
        let target = folder.join(DB_FILE);
        if target.exists() {
            return Err(AppError::invalid(
                "That folder already holds a Daytrace database. Choose an empty folder.",
            ));
        }
        let recorder = self.recorder()?;
        let old = read(&self.open)
            .as_ref()
            .map(|o| o.path.clone())
            .ok_or(AppError::Locked)?;
        let db = self.real()?;
        let fresh = recorder.while_quiet(|| {
            db.checkpoint()?;
            std::fs::create_dir_all(folder)?;
            let copied = std::fs::copy(&old, &target)
                .map_err(AppError::from)
                .and_then(|_| Db::verify_file(&target, &key))
                .and_then(|()| Db::open(&target, &key));
            let fresh = match copied {
                Ok(d) => Arc::new(d),
                Err(e) => {
                    let _ = std::fs::remove_file(&target);
                    return Err(e);
                }
            };
            let pointer = serde_json::to_string(&Pointer {
                folder: folder.to_path_buf(),
            })?;
            std::fs::write(self.home.join(POINTER), pointer)?;
            Ok(fresh)
        })?;
        recorder.replace_db(fresh.clone());
        if let Some(o) = write(&self.open).as_mut() {
            o.db = fresh;
            o.path = target;
        }
        drop(db);
        for ext in ["", "-wal", "-shm"] {
            let file = PathBuf::from(format!("{}{ext}", old.display()));
            if file.exists() && let Err(e) = std::fs::remove_file(&file) {
                return Err(AppError::invalid(format!(
                    "Your data now lives in the new folder, but the old copy at {} could not be removed ({e}). Delete it yourself.",
                    file.display()
                )));
            }
        }
        Ok(())
    }

    pub fn shut_down(&self) {
        if let Ok(r) = self.recorder() {
            let _ = r.stop_focus();
            if let Err(e) = r.flush() {
                tracing::error!("could not save on exit: {e}");
            }
        }
        if let Ok(db) = self.real() {
            let _ = db.checkpoint();
        }
    }
}
