use tauri::AppHandle;
use tauri_plugin_updater::UpdaterExt;

pub fn configured(app: &AppHandle) -> bool {
    app.config().plugins.0.contains_key("updater")
}
#[tauri::command]
pub async fn check_update(app: AppHandle) -> Result<Option<String>, String> {
    if !configured(&app) {
        return Ok(None);
    }
    let update = app
        .updater()
        .map_err(|e| e.to_string())?
        .check()
        .await
        .map_err(|e| e.to_string())?;
    Ok(update.map(|u| u.version))
}
#[tauri::command]
pub async fn install_update(app: AppHandle, version: String) -> Result<(), String> {
    if !configured(&app) {
        return Err("updates_unconfigured".into());
    }
    let update = app
        .updater()
        .map_err(|e| e.to_string())?
        .check()
        .await
        .map_err(|e| e.to_string())?
        .filter(|u| u.version == version)
        .ok_or("update_changed")?;
    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|e| e.to_string())
}
