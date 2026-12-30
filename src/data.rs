use chrono::{DateTime, Local, NaiveDate};
use serde_json::Value as V;
use std::{io::Read, sync::OnceLock, time::Duration};
include!("catalog.rs");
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
    pub record: String,
    pub side: String,
    pub tint: Option<u32>,
    pub id: String,
    pub name: String,
    pub code: String,

    pub logo: String,
    pub score: String,
}
pub fn best_logo(t: &V) -> Option<&str> {
    let valid = |u: &&str| {
        u.starts_with("https://") && !u.contains("/headshots/") && !u.contains("/photo/")
    };
    list(&t["logos"])
        .filter_map(|x| Some((x, x["href"].as_str().filter(valid)?)))
        .max_by_key(|(x, url)| {
            (
                url.contains("/teamlogos/") && x["width"].as_u64().unwrap_or(0)>=300,
                list(&x["rel"]).any(|r|r=="full"),
                x["width"].as_u64().unwrap_or(0).min(512),
                list(&x["rel"]).any(|r| r == "dark"),
            )
        })
        .map(|(_, url)| url)
        .or_else(|| t["logo"].as_str().filter(valid))
}
pub fn team(c: &V) -> Team {
    let t = &c["team"];
    let logo = best_logo(t).unwrap_or_default().to_string();
    Team {
        record: list(&c["records"])
            .find(|r| r["type"] == "total" || r["name"] == "overall")
            .map(|r| text(&r["summary"]))
            .unwrap_or_default(),
        side: match c["homeAway"].as_str() {
            Some("home") => "Home",
            Some("away") => "Away",
            _ => "",
        }
        .into(),
        tint: t["color"]
            .as_str()
            .and_then(|s| u32::from_str_radix(s.trim_start_matches('#'), 16).ok()),
        id: text(&t["id"]),
        name: text(&t["displayName"]),
        code: text(&t["abbreviation"]),

        logo,
        score: c["score"]
            .as_str()
            .or(c["score"]["displayValue"].as_str())
            .unwrap_or("")
            .into(),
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
        if self.id.starts_with("guide/") {
            return self.a.name.clone();
        }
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
}
pub fn individual(l: usize) -> bool {
    matches!(
        LEAGUES[l].1.split('/').next(),
        Some("tennis" | "mma" | "guide")
    )
}
fn athlete(c: &V, tennis: bool) -> Option<Team> {
    let a = &c["athlete"];
    let id = text(&c["id"]);
    let name = text(&a["displayName"]);
    if id.is_empty() || name.is_empty() {
        return None;
    }
    let sets = list(&c["linescores"])
        .filter(|s| s["winner"] == true)
        .count();
    let score = if tennis && c["linescores"].is_array() {
        sets.to_string()
    } else {
        String::new()
    };
    Some(Team {
        record: String::new(),
        side: String::new(),
        tint: None,
        id,
        code: name.split_whitespace().last()?.chars().take(11).collect(),
        name,
        score,
        logo: text(&a["flag"]["href"]),
    })
}
fn contests(v: &V, l: usize) -> Vec<Game> {
    let tennis = LEAGUES[l].1.starts_with("tennis");
    let mut out = vec![];
    for e in list(&v["events"]) {
        for c in list(&e["competitions"]).chain(
            list(&e["groupings"])
                .filter(|gr| {
                    gr["grouping"]["slug"]
                        .as_str()
                        .is_some_and(|s| s.ends_with("singles"))
                })
                .flat_map(|gr| list(&gr["competitions"])),
        ) {
            let (Some(a), Some(b)) = (
                athlete(&c["competitors"][0], tennis),
                athlete(&c["competitors"][1], tennis),
            ) else {
                continue;
            };
            let Some(start) = c["date"].as_str().and_then(|x| {
                DateTime::parse_from_rfc3339(x)
                    .or_else(|_| DateTime::parse_from_str(x, "%Y-%m-%dT%H:%M%#z"))
                    .ok()
            }) else {
                continue;
            };
            let Some(id) = c["id"].as_str() else { continue };
            let status = &c["status"]["type"];
            let state = match status["state"].as_str() {
                Some("post") => 2,
                Some("in") => 1,
                _ => 0,
            };
            let mut label = text(&status["shortDetail"]);
            if !tennis && state == 2 {
                for i in 0..2 {
                    if c["competitors"][i]["winner"] == true {
                        label = format!("Winner · {}", if i == 0 { &a.code } else { &b.code })
                    }
                }
            }
            out.push(Game {
                l,
                id: format!("{}:{}:{id}", LEAGUES[l].1, text(&e["id"])),
                a,
                b,
                start: start.with_timezone(&Local),
                state,
                status: label,
                venue: text(&c["venue"]["fullName"]),
                networks: list(&c["broadcasts"])
                    .flat_map(|x| list(&x["names"]))
                    .map(text)
                    .collect(),
            });
        }
    }
    out
}
pub fn parse(v: &V, l: usize) -> Vec<Game> {
    if individual(l) {
        return contests(v, l);
    }
    list(&v["events"])
        .filter_map(|e| parse_game(e, l))
        .collect()
}
pub fn parse_game(e: &V, l: usize) -> Option<Game> {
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
}
pub fn board(l: usize, date: NaiveDate) -> String {
    format!(
        "https://site.api.espn.com/apis/site/v2/sports/{}/scoreboard?dates={}",
        LEAGUES[l].1,
        date.format("%Y%m%d")
    )
}
pub fn schedule(key: &str) -> Option<(usize, String)> {
    let (l, id) = key.split_once(':')?;
    let l = l.parse::<usize>().ok()?;
    let path = LEAGUES.get(l)?.1;
    let path = if path.starts_with("soccer/") {
        "soccer/all"
    } else {
        path
    };
    if individual(l) {
        return None;
    }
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

pub struct Broadcast {
    pub game: Game,
    pub end: i64,
    pub channels: Vec<usize>,
}
// Index once per guide update. The guide provides broadcast times, not bout results.
pub fn fights(channels: &[Channel]) -> Vec<Broadcast> {
    let mut events = std::collections::BTreeMap::new();
    let ids = ["guide/kickboxing", "guide/muay-thai", "guide/boxing"]
        .map(|path| LEAGUES.iter().position(|l| l.1 == path).unwrap());
    for (index, c) in channels.iter().enumerate() {
        for (start, end, title) in &c.programs {
            let lower = title.to_ascii_lowercase();
            if !lower.contains("box") && !lower.contains("muay") {
                continue;
            }
            let normalized = format!(" {} ", words(&lower));
            let l = if normalized.contains(" kickboxing ") || normalized.contains(" kick boxing ") {
                ids[0]
            } else if normalized.contains(" muay thai ") || normalized.contains(" muaythai ") {
                ids[1]
            } else if (normalized.contains(" boxing ")
                || normalized.contains(" boxeo ")
                || normalized.contains(" boxe "))
                && !normalized.contains(" boxing day ")
            {
                ids[2]
            } else {
                continue;
            };
            let Some(time) = chrono::DateTime::from_timestamp(*start, 0) else {
                continue;
            };
            let entry = events
                .entry((*start, *end, normalized))
                .or_insert_with(|| Broadcast {
                    game: Game {
                        l,
                        id: format!("{}:{start}:{title}", LEAGUES[l].1),
                        a: Team {
                            name: title.clone(),
                            ..Default::default()
                        },
                        b: Team::default(),
                        start: time.with_timezone(&Local),
                        state: 0,
                        status: String::new(),
                        venue: String::new(),
                        networks: vec![],
                    },
                    end: *end,
                    channels: vec![],
                });
            if entry.channels.last() != Some(&index) {
                entry.channels.push(index);
            }
        }
    }
    events.into_values().collect()
}
#[test]
fn guide_fight_types() {
    let c = Channel {
        programs: [
            "Boxing: A vs B",
            "GLORY Kickboxing",
            "Muay Thai",
            "Boxing Day football",
            "Unboxing",
            "Cycling",
        ]
        .iter()
        .map(|s| (10, 20, s.to_string()))
        .collect(),
        ..Default::default()
    };
    let events = fights(&[c.clone(), c]);
    assert_eq!(events.len(), 3);
    for event in &events {
        assert_eq!(event.channels, vec![0, 1]);
        assert!(event.game.title().len() > 0);
    }
    assert!(events.iter().any(|e| LEAGUES[e.game.l].0 == "Kickboxing"));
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
            // The earlier guide owns overlapping slots. Later guides fill gaps.
            if c.programs.is_empty() {
                c.programs.clone_from(v);
            } else if !v.is_empty() {
                let mut next = 0;
                let mut gaps = Vec::new();
                for item in v {
                    while next < c.programs.len() && c.programs[next].1 <= item.0 {
                        next += 1;
                    }
                    if next == c.programs.len() || c.programs[next].0 >= item.1 {
                        gaps.push(item.clone());
                    }
                }
                c.programs.extend(gaps);
                c.programs.sort_by_key(|s| s.0);
            }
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
// Prepared on the provider worker. Keep only public station names, never stream URLs.
pub struct Station {
    name: String,
    pub variant: String,
}
impl Station {
    pub fn index(channels: &[Channel]) -> Vec<Self> {
        channels
            .iter()
            .map(|c| Self {
                name: format!(" {} ", words(&c.name)),
                variant: variant(&c.name).0,
            })
            .collect()
    }
}
fn needle(value: &str) -> Option<String> {
    let key = words(value);
    (key.len() >= 3).then(|| format!(" {key} "))
}
pub fn match_rank(game: &Game) -> impl Fn(&Channel, Option<&Station>) -> i32 {
    let teams = [&game.a, &game.b].map(|t| (needle(&t.name), needle(&t.code)));
    let networks: Vec<_> = game.networks.iter().filter_map(|n| needle(n)).collect();
    move |c, entry| {
        let raw;
        let station = if let Some(e) = entry {
            &e.name
        } else {
            raw = format!(" {} ", words(&c.name));
            &raw
        };
        // Guide titles can change between clicks, so read them at match time.
        let program = if c.now.is_empty() {
            String::new()
        } else {
            format!(" {} ", words(&c.now))
        };
        let team = |(name, code): &(Option<String>, Option<String>)| {
            name.as_ref()
                .is_some_and(|s| station.contains(s) || program.contains(s))
                || code.as_ref().is_some_and(|s| program.contains(s))
        };
        match (team(&teams[0]), team(&teams[1])) {
            (true, true) => 100,
            (true, false) | (false, true) => 50,
            _ if networks.iter().any(|n| station.contains(n)) => 20,
            _ => 0,
        }
    }
}
#[cfg(test)]
fn includes(text: &str, term: &str) -> bool {
    let term = words(term);
    term.len() >= 3 && format!(" {text} ").contains(&format!(" {term} "))
}
#[cfg(test)]
fn quality(c: &Channel, g: &Game) -> i32 {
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

#[cfg(test)]
mod sports_tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn separate_bouts() {
        let c = json!({"id":"9","date":"2026-12-26T18:00Z","competitors":[{"id":"10","athlete":{"displayName":"A Test"}},{"id":"11","athlete":{"displayName":"B Test"}}]});
        let mut d = c.clone();
        d["id"] = json!("10");
        let v = json!({"events":[{"id":"44","competitions":[c,d]}]});
        let games = parse(&v, 19);
        assert_eq!(games.len(), 2);
        assert_ne!(games[0].id, games[1].id);
        assert_eq!(games[0].a.id, "10");
    }
    #[test]
    fn singles_only() {
        let c = json!({"id":"9","date":"2026-12-26T18:00Z","competitors":[{"id":"10","linescores":[{"winner":true,"value":6}],"athlete":{"displayName":"A Test"}},{"id":"11","linescores":[{"winner":false,"value":4}],"athlete":{"displayName":"B Test"}}]});
        let v = json!({"events":[{"id":"12","groupings":[{"grouping":{"slug":"mens-singles"},"competitions":[c]},{"grouping":{"slug":"mens-doubles"},"competitions":[c]}]}]});
        let games = parse(&v, 17);
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].a.score, "1");
        assert_eq!(games[0].b.score, "0");
    }
}

#[test]
fn chooses_sharp_dark_logo() {
    let t = serde_json::json!({"logo":"https://test/small","logos":[{"href":"https://test/100","width":100},{"href":"https://test/500","width":500},{"href":"https://test/dark","width":500,"rel":["dark"]}]});
    assert_eq!(best_logo(&t), Some("https://test/dark"));
    assert!(best_logo(&serde_json::json!({"logo":"https://test/headshots/athlete.png"})).is_none());
}
#[test]
fn poster_shows_local_time_before_start() {
    let v = serde_json::json!({"events":[{"id":"7","date":"2026-12-27T19:00Z","competitions":[{"competitors":[{},{}]}]}]});
    let g = parse(&v, 1).remove(0);
    assert_eq!(g.score(false), g.start.format("%H:%M").to_string());
}
#[test]
fn poster_hides_live_score() {
    let v = serde_json::json!({"events":[{"id":"8","date":"2026-12-27T19:00Z","competitions":[{"venue":{"fullName":"Old Trafford"},"competitors":[{"score":"2"},{"score":"0"}]}]}]});
    let mut g = parse(&v, 1).remove(0);
    g.state = 1;
    assert_eq!(g.score(true), "LIVE");
    assert_eq!(g.venue, "Old Trafford");
}

#[test]
fn indexed_ranking_matches_reference() {
    let mut game = Game {
        l: 0,
        id: String::new(),
        a: Team::default(),
        b: Team::default(),
        start: Local::now(),
        state: 1,
        status: String::new(),
        venue: String::new(),
        networks: vec!["ESPN 1".into()],
    };
    game.a.name = "Real Madrid".into();
    game.b.name = "Getafe".into();
    game.a.code = "RMA".into();
    let rank = match_rank(&game);
    let bench = std::env::var_os("SPORTSHUB_BENCH").is_some();
    let channels: Vec<_> = (0..if bench { 58000 } else { 8 })
        .map(|i| Channel {
            name: ["ESPN 12", "US: ESPN 1 HD", "Real-Madrid", "Other"][i % 4].into(),
            now: if i % 5 == 0 {
                "RMA vs Getafe".into()
            } else {
                String::new()
            },
            ..Default::default()
        })
        .collect();
    let index = Station::index(&channels);
    let start = std::time::Instant::now();
    let expected: Vec<_> = channels.iter().map(|c| quality(c, &game)).collect();
    let before = start.elapsed();
    let start = std::time::Instant::now();
    let actual: Vec<_> = channels
        .iter()
        .zip(&index)
        .map(|(c, s)| rank(c, Some(s)))
        .collect();
    let after = start.elapsed();
    assert_eq!(actual, expected);
    if bench {
        println!("58k rankings: reference {before:?}, indexed {after:?}");
    }
    let mut changed = channels[0].clone();
    changed.now.clear();
    assert_eq!(rank(&changed, Some(&index[0])), 0);
    assert_eq!(rank(&channels[0], None), 100);
}

pub fn restore_listings(previous: &[Channel], incoming: &mut [Channel]) {
    let mut prior = std::collections::HashMap::new();
    for ch in previous.iter().filter(|c| !c.programs.is_empty()) {
        // Providers often omit guide IDs. Only reuse those listings for the same stream.
        let key = if ch.id.trim().is_empty() {
            (false, ch.url.as_str())
        } else {
            (true, ch.id.as_str())
        };
        if !key.1.is_empty() {
            prior.insert(key, &ch.programs);
        }
    }
    for ch in incoming.iter_mut().filter(|c| c.programs.is_empty()) {
        let key = if ch.id.trim().is_empty() {
            (false, ch.url.as_str())
        } else {
            (true, ch.id.as_str())
        };
        if let Some(old) = prior.get(&key) {
            ch.programs.clone_from(old);
        }
    }
}
#[test]
fn missing_guide_ids_never_share_listings() {
    let prev = Channel {
        url: "one".into(),
        programs: vec![(1, 2, "Match".into())],
        ..Default::default()
    };
    let mut channels = ["two", "one", ""].map(|s| Channel {
        url: s.into(),
        ..Default::default()
    });
    restore_listings(&[prev], &mut channels);
    assert!(channels[0].programs.is_empty() && channels[2].programs.is_empty());
    assert_eq!(channels[1].programs[0].2, "Match");
}
