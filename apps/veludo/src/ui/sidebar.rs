use eframe::egui;

use crate::app::VeludoPlayerApp;
use crate::libs::gtk4;
use crate::models::{format_time, PrefSection, ToolSection, Track};

use super::widgets::{fit_sidebar_label, veludo_search_entry};
use super::UiActions;

pub fn render(
    ui: &mut egui::Ui,
    app: &mut VeludoPlayerApp,
    is_playing: bool,
    has_loaded: bool,
    panel_border: egui::Color32,
    list_box_fill: egui::Color32,
    actions: &mut UiActions,
) {
    ui.add_space(6.0);
    let footer_reserved = 142.0_f32;

    if app.show_tools {
        app.search_focused = false;
        ui.label(egui::RichText::new("Ferramentas").size(16.0).strong());
        ui.add_space(2.0);
        ui.small(
            egui::RichText::new("Conversão e organização").color(app.gtk_cfg.palette.muted_fg),
        );
        ui.add_space(10.0);

        let box_height = (ui.available_height() - footer_reserved).max(88.0);
        let box_width = ui.available_width().max(130.0);
        let inner_list_w = (box_width - 14.0).max(110.0);
        let inner_list_h = (box_height - 14.0).max(70.0);

        egui::Frame::new()
            .fill(list_box_fill)
            .stroke(egui::Stroke::new(1.0_f32, panel_border))
            .corner_radius(egui::CornerRadius::same(10))
            .inner_margin(egui::Margin::same(6))
            .show(ui, |ui| {
                ui.allocate_ui(egui::vec2(inner_list_w, inner_list_h), |ui| {
                    ui.shrink_clip_rect(ui.available_rect_before_wrap());
                    ui.set_max_width(inner_list_w);
                    ui.scope(|ui| {
                        let base_style = ui.style().as_ref().clone();
                        ui.set_style(app.gtk_cfg.scrollbar_style(&base_style));
                        egui::ScrollArea::vertical()
                            .id_salt("veludo_sidebar_tools_scroll")
                            .max_width(inner_list_w)
                            .max_height(inner_list_h)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.set_style(base_style);
                                for &sec in &ToolSection::ALL {
                                    let selected = app.tool_section == sec;
                                    ui.push_id(sec as usize, |ui| {
                                        let item_resp = ui
                                            .scope(|ui| {
                                                ui.set_max_width(inner_list_w);
                                                gtk4::gtk_sidebar_item(
                                                    ui,
                                                    sec.sidebar_label(),
                                                    selected,
                                                )
                                            })
                                            .inner;
                                        if item_resp.clicked() {
                                            app.tool_section = sec;
                                        }
                                    });
                                }
                            });
                    });
                });
            });
    } else if app.show_preferences {
        app.search_focused = false;
        ui.label(egui::RichText::new("Preferências").size(16.0).strong());
        ui.add_space(2.0);
        ui.small(
            egui::RichText::new("Escolhe uma categoria").color(app.gtk_cfg.palette.muted_fg),
        );
        ui.add_space(10.0);

        let box_height = (ui.available_height() - footer_reserved).max(88.0);
        let box_width = ui.available_width().max(130.0);
        let inner_list_w = (box_width - 14.0).max(110.0);
        let inner_list_h = (box_height - 14.0).max(70.0);

        egui::Frame::new()
            .fill(list_box_fill)
            .stroke(egui::Stroke::new(1.0_f32, panel_border))
            .corner_radius(egui::CornerRadius::same(10))
            .inner_margin(egui::Margin::same(6))
            .show(ui, |ui| {
                ui.allocate_ui(egui::vec2(inner_list_w, inner_list_h), |ui| {
                    ui.shrink_clip_rect(ui.available_rect_before_wrap());
                    ui.set_max_width(inner_list_w);
                    ui.scope(|ui| {
                        let base_style = ui.style().as_ref().clone();
                        ui.set_style(app.gtk_cfg.scrollbar_style(&base_style));
                        egui::ScrollArea::vertical()
                            .id_salt("veludo_sidebar_prefs_scroll")
                            .max_width(inner_list_w)
                            .max_height(inner_list_h)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.set_style(base_style);
                                for &sec in &PrefSection::ALL {
                                    let selected = app.pref_section == sec;
                                    ui.push_id(sec as usize, |ui| {
                                        let item_resp = ui
                                            .scope(|ui| {
                                                ui.set_max_width(inner_list_w);
                                                gtk4::gtk_sidebar_item(
                                                    ui,
                                                    sec.sidebar_label(),
                                                    selected,
                                                )
                                            })
                                            .inner;
                                        if item_resp.clicked() {
                                            app.pref_section = sec;
                                        }
                                    });
                                }
                            });
                    });
                });
            });
    } else {
        let search_resp = veludo_search_entry(
            ui,
            &mut app.search_query,
            "Pesquisar...",
            app.is_dark,
        );
        app.search_focused = search_resp.has_focus();
        ui.add_space(8.0);

        let playlist_len = app.playlist.len();
        let query = app.search_query.trim().to_lowercase();
        let filtered: Vec<(usize, &Track)> = app
            .playlist
            .iter()
            .enumerate()
            .filter(|(_, t)| {
                query.is_empty()
                    || t.title.to_lowercase().contains(&query)
                    || t.artist.to_lowercase().contains(&query)
                    || t.album.to_lowercase().contains(&query)
            })
            .collect();

        let filtered_total_secs: f64 =
            filtered.iter().map(|(_, t)| t.duration_secs.max(0.0)).sum();
        let count_label = if filtered_total_secs > 0.5 {
            format!(
                "{} de {} faixas • {}",
                filtered.len(),
                playlist_len,
                format_time(filtered_total_secs)
            )
        } else {
            format!("{} de {} faixas", filtered.len(), playlist_len)
        };

        ui.horizontal(|ui| {
            ui.small(count_label);
        });

        if !app.playlist.is_empty() {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if gtk4::gtk_button_flat(ui, "↕ A-Z")
                    .on_hover_text("Ordenar lista por título")
                    .clicked()
                {
                    actions.sort_az = true;
                }
                if gtk4::gtk_button_flat(ui, "🔀 Baralhar")
                    .on_hover_text("Baralhar ordem da lista")
                    .clicked()
                {
                    actions.shuffle_queue = true;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if gtk4::gtk_button_flat(ui, "Limpar").clicked() {
                        actions.clear_playlist = true;
                    }
                });
            });
        }
        ui.add_space(6.0);

        // Reserva espaço fixo no canto inferior esquerdo para Preferências + Sair
        let box_height = (ui.available_height() - footer_reserved).max(88.0);
        let box_width = ui.available_width().max(130.0);
        let inner_list_w = (box_width - 14.0).max(110.0);
        let inner_list_h = (box_height - 14.0).max(70.0);
        let text_max_width = (inner_list_w - 38.0).max(60.0);

        let mut scrolled_active = false;
        egui::Frame::new()
            .fill(list_box_fill)
            .stroke(egui::Stroke::new(1.0_f32, panel_border))
            .corner_radius(egui::CornerRadius::same(10))
            .inner_margin(egui::Margin::same(6))
            .show(ui, |ui| {
                ui.allocate_ui(egui::vec2(inner_list_w, inner_list_h), |ui| {
                    ui.shrink_clip_rect(ui.available_rect_before_wrap());
                    ui.set_max_width(inner_list_w);
                    ui.scope(|ui| {
                        let base_style = ui.style().as_ref().clone();
                        ui.set_style(app.gtk_cfg.scrollbar_style(&base_style));
                        egui::ScrollArea::vertical()
                            .id_salt("veludo_sidebar_playlist_scroll")
                            .max_width(inner_list_w)
                            .max_height(inner_list_h)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.set_style(base_style);
                                if filtered.is_empty() {
                                    ui.add_space(16.0);
                                    ui.weak(if app.playlist.is_empty() {
                                        "A lista está vazia."
                                    } else {
                                        "Nenhum resultado encontrado."
                                    });
                                } else {
                                    for (idx, track) in filtered {
                                        let selected = app.current_index == Some(idx);
                                        let prefix = if selected && is_playing {
                                            "▶ "
                                        } else if selected && has_loaded {
                                            "⏸ "
                                        } else {
                                            ""
                                        };
                                        let dur_suffix = if track.duration_secs > 0.0 {
                                            format!(" ({})", format_time(track.duration_secs))
                                        } else {
                                            String::new()
                                        };
                                        let (label, was_truncated) = fit_sidebar_label(
                                            ui,
                                            prefix,
                                            &track.title,
                                            &track.artist,
                                            &dur_suffix,
                                            text_max_width,
                                        );
                                        ui.push_id(idx, |ui| {
                                            let item_resp = ui
                                                .scope(|ui| {
                                                    ui.set_max_width(inner_list_w);
                                                    gtk4::gtk_sidebar_item(ui, &label, selected)
                                                })
                                                .inner;
                                            let item_resp = if was_truncated {
                                                item_resp.on_hover_text(format!(
                                                    "{}\n{} • {}{dur_suffix}",
                                                    track.title, track.artist, track.album
                                                ))
                                            } else {
                                                item_resp
                                            };
                                            if selected && app.scroll_to_active {
                                                item_resp.scroll_to_me(None);
                                                scrolled_active = true;
                                            }
                                            if item_resp.clicked() {
                                                actions.select_index = Some(idx);
                                            }
                                            item_resp.context_menu(|ui| {
                                                if ui.button("▶ Tocar agora").clicked() {
                                                    actions.select_index = Some(idx);
                                                    ui.close_menu();
                                                }
                                                if app.current_index != Some(idx)
                                                    && ui.button("Tocar a seguir").clicked()
                                                {
                                                    actions.play_next_idx = Some(idx);
                                                    ui.close_menu();
                                                }
                                                if idx > 0
                                                    && ui.button("Mover para cima").clicked()
                                                {
                                                    actions.move_track = Some((idx, idx - 1));
                                                    ui.close_menu();
                                                }
                                                if idx + 1 < playlist_len
                                                    && ui.button("Mover para baixo").clicked()
                                                {
                                                    actions.move_track = Some((idx, idx + 1));
                                                    ui.close_menu();
                                                }
                                                ui.separator();
                                                if ui.button("Detalhes da faixa").clicked() {
                                                    actions.inspect_index = Some(idx);
                                                    ui.close_menu();
                                                }
                                                if ui.button("Remover da lista").clicked() {
                                                    actions.remove_index = Some(idx);
                                                    ui.close_menu();
                                                }
                                            });
                                        });
                                    }
                                }
                            });
                    });
                });
            });
        if scrolled_active {
            app.scroll_to_active = false;
        }
    }

    ui.add_space(6.0);
    ui.separator();
    ui.add_space(4.0);

    let tools_clicked = if app.show_tools {
        gtk4::gtk_button_pill(ui, "⚒ Ferramentas", false).clicked()
    } else {
        gtk4::gtk_button_flat(ui, "⚒ Ferramentas").clicked()
    };
    if tools_clicked {
        app.show_tools = !app.show_tools;
        if app.show_tools {
            app.show_preferences = false;
            if app.ffmpeg_version.is_none() {
                actions.recheck_ffmpeg = true;
            }
        }
    }

    ui.add_space(4.0);

    let pref_clicked = if app.show_preferences {
        gtk4::gtk_button_pill(ui, "⚙ Preferências", false).clicked()
    } else {
        gtk4::gtk_button_flat(ui, "⚙ Preferências").clicked()
    };
    if pref_clicked {
        app.show_preferences = !app.show_preferences;
        if app.show_preferences {
            app.show_tools = false;
        }
    }

    ui.add_space(4.0);

    if gtk4::gtk_button_flat(ui, "🚪 Sair").clicked() {
        actions.exit = true;
    }

    ui.add_space(16.0);
}
