use eframe::egui;

use crate::app::VeludoPlayerApp;
use crate::audio::dsp::SPECTRUM_BARS;
use crate::models::{RepeatMode, Track, format_time};
use xfce_ui::gtk4;

use super::UiActions;
use super::widgets::render_cover_card;

pub fn render_adaptive_tint(ui: &mut egui::Ui, app: &VeludoPlayerApp) {
    let accent = if app.adaptive_tint {
        app.cover_accent.unwrap_or(app.gtk_cfg.palette.accent_bg)
    } else {
        app.gtk_cfg.palette.accent_bg
    };
    let rect = ui.available_rect_before_wrap();
    let top_color = egui::Color32::from_rgba_unmultiplied(
        accent.r(),
        accent.g(),
        accent.b(),
        if app.is_dark { 52 } else { 36 },
    );
    let mid_color = egui::Color32::from_rgba_unmultiplied(
        accent.r(),
        accent.g(),
        accent.b(),
        if app.is_dark { 18 } else { 12 },
    );
    let mid_y = rect.top() + rect.height() * 0.55;
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), top_color);
    mesh.colored_vertex(rect.right_top(), top_color);
    mesh.colored_vertex(egui::pos2(rect.left(), mid_y), mid_color);
    mesh.colored_vertex(egui::pos2(rect.right(), mid_y), mid_color);
    mesh.colored_vertex(rect.left_bottom(), egui::Color32::TRANSPARENT);
    mesh.colored_vertex(rect.right_bottom(), egui::Color32::TRANSPARENT);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    mesh.add_triangle(2, 3, 4);
    mesh.add_triangle(3, 5, 4);
    ui.painter().add(egui::Shape::mesh(mesh));
}

pub fn render_empty_state(
    ui: &mut egui::Ui,
    dock_fill: egui::Color32,
    dock_border: egui::Color32,
    actions: &mut UiActions,
) {
    let avail_rect = ui.available_rect_before_wrap();
    let visible_h = (ui.clip_rect().bottom() - avail_rect.top())
        .min(ui.available_height())
        .max(220.0);
    let top_pad = ((visible_h - 260.0) * 0.35).clamp(12.0, 140.0);
    ui.add_space(top_pad);
    gtk4::adw_clamp(ui, 560.0, |ui| {
        egui::Frame::new()
            .fill(dock_fill)
            .stroke(egui::Stroke::new(1.2_f32, dock_border))
            .corner_radius(egui::CornerRadius::same(14))
            .inner_margin(egui::Margin::same(24))
            .show(ui, |ui| {
                if gtk4::adw_status_page(
                    ui,
                    "🎵",
                    "Nenhuma música selecionada",
                    "Adiciona ficheiros MP3, FLAC, Opus, OGG, WAV, M4A ou listas .m3u para começar a ouvir.",
                    Some("Adicionar Músicas"),
                ) {
                    actions.open_files = true;
                }
            });
    });
}

