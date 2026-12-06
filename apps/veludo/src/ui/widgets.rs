use eframe::egui;

use crate::app::VeludoPlayerApp;
use crate::libs::gtk4;
use crate::models::{format_file_size, format_time, Track};

fn measure_text_width(ui: &egui::Ui, text: &str) -> f32 {
    let font_id = egui::TextStyle::Body.resolve(ui.style());
    ui.painter()
        .layout_no_wrap(text.to_string(), font_id, egui::Color32::WHITE)
        .size()
        .x
        * 1.04
}

pub fn fit_sidebar_label(
    ui: &egui::Ui,
    prefix: &str,
    title: &str,
    artist: &str,
    dur_suffix: &str,
    max_width: f32,
) -> (String, bool) {
    let base = format!("{prefix}{title} — {artist}");
    let full = format!("{base}{dur_suffix}");
    if measure_text_width(ui, &full) <= max_width {
        return (full, false);
    }

    let marker = "... »";
    let chars: Vec<char> = base.chars().collect();
    let min_keep = prefix.chars().count().min(chars.len());
    let mut lo = min_keep;
    let mut hi = chars.len();
    let mut best: Option<String> = None;

    while lo <= hi {
        let mid = (lo + hi) / 2;
        let head: String = chars[..mid].iter().collect();
        let trimmed = head
            .trim_end_matches(|c: char| c.is_whitespace() || c == '-' || c == '—' || c == ',');
        let candidate = format!("{trimmed}{marker}{dur_suffix}");
        if measure_text_width(ui, &candidate) <= max_width {
            best = Some(candidate);
            lo = mid + 1;
        } else {
            if mid == min_keep {
                break;
            }
            hi = mid - 1;
        }
    }

    if let Some(fitted) = best {
        return (fitted, true);
    }

    // Caso o painel seja muito estreito, tenta sem a duração no fim
    let mut lo2 = min_keep;
    let mut hi2 = chars.len();
    let mut best2: Option<String> = None;
    while lo2 <= hi2 {
        let mid = (lo2 + hi2) / 2;
        let head: String = chars[..mid].iter().collect();
        let trimmed = head
            .trim_end_matches(|c: char| c.is_whitespace() || c == '-' || c == '—' || c == ',');
        let candidate = format!("{trimmed}{marker}");
        if measure_text_width(ui, &candidate) <= max_width {
            best2 = Some(candidate);
            lo2 = mid + 1;
        } else {
            if mid == min_keep {
                break;
            }
            hi2 = mid - 1;
        }
    }

    (
        best2.unwrap_or_else(|| format!("{prefix}{marker}")),
        true,
    )
}

pub fn veludo_search_entry(
    ui: &mut egui::Ui,
    query: &mut String,
    hint: &str,
    is_dark: bool,
) -> egui::Response {
    let fill = if is_dark {
        egui::Color32::from_rgb(44, 44, 50)
    } else {
        egui::Color32::from_rgb(255, 255, 255)
    };
    let border = if is_dark {
        egui::Color32::from_rgb(76, 76, 88)
    } else {
        egui::Color32::from_rgb(202, 207, 216)
    };
    let icon_color = if is_dark {
        egui::Color32::from_rgb(175, 180, 192)
    } else {
        egui::Color32::from_rgb(98, 106, 118)
    };

    let mut text_resp: Option<egui::Response> = None;
    egui::Frame::new()
        .fill(fill)
        .stroke(egui::Stroke::new(1.0_f32, border))
        .corner_radius(egui::CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(10, 7))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                // Lupa vetorial nítida (independente das fontes instaladas)
                let (icon_rect, _) =
                    ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
                let p = ui.painter();
                let lens_center = icon_rect.left_top() + egui::vec2(6.5, 6.5);
                p.circle_stroke(lens_center, 4.6, egui::Stroke::new(1.6_f32, icon_color));
                p.line_segment(
                    [
                        lens_center + egui::vec2(3.3, 3.3),
                        icon_rect.left_top() + egui::vec2(14.0, 14.0),
                    ],
                    egui::Stroke::new(1.8_f32, icon_color),
                );

                ui.add_space(4.0);

                let clear_btn_w = if query.is_empty() { 0.0 } else { 22.0 };
                let edit_w = (ui.available_width() - clear_btn_w).max(60.0);
                let resp = ui.add_sized(
                    [edit_w, 18.0],
                    egui::TextEdit::singleline(query)
                        .hint_text(hint)
                        .frame(false),
                );
                text_resp = Some(resp);

                if !query.is_empty() {
                    let (clr_rect, clr_resp) =
                        ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::click());
                    let clr_color = if clr_resp.hovered() {
                        ui.visuals().strong_text_color()
                    } else {
                        icon_color
                    };
                    let c = clr_rect.center();
                    let cp = ui.painter();
                    cp.line_segment(
                        [c + egui::vec2(-3.5, -3.5), c + egui::vec2(3.5, 3.5)],
                        egui::Stroke::new(1.6_f32, clr_color),
                    );
                    cp.line_segment(
                        [c + egui::vec2(3.5, -3.5), c + egui::vec2(-3.5, 3.5)],
                        egui::Stroke::new(1.6_f32, clr_color),
                    );
                    if clr_resp.on_hover_text("Limpar pesquisa").clicked() {
                        query.clear();
                    }
                }
            });
        });

    text_resp.expect("TextEdit response")
}

