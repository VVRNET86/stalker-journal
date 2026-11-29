use crate::{Error, Result, plain};
use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Serialize)]
pub struct Install {
    pub root: PathBuf,
    #[serde(skip_serializing)]
    pub(crate) paks: PathBuf,
    pub store: String,
}
impl Install {
    pub fn open(root: &Path, store: &str) -> Result<Self> {
        let root = root
            .canonicalize()
            .map_err(|_| Error::new("game_directory", 0))?;
        for rel in [
            "Stalker2/Content/Paks",
            "Content/Paks",
            "Content/Stalker2/Content/Paks",
        ] {
            let mut p = root.clone();
            let found = Path::new(rel).components().all(|c| {
                p.push(c);
                fs::symlink_metadata(&p).is_ok_and(|m| m.is_dir() && plain(&m))
            });
            if found
                && crate::game_path(&p).is_ok_and(|l| {
                    l.iter()
                        .any(|p| crate::ext(p, "pak") || crate::ext(p, "utoc"))
                })
            {
                return Ok(Self {
                    root,
                    paks: p,
                    store: store.into(),
                });
            }
        }
        Err(Error::new("game_containers_missing", 0))
    }
    pub fn fingerprint(&self) -> Result<String> {
        crate::fingerprint(&self.paks)
    }
}
#[cfg(windows)]
pub fn discover() -> Vec<Install> {
    use std::{collections::BTreeSet, env};
    let mut entries = Vec::new();
    let mut add = |path: &Path, store: &str| {
        if let Ok(game) = Install::open(path, store) {
            entries.push(game)
        }
    };
    let steam_name = "S.T.A.L.K.E.R. 2 Heart of Chornobyl";
    let mut steam = vec![];
    for (key, value) in [
        (r"HKCU\Software\Valve\Steam", "SteamPath"),
        (r"HKLM\Software\WOW6432Node\Valve\Steam", "InstallPath"),
    ] {
        if let Some(s) = registry(key, value) {
            steam.push(PathBuf::from(s));
        }
    }
    if let Some(base) = env::var_os("ProgramFiles(x86)") {
        steam.push(PathBuf::from(base).join("Steam"))
    }
    let mut libraries = BTreeSet::new();
    for base in steam {
        let path = base.join("steamapps/libraryfolders.vdf");
        if let Some(vdf) = small_text(&path) {
            for p in pairs(&vdf, "path") {
                libraries.insert(PathBuf::from(p));
            }
        }
        libraries.insert(base);
    }
    for base in libraries {
        let folder = base.join("steamapps");
        let manifest = small_text(&folder.join("appmanifest_1643320.acf"));
        let name = manifest
            .as_deref()
            .and_then(|s| pairs(s, "installdir").into_iter().next())
            .filter(|s| !s.contains(['/', '\\', ':']) && s != ".." && s != ".")
            .unwrap_or_else(|| steam_name.into());
        add(&folder.join("common").join(name), "Steam");
    }
    if let Some(program) = env::var_os("ProgramData") {
        let dir = PathBuf::from(program).join("Epic/EpicGamesLauncher/Data/Manifests");
        if let Ok(items) = fs::read_dir(&dir) {
            for entry in items.flatten().take(4096) {
                let p = entry.path();
                if !crate::ext(&p, "item") {
                    continue;
                }
                if let Some(s) = small_text(&p)
                    && let Ok(v) = serde_json::from_str::<serde_json::Value>(&s)
                    && v["DisplayName"].as_str().is_some_and(game_name)
                    && let Some(path) = v["InstallLocation"].as_str()
                {
                    add(Path::new(path), "Epic");
                }
            }
        }
    }
    for (root, store, field, name) in [
        (
            r"HKLM\SOFTWARE\WOW6432Node\GOG.com\Games",
            "GOG",
            "path",
            "gameName",
        ),
        (r"HKLM\SOFTWARE\GOG.com\Games", "GOG", "path", "gameName"),
        (
            r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
            "Steam",
            "InstallLocation",
            "DisplayName",
        ),
        (
            r"HKLM\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
            "GOG",
            "InstallLocation",
            "DisplayName",
        ),
    ] {
        if let Some(list) = reg(&[root, "/s", "/v", name]) {
            let mut key = "";
            for line in list.lines().map(str::trim) {
                if line.starts_with("HKEY_") {
                    key = line;
                } else if value(line, name).is_some_and(game_name)
                    && let Some(path) = registry(key, field)
                {
                    add(Path::new(&path), store);
                }
            }
        }
    }
    for letter in b'C'..=b'Z' {
        let dir = PathBuf::from(format!("{}:\\XboxGames", char::from(letter)));
        if let Ok(items) = fs::read_dir(dir) {
            for e in items.flatten().take(256) {
                if game_name(&e.file_name().to_string_lossy()) {
                    add(&e.path(), "Game Pass");
                }
            }
        }
    }
    let mut seen = BTreeSet::new();
    entries.retain(|p| seen.insert(p.root.clone()));
    entries
}
#[cfg(windows)]
fn game_name(s: &str) -> bool {
    let n = s.to_ascii_lowercase().replace(['.', ' '], "");
    n.contains("stalker2") || n.contains("heartofchornobyl")
}
#[cfg(windows)]
fn small_text(p: &Path) -> Option<String> {
    use std::io::Read;
    let mut s = String::new();
    crate::open(p)
        .ok()?
        .take(1024 * 1024 + 1)
        .read_to_string(&mut s)
        .ok()?;
    (s.len() <= 1024 * 1024).then_some(s)
}
#[cfg(windows)]
fn reg(args: &[&str]) -> Option<String> {
    use std::os::windows::process::CommandExt;
    let path = PathBuf::from(std::env::var_os("SystemRoot")?).join("System32/reg.exe");
    let out = std::process::Command::new(path)
        .arg("query")
        .args(args)
        .creation_flags(0x08000000)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}
#[cfg(windows)]
fn value<'a>(line: &'a str, field: &str) -> Option<&'a str> {
    let rest = line.trim().strip_prefix(field)?.trim_start();
    let (_, v) = rest.split_once(char::is_whitespace)?;
    Some(v.trim()).filter(|v| !v.is_empty())
}
#[cfg(windows)]
fn registry(key: &str, field: &str) -> Option<String> {
    reg(&[key, "/v", field])?
        .lines()
        .find_map(|l| value(l, field))
        .map(str::to_owned)
}
#[cfg(any(windows, test))]
fn pairs(s: &str, key: &str) -> Vec<String> {
    let mut vals = vec![];
    for line in s.lines() {
        let line = line.trim();
        let Some((label, value)) = line.strip_prefix('"').and_then(|l| l.split_once('"')) else {
            continue;
        };
        if label.eq_ignore_ascii_case(key)
            && let Some(value) = value
                .trim()
                .strip_prefix('"')
                .and_then(|l| l.strip_suffix('"'))
        {
            vals.push(value.replace("\\\\", "\\"));
        }
    }
    vals
}
#[cfg(test)]
#[test]
fn parses_vdf() {
    assert_eq!(
        pairs(r#""path" "E:\\SteamLibrary""#, "path"),
        [r"E:\SteamLibrary"]
    );
}