pub fn render_active_track(
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    app: &mut VeludoPlayerApp,
    track: &Track,
    is_playing: bool,
    has_loaded: bool,
    dock_fill: egui::Color32,
    dock_border: egui::Color32,
    actions: &mut UiActions,
) {
    let avail_rect = ui.available_rect_before_wrap();
    // Altura da barra inferior responsiva: espaço suficiente para controlos + volume sem cortes.
    let avail_h = (ui.clip_rect().bottom() - avail_rect.top() - 2.0).max(320.0);
    let dock_height = (avail_h * 0.38).clamp(188.0, 208.0);
    let outer_pad = 16.0_f32;
    let visible_h = avail_h.max(dock_height + 100.0);
    let visible_w = (ui.clip_rect().right() - avail_rect.left() - 2.0)
        .min(avail_rect.width())
        .max(320.0);

    let (content_box, _) =
        ui.allocate_exact_size(egui::vec2(visible_w, visible_h), egui::Sense::hover());

    // dock_rect nunca encosta ao limite inferior: reserva padding de 8 px.
    let dock_bottom = content_box.bottom() - outer_pad;
    let dock_rect = egui::Rect::from_min_max(
        egui::pos2(
            content_box.left() + outer_pad,
            (dock_bottom - dock_height).max(content_box.top() + 80.0),
        ),
        egui::pos2(content_box.right() - outer_pad, dock_bottom),
    );
    let hero_rect = egui::Rect::from_min_max(
        content_box.min,
        egui::pos2(
            content_box.right(),
            (dock_rect.top() - 8.0).max(content_box.top() + 60.0),
        ),
    );
    let hero_h = hero_rect.height().max(80.0);
    let show_cover = hero_h >= 140.0;
    let compact_meta = hero_h < 220.0;
    let show_vis = app.show_visualizer && !compact_meta && hero_h >= 242.0;
    let meta_h = if compact_meta {
        68.0
    } else if show_vis {
        136.0
    } else {
        104.0
    };
    let cover_gap = if compact_meta { 8.0 } else { 14.0 };
    let cover_side = (hero_h - meta_h - cover_gap - 16.0).clamp(56.0, 280.0);

    if show_vis {
        let mut target_bars = [0.0_f32; SPECTRUM_BARS];
        if is_playing && !app.muted {
            if let Some(ref audio) = app.audio {
                audio.shared.read_spectrum(&mut target_bars);
            }
        }
        for (cur, tgt) in app.vis_bars.iter_mut().zip(target_bars.iter()) {
            if !is_playing || app.muted {
                *cur *= 0.84;
                if *cur < 0.01 {
                    *cur = 0.0;
                }
            } else {
                let alpha = if *tgt > *cur { 0.48 } else { 0.24 };
                *cur += (*tgt - *cur) * alpha;
            }
        }
    }

    // Área superior da capa e metadados ajustada à área livre acima dos controlos
    {
        let mut hero_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(hero_rect)
                .layout(egui::Layout::top_down(egui::Align::Center)),
        );
        hero_ui.shrink_clip_rect(hero_rect);
        let used_estimate = if show_cover {
            cover_side + cover_gap + meta_h
        } else {
            meta_h
        };
        let top_spacer = ((hero_h - used_estimate) * 0.45).max(6.0);
        hero_ui.vertical_centered(|ui| {
            ui.add_space(top_spacer);
            if show_cover {
                let card_accent = if app.adaptive_tint {
                    app.cover_accent.or(Some(app.gtk_cfg.palette.accent_bg))
                } else {
                    Some(app.gtk_cfg.palette.accent_bg)
                };
                render_cover_card(
                    ui,
                    track,
                    cover_side,
                    app.is_dark,
                    app.cover_texture.as_ref(),
                    card_accent,
                );
                ui.add_space(cover_gap);
            }

            let mut tech_parts = vec![track.format_label.clone()];
            if let Some(sr) = app.active_sample_rate {
                tech_parts.push(format!("{:.1} kHz", sr as f32 / 1000.0));
            }
            if let Some(ch) = app.active_channels {
                tech_parts.push(format!("{ch} ch"));
            }
            if let Some(kbps) = track.bitrate_kbps.filter(|&k| k > 0) {
                tech_parts.push(format!("~{kbps} kbps"));
            }
            if app.replaygain_enabled {
                if let Some(db) = track.replay_gain_db {
                    tech_parts.push(format!("RG {db:+.1} dB"));
                }
            }
            let tech_line = format!("{} • Detalhes", tech_parts.join(" • "));

            // Cabeçalho: título e artista centrados. Título/artista/álbum são
            // truncados com reticências para nunca invadir a borda nem sobrepor
            // o conteúdo vizinho em janelas estreitas.
            ui.vertical_centered(|ui| {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(&track.title)
                            .size(if compact_meta { 17.0 } else { 20.0 })
                            .strong(),
                    )
                    .truncate(),
                );
                ui.add_space(4.0);
                ui.add(egui::Label::new(egui::RichText::new(&track.artist).size(14.0)).truncate());
            });
            if !compact_meta {
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(&track.album).color(ui.visuals().weak_text_color()),
                    )
                    .truncate(),
                );
                ui.add_space(5.0);
                let tech_resp = ui.add(
                    egui::Label::new(
                        egui::RichText::new(tech_line)
                            .small()
                            .color(ui.visuals().weak_text_color()),
                    )
                    .truncate()
                    .sense(egui::Sense::click()),
                );
                if tech_resp.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if tech_resp
                    .on_hover_text("Abrir detalhes completos da faixa")
                    .clicked()
                {
                    actions.inspect_index = app.current_index;
                }

                if show_vis {
                    ui.add_space(12.0);
                    let vis_w = (ui.available_width() - 20.0).clamp(200.0, 400.0);
                    let vis_h = 24.0_f32;
                    // Centraliza o espectro horizontalmente no espaço disponível
                    ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
                        let (vis_rect, _) =
                            ui.allocate_exact_size(egui::vec2(vis_w, vis_h), egui::Sense::hover());
                        let bar_tint = if app.adaptive_tint {
                            app.cover_accent.unwrap_or(app.gtk_cfg.palette.accent_bg)
                        } else {
                            app.gtk_cfg.palette.accent_bg
                        };
                        let track_bg = egui::Color32::from_rgba_unmultiplied(
                            bar_tint.r(),
                            bar_tint.g(),
                            bar_tint.b(),
                            if app.is_dark { 28 } else { 24 },
                        );
                        let bar_fg = egui::Color32::from_rgba_unmultiplied(
                            bar_tint.r(),
                            bar_tint.g(),
                            bar_tint.b(),
                            if app.is_dark { 210 } else { 195 },
                        );
                        let gap = 3.0_f32;
                        let bar_w = ((vis_w - gap * (SPECTRUM_BARS - 1) as f32)
                            / SPECTRUM_BARS as f32)
                            .max(3.0);
                        let p = ui.painter();
                        for (i, &lvl) in app.vis_bars.iter().enumerate() {
                            let x0 = vis_rect.left() + i as f32 * (bar_w + gap);
                            let bg_r = egui::Rect::from_min_max(
                                egui::pos2(x0, vis_rect.bottom() - 3.0),
                                egui::pos2(x0 + bar_w, vis_rect.bottom()),
                            );
                            p.rect_filled(bg_r, egui::CornerRadius::same(2), track_bg);
                            let h = (lvl * vis_h).clamp(3.0, vis_h);
                            let fg_r = egui::Rect::from_min_max(
                                egui::pos2(x0, vis_rect.bottom() - h),
                                egui::pos2(x0 + bar_w, vis_rect.bottom()),
                            );
                            p.rect_filled(fg_r, egui::CornerRadius::same(2), bar_fg);
                        }
                    });
                }
            }
        });
    }

    let playback_elapsed = if has_loaded {
        app.audio
            .as_ref()
            .map(|a| a.shared.position_secs())
            .unwrap_or(0.0)
    } else {
        app.pending_resume_secs.unwrap_or(0.0)
    };
    let display_elapsed = app.scrubbing_secs.unwrap_or(playback_elapsed);
    let total = track.duration_secs.max(0.0);
    let fraction = if total > 0.0 {
        (display_elapsed / total).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };

    // Caixa inferior ancorada à base com geometria fixa e margens simétricas
    ui.painter()
        .rect_filled(dock_rect, egui::CornerRadius::same(14), dock_fill);
    ui.painter().rect_stroke(
        dock_rect,
        egui::CornerRadius::same(14),
        egui::Stroke::new(1.2_f32, dock_border),
        egui::StrokeKind::Inside,
    );

    let dock_inner_rect = dock_rect.shrink2(egui::vec2(14.0, 16.0));
    let vol_col_w = 72.0_f32;
    let sep_col_w = 20.0_f32;
    let left_col_w = (dock_inner_rect.width() - vol_col_w - sep_col_w).max(180.0);
    let left_col_rect = egui::Rect::from_min_max(
        dock_inner_rect.min,
        egui::pos2(
            dock_inner_rect.left() + left_col_w,
            dock_inner_rect.bottom(),
        ),
    );
    let sep_x = left_col_rect.right() + sep_col_w * 0.5;
    ui.painter().line_segment(
        [
            egui::pos2(sep_x, dock_inner_rect.top() + 4.0),
            egui::pos2(sep_x, dock_inner_rect.bottom() - 4.0),
        ],
        egui::Stroke::new(1.0_f32, app.gtk_cfg.palette.divider_color),
    );
    let vol_col_rect = egui::Rect::from_min_max(
        egui::pos2(dock_inner_rect.right() - vol_col_w, dock_inner_rect.top()),
        dock_inner_rect.max,
    );

    // Coluna esquerda: barra de progresso em cima + comandos em baixo
    {
        let mut left_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(left_col_rect)
                .layout(egui::Layout::top_down(egui::Align::LEFT)),
        );
        left_ui.shrink_clip_rect(left_col_rect);
        left_ui.spacing_mut().item_spacing.y = 3.0;

        let bar_rect = left_ui
            .scope(|ui| {
                ui.set_max_width(left_col_w);
                gtk4::gtk_progress_bar(ui, fraction);
            })
            .response
            .rect;
        let seek_resp = left_ui.interact(
            bar_rect,
            left_ui.id().with("veludo_seek_bar"),
            egui::Sense::click_and_drag(),
        );
        if total > 0.0 {
            if let Some(pos) = seek_resp.interact_pointer_pos() {
                let ratio = ((pos.x - bar_rect.left()) / bar_rect.width().max(1.0)).clamp(0.0, 1.0);
                let max_seek = if total > 0.5 { total - 0.25 } else { total };
                let target = (ratio as f64 * total).clamp(0.0, max_seek);

                if seek_resp.dragged() {
                    app.scrubbing_secs = Some(target);
                }
                if seek_resp.clicked() || seek_resp.drag_stopped() {
                    app.scrubbing_secs = None;
                    actions.seek_secs = Some(target);
                }
            } else if seek_resp.drag_stopped() {
                if let Some(target) = app.scrubbing_secs.take() {
                    actions.seek_secs = Some(target);
                }
            }
            if let Some(hover_pos) = seek_resp.hover_pos() {
                let ratio =
                    ((hover_pos.x - bar_rect.left()) / bar_rect.width().max(1.0)).clamp(0.0, 1.0);
                let hover_secs = ratio as f64 * total;
                seek_resp.on_hover_text(format!("Ir para {}", format_time(hover_secs)));
            }
        }

        left_ui.add_space(2.0);
        left_ui.horizontal(|ui| {
            ui.small(format_time(display_elapsed));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let total_str = if total > 0.0 {
                    format_time(total)
                } else {
                    "--:--".to_string()
                };
                ui.small(total_str);
            });
        });

        left_ui.add_space(2.0);
        left_ui.separator();
        left_ui.add_space(2.0);

        // Comandos principais de transporte centrados na coluna esquerda
        let transport_w_id = left_ui.id().with("veludo_transport_w");
        let measured_w = left_ui
            .ctx()
            .data(|d| d.get_temp::<f32>(transport_w_id))
            .unwrap_or(300.0);
        let lead_space = ((left_col_w - measured_w) * 0.5).clamp(0.0, 80.0);
        left_ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            if lead_space > 0.0 {
                ui.add_space(lead_space);
            }
            let row_inner = ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.spacing_mut().button_padding = egui::vec2(8.0, 5.0);
                if gtk4::gtk_button_flat(ui, "⏮").clicked() {
                    actions.prev = true;
                }

                if gtk4::gtk_button_flat(ui, "⏪ 10s").clicked() {
                    let target = (playback_elapsed - 10.0).max(0.0);
                    actions.seek_secs = Some(target);
                }

                let play_icon = if is_playing { "⏸ Pausa" } else { "▶ Tocar" };
                if gtk4::gtk_button_pill(ui, play_icon, true).clicked() {
                    actions.toggle_play = true;
                }

                if gtk4::gtk_button_flat(ui, "⏹").clicked() {
                    actions.stop = true;
                }

                if gtk4::gtk_button_flat(ui, "10s ⏩").clicked() {
                    if total > 0.5 && playback_elapsed + 10.0 >= total - 0.25 {
                        actions.next = true;
                    } else {
                        let max_dur = if total > 0.5 { total - 0.25 } else { f64::MAX };
                        let target = (playback_elapsed + 10.0).min(max_dur);
                        actions.seek_secs = Some(target);
                    }
                }

                if gtk4::gtk_button_flat(ui, "⏭").clicked() {
                    actions.next = true;
                }
            });
            let actual_w = row_inner.response.rect.width();
            ui.ctx().data_mut(|d| {
                d.insert_temp(transport_w_id, actual_w);
            });
        });

        left_ui.add_space(2.0);

        // Modos de repetição / aleatório + atalhos (quebra para linha seguinte se faltar espaço).
        left_ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().button_padding = egui::vec2(8.0, 5.0);
            ui.spacing_mut().item_spacing.x = 10.0;
            ui.spacing_mut().item_spacing.y = 4.0;

            let repeat_lbl = match app.repeat_mode {
                RepeatMode::Off { .. } => "🔁 Repetir",
                RepeatMode::Playlist => "🔁 Lista",
                RepeatMode::Track => "🔂 Faixa",
            };
            let repeat_resp = if app.repeat_mode != RepeatMode::Off {
                gtk4::gtk_button_pill(ui, repeat_lbl, false)
            } else {
                gtk4::gtk_button_flat(ui, repeat_lbl)
            };
            if repeat_resp
                .on_hover_text("Modo de repetição (Desligado / Lista / Faixa)")
                .clicked()
            {
                app.repeat_mode = app.repeat_mode.next();
                app.config_dirty = true;
            }

            let shuffle_resp = if app.shuffle {
                gtk4::gtk_button_pill(ui, "🔀", false)
            } else {
                gtk4::gtk_button_flat(ui, "🔀")
            };
            if shuffle_resp
                .on_hover_text("Reprodução aleatória (Ativa/Desativa)")
                .clicked()
            {
                app.shuffle = !app.shuffle;
                app.config_dirty = true;
            }

            ui.add_space(8.0);
            ui.label(
                egui::RichText::new("Atalhos: Espaço/S/P/N • Setas: ±5s/Vol")
                    .small()
                    .color(ui.visuals().weak_text_color()),
            );
        });

        // Margem inferior folgada para que "Lista" e os atalhos não encostem à borda.
        left_ui.add_space(12.0);
    }

    // Coluna direita: Volume vertical alinhado ao centro
    {
        let mut vol_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(vol_col_rect)
                .layout(egui::Layout::top_down(egui::Align::Center)),
        );
        vol_ui.shrink_clip_rect(vol_col_rect);
        vol_ui.spacing_mut().item_spacing.y = 6.0;
        vol_ui.spacing_mut().slider_width = 56.0;

        let vol_icon = if app.muted || app.volume <= 0.01 {
            "🔇"
        } else if app.volume < 0.5 {
            "🔉"
        } else {
            "🔊"
        };
        // Área do ícone com altura >= min_size do botão (32 px) para não sobrepor.
        vol_ui.allocate_ui_with_layout(
            egui::vec2(vol_col_w, 34.0),
            egui::Layout::top_down(egui::Align::Center),
            |ui| {
                ui.spacing_mut().button_padding = egui::vec2(8.0, 4.0);
                if gtk4::gtk_button_flat(ui, vol_icon)
                    .on_hover_text("Silenciar / Repor som (M)")
                    .clicked()
                {
                    app.muted = !app.muted;
                    app.sync_sound_params_to_engine();
                }
            },
        );

        vol_ui.add_space(4.0);

        // Altura do slider calculada para nunca empurrar a % para fora do dock.
        let slider_h = (dock_rect.height() - 120.0).clamp(40.0, 68.0);
        vol_ui.allocate_ui_with_layout(
            egui::vec2(vol_col_w, slider_h),
            egui::Layout::top_down(egui::Align::Center),
            |ui| {
                let vol_slider = egui::Slider::new(&mut app.volume, 0.0..=1.0)
                    .vertical()
                    .show_value(false);
                let vol_resp = ui
                    .add_sized([36.0, slider_h - 4.0], vol_slider)
                    .on_hover_text("Volume vertical (Setas Cima / Baixo)");
                if vol_resp.changed() {
                    app.sleep_pre_fade_vol = None;
                    if app.volume > 0.01 {
                        app.muted = false;
                    }
                    app.sync_sound_params_to_engine();
                }
                if vol_resp.drag_stopped() {
                    vol_resp.surrender_focus();
                }
            },
        );

        vol_ui.add_space(4.0);

        let vol_pct = if app.muted {
            "Mudo".to_string()
        } else {
            format!("{}%", (app.volume * 100.0).round() as u32)
        };
        vol_ui.allocate_ui_with_layout(
            egui::vec2(vol_col_w, 18.0),
            egui::Layout::top_down(egui::Align::Center),
            |ui| {
                ui.spacing_mut().button_padding = egui::vec2(6.0, 2.0);
                ui.small(vol_pct);
            },
        );
        // Margem inferior folgada para a percentagem não encostar à borda do painel.
        vol_ui.add_space(16.0);
    }
}
