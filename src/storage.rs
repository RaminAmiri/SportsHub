use super::*;
use std::{
    io::{self, Write},
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
    time::SystemTime,
};

static NEXT: AtomicU64 = AtomicU64::new(0);
pub fn atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension(format!(
        "{}.{}.tmp",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let mut f = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&tmp)?;
    let result = (|| {
        f.write_all(bytes)?;
        if path.extension().is_some_and(|e| e != "cache") {
            f.sync_all()?;
        }
        drop(f);
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}
pub fn preferences(folder: &Path) -> Value {
    for name in ["preferences.json", "preferences.backup"] {
        let v = read_json(folder.join(name));
        if v.is_object() {
            return v;
        }
    }
    Value::Null
}
pub fn save(folder: &Path, v: &Value) -> io::Result<()> {
    let path = folder.join("preferences.json");
    let old = read_json(path.clone());
    if old.is_object() && old.get("playlist").is_none() {
        atomic(
            &folder.join("preferences.backup"),
            &serde_json::to_vec(&old)?,
        )?;
    }
    atomic(&path, &serde_json::to_vec(v)?)
}

pub fn trim(folder: &Path, limit: u64) -> u64 {
    let mut files = Vec::new();
    for item in fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = item.path();
        if path.extension().is_none_or(|s| s != "cache")
            || !path
                .file_stem()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.len() <= 16 && s.chars().all(|c| c.is_ascii_hexdigit()))
        {
            continue;
        }
        if !item.file_type().is_ok_and(|t| t.is_file()) {
            continue;
        }
        if let Ok(m) = item.metadata() {
            files.push((
                m.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                m.len(),
                path,
            ));
        }
    }
    files.sort_by_key(|f| std::cmp::Reverse(f.0));
    let mut total = 0;
    for (time, len, path) in files {
        if total + len > limit || time.elapsed().is_ok_and(|a| a.as_secs() > 14 * 86400) {
            if fs::remove_file(&path).is_ok() {
                continue;
            }
        }
        total += len;
    }
    total
}

pub fn snapshot(source: &Source, channels: &[Channel]) -> Option<Vec<u8>> {
    let rows: Vec<_> = channels
        .iter()
        .map(|c| (&c.id, &c.name, &c.group, &c.url, &c.programs))
        .collect();
    let bytes = serde_json::to_vec(&(source.identity(), Local::now().timestamp(), rows)).ok()?;
    if bytes.len() > 64 * 1024 * 1024 {
        return None;
    }
    provider::protect(bytes, false)
}
pub fn restore(source: &Source, b: Vec<u8>) -> Option<Vec<Channel>> {
    type Record = (String, String, String, String, Vec<(i64, i64, String)>);
    let (id, created, rows): (Value, i64, Vec<Record>) =
        serde_json::from_slice(&provider::protect(b, true)?).ok()?;
    let now = Local::now().timestamp();
    if id != source.identity() || !(0..=86400).contains(&now.saturating_sub(created)) {
        return None;
    }
    let mut channels: Vec<_> = rows
        .into_iter()
        .map(|(id, name, group, url, programs)| Channel {
            id,
            name,
            group,
            url,
            programs,
            now: String::new(),
        })
        .collect();
    data::advance(&mut channels, now);
    Some(channels)
}
pub fn version(tag: &str) -> Option<[u32; 3]> {
    let mut v = tag.trim().trim_start_matches('v').split('.');
    let result = [
        v.next()?.parse().ok()?,
        v.next()?.parse().ok()?,
        v.next()?.parse().ok()?,
    ];
    v.next().is_none().then_some(result)
}
pub fn check_release() -> String {
    let latest = data::json("https://api.github.com/repos/RaminAmiri/SportsHub/releases/latest");
    let Some(v) = latest
        .as_ref()
        .and_then(|v| v["tag_name"].as_str())
        .and_then(version)
    else {
        return "No public release information. Open Releases while signed in to check private builds.".into();
    };
    if Some(v) > version(env!("CARGO_PKG_VERSION")) {
        format!(
            "Version {}.{}.{} available. Open Releases for the installer.",
            v[0], v[1], v[2]
        )
    } else {
        "No newer published version found.".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn version_order() {
        assert!(version("v0.10.0") > version("0.9.9"));
        assert!(version("v1.0.0") > version("0.67.0"));
        assert!(version(env!("CARGO_PKG_VERSION")) >= version("1.0.0"));
        assert_eq!(version("v1.0.0-beta"), None)
    }
    #[test]
    fn recovery_and_cleanup() {
        let folder = std::env::temp_dir().join(format!(
            "sportshub-test-{}-{}",
            std::process::id(),
            Local::now().timestamp_nanos_opt().unwrap()
        ));
        fs::create_dir(&folder).unwrap();
        let first = json!({"teams":["1:4"]});
        save(&folder, &first).unwrap();
        save(&folder, &json!({"hide":true})).unwrap();
        fs::write(folder.join("preferences.json"), b"{").unwrap();
        assert_eq!(preferences(&folder), first);
        fs::write(folder.join("aba.cache"), b"123").unwrap();
        fs::write(folder.join("private.cache"), b"other").unwrap();
        assert_eq!(trim(&folder, 0), 0);
        assert!(!folder.join("aba.cache").exists());
        assert!(folder.join("private.cache").exists());
        assert_eq!(preferences(&folder), first);
        for name in ["preferences.json", "preferences.backup", "private.cache"] {
            fs::remove_file(folder.join(name)).unwrap();
        }
        fs::remove_dir(folder).unwrap();
    }
    #[test]
    fn private_cache() {
        let source = Source {
            m3u: "https://example.org/private".into(),
            ..Default::default()
        };
        let bytes = snapshot(
            &source,
            &[Channel {
                name: "One".into(),
                url: "https://example.org/private".into(),
                ..Default::default()
            }],
        )
        .unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains("private"));
        assert!(restore(&Source::default(), bytes.clone()).is_none());
        assert_eq!(restore(&source, bytes).unwrap()[0].name, "One");
    }
}
