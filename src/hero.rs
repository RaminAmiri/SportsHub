use super::*;

#[derive(Default)]
pub(super) struct Carousel {
    active: Option<(usize, String)>,
    since: f64,
    order: Vec<&'static str>,
    count: usize,
    motion: Option<(f64, f32)>,
    textures: Vec<([u32; 2], TextureHandle)>,
    pub(super) missing: Option<Instant>,
}

fn neighbor(index: usize, dir: i32, len: usize) -> usize {
    (index as i32 + dir).rem_euclid(len as i32) as usize
}
fn swipe_step(offset: f32, width: f32) -> i32 {
    if offset.abs() <= (width * 0.14).min(80.) {
        0
    } else if offset < 0. {
        1
    } else {
        -1
    }
}
fn heading(p: &Painter, at: Pos2, text: &str, size: f32, width: f32, color: Color32) {
    let mut job = eframe::egui::text::LayoutJob::simple_singleline(
        text.into(),
        FontId::new(size, FontFamily::Name("Display".into())),
        color,
    );
    job.wrap.max_width = width.max(1.);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = p.layout_job(job);
    p.galley((at - galley.size() * 0.5).round(), galley, color);
}

impl Carousel {
    fn backdrop(&mut self, ctx: &Context, g: &Game) -> TextureId {
        let key = [g.a.tint.unwrap_or(0x205da1), g.b.tint.unwrap_or(0x614493)];
        if let Some((_, t)) = self.textures.iter().find(|(k, _)| *k == key) {
            return t.id();
        }
        let colors = key.map(style::rgb);
        let mut pixels = Vec::with_capacity(160 * 48);
        for j in 0..48 {
            for i in 0..160 {
                let x = i as f32 / 159.;
                let y = j as f32 / 47.;
                let side = usize::from(x > 0.5);
                let base = colors[side];
                let u = (x - 0.5).abs();
                let light = (-((u - 0.34).powi(2) * 20. + (y - 0.33).powi(2) * 2.4)).exp();
                let strength = light * (u * 6.).min(1.) * 0.66;
                let channel =
                    |v: u8, floor: f32| (floor + strength * (32. + v as f32 * 0.82)) as u8;
                pixels.push(Color32::from_rgb(
                    channel(base.r(), 11.),
                    channel(base.g(), 15.),
                    channel(base.b(), 24.),
                ));
            }
        }
        let t = ctx.load_texture(
            "match-light",
            ColorImage {
                size: [160, 48],
                pixels,
            },
            TextureOptions::LINEAR,
        );
        let id = t.id();
        if self.textures.len() >= 3 {
            let _ = self.textures.remove(0);
        }
        self.textures.push((key, t));
        id
    }
}
impl App {
    pub(super) fn live_banner(&mut self, ui: &mut Ui, games: &[Game]) {
        let live: Vec<_> = games.iter().filter(|g| g.state == 1).collect();
        if live.is_empty() {
            self.hero.active = None;
            self.hero.motion = None;
            return;
        }
        let count = live.len();
        if self.hero.order != self.selection.order || self.hero.count != count {
            self.hero.order.clone_from(&self.selection.order);
            self.hero.count = count;
            self.hero.active = None;
            self.hero.motion = None;
        }
        let time = ui.input(|i| i.time);
        let mut index = live
            .iter()
            .position(|g| {
                self.hero
                    .active
                    .as_ref()
                    .is_some_and(|(l, id)| g.l == *l && g.id == *id)
            })
            .unwrap_or_else(|| {
                self.hero.active = Some((live[0].l, live[0].id.clone()));
                self.hero.since = time;
                self.hero.motion = None;
                0
            });
        let width = ui.available_width();
        let height = (width * 0.275)
            .clamp(224., 330.)
            .min((ui.ctx().screen_rect().height() * 0.47).max(187.));
        let (r, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        if !ui.is_rect_visible(r) {
            return;
        }
        let small = width < 620.;
        let inset = if count == 1 {
            0.
        } else if small {
            32.
        } else {
            52.
        };
        let hit = ui.interact(
            r.shrink2(vec2(inset, 0.)),
            ui.id().with("featured"),
            Sense::click_and_drag(),
        );
        let mut step = 0;
        let mut buttons = vec![];
        if count > 1 {
            for dir in [-1, 1] {
                let center = r.center() + vec2(dir as f32 * (width - inset) * 0.5, 0.);
                let btn = ui
                    .interact(
                        Rect::from_center_size(center, vec2(inset, 52.)),
                        ui.id().with(("hero-arrow", dir)),
                        Sense::click(),
                    )
                    .on_hover_cursor(CursorIcon::PointingHand);
                if btn.clicked() {
                    step = dir;
                }
                buttons.push((center, dir as f32, btn.hovered()));
            }
        }
        let mut offset = 0.;
        if count > 1 {
            if hit.dragged() || hit.drag_stopped() {
                offset = ui
                    .input(|i| {
                        i.pointer
                            .latest_pos()
                            .zip(i.pointer.press_origin())
                            .map(|(p, o)| p.x - o.x)
                    })
                    .unwrap_or_else(|| ui.data(|d| d.get_temp(hit.id)).unwrap_or(0_f32))
                    .clamp(-width, width);
                ui.data_mut(|d| d.insert_temp(hit.id, offset));
                self.hero.since = time;
                self.hero.motion = None;
                if hit.drag_stopped() {
                    step = swipe_step(offset, width);
                    if step == 0 {
                        self.hero.motion = Some((time, offset));
                    }
                }
            } else if step == 0
                && time - self.hero.since >= 6.
                && !hit.is_pointer_button_down_on()
                && !hit.clicked()
                && !ui.input(|i| i.pointer.any_down())
            {
                step = 1;
            }
            if step != 0 {
                index = neighbor(index, step, count);
                self.hero.active = Some((live[index].l, live[index].id.clone()));
                self.hero.since = time;
                self.hero.motion = Some((time, offset + step as f32 * width));
            }
            if let Some((start, from)) = self.hero.motion {
                let t = ((time - start) / 0.42).clamp(0., 1.) as f32;
                offset = from * (1. - t).powi(3);
                if t >= 1. {
                    self.hero.motion = None;
                } else {
                    ui.ctx().request_repaint();
                }
            }
            ui.ctx().request_repaint_after(Duration::from_secs_f64(
                (6. - (time - self.hero.since)).clamp(0.05, 6.),
            ));
        }
        if count > 1 {
            let pixels = physical_size(
                (height * 0.35).min(width * 0.165),
                ui.ctx().pixels_per_point(),
            );
            let next = live[neighbor(index, 1, count)];
            self.preload(&next.a.logo, pixels);
            self.preload(&next.b.logo, pixels);
        }
        let mut inner = ui.new_child(UiBuilder::new().max_rect(r));
        inner.set_clip_rect(ui.clip_rect().intersect(r));
        if offset.abs() > 0.5 && count > 1 {
            let dir = if offset > 0. { -1 } else { 1 };
            self.slide(
                &inner,
                r.translate(vec2(offset + dir as f32 * width, 0.)),
                live[neighbor(index, dir, count)],
            );
        }
        self.slide(&inner, r.translate(vec2(offset, 0.)), live[index]);
        let p = ui.painter();
        for (center, dir, hover) in buttons {
            p.circle_filled(
                center,
                if small { 12. } else { 17. },
                Color32::from_black_alpha(if hover { 180 } else { 84 }),
            );
            p.add(Shape::line(
                vec![
                    center + vec2(-dir * 2., -4.),
                    center + vec2(dir * 2., 0.),
                    center + vec2(-dir * 2., 4.),
                ],
                Stroke::new(1.8_f32, Color32::WHITE),
            ));
        }
        if count > 1 {
            let at = r.center_bottom() - vec2(0., 16.);
            if count <= 9 {
                let mut x = at.x - ((count - 1) as f32 * 11. + 24.) / 2.;
                for n in 0..count {
                    let w = if n == index { 24. } else { 5. };
                    p.rect_filled(
                        Rect::from_min_size(pos2(x, at.y - 2.5), vec2(w, 5.)),
                        3,
                        if n == index {
                            self.accent()
                        } else {
                            Color32::from_gray(96)
                        },
                    );
                    x += w + 6.;
                }
            } else {
                heading(
                    p,
                    at,
                    &format!("{} / {}", index + 1, count),
                    12.,
                    115.,
                    Color32::LIGHT_GRAY,
                );
            }
        }
        if hit.clicked() && self.hero.motion.is_none() {
            self.watch_game(live[index]);
        }
        hit.on_hover_cursor(CursorIcon::PointingHand);
    }
    fn slide(&mut self, ui: &Ui, r: Rect, g: &Game) {
        let w = r.width();
        let h = r.height();
        let small = w < 620.;
        let p = ui.painter().with_clip_rect(ui.clip_rect().intersect(r));
        let id = self.hero.backdrop(ui.ctx(), g);
        Image::new((id, r.size())).corner_radius(18).paint_at(ui, r);
        let c = r.center();
        let top = r.center_top() + vec2(0., h * 0.12);

        let league = LEAGUES[g.l].0;
        let label = p.layout_no_wrap(league.into(), FontId::proportional(14.), Color32::WHITE);
        let x = top.x - (label.size().x.min(w - 108.) + 68.) / 2.;
        let pill = Rect::from_center_size(pos2(x + 27., top.y), vec2(54., 22.));
        p.rect_filled(pill, 11, style::rgb(0xc62f43));
        p.circle_filled(pill.left_center() + vec2(11., 0.), 3., Color32::WHITE);
        heading(
            &p,
            pill.center() + vec2(5., 0.),
            "LIVE",
            11.,
            37.,
            Color32::WHITE,
        );
        heading(
            &p,
            pos2(top.x + 34., top.y),
            league,
            13.,
            w - 108.,
            Color32::LIGHT_GRAY,
        );
        let size = (h * 0.35).min(w * 0.165);
        if g.b.name.is_empty() {
            heading(
                &p,
                c - vec2(0., h * 0.06),
                &g.a.name,
                if small { 18. } else { 29. },
                w * 0.74,
                Color32::WHITE,
            );
        } else {
            for (team, dir) in [(&g.a, -1.), (&g.b, 1.)] {
                let at = c + vec2(dir * w * 0.265, -h * 0.045);
                let ready = self
                    .logos
                    .get(&(
                        team.logo.clone(),
                        physical_size(size, ui.ctx().pixels_per_point()),
                    ))
                    .is_some_and(Option::is_some);
                if !ready {
                    let initials: String = team
                        .name
                        .split_whitespace()
                        .filter_map(|s| s.chars().next())
                        .take(2)
                        .collect();
                    p.circle_filled(at, size * 0.47, Color32::from_black_alpha(65));
                    heading(&p, at, &initials, size * 0.34, size, Color32::WHITE);
                }
                self.logo(ui, team, at, size);
                let name = if small && !team.code.is_empty() {
                    &team.code
                } else {
                    &team.name
                };
                heading(
                    &p,
                    pos2(at.x, r.top() + h * 0.735),
                    name,
                    if small {
                        15.
                    } else {
                        (w * 0.022).clamp(16., 25.)
                    },
                    w * 0.295,
                    Color32::WHITE,
                );
            }
            let score = if self.hide || g.a.score.is_empty() || g.b.score.is_empty() {
                "VS".into()
            } else {
                format!("{} – {}", g.a.score, g.b.score)
            };
            let font = (h * 0.18).min(w * 0.43 / score.chars().count() as f32);
            heading(
                &p,
                c - vec2(0., h * 0.11),
                &score,
                font.max(13.),
                w * 0.32,
                Color32::WHITE,
            );
            if !self.hide {
                heading(
                    &p,
                    c + vec2(0., h * 0.035),
                    &g.status,
                    if small { 11. } else { 14. },
                    w * 0.33,
                    Color32::LIGHT_GRAY,
                );
            }
        }
        let play = Rect::from_center_size(
            c + vec2(0., h * 0.21),
            vec2(
                if small { 88. } else { 134. },
                if small { 30. } else { 38. },
            ),
        );
        p.rect_filled(play, 19, self.accent());
        let ink = style::rgb(0x10141b);
        let at = play.left_center() + vec2(if small { 18. } else { 25. }, 0.);
        p.add(Shape::convex_polygon(
            vec![at + vec2(-3., -5.), at + vec2(5., 0.), at + vec2(-3., 5.)],
            ink,
            Stroke::NONE,
        ));
        heading(
            &p,
            play.center() + vec2(8., 0.),
            if small { "Watch" } else { "Watch live" },
            if small { 12. } else { 14. },
            play.width() - 25.,
            ink,
        );
    }
}
#[test]
fn wrap_both_directions() {
    assert_eq!(neighbor(0, -1, 4), 3);
    assert_eq!(neighbor(3, 1, 4), 0);
}

#[test]
fn swipe_thresholds() {
    assert_eq!(swipe_step(-66., 400.), 1);
    assert_eq!(swipe_step(90., 1400.), -1);
    assert_eq!(swipe_step(5., 400.), 0);
}