pub fn render_cover_card(
    ui: &mut egui::Ui,
    track: &Track,
    side: f32,
    is_dark: bool,
    cover_texture: Option<&egui::TextureHandle>,
    cover_accent: Option<egui::Color32>,
) {
    let card_size = egui::vec2(side, side);
    let accent = cover_accent.unwrap_or_else(|| {
        if is_dark {
            egui::Color32::from_rgb(53, 132, 228)
        } else {
            egui::Color32::from_rgb(28, 113, 216)
        }
    });
    let card_bg = if is_dark {
        egui::Color32::from_rgb(46, 46, 52)
    } else {
        egui::Color32::from_rgb(232, 236, 244)
    };
    let border_color = egui::Color32::from_rgba_unmultiplied(
        accent.r(),
        accent.g(),
        accent.b(),
        if is_dark { 95 } else { 75 },
    );

    ui.vertical_centered(|ui| {
        let halo_outer = egui::Color32::from_rgba_unmultiplied(
            accent.r(),
            accent.g(),
            accent.b(),
            if is_dark { 18 } else { 12 },
        );
        let halo_inner = egui::Color32::from_rgba_unmultiplied(
            accent.r(),
            accent.g(),
            accent.b(),
            if is_dark { 28 } else { 20 },
        );
        let r_outer = side * 0.65;
        let r_inner = side * 0.54;

        if let Some(tex) = cover_texture {
            let outer_idx = ui.painter().add(egui::Shape::Noop);
            let inner_idx = ui.painter().add(egui::Shape::Noop);
            let bg_idx = ui.painter().add(egui::Shape::Noop);
            let resp = ui.add(
                egui::Image::new(tex)
                    .fit_to_exact_size(card_size)
                    .corner_radius(egui::CornerRadius::same(16)),
            );
            let rect = resp.rect;
            let center = rect.center();
            ui.painter()
                .set(outer_idx, egui::Shape::circle_filled(center, r_outer, halo_outer));
            ui.painter()
                .set(inner_idx, egui::Shape::circle_filled(center, r_inner, halo_inner));
            ui.painter().set(
                bg_idx,
                egui::Shape::rect_filled(rect, egui::CornerRadius::same(16), card_bg),
            );
            ui.painter().rect_stroke(
                rect,
                egui::CornerRadius::same(16),
                egui::Stroke::new(1.0_f32, border_color),
                egui::StrokeKind::Inside,
            );
        } else {
            let (rect, _) = ui.allocate_exact_size(card_size, egui::Sense::hover());
            let bg_painter = ui.painter();
            bg_painter.circle_filled(rect.center(), r_outer, halo_outer);
            bg_painter.circle_filled(rect.center(), r_inner, halo_inner);
            let painter = ui.painter_at(rect);
            painter.rect_filled(rect, egui::CornerRadius::same(16), card_bg);
            painter.rect_stroke(
                rect,
                egui::CornerRadius::same(16),
                egui::Stroke::new(1.0_f32, accent.linear_multiply(0.35)),
                egui::StrokeKind::Inside,
            );
            painter.text(
                rect.center() - egui::vec2(0.0, 12.0),
                egui::Align2::CENTER_CENTER,
                "🎵",
                egui::FontId::proportional((side * 0.27).max(32.0)),
                accent,
            );
            painter.text(
                rect.center() + egui::vec2(0.0, (side * 0.20).max(26.0)),
                egui::Align2::CENTER_CENTER,
                &track.format_label,
                egui::FontId::proportional(13.0),
                ui.visuals().weak_text_color(),
            );
        }
    });
}

