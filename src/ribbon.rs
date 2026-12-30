use super::*;

#[derive(Default)]
pub(super) struct Launch {
    first: Option<Instant>,
    done: bool,
}

impl Launch {
    pub(super) fn show(&mut self, ctx: &Context, mark: usize, motion: f32, cinema: bool) -> bool {
        if self.done {
            return false;
        }
        let elapsed = self
            .first
            .get_or_insert_with(Instant::now)
            .elapsed()
            .as_secs_f32();
        let reduced = motion < 0.1;
        let time = elapsed / motion.clamp(1., 1.14);
        if cinema
            || time >= if reduced { 1.05 } else { 2.98 }
            || ctx.input(|i| {
                i.pointer.any_pressed() || i.key_pressed(Key::Escape) || i.key_pressed(Key::Space)
            })
        {
            self.done = true;
            return false;
        }
        let mut p = ctx.layer_painter(LayerId::new(Order::Foreground, Id::new("launch-ribbon")));
        let reveal = if reduced {
            0.
        } else {
            smooth(2.73, 2.98, time)
        };
        p.set_opacity(1. - reveal);
        draw(
            &p,
            ctx.screen_rect(),
            mark,
            if reduced { 1.71 } else { time },
        );
        ctx.request_repaint();
        reveal == 0.
    }
}

fn smooth(a: f32, b: f32, t: f32) -> f32 {
    let u = ((t - a) / (b - a)).clamp(0., 1.);
    u * u * (3. - 2. * u)
}

// Pairs of opposite ribbon edges, in the original 1254-unit SH-ribbon viewBox.
// Each group advances in drawing order, independent of the SVG's stacking order.
type Edge = [f32; 4];
const FOLDS: &[(f32, f32, &[Edge])] = &[
    (
        0.,
        0.32,
        &[
            [146., 832., 146., 1003.],
            [159., 819., 158., 999.],
            [505., 712., 567., 862.],
            [587., 748., 607., 843.],
            [624., 778., 631., 819.],
            [637., 802., 637., 802.],
        ],
    ),
    (
        0.25,
        0.61,
        &[
            [632., 815., 625., 821.],
            [642., 777., 600., 754.],
            [642., 665., 495., 716.],
            [633., 628., 365., 676.],
            [600., 589., 226., 635.],
            [530., 557., 176., 616.],
            [324., 493., 157., 589.],
            [261., 519., 164., 570.],
            [203., 540., 203., 540.],
        ],
    ),
    (
        0.53,
        0.98,
        &[
            [160., 601., 161., 600.],
            [151., 560., 183., 561.],
            [151., 477., 265., 525.],
            [168., 417., 374., 489.],
            [209., 378., 505., 445.],
            [274., 348., 622., 406.],
            [587., 253., 728., 373.],
            [656., 240., 780., 362.],
            [719., 266., 806., 368.],
            [785., 317., 813., 378.],
            [815., 385., 815., 385.],
        ],
    ),
    (
        0.88,
        1.19,
        &[
            [654., 392., 728., 369.],
            [654., 424., 793., 354.],
            [654., 479., 815., 379.],
            [654., 993., 815., 931.],
        ],
    ),
    (
        1.04,
        1.38,
        &[
            [654., 842., 654., 682.],
            [690., 778., 678., 621.],
            [741., 752., 752., 583.],
            [949., 688., 948., 522.],
            [1111., 637., 948., 352.],
            [1111., 299., 948., 352.],
        ],
    ),
    (
        1.28,
        1.49,
        &[
            [948., 685., 1111., 632.],
            [948., 898., 1111., 801.],
            [1065., 860., 1107., 825.],
            [1094., 844., 1094., 844.],
        ],
    ),
];

fn glow(p: &Painter, c: Pos2, radius: f32, color: Color32, strength: f32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(c, color.gamma_multiply(strength));
    for n in 0..=48 {
        let dir = Vec2::angled(std::f32::consts::TAU * n as f32 / 48.);
        mesh.colored_vertex(
            c + dir * radius * 0.38,
            color.gamma_multiply(strength * 0.32),
        );
        mesh.colored_vertex(c + dir * radius, Color32::TRANSPARENT);
        if n > 0 {
            let k = n * 2 - 1;
            mesh.add_triangle(0, k, k + 2);
            mesh.add_triangle(k, k + 1, k + 2);
            mesh.add_triangle(k + 1, k + 2, k + 3);
        }
    }
    p.add(mesh);
}

