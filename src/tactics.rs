use super::*;
fn role(r: &Value) -> &str {
    r["position"]["abbreviation"]
        .as_str()
        .or_else(|| r["athlete"]["position"]["abbreviation"].as_str())
        .unwrap_or("")
}
fn order(s: &str) -> (i32, i32) {
    let row = match s.split('-').next().unwrap_or("") {
        "G" | "GK" => 0,
        "CD" | "CB" | "LB" | "RB" | "D" => 1,
        "DM" | "CDM" | "LWB" | "RWB" => 2,
        "M" | "CM" | "LM" | "RM" => 3,
        "AM" | "CAM" => 4,
        "LW" | "RW" | "CF" => 5,
        _ => 6,
    };
    let side = if matches!(s, "LB" | "LM" | "LW" | "LWB") {
        -2
    } else if s.ends_with("-L") {
        -1
    } else if matches!(s, "RB" | "RM" | "RW" | "RWB") {
        2
    } else if s.ends_with("-R") {
        1
    } else {
        0
    };
    (row, side)
}
fn formation(s: &str) -> Option<Vec<usize>> {
    let mut rows = vec![1];
    for x in s.split('-') {
        let n = x.parse::<usize>().ok()?;
        if !(1..=6).contains(&n) {
            return None;
        }
        rows.push(n)
    }
    (rows.iter().sum::<usize>() == 11).then_some(rows)
}
fn layout<'a>(v: &'a Value, t: &Team, sport: &str) -> Option<(String, Vec<Vec<&'a Value>>)> {
    let side = |rows: &'a Value| list(rows).find(|x| x["team"]["id"] == t.id);
    if sport == "soccer" {
        let s = side(&v["rosters"])?;
        let name = s["formation"].as_str()?;
        let mut starters: Vec<_> = list(&s["roster"])
            .filter(|x| x["starter"] == true)
            .collect();
        if starters.len() != 11 {
            return None;
        }
        starters.sort_by_key(|r| order(role(r)));
        let mut it = starters.into_iter();
        return Some((
            format!("{name}   ·   Starting XI"),
            formation(name)?
                .into_iter()
                .map(|n| it.by_ref().take(n).collect())
                .collect(),
        ));
    }
    let groups = &side(&v["boxscore"]["players"])?["statistics"];
    if sport == "basketball" {
        let mut a: Vec<_> = list(groups)
            .flat_map(|g| list(&g["athletes"]))
            .filter(|x| x["starter"] == true)
            .collect();
        if a.len() != 5 {
            return None;
        }
        a.sort_by_key(|r| match role(r) {
            "PG" | "G" | "SG" => 0,
            "C" => 2,
            _ => 1,
        });
        return Some((
            "Starting five".into(),
            vec![a[..2].to_vec(), a[2..4].to_vec(), a[4..].to_vec()],
        ));
    }
    if sport != "hockey" {
        return None;
    }
    let rows: Vec<Vec<_>> = ["goalies", "defenses", "forwards"]
        .iter()
        .map(|&name| {
            list(groups)
                .filter(|g| g["name"] == name)
                .flat_map(|g| list(&g["athletes"]))
                .collect()
        })
        .collect();
    if rows.iter().any(Vec::is_empty) {
        return None;
    }
    Some(("Position groups   ·   Grouped by role".into(), rows))
}
impl App {
    pub fn board_view(&mut self, ui: &mut Ui, g: &Game) {
        let sport = LEAGUES[g.l].1.split('/').next().unwrap_or("");
        if !matches!(sport, "soccer" | "basketball" | "hockey") {
            return;
        }
        let key = Id::new(("pitch", g.l, &g.id));
        let (mut away, mut page, mut selected) =
            ui.data(|d| d.get_temp::<(bool, usize, String)>(key).unwrap_or_default());
        ui.horizontal_wrapped(|ui| {
            for (i, t) in [&g.a, &g.b].iter().enumerate() {
                if ui.selectable_label(away == (i == 1), &t.name).clicked() {
                    away = i == 1;
                    page = 0;
                    selected.clear()
                }
            }
        });
        let t = if away { &g.b } else { &g.a };
        let v = std::mem::take(&mut self.stats);
        if let Some((title, mut rows)) = layout(&v, t, sport) {
            ui.horizontal_wrapped(|ui| {
                ui.strong(title);
                if sport == "hockey" {
                    let pages = rows
                        .iter()
                        .enumerate()
                        .map(|(i, r)| r.len().div_ceil(i + 1))
                        .max()
                        .unwrap_or(1);
                    for i in 0..pages {
                        if ui
                            .selectable_label(page == i, (i + 1).to_string())
                            .clicked()
                        {
                            page = i;
                            selected.clear()
                        }
                    }
                    for (i, row) in rows.iter_mut().enumerate() {
                        *row = row
                            .iter()
                            .copied()
                            .skip(page * (i + 1))
                            .take(i + 1)
                            .collect();
                    }
                }
            });
            let w = ui.available_width().min(760.);
            let h = (rows.len() as f32 * 80.).max(306.);
            let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
            let p = ui.painter().clone();
            let bg = match sport {
                "soccer" => 0x103f34,
                "basketball" => 0x673d29,
                _ => 0x173950,
            };
            p.rect_filled(rect, 18, style::rgb(bg));
            let line = Stroke::new(1.5f32, Color32::from_white_alpha(90));
            let frame = rect.shrink(11.);
            p.rect_stroke(
                frame,
                if sport == "hockey" { 38 } else { 4 },
                line,
                StrokeKind::Inside,
            );
            let c = frame.center();
            p.circle_stroke(c, w * 0.092, line);
            p.line_segment([frame.left_center(), frame.right_center()], line);
            for dir in [-1., 1.] {
                let edge = c + vec2(0., dir * frame.height() / 2.);
                if sport == "hockey" {
                    for dx in [-0.26, 0.26] {
                        p.circle_stroke(edge + vec2(dx * w, -dir * h * 0.19), w * 0.065, line);
                    }
                    p.line_segment(
                        [
                            frame.left_center() + vec2(0., dir * h * 0.16),
                            frame.right_center() + vec2(0., dir * h * 0.16),
                        ],
                        line,
                    );
                } else {
                    let depth = h * 0.16;
                    let a = edge - vec2(0., dir * depth);
                    p.rect_stroke(
                        Rect::from_two_pos(edge - vec2(w * 0.16, 0.), a + vec2(w * 0.16, 0.)),
                        0,
                        line,
                        StrokeKind::Inside,
                    );
                    if sport == "basketball" {
                        p.circle_stroke(a, 24., line);
                        p.circle_stroke(edge - vec2(0., dir * 12.), 7., line);
                    }
                }
            }
            let mut chosen = None;
            for (i, row) in rows.iter().enumerate() {
                for (j, r) in row.iter().enumerate() {
                    let a = &r["athlete"];
                    let name = a["displayName"].as_str().unwrap_or("Player");
                    let id = a["id"].as_str().unwrap_or(name);
                    let span = (w - 18.) / row.len() as f32;
                    let at = pos2(
                        rect.left() + 9. + span * (j as f32 + 0.5),
                        rect.bottom() - h * (i as f32 + 0.5) / rows.len() as f32 - 10.,
                    );
                    let size = 39f32.min(span * 0.68);
                    let resp = ui
                        .interact(
                            Rect::from_center_size(at + vec2(0., 10.), vec2(span - 2., 75.)),
                            key.with((away, i, j)),
                            Sense::click(),
                        )
                        .on_hover_text(name);
                    if resp.clicked() {
                        selected = id.into()
                    }
                    let active = selected == id;
                    if active {
                        chosen = Some(*r)
                    }
                    let ink = if active || resp.hovered() {
                        M
                    } else {
                        Color32::WHITE
                    };
                    p.circle_filled(at, size / 2. + 1., style::rgb(0x12202a));
                    p.circle_stroke(at, size / 2. + 1., Stroke::new(1.6f32, ink));
                    let mut url = sports::photo(a);
                    if url.is_empty() && sport == "soccer" && id.parse::<u64>().is_ok() {
                        url = format!(
                            "https://a.espncdn.com/i/headshots/soccer/players/full/{id}.png"
                        )
                    }
                    if !self.portrait(ui, &url, at, size) {
                        p.text(
                            at,
                            Align2::CENTER_CENTER,
                            r["jersey"]
                                .as_str()
                                .or(a["jersey"].as_str())
                                .unwrap_or(role(r)),
                            FontId::proportional(15.),
                            ink,
                        );
                    }
                    let caption = a["lastName"]
                        .as_str()
                        .or(a["shortName"].as_str())
                        .unwrap_or(name);
                    let font = FontId::proportional(
                        (span * 1.55 / caption.chars().count().max(1) as f32).clamp(9., 14.),
                    );
                    p.with_clip_rect(
                        ui.clip_rect()
                            .intersect(Rect::from_center_size(at, vec2(span, 110.))),
                    )
                    .text(
                        at + vec2(0., 28.),
                        Align2::CENTER_CENTER,
                        caption,
                        font,
                        ink,
                    );
                    p.text(
                        at + vec2(0., 41.),
                        Align2::CENTER_CENTER,
                        role(r),
                        FontId::proportional(10.),
                        M,
                    );
                }
            }
            if let Some(r) = chosen {
                let a = &r["athlete"];
                ui.strong(a["displayName"].as_str().unwrap_or_default());
                sports::player_details(ui, a);
                if !self.hide {
                    let labels = list(&v["boxscore"]["players"])
                        .filter(|s| s["team"]["id"] == t.id)
                        .flat_map(|s| list(&s["statistics"]))
                        .find(|s| list(&s["athletes"]).any(|x| std::ptr::eq(x, r)))
                        .map(|s| &s["labels"]);
                    ui.horizontal_wrapped(|ui| {
                        for (i, x) in list(&r["stats"]).enumerate() {
                            let label = x["shortDisplayName"]
                                .as_str()
                                .or_else(|| labels.and_then(|l| l[i].as_str()));
                            if let Some(k) = label {
                                if let Some(value) =
                                    x.as_str().or_else(|| x["displayValue"].as_str())
                                {
                                    ui.label(format!("{k}  {value}"));
                                }
                            }
                        }
                    });
                }
            }
        } else {
            ui.label("No confirmed formation available. See roster below.");
        }
        self.stats = v;
        ui.data_mut(|d| d.insert_temp(key, (away, page, selected)));
        ui.separator();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn valid_rows() {
        assert_eq!(formation("4-3-3"), Some(vec![1, 4, 3, 3]));
        assert!(formation("4-4-4").is_none());
        assert!(formation("4-2-3-1").is_some())
    }
    #[test]
    fn positions() {
        assert!(order("LB") < order("CD-L") && order("CD-R") < order("RB"));
        assert!(order("CM") < order("F"))
    }
}
