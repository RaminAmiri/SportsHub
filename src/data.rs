use chrono::{DateTime, Local, NaiveDate};
use serde_json::Value as V;
use std::{io::Read, sync::OnceLock, time::Duration};
pub const LEAGUES: &[(&str, &str)] = &[
    ("NBA", "basketball/nba"),
    ("Premier League", "soccer/eng.1"),
    ("NFL", "football/nfl"),
    ("NHL", "hockey/nhl"),
    ("LaLiga", "soccer/esp.1"),
    ("Champions League", "soccer/uefa.champions"),
    ("Serie A", "soccer/ita.1"),
    ("Bundesliga", "soccer/ger.1"),
    ("MLB", "baseball/mlb"),
    ("Ligue 1", "soccer/fra.1"),
    ("MLS", "soccer/usa.1"),
    ("Europa League", "soccer/uefa.europa"),
    ("Championship", "soccer/eng.2"),
    ("Eredivisie", "soccer/ned.1"),
    ("Primeira Liga", "soccer/por.1"),
    ("Süper Lig", "soccer/tur.1"),
];
pub fn fetch(url: &str, max: u64) -> Option<Vec<u8>> {
    static HTTP: OnceLock<ureq::Agent> = OnceLock::new();
    let mut b = vec![];
    let input: Box<dyn Read> = if url.starts_with("https://") || url.starts_with("http://") {
        let agent = HTTP.get_or_init(|| {
            ureq::AgentBuilder::new()
                .tls_connector(std::sync::Arc::new(
                    native_tls::TlsConnector::new().unwrap(),
                ))
                .timeout(Duration::from_secs(18))
                .build()
        });
        agent.get(url).call().ok()?.into_reader()
    } else {
        Box::new(std::fs::File::open(url).ok()?)
    };
    input.take(max + 1).read_to_end(&mut b).ok()?;
    (b.len() as u64 <= max).then_some(b)
}
pub fn json(url: &str) -> Option<V> {
    serde_json::from_slice(&fetch(url, 16000000)?).ok()
}
fn text(v: &V) -> String {
    v.as_str().unwrap_or_default().to_owned()
}
pub fn list(v: &V) -> impl Iterator<Item = &V> {
    v.as_array().into_iter().flatten()
}
#[derive(Clone, Default, Debug)]
pub struct Team {
    pub id: String,
    pub name: String,
    pub code: String,
    pub color: [u8; 3],
    pub logo: String,
    pub score: String,
    pub record: String,
}
pub fn team(c: &V) -> Team {
    let t = &c["team"];
    let rgb = u32::from_str_radix(&text(&t["color"]), 16)
        .unwrap_or(0x345775)
        .to_be_bytes();
    let mut logo = text(&t["logo"]);
    if logo.is_empty() {
        logo = text(&t["logos"][0]["href"])
    }
    Team {
        id: text(&t["id"]),
        name: text(&t["displayName"]),
        code: text(&t["abbreviation"]),
        color: [rgb[1], rgb[2], rgb[3]],
        logo,
        score: c["score"]
            .as_str()
            .or(c["score"]["displayValue"].as_str())
            .unwrap_or("")
            .into(),
        record: text(&c["records"][0]["summary"]),
    }
}
#[derive(Clone, Debug)]
pub struct Game {
    pub l: usize,
    pub id: String,
    pub a: Team,
    pub b: Team,
    pub start: DateTime<Local>,
    pub state: i32,
    pub status: String,
    pub venue: String,
    pub networks: Vec<String>,
}
impl Game {
    pub fn title(&self) -> String {
        format!("{} vs {}", self.a.name, self.b.name)
    }
    pub fn day(&self) -> NaiveDate {
        self.start.date_naive()
    }
    pub fn score(&self, hide: bool) -> String {
        if self.state == 0 {
            self.start.format("%H:%M").to_string()
        } else if hide || self.a.score.is_empty() {
            if self.state == 1 { "LIVE" } else { "FINAL" }.into()
        } else {
            format!("{} – {}", self.a.score, self.b.score)
        }
    }
    pub fn action(&self, matched: bool) -> i32 {
        let d = |day: NaiveDate| day.format("%Y%m%d").to_string().parse().unwrap();
        sportshub::match_action(
            self.state,
            d(self.day()),
            d(Local::now().date_naive()),
            matched as i32,
            0,
        )
    }
}
pub fn parse(v: &V, l: usize) -> Vec<Game> {
    list(&v["events"])
        .filter_map(|e| {
            let c = &e["competitions"][0];
            let sides = c["competitors"].as_array()?;
            if sides.len() < 2 {
                return None;
            }
            let a = if sides[0]["homeAway"] == "home" && !LEAGUES[l].1.starts_with("soccer") {
                1
            } else {
                0
            };
            let status = if e["status"].is_object() {
                &e["status"]["type"]
            } else {
                &c["status"]["type"]
            };
            Some(Game {
                l,
                id: text(&e["id"]),
                a: team(&sides[a]),
                b: team(&sides[1 - a]),
                start: {
                    let t = e["date"].as_str()?;
                    DateTime::parse_from_rfc3339(t)
                        .or_else(|_| DateTime::parse_from_str(t, "%Y-%m-%dT%H:%M%#z"))
                        .ok()?
                }
                .with_timezone(&Local),
                state: match status["state"].as_str() {
                    Some("in") => 1,
                    Some("post") => 2,
                    _ => 0,
                },
                status: text(&status["shortDetail"]),
                venue: text(&c["venue"]["fullName"]),
                networks: list(&c["broadcasts"])
                    .flat_map(|x| list(&x["names"]))
                    .map(text)
                    .collect(),
            })
        })
        .collect()
}
pub fn board(l: usize, date: NaiveDate) -> String {
    format!(
        "https://site.api.espn.com/apis/site/v2/sports/{}/scoreboard?dates={}",
        LEAGUES[l].1,
        date.format("%Y%m%d")
    )
}
pub fn standings(l: usize) -> String {
    format!(
        "https://site.api.espn.com/apis/v2/sports/{}/standings",
        LEAGUES[l].1
    )
}
pub fn schedule(key: &str) -> Option<(usize, String)> {
    let (l, id) = key.split_once(':')?;
    let l = l.parse::<usize>().ok()?;
    let path = LEAGUES.get(l)?.1;
    Some((
        l,
        format!(
            "https://site.api.espn.com/apis/site/v2/sports/{path}/teams/{id}/schedule?fixture=true"
        ),
    ))
}
#[derive(Default, Clone)]
pub struct Channel {
    pub name: String,
    pub id: String,
    pub url: String,
    pub group: String,
    pub now: String,
    pub programs: Vec<(i64, i64, String)>,
}
pub fn playlist(s: &str) -> Vec<Channel> {
    let mut channels = vec![];
    let mut entry = None;
    for line in s.lines().map(str::trim) {
        if line.starts_with("#EXTINF:") {
            let attr = |k: &str| {
                line.split_once(&format!("{k}=\""))
                    .and_then(|(_, s)| s.split('"').next())
                    .unwrap_or("")
                    .to_owned()
            };
            entry = Some(Channel {
                name: line.rsplit(',').next().unwrap_or("").into(),
                id: attr("tvg-id"),
                group: attr("group-title"),
                ..Default::default()
            })
        } else if line.starts_with("https://") || line.starts_with("http://") {
            if let Some(mut c) = entry.take() {
                if !line.contains("/movie/") && !line.contains("/series/") {
                    c.url = line.into();
                    channels.push(c)
                }
            }
        }
    }
    channels
}
pub fn advance(channels: &mut [Channel], now: i64) {
    for c in channels {
        let title = c
            .programs
            .iter()
            .find(|(a, b, _)| *a <= now && now < *b)
            .map(|s| s.2.as_str())
            .unwrap_or_default();
        if c.now != title {
            c.now = title.to_owned()
        }
    }
}
pub fn guide(xml: &[u8], channels: &mut [Channel]) -> bool {
    use quick_xml::{events::Event, Reader};
    let mut plain = Vec::new();
    let xml = if xml.starts_with(&[31, 139]) {
        if flate2::read::GzDecoder::new(xml)
            .take(160000001)
            .read_to_end(&mut plain)
            .is_err()
            || plain.len() > 160000000
        {
            return false;
        }
        &plain[..]
    } else {
        xml
    };
    let mut reader = Reader::from_reader(xml);
    let mut active = None;
    let mut title = false;
    let mut valid = false;
    let mut slots: std::collections::HashMap<String, Vec<(i64, i64, String)>> = channels
        .iter()
        .filter(|c| !c.id.is_empty())
        .map(|c| (c.id.clone(), vec![]))
        .collect();
    let now = chrono::Utc::now().timestamp();
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) if e.name().as_ref() == b"programme" => {
                let attr = |key: &[u8]| {
                    e.attributes()
                        .flatten()
                        .find(|a| a.key.as_ref() == key)
                        .and_then(|a| a.unescape_value().ok().map(|s| s.into_owned()))
                };
                let date = |key: &[u8]| {
                    let s = attr(key)?;
                    DateTime::parse_from_str(s.trim(), "%Y%m%d%H%M%S %z")
                        .ok()
                        .map(|d| d.timestamp())
                };
                active = match (date(b"start"), date(b"stop"), attr(b"channel")) {
                    (Some(a), Some(b), Some(id))
                        if a < b && b > now && a < now + 86400 && slots.contains_key(&id) =>
                    {
                        Some((a, b, id))
                    }
                    _ => None,
                };
            }
            Ok(Event::Start(e)) => title = e.name().as_ref() == b"title",
            Ok(Event::End(e)) => {
                title = false;
                if e.name().as_ref() == b"tv" {
                    valid = true
                }
                if e.name().as_ref() == b"programme" {
                    active = None
                }
            }
            Ok(Event::Text(t)) if title => {
                if let Some((a, b, id)) = active.take() {
                    slots.get_mut(&id).unwrap().push((
                        a,
                        b,
                        t.unescape().unwrap_or_default().into_owned(),
                    ));
                }
            }
            Ok(Event::CData(t)) if title => {
                if let Some((a, b, id)) = active.take() {
                    slots.get_mut(&id).unwrap().push((
                        a,
                        b,
                        String::from_utf8_lossy(&t).into_owned(),
                    ));
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => return false,
            _ => (),
        }
    }
    if !valid {
        return false;
    }
    for v in slots.values_mut() {
        v.sort_by_key(|s| s.0)
    }
    for c in channels.iter_mut() {
        if let Some(v) = slots.get(&c.id) {
            c.programs = v.clone()
        }
    }
    advance(channels, now);
    true
}
#[test]
fn rolls_guide_at_boundary() {
    let mut channels = [Channel {
        programs: vec![(10, 20, "First".into()), (20, 30, "Second".into())],
        ..Default::default()
    }];
    for (time, name) in [(19, "First"), (20, "Second"), (30, "")] {
        advance(&mut channels, time);
        assert_eq!(channels[0].now, name)
    }
    assert!(!guide(b"<tv><programme>", &mut channels));
    assert_eq!(channels[0].programs.len(), 2);
}
fn words(s: &str) -> String {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}
pub fn variant(name: &str) -> (String, &'static str) {
    let mut tier = "Auto";
    let key = words(name)
        .split_whitespace()
        .filter(|w| {
            let tag = match *w {
                "uhd" | "4k" | "2160p" => "4K",
                "fhd" | "1080p" | "1080i" => "FHD",
                "hd" | "720p" => "HD",
                "sd" | "480p" => "SD",
                _ => return true,
            };
            tier = tag;
            false
        })
        .collect::<Vec<_>>()
        .join(" ");
    (key, tier)
}
fn includes(text: &str, term: &str) -> bool {
    let term = words(term);
    term.len() >= 3 && format!(" {text} ").contains(&format!(" {term} "))
}
pub fn quality(c: &Channel, g: &Game) -> i32 {
    let program = words(&c.now);
    let station = words(&c.name);
    let team = |t: &Team| {
        includes(&program, &t.name) || includes(&station, &t.name) || includes(&program, &t.code)
    };
    match (team(&g.a), team(&g.b)) {
        (true, true) => 100,
        (true, false) | (false, true) => 50,
        _ if g.networks.iter().any(|n| includes(&station, n)) => 20,
        _ => 0,
    }
}
#[test]
fn variants_and_boundaries() {
    assert_eq!(variant("UK: Sky 1 FHD"), ("uk sky 1".into(), "FHD"));
    assert!(!includes("espn 12", "ESPN 1"));
    assert!(includes("real madrid vs getafe", "Real-Madrid"));
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn live_only() {
        let c=playlist("#EXTINF:-1 tvg-id=\"a\",TV\nhttps://host/live/1\n#EXTINF:-1,Film\nhttps://host/movie/2");
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].id, "a");
    }
    #[test]
    fn scores() {
        let v = serde_json::json!({"events":[{"date":"2026-12-10T15:30Z","competitions":[{"competitors":[{"team":{"id":"1"}},{"team":{"id":"2"}}]}]}]});
        assert_eq!(parse(&v, 0).len(), 1);
    }
}

#[cfg(test)]
mod guide_tests {
    use super::*;
    #[test]
    fn guide_only_selects_current_show() {
        let mut c = playlist("#EXTINF:-1 tvg-id=\"a\",Sports\nhttps://example.invalid/live/1");
        guide(br#"<tv><programme start="20020101000000 +0000" stop="20030101000000 +0000" channel="a"><title>Old</title></programme><programme start="20200101000000 +0000" stop="20990101000000 +0000" channel="a"><title>Home &amp; Away</title></programme></tv>"#,&mut c);
        assert_eq!(c[0].now, "Home & Away");
    }
}

#[test]
fn compressed_xml_and_cdata() {
    use std::io::Write;
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    encoder.write_all(br#"<tv><programme channel="a" start="20200101000000 +0000" stop="20990101000000 +0000"><title><![CDATA[Home & Away]]></title></programme></tv>"#).unwrap();
    let mut channels = [Channel {
        id: "a".into(),
        ..Default::default()
    }];
    assert!(guide(&encoder.finish().unwrap(), &mut channels));
    assert_eq!(channels[0].now, "Home & Away");
}