fn draw(p: &Painter, screen: Rect, mark: usize, t: f32) {
    p.rect_filled(screen, 0, style::rgb(0x07080c));
    let texture = style::logo_texture(p.ctx(), mark);
    let icon = style::shared_icon(mark);
    let pixel = ((icon.height * 35 / 100 * icon.width + icon.width * 35 / 100) * 4) as usize;
    let hue = Color32::from_rgb(icon.rgba[pixel], icon.rgba[pixel + 1], icon.rgba[pixel + 2]);
    let size = (screen.height() * 0.39)
        .min(screen.width() * 0.57)
        .min(298.);
    let settle = smooth(1.22, 1.68, t);
    let side = size * (1.08 - 0.08 * settle);
    let center = screen.center() - vec2(0., size * 0.11 * settle);
    let rect = Rect::from_center_size(center, Vec2::splat(side));
    let map = |point: Pos2| rect.min + point.to_vec2() * (side / 1254.);
    glow(
        p,
        center,
        side * 1.22,
        hue,
        (0.07 + 0.09 * (1. - settle)) * smooth(0., 0.5, t),
    );
    if t >= 1.49 {
        p.image(
            texture.id(),
            rect,
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            Color32::WHITE,
        );
    } else {
        let mut mesh = Mesh::with_texture(texture.id());
        for &(start, end, edges) in FOLDS {
            if t <= start {
                continue;
            }
            let u = ((t - start) / (end - start)).min(1.);
            let progress = 0.34 * u + 0.66 * smooth(0., 1., u);
            let length = |ab: &[Edge]| {
                let [a, b, c, d] = ab[0];
                let [e, f, g, h] = ab[1];
                (vec2(e - a, f - b).length() + vec2(g - c, h - d).length()) * 0.5
            };
            let total = edges.windows(2).map(length).sum::<f32>();
            let mut distance = 0.;
            let mut tip = center;
            for pair in edges.windows(2) {
                let len = length(pair);
                let visible = (progress * total - distance).clamp(0., len);
                if visible <= 0. {
                    break;
                }
                let steps = (visible / 13.).ceil() as usize;
                for step in 0..=steps {
                    let along = step as f32 / steps as f32 * visible;
                    let behind = (progress * total - distance - along).max(0.);
                    let curl = (1. - smooth(0., 155., behind)) * (1. - smooth(0.65, 1., u));
                    let at = |k: usize| lerp(pair[0][k]..=pair[1][k], along / len);
                    let a = pos2(at(0), at(1));
                    let b = pos2(at(2), at(3));
                    let mid = a.lerp(b, 0.5);
                    tip = map(mid);
                    for point in [a, b] {
                        let offset = point - mid;
                        let bent = mid + offset * (1. - 0.44 * curl) + offset.rot90() * curl * 0.34;
                        mesh.vertices.push(epaint::Vertex {
                            pos: map(bent),
                            uv: point / 1254.,
                            color: Color32::from_gray((255. - curl * 64.) as u8),
                        });
                    }
                    if step > 0 {
                        let k = mesh.vertices.len() as u32 - 4;
                        mesh.add_triangle(k, k + 1, k + 2);
                        mesh.add_triangle(k + 1, k + 2, k + 3);
                    }
                }
                distance += len;
            }
            if u < 1. {
                glow(p, tip, side * 0.31, hue, 0.31 * (1. - smooth(0.75, 1., u)));
            }
        }
        p.add(mesh);
    }
    // A diagonal reflection travels across the finished face. The logo texture
    // masks the light, including the open spaces between the folds.
    if (1.33..1.70).contains(&t) {
        let mut light = Mesh::with_texture(texture.id());
        let x = lerp(-0.18..=1.18, (t - 1.33) / 0.37);
        for i in 0..=24 {
            let dx = (i as f32 - 12.) / 72.;
            let intensity = (1. - smooth(0., 0.165, dx.abs())) * 0.48 * smooth(1.33, 1.46, t);
            for y in [0., 1.] {
                let uv = pos2(x + dx + (0.5 - y) * 0.24, y);
                light.vertices.push(epaint::Vertex {
                    uv,
                    pos: rect.min + uv.to_vec2() * side,
                    color: Color32::from_additive_luminance((intensity * 255.) as u8),
                });
            }
            if i > 0 {
                let k = 2 * i - 2;
                light.add_triangle(k, k + 1, k + 2);
                light.add_triangle(k + 1, k + 2, k + 3);
            }
        }
        p.add(light);
    }
    if settle > 0. {
        let height = (size * 0.119).clamp(19., 36.);
        let mut word = eframe::egui::text::LayoutJob::default();
        for (part, color) in [
            ("Sports", Color32::WHITE),
            ("Hub", style::mix(hue, Color32::WHITE, 0.32)),
        ] {
            word.append(
                part,
                0.,
                TextFormat {
                    font_id: FontId::new(height, FontFamily::Name("Display".into())),
                    extra_letter_spacing: -height * 0.035,
                    color: color.gamma_multiply(settle),
                    ..Default::default()
                },
            );
        }
        let word = p.layout_job(word);
        let at = center + vec2(0., size * 0.425 + 9. * (1. - settle));
        p.galley(at - word.size() * 0.5, word, Color32::WHITE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ribbon_frames_are_valid_for_every_mark() {
        let ctx = Context::default();
        let mut fonts = FontDefinitions::default();
        fonts.families.insert(
            FontFamily::Name("Display".into()),
            fonts.families[&FontFamily::Proportional].clone(),
        );
        ctx.set_fonts(fonts);
        for mark in 0..10 {
            for t in [0.12, 0.31, 0.55, 0.92, 1.1, 1.31, 1.47, 1.55, 1.71] {
                let output = ctx.run(RawInput::default(), |ctx| {
                    draw(
                        &ctx.layer_painter(LayerId::background()),
                        Rect::from_min_size(Pos2::ZERO, vec2(320., 260.)),
                        mark,
                        t,
                    );
                });
                let draws = ctx.tessellate(output.shapes, output.pixels_per_point);
                assert!(draws.iter().any(|item|matches!(&item.primitive,epaint::Primitive::Mesh(m) if m.texture_id!=TextureId::default() && !m.indices.is_empty())));
                for item in draws {
                    if let epaint::Primitive::Mesh(m) = item.primitive {
                        assert!(m.is_valid());
                        assert!(m
                            .vertices
                            .iter()
                            .all(|v| v.pos.is_finite() && v.uv.is_finite()));
                    }
                }
            }
        }
    }

    #[test]
    fn intro_only_runs_once_and_never_covers_playback() {
        let mut launch = Launch::default();
        let ctx = Context::default();
        let _ = ctx.run(RawInput::default(), |ctx| {
            assert!(launch.show(ctx, 2, 1., false));
            assert!(!launch.show(ctx, 2, 1., true));
            assert!(!launch.show(ctx, 2, 1., false));
        });
    }
}
