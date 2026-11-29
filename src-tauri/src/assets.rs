use s2_assets::install::Install;
use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Default)]
pub struct Assets {
    active: Option<Install>,
    options: Vec<Install>,
    summary: Option<Arc<s2_assets::Report>>,
    job_running: bool,
}
pub type AssetState = Mutex<Assets>;
#[derive(Serialize)]
pub struct Status {
    active: Option<Install>,
    options: Vec<Install>,
    report: Option<ArcReport>,
    cache: String,
}
#[derive(Serialize)]
struct ArcReport(#[serde(serialize_with = "serialize_report")] Arc<s2_assets::Report>);
fn serialize_report<S: serde::Serializer>(
    report: &Arc<s2_assets::Report>,
    s: S,
) -> Result<S::Ok, S::Error> {
    report.as_ref().serialize(s)
}
type Cmd<T> = Result<T, String>;
fn msg(e: impl std::fmt::Display) -> String {
    e.to_string()
}
#[tauri::command]
pub fn asset_status(app: AppHandle, state: State<AssetState>) -> Cmd<Status> {
    let s = state.lock().map_err(msg)?;
    Ok(Status {
        active: s.active.clone(),
        options: s.options.clone(),
        report: s.summary.clone().map(ArcReport),
        cache: app
            .path()
            .app_local_data_dir()
            .map_err(msg)?
            .join("artifact-cache")
            .to_string_lossy()
            .into_owned(),
    })
}
pub fn init(local: &Path) -> AssetState {
    let preferred = read_preference(local);
    Mutex::new(Assets {
        active: preferred,
        ..Assets::default()
    })
}
fn read_preference(local: &Path) -> Option<Install> {
    let p = local.join("asset-install.json");
    let b = fs::read(p).ok()?;
    let (path, store): (PathBuf, String) = serde_json::from_slice(&b).ok()?;
    Install::open(&path, &store).ok()
}
#[tauri::command]
pub async fn discover_assets(app: AppHandle) -> Cmd<()> {
    tauri::async_runtime::spawn_blocking(move || {
        let installs = s2_assets::install::discover();
        let state = app.state::<AssetState>();
        let mut s = state.lock().map_err(msg)?;
        if s.active.is_none() {
            s.active = installs.first().cloned();
        }
        s.options = installs;
        Ok(())
    })
    .await
    .map_err(msg)?
}
#[tauri::command]
pub async fn select_install(app: AppHandle, index: Option<usize>) -> Cmd<()> {
    tauri::async_runtime::spawn_blocking(move || {
        let local = app.path().app_local_data_dir().map_err(msg)?;
        let s = app.state::<AssetState>();
        let install = match index {
            Some(i) => s
                .lock()
                .map_err(msg)?
                .options
                .get(i)
                .cloned()
                .ok_or("install_index")?,
            None => {
                let Some(p) = rfd::FileDialog::new().pick_folder() else {
                    return Ok(());
                };
                Install::open(&p, "Manual").map_err(msg)?
            }
        };
        let canonical = local.canonicalize().map_err(msg)?;
        if canonical.starts_with(&install.root) || install.root.starts_with(&canonical) {
            return Err("overlapping_directory".into());
        }
        let bytes = serde_json::to_vec(&(&install.root, &install.store)).map_err(msg)?;
        let mut file = tempfile::NamedTempFile::new_in(&local).map_err(msg)?;
        use std::io::Write;
        file.write_all(&bytes).map_err(msg)?;
        file.persist(local.join("asset-install.json"))
            .map_err(msg)?;
        let mut s = s.lock().map_err(msg)?;
        s.active = Some(install);
        s.summary = None;
        Ok(())
    })
    .await
    .map_err(msg)?
}
#[tauri::command]
pub async fn scan_icons(app: AppHandle, ids: Vec<String>) -> Cmd<Status> {
    if ids.len() > 128 {
        return Err("too_many_icons".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let local = app.path().app_local_data_dir().map_err(msg)?;
        let state = app.state::<AssetState>();
        let mut s = state.lock().map_err(msg)?;
        let Some(install) = s.active.clone() else {
            drop(s);
            return asset_status(app.clone(), state);
        };
        if s.job_running {
            return Err("scan_in_progress".into());
        }
        let fingerprint = install.fingerprint().map_err(msg)?;
        if s.summary.as_ref().is_some_and(|r| {
            r.fingerprint == fingerprint
                && ids
                    .iter()
                    .all(|i| r.icons.contains_key(i) || r.missing.contains(i))
        }) {
            drop(s);
            return asset_status(app.clone(), state);
        }
        let previous = s.summary.take();
        s.job_running = true;
        drop(s);
        let result = s2_assets::scan(
            &install,
            &local.join("artifact-cache"),
            &ids,
            previous.as_deref(),
            |done, total| {
                let _ = app.emit("asset-progress", [done, total]);
            },
        );
        let mut s = state.lock().map_err(msg)?;
        s.job_running = false;
        if s.active.as_ref().is_some_and(|i| i.root == install.root) {
            s.summary = Some(Arc::new(result.map_err(msg)?));
        }
        drop(s);
        asset_status(app.clone(), state)
    })
    .await
    .map_err(msg)?
}
#[tauri::command]
pub async fn save_asset_report(app: AppHandle) -> Cmd<String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AssetState>();
        let s = state.lock().map_err(msg)?;
        let report = s.summary.as_ref().ok_or("scan_required")?;
        let text = serde_json::to_string_pretty(&serde_json::json!({
        "store":report.store,"containers":report.containers,"found":report.icons.len(),
        "missing_count":report.missing.len(),"missing":report.missing,"first_error":report.first_error,"error_container":report.error_container
        }))
        .map_err(msg)?;
        let active = s.active.clone();
        drop(s);
        let dir = app.path().app_local_data_dir().map_err(msg)?;
        if let Some(install) = active
            && dir.canonicalize().map_err(msg)?.starts_with(install.root)
        {
            return Err("overlapping_directory".into());
        }
        let mut file = tempfile::Builder::new()
            .prefix("stalker-assets-")
            .suffix(".txt")
            .tempfile_in(dir)
            .map_err(msg)?;
        use std::io::Write;
        file.write_all(text.as_bytes()).map_err(msg)?;
        let (_, path) = file.keep().map_err(msg)?;
        Ok(path.to_string_lossy().into_owned())
    })
    .await
    .map_err(msg)?
}
