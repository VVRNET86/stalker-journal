use crate::startup;
use s2_journal::{Journal, View};
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{Mutex, mpsc},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Emitter, Manager, State};

type Cmd<T> = Result<T, String>;
fn msg(e: impl std::fmt::Display) -> String {
    e.to_string()
}
const SAMPLES: [&[u8]; 5] = [
    include_bytes!("../../data/simulation/1.gvas"),
    include_bytes!("../../data/simulation/2.gvas"),
    include_bytes!("../../data/simulation/3.gvas"),
    include_bytes!("../../data/simulation/4.gvas"),
    include_bytes!("../../data/simulation/5.gvas"),
];
struct Shared {
    dir: PathBuf,
    db: Mutex<Journal>,
    source: Mutex<Source>,
    wake: mpsc::SyncSender<()>,
}
#[derive(Clone, Serialize)]
struct Source {
    folder: PathBuf,
    demo: bool,
    reports: BTreeMap<String, Value>,
    status: String,
}
#[derive(Serialize)]
struct Screen {
    source: Source,
    journal: View,
}
#[tauri::command]
fn screen(s: State<Shared>, run: String) -> Cmd<Screen> {
    let source = s.source.lock().map_err(msg)?.clone();
    let journal = s.db.lock().map_err(msg)?.view(&run).map_err(msg)?;
    Ok(Screen { source, journal })
}
fn safe_folder(dir: &Path, p: &Path) -> Cmd<PathBuf> {
    let p = p.canonicalize().map_err(msg)?;
    let dir = dir.canonicalize().map_err(msg)?;
    if !p.is_dir() || p.starts_with(&dir) || dir.starts_with(&p) {
        return Err("Invalid or overlapping folder".into());
    }
    Ok(p)
}
fn sample(dir: &Path, i: usize) -> io::Result<()> {
    let dest = dir.join(format!("demo-{}.sav", i + 1));
    if dest.exists() {
        return Ok(());
    }
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(SAMPLES[i])?;
    tmp.as_file()
        .set_modified(UNIX_EPOCH + Duration::from_secs(1_780_000_000 + i as u64 * 1800))?;
    match tmp.persist_noclobber(dest) {
        Ok(_) => Ok(()),
        Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        Err(e) => Err(e.error),
    }
}
fn autos() -> Vec<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(|p| s2_watcher::discover(&PathBuf::from(p).join("Stalker2/Saved")))
        .unwrap_or_default()
}
#[tauri::command]
fn candidates() -> Vec<PathBuf> {
    autos()
}
fn activate(s: &Shared, folder: PathBuf, demo: bool) -> Cmd<()> {
    let mut source = s.source.lock().map_err(msg)?;
    s.db.lock()
        .map_err(msg)?
        .set(
            "folder",
            if demo {
                ""
            } else {
                folder.to_str().ok_or("Invalid folder name")?
            },
        )
        .map_err(msg)?;
    *source = Source {
        folder,
        demo,
        reports: BTreeMap::new(),
        status: "scanning".into(),
    };
    let _ = s.wake.try_send(());
    Ok(())
}
#[tauri::command]
fn select_source(s: State<Shared>, mode: String, index: Option<usize>) -> Cmd<bool> {
    let folder = match mode.as_str() {
        "demo" => s.dir.join("simulation"),
        "auto" => autos()
            .get(index.unwrap_or(0))
            .cloned()
            .ok_or("No save folders found")?,
        "manual" => match rfd::FileDialog::new().pick_folder() {
            Some(p) => p,
            None => return Ok(false),
        },
        _ => return Err("Invalid source".into()),
    };
    let demo = mode == "demo";
    let folder = if demo {
        folder
    } else {
        safe_folder(&s.dir, &folder)?
    };
    activate(&s, folder, demo)?;
    Ok(true)
}
#[tauri::command]
fn simulate(s: State<Shared>) -> Cmd<()> {
    let src = s.source.lock().map_err(msg)?;
    if !src.demo {
        return Err("Simulation only".into());
    }
    sample(&s.dir.join("simulation"), 4).map_err(msg)?;
    let _ = s.wake.try_send(());
    Ok(())
}
#[tauri::command]
fn export_journal(s: State<Shared>, run: String, format: String) -> Cmd<String> {
    let source = s.source.lock().map_err(msg)?.clone();
    let db = s.db.lock().map_err(msg)?;
    let dir = s.dir.join("exports");
    fs::create_dir_all(&dir).map_err(msg)?;
    let ext = match format.as_str() {
        "json" => "json",
        "csv" => "csv",
        "backup" => "sqlite",
        _ => return Err("Invalid format".into()),
    };
    let mut file = tempfile::Builder::new()
        .prefix("journal-")
        .suffix(&format!(".{ext}"))
        .tempfile_in(&dir)
        .map_err(msg)?;
    let view = db.view(&run).map_err(msg)?;
    match format.as_str() {
        "backup" => db.backup(file.path()).map_err(msg)?,
        "json" => serde_json::to_writer_pretty(
            file.as_file_mut(),
            &if source.demo {
                json!({"mode":"simulation","journal":view})
            } else {
                json!({"mode":"inspection","reports":source.reports})
            },
        )
        .map_err(msg)?,
        _ => {
            let mut w = csv::Writer::from_writer(file.as_file_mut());
            if source.demo {
                w.write_record(["id", "first_seen_ms", "save", "context", "current"])
                    .map_err(msg)?;
                for f in view.finds {
                    w.write_record([
                        f.id,
                        f.first.to_string(),
                        f.file,
                        f.context,
                        f.current.unwrap_or_default(),
                    ])
                    .map_err(msg)?;
                }
            } else {
                w.write_record(["save", "report"]).map_err(msg)?;
                for (name, report) in source.reports {
                    let label = if name.starts_with(['=', '+', '-', '@', '\t', '\r']) {
                        format!("'{name}")
                    } else {
                        name
                    };
                    w.write_record([label, report.to_string()]).map_err(msg)?;
                }
            }
            w.flush().map_err(msg)?;
        }
    }
    let (_, path) = file.keep().map_err(msg)?;
    Ok(path.display().to_string())
}
fn inspect(b: &[u8]) -> Cmd<Value> {
    if b.starts_with(b"GVAS") {
        let p = s2_save::parse(b).map_err(msg)?;
        Ok(json!({"kind":"gvas","header":p.header}))
    } else {
        let p = s2_save::inspect_packed(b).map_err(msg)?;
        Ok(json!({"kind":"kraken","details":p}))
    }
}
fn scan(
    app: &AppHandle,
    folder: &Path,
    demo: bool,
    cache: &mut BTreeMap<PathBuf, (u64, SystemTime)>,
) -> Cmd<bool> {
    let state = app.state::<Shared>();
    let mut paths = s2_watcher::saves(folder).map_err(msg)?;
    paths.sort_by_key(|p| (p.metadata().and_then(|m| m.modified()).ok(), p.clone()));
    let mut changed = false;
    let mut existing = std::collections::BTreeSet::new();
    for p in paths {
        let name = p
            .file_name()
            .ok_or("Invalid file")?
            .to_string_lossy()
            .into_owned();
        existing.insert(name.clone());
        let m = p.metadata().map_err(msg)?;
        let stamp = (m.len(), m.modified().map_err(msg)?);
        if cache.get(&p) == Some(&stamp) {
            continue;
        }
        let (report, stable) = match s2_watcher::copy_stable(folder, &p) {
            Ok((at, b)) => {
                let v = if demo {
                    let snap = s2_save::parse(&b)
                        .map_err(msg)?
                        .snapshot
                        .ok_or("Invalid demo")?;
                    let ms = at.duration_since(UNIX_EPOCH).map_err(msg)?.as_millis() as i64;
                    state
                        .db
                        .lock()
                        .map_err(msg)?
                        .ingest(&snap, &name, ms, &format!("{:x}", Sha256::digest(&b)))
                        .map_err(msg)?;
                    json!({"kind":"simulation"})
                } else {
                    let digest = format!("{:x}", Sha256::digest(&b));
                    let cached = state
                        .db
                        .lock()
                        .map_err(msg)?
                        .inspection(&digest)
                        .map_err(msg)?;
                    if let Some(value) = cached.and_then(|v| serde_json::from_str(&v).ok()) {
                        value
                    } else {
                        let report =
                            inspect(&b).unwrap_or_else(|e| json!({"kind":"partial","error":e}));
                        state
                            .db
                            .lock()
                            .map_err(msg)?
                            .remember_inspection(&digest, &report.to_string())
                            .map_err(msg)?;
                        report
                    }
                };
                (v, true)
            }
            Err(e) => (json!({"kind":"pending","error":msg(e)}), false),
        };
        let mut source = state.source.lock().map_err(msg)?;
        if source.folder != folder {
            return Ok(false);
        }
        if source.reports.get(&name) != Some(&report) {
            source.reports.insert(name, report);
            changed = true
        }
        if stable {
            cache.insert(p, stamp);
        }
    }
    let mut src = state.source.lock().map_err(msg)?;
    if src.folder == folder {
        let old = src.reports.len();
        src.reports.retain(|k, _| existing.contains(k));
        changed |= old != src.reports.len();
    }
    cache.retain(|p, _| p.exists());
    Ok(changed)
}
fn monitor(app: AppHandle, rx: mpsc::Receiver<()>) {
    let state = app.state::<Shared>();
    let mut last = PathBuf::new();
    let mut watcher = None;
    let mut cache = BTreeMap::new();
    loop {
        let (folder, demo) = match state.source.lock() {
            Ok(s) => (s.folder.clone(), s.demo),
            Err(_) => return,
        };
        if last != folder || watcher.is_none() {
            let tx = state.wake.clone();
            watcher = s2_watcher::watch(&folder, move || {
                let _ = tx.try_send(());
            })
            .ok();
            if last != folder {
                cache.clear()
            }
            last = folder.clone();
        }
        let result = scan(&app, &folder, demo, &mut cache);
        let status = match &result {
            Err(e) => e.clone(),
            Ok(_) if watcher.is_none() => "polling".into(),
            Ok(_) => "ready".into(),
        };
        if let Ok(mut src) = state.source.lock()
            && src.folder == folder
        {
            let refresh = src.status != status || result == Ok(true);
            src.status = status;
            if refresh {
                let _ = app.emit("journal-updated", ());
            }
        }
        match rx.recv_timeout(Duration::from_secs(12)) {
            Ok(()) => {
                thread::sleep(Duration::from_millis(350));
                while rx.try_recv().is_ok() {}
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
            _ => {}
        }
    }
}
fn setup(app: &mut tauri::App) -> startup::Result<()> {
    let local = startup::step("Путь к локальным данным", app.path().app_local_data_dir())?;
    startup::step(
        "Создание папки локальных данных",
        fs::create_dir_all(&local),
    )?;
    app.manage(crate::assets::init(&local));
    let dir = startup::step("Путь к данным журнала", app.path().app_data_dir())?;
    let sim = dir.join("simulation");
    startup::step("Создание папки деморежима", fs::create_dir_all(&sim))?;
    for i in 0..4 {
        startup::step("Подготовка демосохранений", sample(&sim, i))?;
    }
    let db = startup::step(
        "Открытие базы журнала",
        Journal::open(&dir.join("journal.sqlite")),
    )?;
    let chosen = startup::step("Чтение настроек журнала", db.get("folder"))?;
    let picked = match chosen {
        Some(p) if !p.is_empty() => Some(PathBuf::from(p)),
        Some(_) => None,
        None => autos().into_iter().next(),
    };
    let folder = match picked {
        Some(p) if p.exists() => startup::step(
            "Проверка папки сохранений",
            safe_folder(&dir, &p).map_err(io::Error::other),
        )?,
        Some(p) => p,
        None => sim.clone(),
    };
    let (wake, rx) = mpsc::sync_channel(1);
    app.manage(Shared {
        dir,
        db: Mutex::new(db),
        source: Mutex::new(Source {
            demo: folder == sim,
            folder,
            reports: BTreeMap::new(),
            status: "scanning".into(),
        }),
        wake,
    });
    let window =
        app.config().app.windows.first().ok_or_else(|| {
            startup::Error::new("Главное окно", "В конфигурации нет главного окна")
        })?;
    let builder = startup::step(
        "Настройка главного окна",
        tauri::WebviewWindowBuilder::from_config(app.handle(), window),
    )?;
    startup::step("Запуск главного окна и WebView2", builder.build())?;
    let handle = app.handle().clone();
    startup::step(
        "Запуск наблюдения за сохранениями",
        thread::Builder::new()
            .name("save-monitor".into())
            .spawn(move || monitor(handle, rx)),
    )?;
    Ok(())
}

pub fn run() -> startup::Result<()> {
    startup::step(
        "Проверка Microsoft Edge WebView2 Runtime",
        tauri::webview_version(),
    )
    .map_err(|e| e.with_hint("Проверьте, установлен ли Microsoft Edge WebView2 Runtime x64."))?;
    let context = tauri::generate_context!();
    let mut builder = tauri::Builder::default();
    if context.config().plugins.0.contains_key("updater") {
        builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
    }
    let app = startup::step(
        "Инициализация Tauri и модулей",
        builder
            .setup(|app| {
                if let Err(error) = setup(app) {
                    startup::terminate(error);
                }
                startup::ready();
                Ok(())
            })
            .invoke_handler(tauri::generate_handler![
                screen,
                candidates,
                select_source,
                simulate,
                export_journal,
                crate::assets::asset_status,
                crate::assets::discover_assets,
                crate::assets::select_install,
                crate::assets::scan_icons,
                crate::assets::save_asset_report,
                crate::update::check_update,
                crate::update::install_update
            ])
            .build(context),
    )?;
    app.run(|_, _| {});
    Ok(())
}