pub fn render_drop_overlay(ctx: &egui::Context, is_dark: bool) {
    let bg = if is_dark {
        egui::Color32::from_rgba_unmultiplied(36, 36, 44, 235)
    } else {
        egui::Color32::from_rgba_unmultiplied(246, 248, 252, 238)
    };
    let stroke_color = if is_dark {
        egui::Color32::from_rgb(98, 160, 234)
    } else {
        egui::Color32::from_rgb(28, 113, 216)
    };
    egui::Area::new(egui::Id::new("veludo_drop_overlay"))
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .interactable(false)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(bg)
                .stroke(egui::Stroke::new(2.0_f32, stroke_color))
                .corner_radius(egui::CornerRadius::same(18))
                .inner_margin(egui::Margin::symmetric(28, 20))
                .show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.label(egui::RichText::new("🎵").size(36.0));
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new("Larga aqui os ficheiros ou pastas de áudio")
                                .size(16.0)
                                .strong(),
                        );
                    });
                });
        });
}

pub fn render_track_details_window(ctx: &egui::Context, app: &mut VeludoPlayerApp) {
    let Some(inspect_idx) = app.inspect_track_index else {
        return;
    };
    let Some(track) = app.playlist.get(inspect_idx).cloned() else {
        app.inspect_track_index = None;
        return;
    };

    let mut open = true;
    let mut close_clicked = false;
    egui::Window::new("Detalhes da Faixa")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .default_width(500.0)
        .max_width(560.0)
        .show(ctx, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let thumb_side = 56.0_f32;
                if app.cover_track_path.as_ref() == Some(&track.path) {
                    if let Some(ref tex) = app.cover_texture {
                        ui.add(
                            egui::Image::new(tex)
                                .fit_to_exact_size(egui::vec2(thumb_side, thumb_side))
                                .corner_radius(egui::CornerRadius::same(10)),
                        );
                    }
                } else {
                    let (r, _) = ui.allocate_exact_size(
                        egui::vec2(thumb_side, thumb_side),
                        egui::Sense::hover(),
                    );
                    let p = ui.painter_at(r);
                    p.rect_filled(
                        r,
                        egui::CornerRadius::same(10),
                        app.gtk_cfg.palette.card_bg,
                    );
                    p.rect_stroke(
                        r,
                        egui::CornerRadius::same(10),
                        egui::Stroke::new(1.0_f32, app.gtk_cfg.palette.divider_color),
                        egui::StrokeKind::Inside,
                    );
                    p.text(
                        r.center(),
                        egui::Align2::CENTER_CENTER,
                        "🎵",
                        egui::FontId::proportional(24.0),
                        app.gtk_cfg.palette.accent_bg,
                    );
                }
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new(&track.title).size(16.5).strong());
                    ui.label(&track.artist);
                    ui.weak(&track.album);
                });
            });

            ui.add_space(8.0);
            ui.separator();
            ui.add_space(8.0);

            egui::Grid::new("veludo_track_details_grid")
                .num_columns(2)
                .spacing([14.0, 6.0])
                .striped(true)
                .show(ui, |ui| {
                    if let Some(num) = track.track_number {
                        ui.strong("Faixa n.º");
                        ui.label(num.to_string());
                        ui.end_row();
                    }
                    if let Some(yr) = track.year {
                        ui.strong("Ano");
                        ui.label(yr.to_string());
                        ui.end_row();
                    }
                    if let Some(ref genre) = track.genre {
                        ui.strong("Género");
                        ui.label(genre);
                        ui.end_row();
                    }
                    ui.strong("Duração");
                    ui.label(if track.duration_secs > 0.0 {
                        format_time(track.duration_secs)
                    } else {
                        "Desconhecida".to_string()
                    });
                    ui.end_row();

                    ui.strong("Formato");
                    ui.label(&track.format_label);
                    ui.end_row();

                    if let Some(kbps) = track.bitrate_kbps.filter(|&k| k > 0) {
                        ui.strong("Taxa de bits");
                        ui.label(format!("~{kbps} kbps"));
                        ui.end_row();
                    }
                    if let Some(db) = track.replay_gain_db {
                        ui.strong("ReplayGain");
                        ui.label(format!("{db:+.2} dB"));
                        ui.end_row();
                    }
                    if track.file_size_bytes > 0 {
                        ui.strong("Tamanho");
                        ui.label(format_file_size(track.file_size_bytes));
                        ui.end_row();
                    }
                    ui.strong("Caminho");
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(track.path.display().to_string()).small(),
                        )
                        .wrap(),
                    );
                    ui.end_row();
                });

            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if gtk4::gtk_button_flat(ui, "Copiar caminho").clicked() {
                    ctx.copy_text(track.path.to_string_lossy().into_owned());
                    gtk4::adw_toast(ctx, "Caminho copiado para a área de transferência.");
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if gtk4::gtk_button_pill(ui, "Fechar", true).clicked() {
                        close_clicked = true;
                    }
                });
            });
        });

    if !open || close_clicked {
        app.inspect_track_index = None;
    }
}
