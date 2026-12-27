use super::*;
use std::sync::Arc;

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
    pub leagues: HashMap<usize, String>,
    slim: bool,
    hide_scores: bool,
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
pub(super) fn symbol(code: u32) -> RichText {
    RichText::new(char::from_u32(code).unwrap().to_string())
        .font(FontId::new(15., FontFamily::Name("Icons".into())))
}
fn icon(ui: &mut Ui, code: u32, tip: &str) -> bool {
    ui.add_sized([26., 26.], Button::new(symbol(code)).frame(false))
        .on_hover_text(tip)
        .clicked()
}
fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("Display".into()))
}
const NAV: [(Page, &str, u32); 7] = [
    (Page::Home, "Home", 0xe80f),
    (Page::Watch, "Watch", 0xe768),
    (Page::Guide, "Live TV", 0xe7f4),
    (Page::Table, "Standings", 0xe9d9),
    (Page::Teams, "My Teams", 0xe734),
    (Page::Account, "Profile", 0xe77b),
    (Page::Settings, "Settings", 0xe713),
];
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
                .tint(Color32::from_white_alpha(145))
                .paint_at(ui, r);
            ui.painter()
                .rect_filled(r, 18, Color32::from_black_alpha(122));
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

    pub fn mobile_nav(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.menu_button(symbol(0xe700), |ui| {
                for (page, name, _) in NAV {
                    if ui.selectable_label(page == self.page, name).clicked() {
                        self.go(page);
                        ui.close_menu()
                    }
                }
            });
            ui.strong(NAV.iter().find(|n| n.0 == self.page).unwrap().1);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon(ui, 0xe713, "Settings") {
                    self.go(Page::Settings)
                }
                if icon(ui, 0xe768, "Watch") {
                    self.go(Page::Watch)
                }
                if icon(ui, 0xe80f, "Home") {
                    self.go(Page::Home)
                }
            });
        });
    }
    pub fn rails(&mut self, ctx: &Context) {
        let width = ctx.screen_rect().width();
        if width < 640. {
            return;
        }
        let slim = self.front.slim || width < 850.;
        let side = if slim {
            60.
        } else {
            (width * 0.158).clamp(177., 238.)
        };
        SidePanel::left("library")
            .exact_width(side)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::NONE.inner_margin(10))
            .show(ctx, |ui| {
                ScrollArea::vertical().id_salt("navigation").show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 3.;
                    for (i, (page, name, code)) in NAV.iter().copied().enumerate() {
                        if i == 3 || i == 5 {
                            ui.add_space(13.);
                            if !slim {
                                ui.horizontal(|ui| {
                                    ui.add_space(9.);
                                    ui.weak(if i == 3 { "Library" } else { "Personal" });
                                });
                                ui.add_space(4.);
                            }
                        }
                        let (r, hit) =
                            ui.allocate_exact_size(vec2(ui.available_width(), 35.), Sense::click());
                        let on = self.page == page;
                        let p = ui.painter();
                        if on || hit.hovered() {
                            p.rect_filled(
                                r,
                                7,
                                if on {
                                    self.accent().gamma_multiply(0.18)
                                } else {
                                    self.paper()
                                },
                            );
                        }
                        let color = if on {
                            self.accent()
                        } else if hit.hovered() {
                            WHITE
                        } else {
                            Color32::from_gray(192)
                        };
                        p.text(
                            r.left_center() + vec2(19., 0.),
                            Align2::CENTER_CENTER,
                            char::from_u32(code).unwrap(),
                            FontId::new(15., FontFamily::Name("Icons".into())),
                            color,
                        );
                        if !slim {
                            text(
                                p,
                                r.left_center() + vec2(39., 0.),
                                Align2::LEFT_CENTER,
                                name,
                                15.,
                                color,
                            );
                        }
                        if hit.on_hover_text(name).clicked() {
                            self.go(page)
                        }
                    }
                    if !slim {
                        ui.add_space(20.);
                        ui.horizontal(|ui| {
                            ui.add_space(9.);
                            ui.weak("Competitions");
                        });
                        ui.add_space(6.);
                        let mut ids: Vec<usize> = (0..LEAGUES.len())
                            .filter(|&l| self.games.iter().any(|g| g.l == l))
                            .collect();
                        ids.sort_by_key(|&l| !self.games.iter().any(|g| g.l == l && g.state == 1));
                        for l in ids {
                            let logo = self.front.leagues.get(&l).cloned();
                            let (r, hit) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 37.),
                                Sense::click(),
                            );
                            if hit.hovered() || (self.page == Page::Watch && self.filter == Some(l))
                            {
                                ui.painter()
                                    .rect_filled(r, 6, Color32::from_white_alpha(13));
                            }
                            let c = r.left_center() + vec2(19., 0.);
                            ui.painter().rect_filled(
                                Rect::from_center_size(c, Vec2::splat(25.)),
                                5,
                                self.paper(),
                            );
                            if let Some(url) = logo {
                                self.artwork(ui, &url, Rect::from_center_size(c, Vec2::splat(21.)))
                            } else {
                                text(
                                    ui.painter(),
                                    c,
                                    Align2::CENTER_CENTER,
                                    &LEAGUES[l].0.chars().take(2).collect::<String>(),
                                    11.,
                                    self.accent(),
                                )
                            }
                            text(
                                ui.painter(),
                                r.left_center() + vec2(39., 0.),
                                Align2::LEFT_CENTER,
                                LEAGUES[l].0,
                                13.,
                                Color32::from_gray(200),
                            );
                            if hit.clicked() {
                                self.filter = Some(l);
                                self.date = today();
                                self.go(Page::Watch)
                            }
                        }
                    }
                });
            });
        if width >= 1010.
            && !self.front.hide_scores
            && !matches!(self.page, Page::Settings | Page::Account)
        {
            SidePanel::right("results")
                .exact_width((width * 0.212).clamp(224., 345.))
                .resizable(false)
                .show_separator_line(false)
                .frame(Frame::NONE.inner_margin(Margin::symmetric(15, 10)))
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.strong("Scoreboard");
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if icon(ui, if self.hide { 0xed1a } else { 0xe7b3 }, "Toggle scores") {
                                self.hide = !self.hide;
                                self.save_config()
                            }
                        });
                    });
                    ui.add_space(9.);
                    let (mini, _) = choices(&self.games, &self.fav, Local::now().timestamp());
                    ScrollArea::vertical().id_salt("ticker").show(ui, |ui| {
                        if mini.is_empty() {
                            ui.weak("No upcoming games");
                        }
                        for i in mini {
                            let g = self.games[i].clone();
                            let (r, hit) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 107.),
                                Sense::click(),
                            );
                            let p = ui.painter().clone();
                            if hit.hovered() {
                                p.rect_filled(r, 9, Color32::from_white_alpha(12));
                            }
                            text(
                                &p,
                                r.min + vec2(9., 13.),
                                Align2::LEFT_CENTER,
                                LEAGUES[g.l].0,
                                12.,
                                Color32::from_gray(170),
                            );
                            let live = g.state == 1;
                            text(
                                &p,
                                r.right_top() + vec2(-9., 13.),
                                Align2::RIGHT_CENTER,
                                if live { "Live" } else { "Upcoming" },
                                12.,
                                self.accent(),
                            );
                            for (j, t) in [&g.a, &g.b].iter().enumerate() {
                                let pos = r.min + vec2(20., 41. + j as f32 * 30.);
                                self.logo(ui, t, pos, 22.);
                                let title =
                                    if p.layout_no_wrap(
                                        t.name.clone(),
                                        FontId::proportional(14.),
                                        WHITE,
                                    )
                                    .size()
                                    .x > r.width() - 89.
                                    {
                                        &t.code
                                    } else {
                                        &t.name
                                    };
                                text(
                                    &p,
                                    pos + vec2(21., 0.),
                                    Align2::LEFT_CENTER,
                                    title,
                                    14.,
                                    WHITE,
                                );
                                if live && !self.hide {
                                    p.text(
                                        pos2(r.right() - 9., pos.y),
                                        Align2::RIGHT_CENTER,
                                        &t.score,
                                        bold(15.),
                                        WHITE,
                                    );
                                }
                            }
                            text(
                                &p,
                                r.left_bottom() + vec2(9., -12.),
                                Align2::LEFT_CENTER,
                                &if live {
                                    if self.hide {
                                        "In progress".into()
                                    } else {
                                        g.status.clone()
                                    }
                                } else {
                                    g.start.format("%a, %b %d   ·   %H:%M").to_string()
                                },
                                12.,
                                Color32::from_gray(163),
                            );
                            p.line_segment(
                                [r.left_bottom(), r.right_bottom()],
                                Stroke::new(1f32, self.paper()),
                            );
                            if hit.clicked() {
                                self.details(&g)
                            }
                        }
                    });
                });
        }
    }

    pub fn front_page(&mut self, ui: &mut Ui) {
        let (mini, heroes) = choices(&self.games, &self.fav, Local::now().timestamp());
        if heroes.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(90.);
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
        let height = (ui.available_height() * 0.47).clamp(252., 434.);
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
            if self.dialog.is_some() || ui.memory(|m| m.any_popup_open()) || res.dragged() {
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

            let p = ui.painter().clone();
            let w = r.width();
            let small = w < 515.;
            p.rect_filled(
                r,
                14,
                Color32::from_rgb(g.a.color[0] / 2, g.a.color[1] / 2, g.a.color[2] / 2),
            );
            if let Some((bytes, credit, ratio)) = self
                .front
                .photos
                .get(&self.front.current)
                .and_then(|p| p.pic.as_ref())
            {
                let rel = ratio / r.aspect_ratio();
                let dx = (1. - 1. / rel).max(0.) / 2.;
                let dy = (1. - rel).max(0.);
                Image::from_bytes(
                    format!("bytes://photo-{}.jpg", self.front.current),
                    bytes.clone(),
                )
                .corner_radius(14)
                .uv(Rect::from_min_max(
                    pos2(dx, dy * 0.32),
                    pos2(1. - dx, 1. - dy * 0.68),
                ))
                .paint_at(ui, r);
                text(
                    &p,
                    r.right_top() + vec2(-14., 15.),
                    Align2::RIGHT_CENTER,
                    credit,
                    10.,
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
                    let center = r.center() + vec2((i as f32 - 0.5) * w * 0.43, -32.);
                    let size = (height * 0.52).min(w * 0.33);
                    if !self.portrait(ui, &faces[i], center, size) {
                        self.logo(ui, t, center, size * 0.8);
                    }
                }
            }
            let mut shade = Mesh::default();
            for (j, (y, a)) in [(0.12, 0), (0.44, 16), (0.68, 190), (0.92, 250), (1., 255)]
                .into_iter()
                .enumerate()
            {
                for x in [r.left(), r.right()] {
                    shade.colored_vertex(
                        pos2(x, r.top() + y * height),
                        self.base().gamma_multiply(a as f32 / 255.),
                    );
                }
                if j > 0 {
                    let n = j as u32 * 2;
                    shade.add_triangle(n - 2, n - 1, n);
                    shade.add_triangle(n, n - 1, n + 1);
                }
            }
            p.add(Shape::mesh(shade));
            let size = if small {
                61.
            } else {
                (w * 0.153).clamp(86., 131.)
            };
            let mid = r.left_bottom() + vec2(17. + size / 2., -size * 0.55 - 6.);
            p.circle_filled(mid, size / 2., self.paper());
            p.circle_stroke(
                mid,
                size / 2.,
                Stroke::new(1f32, Color32::from_white_alpha(40)),
            );
            for (i, t) in [&g.a, &g.b].iter().enumerate() {
                self.logo(
                    ui,
                    t,
                    mid + vec2((i as f32 - 0.5) * size * 0.445, 0.),
                    size * 0.42,
                );
            }
            let x = r.left() + size + 31.;
            let y = r.bottom() - 97.;
            let full = g.title();
            let title = if small {
                format!("{} vs {}", g.a.code, g.b.code)
            } else {
                full
            };
            let mut title_size = (w * 0.041).clamp(20., 34.);
            let tw = p
                .layout_no_wrap(title.clone(), bold(title_size), WHITE)
                .size()
                .x;
            title_size *= ((r.right() - x - 10.) / tw).min(1.);
            p.text(
                pos2(x, y),
                Align2::LEFT_CENTER,
                title,
                bold(title_size),
                WHITE,
            );
            let info = if g.state == 1 {
                format!("{}   ·   Live   ·   {}", LEAGUES[g.l].0, g.score(self.hide))
            } else {
                format!(
                    "{}   ·   {}",
                    LEAGUES[g.l].0,
                    g.start.format("%a, %b %d   ·   %H:%M")
                )
            };
            text(
                &p,
                pos2(x, y + 29.),
                Align2::LEFT_CENTER,
                &info,
                if small { 12. } else { 14. },
                Color32::from_gray(212),
            );
            let button = Rect::from_min_size(pos2(x, r.bottom() - 46.), vec2(93., 33.));
            let click = ui.interact(button, ui.id().with("watch"), Sense::click());
            p.rect_filled(
                button,
                8,
                if click.hovered() {
                    WHITE
                } else {
                    self.accent()
                },
            );
            let playable = g.action(false) != 0;
            p.text(
                button.center(),
                Align2::CENTER_CENTER,
                if playable { "▶  Watch" } else { "Details" },
                bold(14.),
                DARK,
            );
            if click.clicked() {
                if playable {
                    self.open(&g, false)
                } else {
                    self.details(&g)
                }
            }
            for (i, code, tip) in [(0, 0xe734, "Follow teams"), (1, 0xe712, "Match details")] {
                let btn = Rect::from_min_size(
                    button.right_top() + vec2(7. + i as f32 * 40., 0.),
                    Vec2::splat(33.),
                );
                if btn.right() > r.right() {
                    continue;
                }
                let hit = ui
                    .interact(btn, ui.id().with(("act", i)), Sense::click())
                    .on_hover_text(tip);
                p.rect_filled(
                    btn,
                    8,
                    if hit.hovered() {
                        self.accent().gamma_multiply(0.3)
                    } else {
                        self.paper()
                    },
                );
                p.text(
                    btn.center(),
                    Align2::CENTER_CENTER,
                    char::from_u32(code).unwrap(),
                    FontId::new(15., FontFamily::Name("Icons".into())),
                    if i == 0 && self.favorite(&g) {
                        self.accent()
                    } else {
                        WHITE
                    },
                );
                if i == 0 {
                    let id = hit.id.with("follow");
                    if hit.clicked() {
                        ui.memory_mut(|m| m.toggle_popup(id));
                    }
                    popup_below_widget(
                        ui,
                        id,
                        &hit,
                        PopupCloseBehavior::CloseOnClickOutside,
                        |ui| {
                            for t in [&g.a, &g.b] {
                                let k = key(g.l, t);
                                if ui
                                    .selectable_label(self.fav.contains(&k), &t.name)
                                    .clicked()
                                {
                                    self.follow(k);
                                    ui.close_menu()
                                }
                            }
                        },
                    );
                } else if hit.clicked() {
                    self.details(&g)
                }
            }
            if heroes.len() > 1 && !small {
                for (i, advance) in [heroes.len() - 1, 1].into_iter().enumerate() {
                    let b = Rect::from_center_size(
                        r.right_bottom() + vec2(-66. + i as f32 * 36., -29.),
                        Vec2::splat(31.),
                    );
                    if b.left() < button.right() + 90. {
                        continue;
                    }
                    let hit = ui.interact(b, ui.id().with(("slide", i)), Sense::click());
                    p.circle_filled(
                        b.center(),
                        15.,
                        Color32::from_white_alpha(if hit.hovered() { 35 } else { 13 }),
                    );
                    text(
                        &p,
                        b.center(),
                        Align2::CENTER_CENTER,
                        if i == 0 { "‹" } else { "›" },
                        21.,
                        WHITE,
                    );
                    if hit.clicked() {
                        self.front.current =
                            key_for(&self.games[heroes[(index + advance) % heroes.len()]]);
                        self.front.since = now;
                    }
                }
            }
            ui.add_space(5.);
            ui.horizontal(|ui| {
                ui.heading(if self.games.iter().any(|g| g.state == 1) {
                    "Live now"
                } else {
                    "Up next"
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.link("View schedule").clicked() {
                        self.filter = None;
                        self.date = today();
                        self.go(Page::Watch)
                    }
                });
            });
            let mut rows: Vec<_> = self
                .games
                .iter()
                .filter(|g| g.state == 1)
                .cloned()
                .collect();
            if rows.is_empty() {
                rows = mini.iter().map(|&i| self.games[i].clone()).collect()
            }
            Frame::NONE
                .fill(self.paper())
                .corner_radius(12)
                .inner_margin(6)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 1.;
                    for (i, g) in rows.iter().enumerate() {
                        let (r, resp) =
                            ui.allocate_exact_size(vec2(ui.available_width(), 57.), Sense::click());
                        let p = ui.painter().clone();
                        if resp.hovered() {
                            p.rect_filled(r, 7, self.accent().gamma_multiply(0.13));
                        }
                        let c = r.left_center();
                        let muted = Color32::from_gray(168);
                        if !small {
                            text(
                                &p,
                                c + vec2(18., 0.),
                                Align2::CENTER_CENTER,
                                &(i + 1).to_string(),
                                13.,
                                muted,
                            );
                        }
                        let at = c + vec2(if small { 20. } else { 57. }, 0.);
                        self.logo(ui, &g.a, at - vec2(6., 4.), 26.);
                        self.logo(ui, &g.b, at + vec2(9., 5.), 25.);
                        let title = if w < 590. {
                            format!("{} vs {}", g.a.code, g.b.code)
                        } else {
                            g.title()
                        };
                        let head = at + vec2(33., -10.);
                        let clip = Rect::from_min_max(r.min, pos2(r.right() - 92., r.bottom()));
                        text(
                            &p.with_clip_rect(clip.intersect(ui.clip_rect())),
                            head,
                            Align2::LEFT_CENTER,
                            &title,
                            14.,
                            WHITE,
                        );
                        text(
                            &p.with_clip_rect(clip.intersect(ui.clip_rect())),
                            head + vec2(0., 20.),
                            Align2::LEFT_CENTER,
                            LEAGUES[g.l].0,
                            12.,
                            muted,
                        );
                        if w > 650. {
                            text(
                                &p,
                                pos2(r.right() - 160., c.y),
                                Align2::CENTER_CENTER,
                                &if self.hide || g.state != 1 {
                                    g.start.format("%a %d").to_string()
                                } else {
                                    g.status.clone()
                                },
                                13.,
                                muted,
                            );
                        }
                        p.text(
                            r.right_center() - vec2(16., 0.),
                            Align2::RIGHT_CENTER,
                            g.score(self.hide),
                            bold(15.),
                            if g.state == 1 { self.accent() } else { WHITE },
                        );
                        if resp.clicked() {
                            self.details(g)
                        }
                    }
                });
        });
    }
}
impl App {
    pub fn window_strip(&mut self, ctx: &Context) {
        TopBottomPanel::top("window")
            .show_separator_line(false)
            .frame(Frame::NONE.inner_margin(Margin::symmetric(14, 4)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().button_padding = vec2(7., 2.);
                    ui.spacing_mut().item_spacing.x = 6.;
                    if ctx.screen_rect().width() >= 640. && icon(ui, 0xe700, "Toggle library") {
                        self.front.slim = !self.front.slim
                    }
                    if ui
                        .add_enabled(
                            self.dialog.is_some() || !self.prev.is_empty(),
                            Button::new(symbol(0xe76b)).frame(false),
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
                        .add_enabled(
                            !self.next.is_empty(),
                            Button::new(symbol(0xe76c)).frame(false),
                        )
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
                        .add(Button::new(symbol(0xe72c)).frame(false))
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
                        if ctx.screen_rect().width() >= 1010.
                            && !matches!(self.page, Page::Settings | Page::Account)
                            && icon(ui, 0xe8fd, "Toggle scoreboard")
                        {
                            self.front.hide_scores = !self.front.hide_scores
                        }
                        if ctx.screen_rect().width() > 520. && icon(ui, 0xe77b, "Profile") {
                            self.go(Page::Account)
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
