use super::*;
use std::sync::Arc;
const LIME: Color32 = Color32::from_rgb(201, 235, 17);
const WHITE: Color32 = Color32::WHITE;
const DARK: Color32 = Color32::from_rgb(14, 15, 12);
#[derive(Clone, Default)]
pub struct Photo {
    pic: Option<(Arc<[u8]>, String, f32)>,
    faces: [String; 2],
}
fn fresh(path: &std::path::Path, secs: u64) -> bool {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|d| d.as_secs() < secs)
}
fn face(summary: &Value, t: &Team) -> String {
    let mut players = vec![];
    for side in list(&summary["rosters"]).filter(|s| s["team"]["id"] == t.id) {
        players.extend(
            list(&side["roster"])
                .filter(|r| r["starter"] == true)
                .map(|r| &r["athlete"]),
        );
    }
    for side in list(&summary["leaders"]).filter(|s| s["team"]["id"] == t.id) {
        players.extend(
            list(&side["leaders"])
                .flat_map(|c| list(&c["leaders"]))
                .map(|r| &r["athlete"]),
        );
    }
    for side in list(&summary["boxscore"]["players"]).filter(|s| s["team"]["id"] == t.id) {
        players.extend(
            list(&side["statistics"])
                .flat_map(|c| list(&c["athletes"]))
                .filter(|r| r["starter"] == true)
                .map(|r| &r["athlete"]),
        );
    }
    players
        .into_iter()
        .map(sports::photo)
        .find(|u| u.starts_with("https://a.espncdn.com/"))
        .unwrap_or_default()
}
fn download(url: &str) -> Option<(Arc<[u8]>, f32)> {
    if !photo_url(url) {
        return None;
    }
    let path = cache(url);
    let cached = fresh(&path, 86400);
    let bytes = if cached {
        fs::read(&path).ok()?
    } else {
        fetch(url, 4000000)?
    };
    let (w, h) = image::ImageReader::new(std::io::Cursor::new(&bytes))
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()?;
    if w < h || w < 400 || w > 4800 || h > 3200 {
        return None;
    }
    if !cached {
        let _ = storage::atomic(&path, &bytes);
    }
    Some((bytes.into(), w as f32 / h as f32))
}
fn load_photo(g: &Game) -> Photo {
    if individual(g.l) {
        let mut p = Photo::default();
        if LEAGUES[g.l].1.starts_with("mma") {
            for (i, t) in [&g.a, &g.b].iter().enumerate() {
                if t.id.parse::<u64>().is_ok() {
                    p.faces[i] = format!(
                        "https://a.espncdn.com/i/headshots/mma/players/full/{}.png",
                        t.id
                    )
                }
            }
        }
        return p;
    }
    let path = cache(&format!("art-v2:{}:{}:{}", LEAGUES[g.l].1, g.id, g.state));
    let ttl = if g.state == 1 { 900 } else { 43200 };
    let record = read_json(path.clone());
    let restore = || {
        let mut photo = Photo::default();
        for i in 0..2 {
            if let Some(url) = record["faces"][i]
                .as_str()
                .filter(|u| u.starts_with("https://a.espncdn.com/"))
            {
                photo.faces[i] = url.into();
            }
        }
        let url = record["url"].as_str().unwrap_or_default();
        photo.pic =
            download(url).map(|(b, r)| (b, record["credit"].as_str().unwrap_or("ESPN").into(), r));
        photo
    };
    if fresh(&path, ttl) {
        let restored = restore();
        if restored.pic.is_some() || !record["url"].is_string() {
            return restored;
        }
    }
    let base = format!(
        "https://site.api.espn.com/apis/site/v2/sports/{}",
        LEAGUES[g.l].1
    );
    let summary = data::json(&format!("{base}/summary?event={}", g.id));
    let v = summary.as_ref().unwrap_or(&Value::Null);
    let mut faces = [face(v, &g.a), face(v, &g.b)];
    if LEAGUES[g.l].1.starts_with("soccer/") {
        for (i, t) in [&g.a, &g.b].iter().enumerate() {
            if faces[i].is_empty() {
                if let Some(id) = list(&v["rosters"])
                    .filter(|s| s["team"]["id"] == t.id)
                    .flat_map(|s| list(&s["roster"]))
                    .find(|r| {
                        r["starter"] == true
                            && matches!(
                                r["position"]["abbreviation"].as_str(),
                                Some("F" | "CF" | "ST")
                            )
                    })
                    .and_then(|r| r["athlete"]["id"].as_str())
                    .filter(|s| s.parse::<u64>().is_ok())
                {
                    faces[i] =
                        format!("https://a.espncdn.com/i/headshots/soccer/players/full/{id}.png");
                }
            }
        }
    }

    let mut choices: Vec<_> = list(&v["article"]["images"])
        .filter_map(|i| i["url"].as_str())
        .filter(|u| photo_url(u))
        .map(|u| (u.to_string(), "Event coverage · ESPN"))
        .collect();
    for team in [None, Some(&g.a), Some(&g.b)] {
        if let Some(t) = team {
            if t.id.is_empty() || g.id.contains(':') {
                continue;
            }
            let url = format!("{base}/news?team={}&limit=10", t.id);
            let news_path = cache(&url);
            let news = if fresh(&news_path, 3600) {
                read_json(news_path)
            } else if let Some(n) = data::json(&url) {
                let _ = storage::atomic(&news_path, n.to_string().as_bytes());
                n
            } else {
                Value::Null
            };
            if let Some(u) = team_story(&news, g) {
                choices.push((u, "Team coverage · ESPN"))
            }
        }
        for (url, credit) in choices.drain(..).take(3) {
            if let Some((b, r)) = download(&url) {
                let _ = storage::atomic(
                    &path,
                    json!({"url":url,"credit":credit,"faces":faces})
                        .to_string()
                        .as_bytes(),
                );
                return Photo {
                    pic: Some((b, credit.into(), r)),
                    faces,
                };
            }
        }
    }
    if record["url"].is_string() {
        return restore();
    }
    if summary.is_some() {
        let _ = storage::atomic(&path, json!({"faces":faces}).to_string().as_bytes());
    }
    Photo { pic: None, faces }
}

