use std::sync::Arc;

use eframe::egui;

/// Gera o ícone de janela 128×128 RGBA em Rust puro (zero dependências extras),
/// alinhado visualmente com `assets/veludo.svg`: cartão arredondado cor de veludo
/// com um **V** estilizado fundido numa **Clave de Sol** dourada.
pub fn build_window_icon() -> Arc<egui::IconData> {
    const SIZE: usize = 128;
    let mut rgba = vec![0u8; SIZE * SIZE * 4];

    // Pré-amostrar curvas em polilinhas densas para cálculo rápido de distância (SDF).
    let mut v_clef: Vec<(f32, f32)> = Vec::new();
    push_line(&mut v_clef, (28.0, 36.0), (51.0, 96.0), 28);
    push_cubic(
        &mut v_clef,
        (51.0, 96.0),
        (53.0, 101.0),
        (58.0, 101.0),
        (60.0, 96.0),
        12,
    );
    push_line(&mut v_clef, (60.0, 96.0), (80.0, 41.0), 28);
    push_cubic(
        &mut v_clef,
        (80.0, 41.0),
        (84.0, 29.0),
        (79.0, 21.0),
        (73.0, 21.0),
        18,
    );
    push_cubic(
        &mut v_clef,
        (73.0, 21.0),
        (66.0, 21.0),
        (63.0, 30.0),
        (67.0, 44.0),
        18,
    );
    push_line(&mut v_clef, (67.0, 44.0), (78.0, 88.0), 24);
    push_cubic(
        &mut v_clef,
        (78.0, 88.0),
        (80.0, 98.0),
        (73.0, 105.0),
        (64.0, 104.0),
        18,
    );
    push_cubic(
        &mut v_clef,
        (64.0, 104.0),
        (59.0, 103.5),
        (56.0, 100.0),
        (57.0, 96.0),
        10,
    );

    let mut spiral: Vec<(f32, f32)> = Vec::new();
    push_cubic(
        &mut spiral,
        (79.0, 44.0),
        (92.0, 49.0),
        (97.0, 64.0),
        (90.0, 77.0),
        22,
    );
    push_cubic(
        &mut spiral,
        (90.0, 77.0),
        (84.0, 88.0),
        (68.0, 90.0),
        (61.0, 81.0),
        22,
    );
    push_cubic(
        &mut spiral,
        (61.0, 81.0),
        (55.0, 73.0),
        (59.0, 61.0),
        (69.0, 59.0),
        20,
    );
    push_cubic(
        &mut spiral,
        (69.0, 59.0),
        (77.0, 58.0),
        (82.0, 64.0),
        (80.0, 71.0),
        16,
    );
    push_cubic(
        &mut spiral,
        (80.0, 71.0),
        (78.5, 76.0),
        (73.0, 77.5),
        (69.5, 74.5),
        14,
    );

    for y in 0..SIZE {
        let py = y as f32 + 0.5;
        for x in 0..SIZE {
            let px = x as f32 + 0.5;

            let mut acc = [0.0_f32; 4];

            // Sombra inferior subtil (Adwaita HIG)
            let shadow_d = sd_rounded_box(px - 64.0, py - 67.0, 54.0, 53.0, 26.0);
            let shadow_a = smooth_coverage(shadow_d, 1.8) * 0.52;
            blend_over(
                &mut acc,
                [18.0 / 255.0, 11.0 / 255.0, 34.0 / 255.0, shadow_a],
            );

            // Cartão principal cor de veludo
            let card_d = sd_rounded_box(px - 64.0, py - 63.0, 54.0, 53.0, 26.0);
            let card_a = smooth_coverage(card_d, 1.1);
            if card_a > 0.0 {
                let t = ((px - 12.0) / 104.0 * 0.5 + (py - 8.0) / 112.0 * 0.5).clamp(0.0, 1.0);
                let mut bg = if t < 0.52 {
                    lerp_rgb([107.0, 45.0, 108.0], [62.0, 30.0, 90.0], t / 0.52)
                } else {
                    lerp_rgb([62.0, 30.0, 90.0], [30.0, 19.0, 56.0], (t - 0.52) / 0.48)
                };

                // Brilho radial suave no canto superior esquerdo
                let gx = (px - 44.0) / 76.0;
                let gy = (py - 32.0) / 76.0;
                let gr = (gx * gx + gy * gy).sqrt().clamp(0.0, 1.0);
                let glow = (1.0 - gr).powf(2.1) * 0.34;
                bg[0] = bg[0] * (1.0 - glow) + 209.0 * glow;
                bg[1] = bg[1] * (1.0 - glow) + 123.0 * glow;
                bg[2] = bg[2] * (1.0 - glow) + 191.0 * glow;

                blend_over(
                    &mut acc,
                    [bg[0] / 255.0, bg[1] / 255.0, bg[2] / 255.0, card_a],
                );

                // Borda interior subtil
                let border_d = (card_d + 0.9).abs() - 0.75;
                let border_a = smooth_coverage(border_d, 0.8) * 0.16 * card_a;
                blend_over(&mut acc, [1.0, 1.0, 1.0, border_a]);
            }

            // Sombra leve atrás do glifo
            let d_v_sh = dist_to_polyline(px, py - 1.6, &v_clef) - 4.85;
            let a_v_sh = smooth_coverage(d_v_sh, 1.6) * 0.28 * card_a;
            blend_over(&mut acc, [0.05, 0.02, 0.10, a_v_sh]);

            // Glifo principal: V + haste da Clave de Sol
            let d_v = dist_to_polyline(px, py, &v_clef) - 4.75;
            let a_v = smooth_coverage(d_v, 1.05);
            if a_v > 0.0 {
                let gt = ((px - 28.0) / 70.0 * 0.4 + (py - 22.0) / 86.0 * 0.6).clamp(0.0, 1.0);
                let c = lerp_rgb([255.0, 255.0, 255.0], [216.0, 196.0, 238.0], gt);
                blend_over(&mut acc, [c[0] / 255.0, c[1] / 255.0, c[2] / 255.0, a_v]);
            }

            // Espiral da Clave de Sol em dourado
            let d_sp = dist_to_polyline(px, py, &spiral) - 3.4;
            let d_dot = ((px - 69.5).powi(2) + (py - 73.5).powi(2)).sqrt() - 3.6;
            let a_sp = smooth_coverage(d_sp.min(d_dot), 1.05);
            if a_sp > 0.0 {
                let gt = ((py - 50.0) / 42.0).clamp(0.0, 1.0);
                let c = lerp_rgb([255.0, 224.0, 102.0], [229.0, 165.0, 10.0], gt);
                blend_over(&mut acc, [c[0] / 255.0, c[1] / 255.0, c[2] / 255.0, a_sp]);
            }

            let idx = (y * SIZE + x) * 4;
            rgba[idx] = (acc[0].clamp(0.0, 1.0) * 255.0).round() as u8;
            rgba[idx + 1] = (acc[1].clamp(0.0, 1.0) * 255.0).round() as u8;
            rgba[idx + 2] = (acc[2].clamp(0.0, 1.0) * 255.0).round() as u8;
            rgba[idx + 3] = (acc[3].clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }

    Arc::new(egui::IconData {
        rgba,
        width: SIZE as u32,
        height: SIZE as u32,
    })
}

fn sd_rounded_box(px: f32, py: f32, bx: f32, by: f32, r: f32) -> f32 {
    let qx = px.abs() - bx + r;
    let qy = py.abs() - by + r;
    let out = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    let inside = qx.max(qy).min(0.0);
    out + inside - r
}

fn smooth_coverage(dist: f32, feather: f32) -> f32 {
    let t = ((feather * 0.5 - dist) / feather).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn lerp_rgb(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn blend_over(dst: &mut [f32; 4], src: [f32; 4]) {
    let sa = src[3];
    if sa <= 0.0 {
        return;
    }
    let out_a = sa + dst[3] * (1.0 - sa);
    if out_a <= 1e-6 {
        *dst = [0.0; 4];
        return;
    }
    dst[0] = (src[0] * sa + dst[0] * dst[3] * (1.0 - sa)) / out_a;
    dst[1] = (src[1] * sa + dst[1] * dst[3] * (1.0 - sa)) / out_a;
    dst[2] = (src[2] * sa + dst[2] * dst[3] * (1.0 - sa)) / out_a;
    dst[3] = out_a;
}

fn push_line(out: &mut Vec<(f32, f32)>, a: (f32, f32), b: (f32, f32), steps: usize) {
    let start = if out.is_empty() { 0 } else { 1 };
    for i in start..=steps {
        let t = i as f32 / steps as f32;
        out.push((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
    }
}

fn push_cubic(
    out: &mut Vec<(f32, f32)>,
    p0: (f32, f32),
    p1: (f32, f32),
    p2: (f32, f32),
    p3: (f32, f32),
    steps: usize,
) {
    let start = if out.is_empty() { 0 } else { 1 };
    for i in start..=steps {
        let t = i as f32 / steps as f32;
        let u = 1.0 - t;
        let x =
            u * u * u * p0.0 + 3.0 * u * u * t * p1.0 + 3.0 * u * t * t * p2.0 + t * t * t * p3.0;
        let y =
            u * u * u * p0.1 + 3.0 * u * u * t * p1.1 + 3.0 * u * t * t * p2.1 + t * t * t * p3.1;
        out.push((x, y));
    }
}

fn dist_to_polyline(px: f32, py: f32, pts: &[(f32, f32)]) -> f32 {
    let mut best = f32::MAX;
    for w in pts.windows(2) {
        let (ax, ay) = w[0];
        let (bx, by) = w[1];
        let abx = bx - ax;
        let aby = by - ay;
        let len_sq = abx * abx + aby * aby;
        let t = if len_sq > 1e-6 {
            (((px - ax) * abx + (py - ay) * aby) / len_sq).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let cx = ax + abx * t;
        let cy = ay + aby * t;
        let d_sq = (px - cx).powi(2) + (py - cy).powi(2);
        if d_sq < best {
            best = d_sq;
        }
    }
    best.sqrt()
}
