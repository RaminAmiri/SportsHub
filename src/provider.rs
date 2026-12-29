use crate::data::{fetch, guide, playlist, Channel};
use serde_json::{json, Value};
use std::{collections::HashMap, ffi::c_void, ptr};
use url::Url;

#[derive(Clone, Default, PartialEq)]
pub struct Source {
    pub xtream: bool,
    pub server: String,
    pub username: String,
    pub password: String,
    pub m3u: String,
    pub guide: String,
    pub custom: String,
    pub hls: bool,
}
type Result<T> = std::result::Result<T, &'static str>;
impl Source {
    pub fn configured(&self) -> bool {
        if self.xtream {
            !self.server.is_empty()
        } else {
            !self.m3u.is_empty()
        }
    }
    fn base(&self) -> Result<Url> {
        let mut u = Url::parse(self.server.trim()).map_err(|_| {
            "Enter the full server URL, including http:// or https:// and the port."
        })?;
        if !matches!(u.scheme(), "http" | "https")
            || !u.has_host()
            || !u.username().is_empty()
            || u.password().is_some()
            || u.query().is_some()
            || u.fragment().is_some()
        {
            return Err("Enter the server address only. Put your login in the fields below.");
        }
        if self.username.trim().is_empty() || self.password.is_empty() {
            return Err("Enter both your username and password.");
        }
        if ["get.php", "player_api.php", "xmltv.php"]
            .contains(&u.path_segments().unwrap().next_back().unwrap_or(""))
        {
            u.path_segments_mut().unwrap().pop();
        }
        Ok(u)
    }
    fn api(&self, base: &Url, file: &str, action: &str) -> String {
        let mut u = base.clone();
        u.path_segments_mut().unwrap().pop_if_empty().push(file);
        u.query_pairs_mut()
            .append_pair("username", self.username.trim())
            .append_pair("password", &self.password);
        if !action.is_empty() {
            u.query_pairs_mut().append_pair("action", action);
        }
        u.into()
    }
    fn xtream_channels(&self) -> Result<(Vec<Channel>, String)> {
        let base = self.base()?;
        let request = |act: &str| -> Result<Value> {
            let b = fetch(&self.api(&base, "player_api.php", act), 96_000_000)
                .ok_or("Cannot reach the provider. Check the URL, port and login.")?;
            let v: Value = serde_json::from_slice(&b)
                .map_err(|_| "Invalid Xtream response. Check the server URL.")?;
            if v["user_info"]["auth"] == 0
                || v["user_info"]["auth"] == "0"
                || v["user_info"]["auth"] == false
            {
                return Err("Login rejected. Check your username and password.");
            }
            if let Some(s) = v["user_info"]["status"].as_str() {
                if !s.eq_ignore_ascii_case("active") {
                    return Err("The provider reports an inactive subscription.");
                }
            }
            Ok(v)
        };
        let streams = request("get_live_streams")?;
        let rows = streams
            .as_array()
            .ok_or("No live streams returned. Check your subscription.")?;
        let cats = request("get_live_categories").unwrap_or_default();
        let id = |x: &Value| {
            x.as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| x.to_string())
        };
        let names: HashMap<_, _> = cats
            .as_array()
            .into_iter()
            .flatten()
            .map(|x| {
                (
                    id(&x["category_id"]),
                    x["category_name"].as_str().unwrap_or_default(),
                )
            })
            .collect();
        let mut channels = Vec::new();
        for s in rows {
            let key = id(&s["stream_id"]);
            if key.parse::<u64>().is_err() {
                continue;
            }
            let mut u = base.clone();
            let ext = if self.hls { "m3u8" } else { "ts" };
            u.path_segments_mut().unwrap().pop_if_empty().extend([
                "live",
                self.username.trim(),
                &self.password,
                &format!("{key}.{ext}"),
            ]);
            channels.push(Channel {
                name: s["name"].as_str().unwrap_or("Live").into(),
                id: s["epg_channel_id"].as_str().unwrap_or_default().into(),
                group: names
                    .get(&id(&s["category_id"]))
                    .copied()
                    .unwrap_or_default()
                    .into(),
                url: u.into(),
                now: String::new(),
                programs: vec![],
            });
        }
        let xml = if self.custom.trim().is_empty() {
            self.api(&base, "xmltv.php", "")
        } else {
            self.custom.trim().into()
        };
        Ok((channels, xml))
    }
    pub fn account(&self) -> String {
        if !self.xtream {
            return "M3U · Subscription details are managed by your provider".into();
        }
        let Some(info) = self
            .base()
            .ok()
            .and_then(|b| fetch(&self.api(&b, "player_api.php", ""), 512000))
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        else {
            return "Account details unavailable".into();
        };
        account_label(&info["user_info"])
    }
    #[cfg(test)]
    pub fn load(&self) -> Result<(Vec<Channel>, String)> {
        self.sync().map(|(c, s, _)| (c, s))
    }
    pub fn sync(&self) -> Result<(Vec<Channel>, String, Vec<(bool, String)>)> {
        let (mut c, xml) = if self.xtream {
            self.xtream_channels()?
        } else {
            let b = fetch(self.m3u.trim(), 96_000_000)
                .ok_or("Cannot open the playlist. Check the URL or file path.")?;
            (
                playlist(&String::from_utf8_lossy(&b)),
                self.guide.trim().to_owned(),
            )
        };
        if c.is_empty() {
            return Err("No live channels found. Check the playlist or subscription.");
        }
        let mut msg = format!("Connected  ·  {} live channels", c.len());
        let mut seen = std::collections::HashSet::new();
        let mut loaded = 0;
        let mut results = Vec::new();
        for link in xml.lines().map(str::trim).filter(|l| !l.is_empty()) {
            if !seen.insert(link) {
                continue;
            }
            let ok = fetch(link, 160_000_000).is_some_and(|b| guide(&b, &mut c));
            results.push((ok, chrono::Local::now().format("%H:%M").to_string()));
            if ok {
                loaded += 1;
            }
        }
        if !seen.is_empty() {
            if loaded == 0 {
                msg.push_str("  ·  Guide unavailable");
            } else {
                msg.push_str(&format!(
                    "  ·  {loaded}/{} guides  ·  {} current listings",
                    seen.len(),
                    c.iter().filter(|x| !x.now.is_empty()).count()
                ));
                if loaded < seen.len() {
                    msg.push_str("  ·  Some guides unavailable");
                }
            }
        }
        Ok((c, msg, results))
    }
    pub fn identity(&self) -> Value {
        json!([
            self.xtream,
            self.server,
            self.username,
            self.password,
            self.m3u,
            self.guide,
            self.custom,
            self.hls
        ])
    }
    pub fn seal(&self) -> Option<Vec<u8>> {
        let v = self.identity();
        protect(v.to_string().into_bytes(), false)
    }
    pub fn restore(b: Vec<u8>) -> Option<Self> {
        let v: Value = serde_json::from_slice(&protect(b, true)?).ok()?;
        Some(Self {
            xtream: v[0].as_bool()?,
            server: v[1].as_str()?.into(),
            username: v[2].as_str()?.into(),
            password: v[3].as_str()?.into(),
            m3u: v[4].as_str()?.into(),
            guide: v[5].as_str()?.into(),
            custom: v[6].as_str()?.into(),
            hls: v[7].as_bool()?,
        })
    }
}
#[repr(C)]
struct Blob {
    len: u32,
    data: *mut u8,
}
#[link(name = "crypt32")]
extern "system" {
    fn CryptProtectData(
        a: *mut Blob,
        descr: *const u16,
        entropy: *mut Blob,
        reserved: *mut c_void,
        prompt: *mut c_void,
        flags: u32,
        out: *mut Blob,
    ) -> i32;
    fn CryptUnprotectData(
        a: *mut Blob,
        descr: *mut *mut u16,
        entropy: *mut Blob,
        reserved: *mut c_void,
        prompt: *mut c_void,
        flags: u32,
        out: *mut Blob,
    ) -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    fn LocalFree(p: *mut c_void) -> *mut c_void;
}
pub(crate) fn protect(mut buf: Vec<u8>, decode: bool) -> Option<Vec<u8>> {
    use ptr::null_mut;
    let mut a = Blob {
        len: buf.len().try_into().ok()?,
        data: buf.as_mut_ptr(),
    };
    let mut out = Blob {
        len: 0,
        data: null_mut(),
    };
    // The buffers live through the call. Windows owns the returned allocation.
    unsafe {
        let ok = if decode {
            CryptUnprotectData(
                &mut a,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
                1,
                &mut out,
            )
        } else {
            CryptProtectData(
                &mut a,
                ptr::null(),
                null_mut(),
                null_mut(),
                null_mut(),
                1,
                &mut out,
            )
        };
        if ok == 0 || out.data.is_null() {
            return None;
        }
        let result = std::slice::from_raw_parts(out.data, out.len as usize).to_vec();
        LocalFree(out.data.cast());
        Some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    fn mock(bodies: Vec<&'static str>) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for body in bodies {
                let (mut c, _) = listener.accept().unwrap();
                let mut r = BufReader::new(&c);
                let mut line = String::new();
                loop {
                    line.clear();
                    if r.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                        break;
                    }
                }
                write!(
                    c,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                )
                .unwrap();
            }
        });
        format!("http://{address}/panel/")
    }
    #[test]
    fn xtream() {
        let server = mock(vec![
            r#"[{"stream_id":27,"name":"Sports","category_id":"1","epg_channel_id":"tv"}]"#,
            r#"[{"category_id":1,"category_name":"Sport"}]"#,
            r#"<tv><programme start="20200101000000 +0000" stop="20990101000000 +0000" channel="tv"><title>Basketball</title></programme></tv>"#,
        ]);
        let source = Source {
            server: server.clone(),
            xtream: true,
            username: "a+b".into(),
            password: "x/y&z".into(),
            hls: true,
            ..Default::default()
        };
        let (c, _) = source.load().unwrap();
        assert_eq!(c[0].now, "Basketball");
        assert_eq!(c[0].group, "Sport");
        assert_eq!(c[0].url, format!("{server}live/a+b/x%2Fy&z/27.m3u8"));
        let api = source.api(
            &source.base().unwrap(),
            "player_api.php",
            "get_live_streams",
        );
        assert!(api.ends_with(
            "/panel/player_api.php?username=a%2Bb&password=x%2Fy%26z&action=get_live_streams"
        ));
    }
    #[test]
    fn multiple_guides() {
        let playlist=mock(vec!["#EXTM3U\n#EXTINF:-1 tvg-id=\"first\",First\nhttp://localhost/live/1\n#EXTINF:-1 tvg-id=\"second\",Second\nhttp://localhost/live/2"]);
        let first = mock(vec![
            r#"<tv><programme channel="first" start="20200101000000 +0000" stop="20990101000000 +0000"><title>Game A</title></programme></tv>"#,
        ]);
        let second = mock(vec![
            r#"<tv><programme channel="first" start="20200101000000 +0000" stop="20990101000000 +0000"><title>Duplicate</title></programme><programme channel="second" start="20200101000000 +0000" stop="20990101000000 +0000"><title>Game B</title></programme></tv>"#,
        ]);
        let s = Source {
            m3u: playlist,
            guide: format!("{first}\n{second}\n{first}"),
            ..Default::default()
        };
        let (c, msg, rows) = s.sync().unwrap();
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|(ok, time)| *ok && time.len() == 5));
        assert_eq!(c[0].now, "Game A");
        assert_eq!(c[0].programs.len(), 1);
        assert_eq!(c[1].now, "Game B");
        assert!(msg.contains("2/2 guides"));
        assert!(Source::restore(s.seal().unwrap()).unwrap() == s);
    }
    #[test]
    fn denied() {
        let s = Source {
            xtream: true,
            server: mock(vec![r#"{"user_info":{"auth":0}}"#]),
            username: "x".into(),
            password: "y".into(),
            ..Default::default()
        };
        assert_eq!(
            s.load().err().unwrap(),
            "Login rejected. Check your username and password."
        );
    }
    #[test]
    fn m3u() {
        let s = Source {
            m3u: mock(vec!["#EXTM3U\n#EXTINF:-1,TV\nhttp://localhost/live/1"]),
            ..Default::default()
        };
        assert_eq!(s.load().unwrap().0[0].name, "TV")
    }
    #[test]
    fn protected() {
        let s = Source {
            xtream: true,
            password: "test-secret-123".into(),
            ..Default::default()
        };
        let b = s.seal().unwrap();
        assert!(!String::from_utf8_lossy(&b).contains(&s.password));
        assert!(Source::restore(b).unwrap() == s)
    }
}

fn account_label(v: &Value) -> String {
    let number = |key: &str| {
        v[key]
            .as_i64()
            .or_else(|| v[key].as_str()?.parse::<i64>().ok())
    };
    let count = |key: &str| number(key).map_or_else(|| "—".into(), |n| n.to_string());
    let expires = number("exp_date")
        .filter(|n| *n > 0)
        .and_then(|n| chrono::DateTime::from_timestamp(n, 0))
        .map(|t| {
            t.with_timezone(&chrono::Local)
                .format("%d %b %Y")
                .to_string()
        })
        .unwrap_or_else(|| "unspecified".into());
    let status = match v["status"]
        .as_str()
        .unwrap_or_default()
        .to_lowercase()
        .as_str()
    {
        "active" => "Active",
        "expired" => "Expired",
        "disabled" => "Disabled",
        "banned" => "Banned",
        _ => "Status unavailable",
    };
    format!(
        "{status}  ·  Expires {expires}  ·  Connections {} / {}",
        count("active_cons"),
        count("max_connections")
    )
}
#[test]
fn account_fields() {
    let a = account_label(
        &json!({"status":"Active","active_cons":"1","max_connections":2,"password":"secret","exp_date":"1893456000"}),
    );
    assert!(a.contains("1 / 2") && !a.contains("secret") && !a.contains("unspecified"));
}