#[derive(Default)]
pub struct Front {
    current: String,
    since: f64,
    offset: f32,
    requested: HashSet<String>,
    photos: HashMap<String, Photo>,
    times: HashMap<String, Instant>,
}
fn key_for(g: &Game) -> String {
    format!("{}-{}", g.l, g.id)
}
fn photo_url(s: &str) -> bool {
    (s.starts_with("https://a.espncdn.com/photo/")
        || s.starts_with("https://espnmedia-cdn.akamaized.net/espn/media/"))
        && !s.contains("logo")
}
fn team_story(news: &Value, g: &Game) -> Option<String> {
    let mut best = None;
    for a in list(&news["articles"]) {
        let ids: Vec<_> = list(&a["categories"])
            .filter(|c| c["type"] == "team")
            .filter_map(|c| c["teamId"].as_u64())
            .map(|id| id.to_string())
            .collect();
        if ids.len() > 4 || !(ids.contains(&g.a.id) || ids.contains(&g.b.id)) {
            continue;
        }
        for img in list(&a["images"]) {
            let Some(url) = img["url"].as_str().filter(|s| photo_url(s)) else {
                continue;
            };
            let w = img["width"].as_u64().unwrap_or(0);
            let h = img["height"].as_u64().unwrap_or(0);
            if w < 500 || h >= w {
                continue;
            }
            let score = if ids.contains(&g.a.id) && ids.contains(&g.b.id) {
                5000 + w
            } else {
                w
            };
            if best.as_ref().is_none_or(|(n, _)| score > *n) {
                best = Some((score, url.to_owned()))
            }
        }
    }
    best.map(|(_, s)| s)
}
fn choices(games: &[Game], fav: &HashSet<String>, now: i64) -> (Vec<usize>, Vec<usize>) {
    let mut ids: Vec<_> = (0..games.len())
        .filter(|&i| {
            let g = &games[i];
            g.state == 1 || g.state == 0 && g.start.timestamp() >= now
        })
        .collect();
    ids.sort_by_key(|&i| (games[i].state != 1, games[i].start));
    let mini = ids.iter().copied().take(5).collect();
    let mut seen = HashSet::new();
    let mut heroes: Vec<_> = ids
        .iter()
        .copied()
        .filter(|&i| {
            let g = &games[i];
            let mut found = false;
            for t in [&g.a, &g.b] {
                let id = key(g.l, t);
                if fav.contains(&id) && seen.insert(id) {
                    found = true
                }
            }
            found
        })
        .collect();
    if heroes.is_empty() {
        heroes = ids
            .iter()
            .copied()
            .filter(|&i| games[i].state == 1)
            .collect()
    }
    if heroes.is_empty() {
        heroes.extend(ids.first().copied())
    }
    (mini, heroes)
}
fn text(p: &Painter, at: Pos2, align: Align2, s: &str, size: f32, color: Color32) {
    p.text(at, align, s, FontId::proportional(size), color);
}
fn pill(ui: &mut Ui, r: Rect, label: &str, highlight: bool, id: Id) -> bool {
    let res = ui
        .interact(r, id, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let p = ui.painter();
    p.rect_filled(
        r,
        30,
        if highlight {
            if res.hovered() {
                WHITE
            } else {
                LIME
            }
        } else {
            Color32::from_white_alpha(if res.hovered() { 65 } else { 27 })
        },
    );
    p.rect_stroke(
        r,
        30,
        Stroke::new(1_f32, Color32::from_white_alpha(44)),
        StrokeKind::Inside,
    );
    text(
        p,
        r.center(),
        Align2::CENTER_CENTER,
        label,
        14.,
        if highlight { DARK } else { WHITE },
    );
    res.clicked()
}
impl App {
    pub fn accept_photo(&mut self, id: String, photo: Photo, ctx: &Context) {
        self.front.requested.remove(&id);
        if self.front.photos.len() >= 48 {
            if let Some(old) = self
                .front
                .photos
                .keys()
                .filter(|s| **s != self.front.current)
                .min_by_key(|s| self.front.times.get(*s))
                .cloned()
            {
                self.front.photos.remove(&old);
                self.front.times.remove(&old);
                ctx.forget_image(&format!("bytes://photo-{old}.jpg"));
            }
        }
        ctx.forget_image(&format!("bytes://photo-{id}.jpg"));
        self.front.times.insert(id.clone(), Instant::now());
        self.front.photos.insert(id, photo);
    }
    fn request_photo(&mut self, g: &Game) {
        let id = key_for(g);
        if let Some(at) = self.front.times.get(&id) {
            if at.elapsed().as_secs() < 900 {
                return;
            }
        }
        if self.front.requested.len() >= 4 {
            return;
        }
        if !self.front.requested.insert(id.clone()) {
            return;
        }
        let tx = self.tx.clone();
        let game = g.clone();
        thread::spawn(move || {
            let photo = load_photo(&game);
            let _ = tx.send(Msg::Photo(id, photo));
        });
    }
    pub(super) fn portrait(&mut self, ui: &Ui, url: &String, c: Pos2, size: f32) -> bool {
        if url.is_empty() {
            return false;
        }
        let rect = Rect::from_center_size(c, Vec2::splat(size));
        if !self.logos.get(url).is_some_and(|b| !b.is_empty()) {
            self.preload(url);
            return false;
        }
        ui.painter()
            .circle_filled(c, size / 2., Color32::from_black_alpha(90));
        Image::from_bytes(format!("bytes://{}.png", url), self.logos[url].clone())
            .corner_radius((size / 2.) as u8)
            .paint_at(ui, rect);
        true
    }
    pub fn card_art(&mut self, ui: &Ui, g: &Game, r: Rect) -> [String; 2] {
        self.request_photo(g);
        let Some(photo) = self.front.photos.get(&key_for(g)) else {
            return Default::default();
        };
        if let Some((bytes, _, aspect)) = &photo.pic {
            let ratio = aspect / r.aspect_ratio();
            let x = (1. - 1. / ratio).max(0.) / 2.;
            let y = (1. - ratio).max(0.) / 2.;
            Image::from_bytes(format!("bytes://photo-{}.jpg", key_for(g)), bytes.clone())
                .corner_radius(18)
                .uv(Rect::from_min_max(pos2(x, y), pos2(1. - x, 1. - y)))
                .tint(Color32::from_white_alpha(125))
                .paint_at(ui, r);
            ui.painter()
                .rect_filled(r, 18, Color32::from_black_alpha(82));
        }
        photo.faces.clone()
    }
    fn details(&mut self, g: &Game) {
        self.search.clear();
        self.stats = Value::Null;
        self.summary_request = None;
        self.tab = Default::default();
        self.dialog = Some((g.clone(), false));
    }
    pub fn front_page(&mut self, ui: &mut Ui) {
        let (mini, heroes) = choices(&self.games, &self.fav, Local::now().timestamp());
        let width = ui.available_width();
        if heroes.is_empty() {
            ui.add_space(62.);
            ui.vertical_centered(|ui| {
                if self.busy {
                    ui.spinner();
                } else {
                    ui.heading("No upcoming fixtures");
                    if ui.button("Browse schedule").clicked() {
                        self.go(Page::Watch)
                    }
                }
            });
            return;
        }
        let gap = 9.;
        let w = ((width - 4. * gap) / 5.).max(171.);
        ScrollArea::horizontal().id_salt("minis").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for i in mini {
                    let g = self.games[i].clone();
                    let (r, res) = ui.allocate_exact_size(vec2(w, 68.), Sense::click());
                    let p = ui.painter().clone();
                    p.rect_filled(
                        r,
                        34,
                        if res.hovered() {
                            style::rgb(0x292D19)
                        } else {
                            Color32::from_black_alpha(172)
                        },
                    );
                    p.rect_stroke(
                        r,
                        34,
                        Stroke::new(
                            1_f32,
                            if res.hovered() {
                                LIME
                            } else {
                                Color32::from_white_alpha(32)
                            },
                        ),
                        StrokeKind::Inside,
                    );
                    for (t, x) in [(&g.a, r.left() + 31.), (&g.b, r.right() - 31.)] {
                        let at = pos2(x, r.center().y);
                        p.circle_filled(at, 21., Color32::from_white_alpha(14));
                        self.logo(ui, t, at, 30.);
                    }
                    text(
                        &p,
                        r.center() - vec2(0., 9.),
                        Align2::CENTER_CENTER,
                        &g.score(self.hide),
                        if w < 193. { 16. } else { 20. },
                        WHITE,
                    );
                    let status = if g.state == 1 {
                        if self.hide {
                            "LIVE".into()
                        } else {
                            format!("• {}", g.status)
                        }
                    } else {
                        g.start.format("%a %d %b").to_string()
                    };
                    text(
                        &p,
                        r.center() + vec2(0., 13.),
                        Align2::CENTER_CENTER,
                        &status,
                        11.,
                        if g.state == 1 {
                            style::rgb(0xFF745B)
                        } else {
                            Color32::LIGHT_GRAY
                        },
                    );
                    if res
                        .on_hover_text(g.title())
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                    {
                        self.details(&g)
                    }
                }
            });
        });
        ui.add_space(6.);
        let height = ui.available_height().max(330.);
        ScrollArea::vertical().id_salt("feature").show(ui, |ui| {
            let (r, res) =
                ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::drag());
            let now = ui.input(|i| i.time);
            let mut index = heroes
                .iter()
                .position(|&i| key_for(&self.games[i]) == self.front.current)
                .unwrap_or(0);
            if self.front.current != key_for(&self.games[heroes[index]]) {
                self.front.since = now;
            }
            if self.dialog.is_some() || res.dragged() {
                self.front.since = now
            }
            let mut step = 0;
            if heroes.len() > 1 {
                if now - self.front.since >= 7. {
                    step = 1;
                }
                let dx = ui.input(|i| {
                    i.pointer
                        .interact_pos()
                        .zip(i.pointer.press_origin())
                        .map_or(0., |(end, start)| end.x - start.x)
                });
                if res.drag_stopped() && dx.abs() > 30. {
                    step = if dx < 0. { 1 } else { heroes.len() - 1 }
                }
                if step > 0 {
                    index = (index + step) % heroes.len();
                    self.front.since = now;
                    self.front.offset = 1.;
                }
            }
            let g = self.games[heroes[index]].clone();
            self.front.current = key_for(&g);
            self.request_photo(&g);
            if heroes.len() > 1 && now - self.front.since > 3. {
                self.request_photo(&self.games[heroes[(index + 1) % heroes.len()]].clone());
            }
            self.front.offset = (self.front.offset - ui.input(|i| i.stable_dt) * 2.4).max(0.);
            if self.front.offset > 0. {
                ui.ctx().request_repaint()
            }
            let mut clip = ui.new_child(UiBuilder::new().max_rect(r));
            clip.set_clip_rect(ui.clip_rect().intersect(r));
            let ui = &mut clip;
            let p = ui.painter().clone();
            let small = r.width() < 675.;
            p.rect_filled(
                r,
                28,
                Color32::from_rgb(g.b.color[0] / 2, g.b.color[1] / 2, g.b.color[2] / 2),
            );
            if let Some((bytes, credit, aspect)) = self
                .front
                .photos
                .get(&self.front.current)
                .and_then(|p| p.pic.as_ref())
            {
                let img = Image::from_bytes(
                    format!("bytes://photo-{}.jpg", self.front.current),
                    bytes.clone(),
                )
                .corner_radius(28);
                let ratio = *aspect / (r.width() / r.height());
                let dx = (1. - 1. / ratio).max(0.) * 0.5;
                let dy = (1. - ratio).max(0.) * 0.35;
                img.uv(Rect::from_min_max(
                    pos2(dx, dy),
                    pos2(1. - dx, 1. - dy * 1.85),
                ))
                .paint_at(ui, r);
                text(
                    &p,
                    r.right_top() + vec2(-22., 24.),
                    Align2::RIGHT_CENTER,
                    credit,
                    11.,
                    WHITE,
                );
            } else {
                let faces = self
                    .front
                    .photos
                    .get(&self.front.current)
                    .map(|p| p.faces.clone())
                    .unwrap_or_default();
                for (i, t) in [&g.a, &g.b].iter().enumerate() {
                    let size = r.height().min(r.width() * 0.48) * 0.49;
                    let center = pos2(
                        r.left() + r.width() * (0.63 + i as f32 * 0.21),
                        r.center().y,
                    );
                    if !self.portrait(ui, &faces[i], center, size) {
                        self.logo(ui, t, center, size * 0.78)
                    }
                }
            }
            let mut shade = Mesh::default();
            for i in 0..=75u32 {
                let t = i as f32 / 75.;
                let alpha = if small {
                    135.
                } else {
                    38. + 188. * (1. - t).powf(1.5)
                };
                let x = r.left() + t * r.width();
                let d = (28. - (x - r.left()).min(r.right() - x)).max(0.);
                let inset = 28. - (784. - d * d).sqrt();
                for y in [r.top() + inset, r.bottom() - inset] {
                    shade.colored_vertex(pos2(x, y), Color32::from_black_alpha(alpha as u8));
                }
                if i > 0 {
                    let n = i * 2;
                    shade.add_triangle(n - 2, n - 1, n);
                    shade.add_triangle(n - 1, n, n + 1);
                }
            }
            p.add(Shape::mesh(shade));
            let x = r.left()
                + if small { 21. } else { r.width() * 0.046 }
                + self.front.offset.powi(2) * 110.;
            let y = r.top() + if small { 30. } else { r.height() * 0.13 };
            let live = g.state == 1;
            let badge = Rect::from_min_size(pos2(x, y), vec2(79., 29.));
            p.rect_filled(badge, 16, LIME);
            text(
                &p,
                badge.center(),
                Align2::CENTER_CENTER,
                if live { "Live" } else { "Up next" },
                13.,
                DARK,
            );
            text(
                &p,
                pos2(x + 93., y + 14.),
                Align2::LEFT_CENTER,
                LEAGUES[g.l].0,
                14.,
                WHITE,
            );
            let font = FontFamily::Name("Display".into());
            let mut size = (r.height() * 0.136).min(r.width() * 0.085).clamp(30., 95.);
            let names = [g.a.name.to_uppercase(), g.b.name.to_uppercase()];
            let max = if small {
                r.width() - 42.
            } else {
                r.width() * 0.57
            };
            for name in &names {
                let actual = p
                    .layout_no_wrap(name.clone(), FontId::new(size, font.clone()), WHITE)
                    .size()
                    .x;
                if actual > max {
                    size *= max / actual;
                }
            }
            for (i, name) in names.iter().enumerate() {
                p.text(
                    pos2(x, y + 42. + i as f32 * size * 1.09),
                    Align2::LEFT_TOP,
                    name,
                    FontId::new(size, font.clone()),
                    WHITE,
                );
            }
            let sy = y + 53. + size * 2.19;
            text(
                &p,
                pos2(x, sy),
                Align2::LEFT_TOP,
                &g.start.format("%A, %d %B  ·  %H:%M").to_string(),
                15.,
                WHITE,
            );
            let cy = (sy + 43.).min(r.bottom() - if small { 125. } else { 90. });
            let watch = g.action(false) != 0;
            let action = Rect::from_min_size(pos2(x, cy), vec2(134., 42.));
            if pill(
                ui,
                action,
                if watch {
                    "▶  Watch now"
                } else {
                    "Match details"
                },
                true,
                Id::new("play-main"),
            ) {
                if watch {
                    self.open(&g, false)
                } else {
                    self.details(&g)
                }
            }
            if pill(
                ui,
                action.translate(vec2(144., 0.)),
                if watch {
                    "Match details"
                } else {
                    "All matches"
                },
                false,
                Id::new("details-main"),
            ) {
                if watch {
                    self.details(&g)
                } else {
                    self.go(Page::Watch)
                }
            }
            if !small && watch {
                let center = r.min + vec2(r.width() * 0.66, r.height() * 0.42);
                let play = ui.interact(
                    Rect::from_center_size(center, Vec2::splat(64.)),
                    Id::new("hero-play"),
                    Sense::click(),
                );
                p.circle_filled(center, if play.hovered() { 35. } else { 32. }, LIME);
                p.add(Shape::convex_polygon(
                    vec![
                        center + vec2(-6., -10.),
                        center + vec2(10., 0.),
                        center + vec2(-6., 10.),
                    ],
                    DARK,
                    Stroke::NONE,
                ));
                if play.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    self.open(&g, false)
                }
            }
            let card = if small {
                Rect::from_min_size(
                    pos2(r.left() + 17., r.bottom() - 78.),
                    vec2(r.width() - 34., 64.),
                )
            } else {
                let s = vec2(
                    (r.width() * 0.30).clamp(229., 381.),
                    (r.height() * 0.26).clamp(110., 164.),
                );
                Rect::from_min_size(r.max - s - vec2(27., 28.), s)
            };
            p.rect_filled(card, 22, Color32::from_black_alpha(208));
            p.rect_stroke(
                card,
                22,
                Stroke::new(1_f32, Color32::from_white_alpha(44)),
                StrokeKind::Inside,
            );
            let c = card.center();
            for (side, t) in [(-1., &g.a), (1., &g.b)] {
                let pos = c + vec2(side * card.width() * 0.348, 0.);
                self.logo(ui, t, pos, if small { 35. } else { 44. });
                if !small {
                    text(
                        &p,
                        pos + vec2(0., 34.),
                        Align2::CENTER_CENTER,
                        &t.code,
                        12.,
                        WHITE,
                    )
                }
            }
            text(
                &p,
                c,
                Align2::CENTER_CENTER,
                &g.score(self.hide),
                if small {
                    26.
                } else {
                    (card.width() * 0.117).min(47.)
                },
                WHITE,
            );
            if !small {
                text(
                    &p,
                    c - vec2(0., card.height() * 0.30),
                    Align2::CENTER_CENTER,
                    if live && !self.hide {
                        &g.status
                    } else {
                        LEAGUES[g.l].0
                    },
                    13.,
                    LIME,
                );
            }
            if ui
                .interact(card, Id::new("hero-score"), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand)
                .clicked()
            {
                self.details(&g)
            }
            if !small && heroes.len() > 1 {
                for i in 0..heroes.len().min(9) {
                    let at = pos2(
                        r.left() + r.width() * 0.046 + 12. + i as f32 * 28.,
                        r.bottom() - 32.,
                    );
                    let dot = Rect::from_center_size(at, vec2(23., 5.));
                    p.rect_filled(
                        dot,
                        3,
                        if i == index % 9 {
                            LIME
                        } else {
                            Color32::from_white_alpha(90)
                        },
                    );
                    if ui
                        .interact(
                            dot.expand2(vec2(1., 9.)),
                            Id::new(("slide", i)),
                            Sense::click(),
                        )
                        .clicked()
                    {
                        self.front.current = key_for(&self.games[heroes[i]]);
                        self.front.since = now;
                        self.front.offset = 1.;
                    }
                }
            }
        });
    }
}
pub fn surface(ctx: &Context) {
    let r = ctx.screen_rect();
    let mut mesh = Mesh::default();
    for j in 0..=8u32 {
        for i in 0..=16u32 {
            let x = i as f32 / 16.;
            let y = j as f32 / 8.;
            let glow = (-7. * (x - 0.51).powi(2) - 6. * y * y).exp();
            mesh.colored_vertex(
                r.min + vec2(x * r.width(), y * r.height()),
                Color32::from_rgb(
                    7 + (39. * glow) as u8,
                    8 + (44. * glow) as u8,
                    6 + (7. * glow) as u8,
                ),
            );
            if i > 0 && j > 0 {
                let n = j * 17 + i;
                mesh.add_triangle(n - 18, n - 17, n);
                mesh.add_triangle(n - 18, n, n - 1);
            }
        }
    }
    ctx.layer_painter(LayerId::background())
        .add(Shape::mesh(mesh));
}
impl App {
    pub fn window_strip(&mut self, ctx: &Context) {
        TopBottomPanel::top("window")
            .show_separator_line(false)
            .frame(Frame::NONE.inner_margin(Margin::symmetric(14, 4)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().button_padding = vec2(5., 1.);
                    ui.spacing_mut().item_spacing.x = 6.;
                    if ui
                        .add_enabled(
                            self.dialog.is_some() || !self.prev.is_empty(),
                            Button::new("‹").frame(false),
                        )
                        .on_hover_text("Back")
                        .clicked()
                    {
                        if self.dialog.take().is_none() {
                            if let Some(p) = self.prev.pop() {
                                self.next.push(self.page);
                                self.page = p;
                                if p == Page::Home || p == Page::Watch {
                                    self.request_scores(false)
                                }
                            }
                        }
                    }
                    if ui
                        .add_enabled(!self.next.is_empty(), Button::new("›").frame(false))
                        .on_hover_text("Forward")
                        .clicked()
                    {
                        if let Some(p) = self.next.pop() {
                            self.prev.push(self.page);
                            self.page = p;
                            if p == Page::Home || p == Page::Watch {
                                self.request_scores(false)
                            }
                        }
                    }
                    if ui
                        .add(Button::new("⟳").frame(false))
                        .on_hover_text("Refresh")
                        .clicked()
                    {
                        self.refresh();
                        self.sources();
                        if self.page == Page::Table {
                            self.load_table()
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        for (i, col) in [0xff605c, 0xffbd44, 0x36ce59].iter().enumerate() {
                            let (r, hit) = ui.allocate_exact_size(vec2(15., 21.), Sense::click());
                            ui.painter()
                                .circle_filled(r.center(), 5.5, style::rgb(*col));
                            if hit.clicked() {
                                ctx.send_viewport_cmd(match i {
                                    0 => ViewportCommand::Close,
                                    1 => ViewportCommand::Minimized(true),
                                    _ => ViewportCommand::Maximized(
                                        !ctx.input(|i| i.viewport().maximized.unwrap_or(false)),
                                    ),
                                })
                            }
                        }
                        let drag = ui.allocate_response(
                            vec2(ui.available_width(), 22.),
                            Sense::click_and_drag(),
                        );
                        if drag.drag_started() {
                            ctx.send_viewport_cmd(ViewportCommand::StartDrag)
                        }
                        if drag.double_clicked() {
                            ctx.send_viewport_cmd(ViewportCommand::Maximized(
                                !ctx.input(|i| i.viewport().maximized.unwrap_or(false)),
                            ))
                        }
                    });
                });
            });
    }
    pub fn navigation(&mut self, ui: &mut Ui) {
        let width = ui.available_width();
        let wide = width >= 815.;
        let pages = [
            (Page::Home, "Home"),
            (Page::Table, "Standings"),
            (Page::Teams, "My Teams"),
            (Page::Watch, "Watch"),
        ];
        let (r, _) =
            ui.allocate_exact_size(vec2(width, if wide { 64. } else { 53. }), Sense::hover());
        let p = ui.painter().clone();
        p.rect_filled(
            r,
            36,
            Color32::from_black_alpha(if self.page == Page::Home { 54 } else { 190 }),
        );
        p.rect_stroke(
            r,
            36,
            Stroke::new(1_f32, Color32::from_white_alpha(24)),
            StrokeKind::Inside,
        );
        let c = r.center();
        style::logo(
            ui,
            Rect::from_center_size(pos2(r.left() + 30., c.y), Vec2::splat(34.)),
        );
        if width > 460. {
            text(
                &p,
                pos2(r.left() + 53., c.y),
                Align2::LEFT_CENTER,
                "SportsHub",
                20.,
                WHITE,
            );
        }
        let mut items = ui.new_child(
            UiBuilder::new()
                .max_rect(r.shrink2(vec2(12., 3.)))
                .layout(Layout::right_to_left(Align::Center)),
        );
        if items
            .add(
                Button::new(RichText::new("Profile").color(DARK).strong())
                    .fill(LIME)
                    .corner_radius(20)
                    .min_size(vec2(83., 36.)),
            )
            .clicked()
        {
            self.go(Page::Account)
        }
        if items
            .add(
                Button::new(RichText::new("⚙").color(WHITE).size(18.))
                    .min_size(Vec2::splat(35.))
                    .fill(Color32::from_white_alpha(20)),
            )
            .on_hover_text("Settings")
            .clicked()
        {
            self.go(Page::Settings)
        }
        if wide {
            for (i, (page, name)) in pages.iter().enumerate() {
                let rect =
                    Rect::from_center_size(c + vec2((i as f32 - 1.5) * 103., 0.), vec2(98., 37.));
                let on = self.page == *page;
                let response = ui
                    .interact(rect, Id::new(("route", i)), Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand);
                if on || response.hovered() {
                    p.rect_filled(
                        rect,
                        22,
                        if on {
                            LIME
                        } else {
                            Color32::from_white_alpha(26)
                        },
                    );
                }
                text(
                    &p,
                    rect.center(),
                    Align2::CENTER_CENTER,
                    name,
                    15.,
                    if on { DARK } else { WHITE },
                );
                if response.clicked() {
                    self.go(*page)
                }
            }
        } else {
            items.menu_button(RichText::new("Menu").color(WHITE), |ui| {
                for (page, name) in pages {
                    if ui.selectable_label(self.page == page, name).clicked() {
                        self.go(page);
                        ui.close_menu();
                    }
                }
            });
        }
    }
    pub fn account_page(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().show(ui, |ui| {
            ui.heading("Profile");
            ui.add_space(12.);
            glass::glass().fill(self.paper()).show(ui, |ui| {
                ui.set_width((ui.available_width() - 8.).min(660.));
                ui.heading(if self.source.configured() {
                    if self.source.xtream {
                        "Xtream Codes"
                    } else {
                        "M3U playlist"
                    }
                } else {
                    "Local profile"
                });
                ui.label(&self.account);
                ui.label(format!(
                    "{} followed teams    ·    {} channels",
                    self.fav.len(),
                    self.channels.len()
                ));
                ui.label(&self.guide_status);
                ui.horizontal_wrapped(|ui| {
                    for (page, name) in [
                        (Page::Teams, "My Teams"),
                        (Page::Guide, "Live TV"),
                        (Page::Settings, "Settings"),
                    ] {
                        if ui.button(name).clicked() {
                            self.go(page)
                        }
                    }
                });
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn game(id: &str, state: i32, h: i64) -> Game {
        Game {
            l: 0,
            id: id.into(),
            a: Team {
                id: id.into(),
                ..Default::default()
            },
            b: Team::default(),
            start: Local::now() + chrono::Duration::hours(h),
            state,
            status: String::new(),
            venue: String::new(),
            networks: vec![],
        }
    }
    #[test]
    fn favorites_and_ticker() {
        let games = [
            game("1", 0, 33),
            game("2", 1, -1),
            game("1", 0, 20),
            game("3", 2, -4),
            game("4", 0, 5),
            game("5", 0, 6),
            game("6", 0, 7),
        ];
        let now = Local::now().timestamp();
        let fav = HashSet::from([key(0, &games[0].a), key(0, &games[4].a)]);
        assert_eq!(
            choices(&games, &fav, now),
            (vec![1, 4, 5, 6, 2], vec![4, 2])
        );
        assert_eq!(choices(&games, &HashSet::new(), now).1, vec![1]);
        assert_eq!(choices(&games[2..], &HashSet::new(), now).1, vec![2]);
    }
    #[test]
    fn only_use_matching_team_heads() {
        let s = json!({"rosters":[{"team":{"id":"5"},"roster":[{"starter":true,"athlete":{"headshot":"https://a.espncdn.com/i/5.png"}}]}]});
        assert!(face(&s, &game("7", 1, 0).a).is_empty());
        assert!(face(&s, &game("5", 1, 0).a).ends_with("5.png"));
    }
    #[test]
    fn matching_photo_only() {
        let news = serde_json::json!({"articles":[{"categories":[{"type":"team","teamId":7}],"images":[{"width":800,"height":450,"url":"https://a.espncdn.com/photo/test.jpg"}]}]});
        assert!(team_story(&news, &game("7", 1, 0)).is_some());
        assert!(team_story(&news, &game("8", 1, 0)).is_none());
    }
}
