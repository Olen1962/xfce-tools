use std::time::{Duration, Instant};

use eframe::egui;

use crate::app::VeludoPlayerApp;
use crate::audio::dsp::{
    detect_eq_preset_id, eq_preset_display_name, find_eq_preset, EQ_BAND_COUNT, EQ_BAND_LABELS,
};
use crate::config::{
    default_config_dir, default_eq_presets_file_path, default_music_dir_path,
    default_playlist_file_path, location_pointer_path, open_folder_in_system,
    read_location_pointer, resolve_config_dir_with_source, resolve_eq_presets_path,
    resolve_music_dir, resolve_playlist_path,
};
use xfce_ui::gtk4;
use crate::models::{PathTarget, PrefSection, ThemeMode, Track};
use crate::theme::{accent_preset_by_id, ACCENT_PRESETS};

use super::UiActions;

fn draw_pref_divider(ui: &mut egui::Ui, divider_color: egui::Color32) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().line_segment(
        [
            egui::pos2(r.left() + 16.0, r.center().y),
            egui::pos2(r.right() - 16.0, r.center().y),
        ],
        egui::Stroke::new(1.0_f32, divider_color),
    );
}

pub fn render(
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    app: &mut VeludoPlayerApp,
    current_track: Option<&Track>,
    has_loaded: bool,
    actions: &mut UiActions,
) {
    let divider_color = app.gtk_cfg.palette.divider_color;
    let muted_color = app.gtk_cfg.palette.muted_fg;

    let clamp_w = match app.pref_section {
        PrefSection::Equalizer | PrefSection::Library => 720.0,
        _ => 620.0,
    };
    gtk4::adw_clamp(ui, clamp_w, |ui| {
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.heading(egui::RichText::new("Preferências").size(22.0).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if gtk4::gtk_button_flat(ui, "Voltar")
                    .on_hover_text("Voltar ao leitor (Esc)")
                    .clicked()
                {
                    app.show_preferences = false;
                }
            });
        });
        ui.add_space(10.0);

        match app.pref_section {
            PrefSection::Appearance => {
                render_appearance(ui, app, divider_color, muted_color, actions)
            }
            PrefSection::Audio => render_audio(
                ui,
                app,
                current_track,
                has_loaded,
                divider_color,
                muted_color,
                actions,
            ),
            PrefSection::Equalizer => render_equalizer(ctx, ui, app, muted_color),
            PrefSection::SleepTimer => render_sleep_timer(ctx, ui, app),
            PrefSection::Library => {
                render_library(ctx, ui, app, divider_color, muted_color, actions)
            }
            PrefSection::Shortcuts => render_shortcuts(ui, muted_color),
        }

        ui.add_space(16.0);
    });
}

fn render_appearance(
    ui: &mut egui::Ui,
    app: &mut VeludoPlayerApp,
    divider_color: egui::Color32,
    muted_color: egui::Color32,
    actions: &mut UiActions,
) {
    let (_, active_accent_name, _) = accent_preset_by_id(&app.accent_id);
    gtk4::adw_preferences_group(
        ui,
        Some("Aparência e Tema"),
        Some("Tema do ambiente, cor de destaque, tingimento e espectro"),
        |ui| {
            egui::Frame::NONE
                .inner_margin(egui::Margin::symmetric(16, 12))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label("Tema");
                            if app.theme_mode == ThemeMode::System {
                                let active_label = if app.system_is_dark {
                                    "Ativo no sistema: Escuro"
                                } else {
                                    "Ativo no sistema: Claro"
                                };
                                ui.small(egui::RichText::new(active_label).color(muted_color));
                            }
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().button_padding = egui::vec2(10.0, 5.0);
                            for &mode in ThemeMode::ALL.iter().rev() {
                                let selected = app.theme_mode == mode;
                                let btn = if selected {
                                    gtk4::gtk_button_pill(ui, mode.label(), false)
                                } else {
                                    gtk4::gtk_button_flat(ui, mode.label())
                                };
                                if btn.clicked() && !selected {
                                    actions.set_theme_mode = Some(mode);
                                }
                            }
                        });
                    });
                });

            draw_pref_divider(ui, divider_color);

            egui::Frame::NONE
                .inner_margin(egui::Margin::symmetric(16, 12))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Cor de destaque");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.small(egui::RichText::new(active_accent_name).color(muted_color));
                        });
                    });
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        let scheme = app.gtk_cfg.scheme;
                        for (id, label, preset) in ACCENT_PRESETS {
                            let (swatch_color, _) = preset.colors(scheme);
                            let is_selected = app.accent_id == *id;
                            let (rect, resp) = ui
                                .allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::click());
                            let c = rect.center();
                            let painter = ui.painter();
                            if is_selected {
                                painter.circle_stroke(
                                    c,
                                    13.0,
                                    egui::Stroke::new(2.0_f32, ui.visuals().strong_text_color()),
                                );
                            } else if resp.hovered() {
                                painter.circle_stroke(
                                    c,
                                    12.5,
                                    egui::Stroke::new(1.4_f32, muted_color),
                                );
                            }
                            painter.circle_filled(c, 10.0, swatch_color);
                            if is_selected {
                                painter.circle_stroke(
                                    c,
                                    6.0,
                                    egui::Stroke::new(2.0_f32, egui::Color32::WHITE),
                                );
                            }
                            if resp.on_hover_text(*label).clicked() && !is_selected {
                                actions.set_accent = Some((*id).to_string());
                            }
                        }
                    });
                });

            draw_pref_divider(ui, divider_color);

            if gtk4::adw_switch_row(
                ui,
                "Tingimento adaptativo pela cor da capa",
                None,
                true,
                &mut app.adaptive_tint,
            ) {
                app.config_dirty = true;
            }

            if gtk4::adw_switch_row(
                ui,
                "Visualizador de espectro ao reproduzir",
                Some("Mostra barras de frequência em tempo real abaixo da capa"),
                true,
                &mut app.show_visualizer,
            ) {
                app.config_dirty = true;
            }
        },
    );
}

fn render_audio(
    ui: &mut egui::Ui,
    app: &mut VeludoPlayerApp,
    current_track: Option<&Track>,
    has_loaded: bool,
    divider_color: egui::Color32,
    muted_color: egui::Color32,
    actions: &mut UiActions,
) {
    let audio_backend_desc = if let Some(ref audio) = app.audio {
        match (current_track, app.active_sample_rate, app.active_channels) {
            (Some(t), Some(sr), Some(ch)) => format!(
                "{} ({:.1} kHz, {ch} ch) • Saída: {}",
                t.format_label,
                sr as f32 / 1000.0,
                audio.backend_label
            ),
            (Some(t), _, _) => format!("{} • Saída: {}", t.format_label, audio.backend_label),
            (None, _, _) => format!("Saída ativa: {}", audio.backend_label),
        }
    } else {
        "Sem saída de áudio inicializada".to_string()
    };

    gtk4::adw_preferences_group(
        ui,
        Some("Som e Áudio"),
        Some(&audio_backend_desc),
        |ui| {
            egui::Frame::NONE
                .inner_margin(egui::Margin::symmetric(16, 12))
                .show(ui, |ui| {
                    if let Some(ref err_msg) = app.audio_error {
                        ui.colored_label(
                            egui::Color32::from_rgb(224, 60, 60),
                            format!("⚠ {err_msg}"),
                        );
                        ui.add_space(8.0);
                    }

                    let row_w = ui.available_width();
                    let label_col_w = 142.0_f32;
                    let right_col_w = 116.0_f32;
                    let slider_w = (row_w - label_col_w - right_col_w - 16.0).max(80.0);

                    // Volume + Silenciar
                    ui.horizontal(|ui| {
                        ui.allocate_ui_with_layout(
                            egui::vec2(label_col_w, 24.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.spacing_mut().button_padding = egui::vec2(6.0, 2.0);
                                let vol_icon = if app.muted || app.volume <= 0.01 {
                                    "🔇"
                                } else if app.volume < 0.5 {
                                    "🔉"
                                } else {
                                    "🔊"
                                };
                                if gtk4::gtk_button_flat(ui, vol_icon).clicked() {
                                    app.muted = !app.muted;
                                    app.sync_sound_params_to_engine();
                                }
                                ui.label("Volume");
                            },
                        );
                        let slider = egui::Slider::new(&mut app.volume, 0.0..=1.0).show_value(false);
                        if ui.add_sized([slider_w, 20.0], slider).changed() {
                            if app.volume > 0.01 {
                                app.muted = false;
                            }
                            app.sync_sound_params_to_engine();
                        }
                        ui.allocate_ui_with_layout(
                            egui::vec2(right_col_w, 24.0),
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                let vol_pct = if app.muted {
                                    "Mudo".to_string()
                                } else {
                                    format!("{}%", (app.volume * 100.0).round() as u32)
                                };
                                ui.small(vol_pct);
                            },
                        );
                    });

                    ui.add_space(10.0);

                    // Balanço Estéreo Esquerda / Direita
                    ui.horizontal(|ui| {
                        ui.allocate_ui_with_layout(
                            egui::vec2(label_col_w, 24.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.label("Balanço L/R");
                            },
                        );
                        let bal_slider =
                            egui::Slider::new(&mut app.balance, -1.0..=1.0).show_value(false);
                        if ui.add_sized([slider_w, 20.0], bal_slider).changed() {
                            app.sync_sound_params_to_engine();
                        }
                        ui.allocate_ui_with_layout(
                            egui::vec2(right_col_w, 24.0),
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                ui.spacing_mut().button_padding = egui::vec2(6.0, 2.0);
                                let bal_label = if app.balance.abs() < 0.03 {
                                    "Centro".to_string()
                                } else if app.balance < 0.0 {
                                    format!("E {:.0}%", (-app.balance * 100.0).round())
                                } else {
                                    format!("D {:.0}%", (app.balance * 100.0).round())
                                };
                                ui.small(bal_label);
                                if app.balance.abs() >= 0.03
                                    && gtk4::gtk_button_flat(ui, "Centrar").clicked()
                                {
                                    app.balance = 0.0;
                                    app.sync_sound_params_to_engine();
                                }
                            },
                        );
                    });

                    ui.add_space(10.0);

                    // Pré-amplificador com limitador suave anti-distorção
                    ui.horizontal(|ui| {
                        ui.allocate_ui_with_layout(
                            egui::vec2(label_col_w, 24.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.label("Pré-amplificador");
                            },
                        );
                        let preamp_slider =
                            egui::Slider::new(&mut app.preamp, 0.5..=1.5).show_value(false);
                        if ui
                            .add_sized([slider_w, 20.0], preamp_slider)
                            .on_hover_text("Ganho adicional com limitador suave anti-distorção")
                            .changed()
                        {
                            app.sync_sound_params_to_engine();
                        }
                        ui.allocate_ui_with_layout(
                            egui::vec2(right_col_w, 24.0),
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                ui.spacing_mut().button_padding = egui::vec2(6.0, 2.0);
                                ui.small(format!("{}%", (app.preamp * 100.0).round() as u32));
                                if (app.preamp - 1.0).abs() >= 0.015
                                    && gtk4::gtk_button_flat(ui, "100%").clicked()
                                {
                                    app.preamp = 1.0;
                                    app.sync_sound_params_to_engine();
                                }
                            },
                        );
                    });
                });

            draw_pref_divider(ui, divider_color);

            if gtk4::adw_switch_row(
                ui,
                "Suavização anti-clique",
                Some("Fade suave ao iniciar e pausar a faixa"),
                false,
                &mut app.smooth_fade,
            ) {
                app.sync_sound_params_to_engine();
            }

            if gtk4::adw_switch_row(
                ui,
                "Normalização automática (ReplayGain)",
                Some("Equilibra o volume entre álbuns e faixas"),
                false,
                &mut app.replaygain_enabled,
            ) {
                app.sync_sound_params_to_engine();
            }

            // Seleção de dispositivo de saída e diagnóstico
            egui::Frame::NONE
                .inner_margin(egui::Margin::symmetric(16, 12))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.allocate_ui_with_layout(
                            egui::vec2(106.0, 26.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.label("Dispositivo");
                            },
                        );
                        let current_label = app
                            .audio_outputs
                            .iter()
                            .find(|o| o.id == app.selected_output_id)
                            .map(|o| o.label.as_str())
                            .unwrap_or("Automático (Recomendado)");

                        let mut chosen_id = app.selected_output_id.clone();
                        let combo_w = (ui.available_width() - 4.0).clamp(180.0, 460.0);
                        egui::ComboBox::from_id_salt("audio_output_select")
                            .selected_text(current_label)
                            .width(combo_w)
                            .show_ui(ui, |ui| {
                                for opt in &app.audio_outputs {
                                    ui.selectable_value(&mut chosen_id, opt.id.clone(), &opt.label);
                                }
                            });
                        if chosen_id != app.selected_output_id {
                            actions.switch_output = Some(chosen_id);
                        }
                    });

                    ui.add_space(8.0);

                    ui.horizontal_wrapped(|ui| {
                        if gtk4::gtk_button_flat(ui, "🔄 Reiniciar Saída").clicked() {
                            actions.reinit_audio = true;
                        }
                        if gtk4::gtk_button_flat(ui, "🔔 Testar Som").clicked() {
                            actions.test_tone = true;
                        }
                    });
                    ui.add_space(4.0);
                    ui.small(
                        egui::RichText::new(if has_loaded {
                            "Nota: pára a faixa atual (⏹) para ouvir o tom de teste."
                        } else {
                            "Nota: saídas sem colunas ligadas (ex.: HDMI) ficam silenciosas no teste."
                        })
                        .color(muted_color),
                    );
                });
        },
    );
}

fn render_equalizer(
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    app: &mut VeludoPlayerApp,
    muted_color: egui::Color32,
) {
    let active_eq_name = eq_preset_display_name(&app.eq_presets, &app.eq_preset_id).to_string();
    let can_delete = !app.eq_preset_id.eq_ignore_ascii_case("flat")
        && !app.eq_preset_id.eq_ignore_ascii_case("custom");
    let mut reload_requested = false;
    let mut save_requested = false;
    let mut delete_requested = false;
    let mut restore_requested = false;

    gtk4::adw_preferences_group(
        ui,
        Some("Equalizador Gráfico (10 Bandas)"),
        Some("Ajuste tonal em tempo real sem distorção (31 Hz a 16 kHz)"),
        |ui| {
            if gtk4::adw_switch_row(
                ui,
                "Ativar equalizador",
                None,
                false,
                &mut app.eq_enabled,
            ) {
                app.sync_sound_params_to_engine();
            }

            egui::Frame::NONE
                .inner_margin(egui::Margin::symmetric(16, 12))
                .show(ui, |ui| {
                    // Linha 1: seleção de preset e ações rápidas
                    ui.horizontal_wrapped(|ui| {
                        ui.allocate_ui_with_layout(
                            egui::vec2(96.0, 26.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.label("Predefinição");
                            },
                        );
                        let mut chosen_preset = app.eq_preset_id.clone();
                        let combo_w = (ui.available_width() - 230.0).clamp(160.0, 260.0);
                        egui::ComboBox::from_id_salt("eq_preset_select")
                            .selected_text(&active_eq_name)
                            .width(combo_w)
                            .show_ui(ui, |ui| {
                                for preset in &app.eq_presets {
                                    ui.selectable_value(
                                        &mut chosen_preset,
                                        preset.id.clone(),
                                        &preset.name,
                                    );
                                }
                            });
                        if chosen_preset != app.eq_preset_id {
                            if let Some(found) = find_eq_preset(&app.eq_presets, &chosen_preset) {
                                app.eq_preset_id = found.id.clone();
                                app.eq_preamp_db = found.preamp_db;
                                app.eq_bands = found.bands;
                                app.eq_enabled = true;
                                app.sync_sound_params_to_engine();
                            }
                        }
                        if gtk4::gtk_button_flat(ui, "Repor Plano")
                            .on_hover_text("Coloca todas as bandas e o pré-ganho a 0.0 dB")
                            .clicked()
                        {
                            app.eq_preamp_db = 0.0;
                            app.eq_bands = [0.0; EQ_BAND_COUNT];
                            app.eq_preset_id = "flat".to_string();
                            app.sync_sound_params_to_engine();
                        }
                        ui.add_space(16.0);
                        ui.separator();
                        ui.add_space(16.0);
                        if gtk4::gtk_button_flat(ui, "↺ Recarregar")
                            .on_hover_text("Recarregar predefinições do ficheiro eq_presets.ini")
                            .clicked()
                        {
                            reload_requested = true;
                        }
                    });

                    ui.add_space(10.0);

                    // Linha 2: guardar preset próprio, apagar selecionado ou restaurar padrões
                    ui.horizontal_wrapped(|ui| {
                        ui.allocate_ui_with_layout(
                            egui::vec2(96.0, 32.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.label("Guardar como");
                            },
                        );
                        let p = &app.gtk_cfg.palette;
                        let mut edit_enter = false;
                        egui::Frame::NONE
                            .fill(p.entry_bg)
                            .stroke(egui::Stroke::new(1.0_f32, p.border_color))
                            .corner_radius(egui::CornerRadius::same(6))
                            .inner_margin(egui::Margin::symmetric(8, 5))
                            .show(ui, |ui| {
                                let edit_resp = ui.add_sized(
                                    [180.0, 20.0],
                                    egui::TextEdit::singleline(&mut app.eq_new_preset_name)
                                        .hint_text("Nome do preset...")
                                        .frame(false),
                                );
                                if edit_resp.lost_focus()
                                    && ui.input(|i| i.key_pressed(egui::Key::Enter))
                                {
                                    edit_enter = true;
                                }
                            });
                        if edit_enter {
                            save_requested = true;
                        }
                        if gtk4::gtk_button_suggested(ui, "Guardar")
                            .on_hover_text("Guardar (ou atualizar) este preset em eq_presets.ini")
                            .clicked()
                        {
                            save_requested = true;
                        }
                        if can_delete
                            && gtk4::gtk_button_destructive(ui, "Apagar")
                                .on_hover_text("Remover o preset selecionado de eq_presets.ini")
                                .clicked()
                        {
                            delete_requested = true;
                        }
                        ui.add_space(16.0);
                        ui.separator();
                        ui.add_space(16.0);
                        if gtk4::gtk_button_flat(ui, "↺ Padrões")
                            .on_hover_text("Restaurar os 18 presets de origem em eq_presets.ini")
                            .clicked()
                        {
                            restore_requested = true;
                        }
                    });

                    ui.add_space(10.0);

                    // Linha 3: pré-ganho por preset (-6 a +6 dB)
                    ui.horizontal(|ui| {
                        ui.allocate_ui_with_layout(
                            egui::vec2(96.0, 22.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.label("Pré-ganho EQ");
                            },
                        );
                        let slider_w = (ui.available_width() - 170.0).clamp(120.0, 360.0);
                        ui.spacing_mut().slider_width = slider_w;
                        let pre_resp = ui.add_enabled(
                            app.eq_enabled,
                            egui::Slider::new(&mut app.eq_preamp_db, -6.0..=6.0)
                                .step_by(0.5)
                                .show_value(false),
                        );
                        if pre_resp.changed() {
                            app.eq_preset_id = detect_eq_preset_id(
                                &app.eq_presets,
                                &app.eq_bands,
                                app.eq_preamp_db,
                            );
                            app.sync_sound_params_to_engine();
                        }
                        // Dois valores à direita: o pré-ganho definido pelo preset
                        // selecionado e o ganho/ compensação atualmente ativo no slider.
                        let preset_preamp = find_eq_preset(&app.eq_presets, &app.eq_preset_id)
                            .map(|p| p.preamp_db)
                            .unwrap_or(0.0);
                        let preset_txt = if preset_preamp.abs() < 0.05 {
                            "Preset: 0.0 dB".to_string()
                        } else {
                            format!("Preset: {preset_preamp:+.1} dB")
                        };
                        let active_txt = if app.eq_preamp_db.abs() < 0.05 {
                            "Ajuste atual: 0.0 dB".to_string()
                        } else {
                            format!("Ajuste atual: {:+.1} dB", app.eq_preamp_db)
                        };
                        let active_differs = (app.eq_preamp_db - preset_preamp).abs() >= 0.05;
                        ui.allocate_ui_with_layout(
                            egui::vec2(170.0, 22.0),
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                ui.spacing_mut().button_padding = egui::vec2(6.0, 2.0);
                                if app.eq_preamp_db.abs() >= 0.05
                                    && gtk4::gtk_button_flat(ui, "0 dB").clicked()
                                {
                                    app.eq_preamp_db = 0.0;
                                    app.eq_preset_id = detect_eq_preset_id(
                                        &app.eq_presets,
                                        &app.eq_bands,
                                        app.eq_preamp_db,
                                    );
                                    app.sync_sound_params_to_engine();
                                }
                                ui.small(egui::RichText::new(preset_txt).color(muted_color));
                                ui.small(
                                    egui::RichText::new(active_txt)
                                        .color(if active_differs {
                                            ui.visuals().strong_text_color()
                                        } else {
                                            muted_color
                                        }),
                                );
                            },
                        );
                    });

                    ui.add_space(14.0);

                    // Linha 4: 10 bandas verticais ISO
                    ui.columns(EQ_BAND_COUNT, |cols| {
                        let mut changed_eq = false;
                        for (band_idx, col_ui) in cols.iter_mut().enumerate() {
                            col_ui.vertical_centered(|ui| {
                                ui.small(egui::RichText::new(EQ_BAND_LABELS[band_idx]).strong());
                                ui.add_space(4.0);
                                ui.spacing_mut().slider_width = 104.0;
                                let resp = ui.add_enabled(
                                    app.eq_enabled,
                                    egui::Slider::new(&mut app.eq_bands[band_idx], -12.0..=12.0)
                                        .vertical()
                                        .show_value(false),
                                );
                                if resp.changed() {
                                    changed_eq = true;
                                }
                                ui.add_space(4.0);
                                let db_val = app.eq_bands[band_idx];
                                let db_txt = if db_val.abs() < 0.05 {
                                    "0.0".to_string()
                                } else {
                                    format!("{db_val:+.1}")
                                };
                                ui.small(egui::RichText::new(db_txt).color(muted_color));
                            });
                        }
                        if changed_eq {
                            app.eq_preset_id = detect_eq_preset_id(
                                &app.eq_presets,
                                &app.eq_bands,
                                app.eq_preamp_db,
                            );
                            app.sync_sound_params_to_engine();
                        }
                    });
                });
        },
    );

    if reload_requested {
        app.reload_eq_presets(ctx);
    }
    if save_requested {
        app.save_current_eq_preset(ctx);
    }
    if delete_requested {
        app.delete_selected_eq_preset(ctx);
    }
    if restore_requested {
        app.reset_eq_presets(ctx);
    }
}

fn render_sleep_timer(ctx: &egui::Context, ui: &mut egui::Ui, app: &mut VeludoPlayerApp) {
    let sleep_desc = if app.sleep_after_track {
        "Ativo: pausar no fim da faixa atual".to_string()
    } else if let Some(end) = app.sleep_timer_end {
        let rem = end.saturating_duration_since(Instant::now());
        let rem_ceil = rem.as_secs() + u64::from(rem.subsec_nanos() > 0);
        format!(
            "Ativo: faltam {:02}:{:02} para pausar (com fade nos últimos 5 s)",
            rem_ceil / 60,
            rem_ceil % 60
        )
    } else {
        "Desativado — pausa automaticamente a reprodução após o tempo definido".to_string()
    };

    gtk4::adw_preferences_group(ui, Some("Temporizador de Sono"), Some(&sleep_desc), |ui| {
        egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(16, 12))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().button_padding = egui::vec2(10.0, 5.0);
                    let is_off = app.sleep_timer_end.is_none() && !app.sleep_after_track;
                    let off_btn = if is_off {
                        gtk4::gtk_button_pill(ui, "Desativado", false)
                    } else {
                        gtk4::gtk_button_flat(ui, "Desativado")
                    };
                    if off_btn.clicked() {
                        app.cancel_sleep_timer();
                    }

                    for mins in [15_u64, 30, 45, 60] {
                        let target_secs = mins * 60;
                        let active = !app.sleep_after_track
                            && app.sleep_timer_end.is_some()
                            && app.sleep_timer_total_secs == target_secs;
                        let label = format!("{mins} min");
                        let btn = if active {
                            gtk4::gtk_button_pill(ui, &label, false)
                        } else {
                            gtk4::gtk_button_flat(ui, &label)
                        };
                        if btn.clicked() {
                            app.cancel_sleep_timer();
                            app.sleep_timer_total_secs = target_secs;
                            app.sleep_timer_end =
                                Some(Instant::now() + Duration::from_secs(target_secs));
                            gtk4::adw_toast(
                                ctx,
                                &format!("Temporizador de sono definido para {mins} minutos."),
                            );
                        }
                    }

                    let end_btn = if app.sleep_after_track {
                        gtk4::gtk_button_pill(ui, "Fim da faixa", false)
                    } else {
                        gtk4::gtk_button_flat(ui, "Fim da faixa")
                    };
                    if end_btn.clicked() {
                        app.cancel_sleep_timer();
                        app.sleep_after_track = true;
                        gtk4::adw_toast(ctx, "A reprodução irá parar no fim da faixa atual.");
                    }
                });
            });
    });
}

fn render_library(
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    app: &mut VeludoPlayerApp,
    divider_color: egui::Color32,
    muted_color: egui::Color32,
    actions: &mut UiActions,
) {
    gtk4::adw_preferences_group(
        ui,
        Some("Biblioteca e Listas"),
        Some("Comportamento ao carregar faixas, listas .m3u e predefinições"),
        |ui| {
            if gtk4::adw_switch_row(
                ui,
                "Reproduzir automaticamente ao adicionar músicas",
                None,
                false,
                &mut app.autoplay_on_add,
            ) {
                app.config_dirty = true;
            }

            if gtk4::adw_switch_row(
                ui,
                "Guardar lista e posição exata entre sessões",
                None,
                false,
                &mut app.remember_playlist,
            ) {
                app.config_dirty = true;
                app.playlist_dirty = true;
            }

            egui::Frame::NONE
                .inner_margin(egui::Margin::symmetric(16, 12))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if gtk4::gtk_button_flat(ui, "Importar .m3u").clicked() {
                            actions.import_m3u = true;
                        }
                        if gtk4::gtk_button_flat(ui, "Exportar .m3u").clicked() {
                            actions.export_m3u = true;
                        }
                        if gtk4::gtk_button_flat(ui, "↺ Repor Predefinições").clicked() {
                            actions.reset_prefs = true;
                        }
                    });
                });
        },
    );

    ui.add_space(14.0);

    let entry_bg = app.gtk_cfg.palette.entry_bg;
    let border_color = app.gtk_cfg.palette.border_color;
    let mut apply_config_dir: Option<Option<String>> = None;
    let mut apply_eq_path: Option<Option<String>> = None;
    let mut apply_playlist_path: Option<Option<String>> = None;
    let mut apply_music_dir: Option<Option<String>> = None;

    gtk4::adw_preferences_group(
        ui,
        Some("Caminhos e Ficheiros"),
        Some("Pasta de configuração (XDG / location.toml), presets EQ, lista de sessão e pasta inicial"),
        |ui| {
            // 1. Pasta de configuração base (CLI > VELUDO_CONFIG_DIR > location.toml > padrão XDG)
            egui::Frame::NONE
                .inner_margin(egui::Margin::symmetric(16, 12))
                .show(ui, |ui| {
                    let default_hint = default_config_dir()
                        .map(|p| format!("Padrão: {}", p.display()))
                        .unwrap_or_else(|| "Padrão XDG (~/.config/veludo)".to_string());
                    let resolved = resolve_config_dir_with_source();
                    let pointer_val = read_location_pointer();
                    let pointer_saved = pointer_val
                        .as_ref()
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let is_dirty = app.config_dir_input.trim() != pointer_saved.trim();
                    let is_custom = pointer_val.is_some();

                    ui.label(egui::RichText::new("Pasta de configuração (Veludo)").strong());
                    if let Some((ref active_dir, source)) = resolved {
                        ui.small(
                            egui::RichText::new(format!(
                                "Ativa: {} (origem: {})",
                                active_dir.display(),
                                source.label()
                            ))
                            .color(muted_color),
                        );
                    }
                    ui.small(
                        egui::RichText::new(
                            "Ao alterar, config.ini, eq_presets.ini e playlist.txt são migrados sem sobrescrever ficheiros já existentes.",
                        )
                        .color(muted_color),
                    );
                    ui.add_space(6.0);
                    let mut pressed_enter = false;
                    egui::Frame::NONE
                        .fill(entry_bg)
                        .stroke(egui::Stroke::new(1.0_f32, border_color))
                        .corner_radius(egui::CornerRadius::same(6))
                        .inner_margin(egui::Margin::symmetric(8, 5))
                        .show(ui, |ui| {
                            let w = (ui.available_width() - 4.0).max(160.0);
                            let resp = ui.add_sized(
                                [w, 20.0],
                                egui::TextEdit::singleline(&mut app.config_dir_input)
                                    .hint_text(default_hint.as_str())
                                    .frame(false),
                            );
                            if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                pressed_enter = true;
                            }
                        });
                    if pressed_enter {
                        apply_config_dir = Some(Some(app.config_dir_input.clone()));
                    }
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        let apply_clicked = if is_dirty {
                            gtk4::gtk_button_suggested(ui, "Aplicar").clicked()
                        } else {
                            gtk4::gtk_button_flat(ui, "Aplicar").clicked()
                        };
                        if apply_clicked {
                            apply_config_dir = Some(Some(app.config_dir_input.clone()));
                        }
                        if gtk4::gtk_button_flat(ui, "Escolher...").clicked() {
                            actions.pick_path = Some(PathTarget::ConfigDir);
                        }
                        if let Some((ref active_dir, _)) = resolved {
                            if gtk4::gtk_button_flat(ui, "Abrir pasta").clicked() {
                                if let Err(err) = open_folder_in_system(active_dir) {
                                    gtk4::adw_toast(ctx, &err);
                                }
                            }
                            if gtk4::gtk_button_flat(ui, "Copiar").clicked() {
                                ctx.copy_text(active_dir.to_string_lossy().into_owned());
                                gtk4::adw_toast(ctx, "Pasta de configuração copiada.");
                            }
                        }
                        if is_custom && gtk4::gtk_button_flat(ui, "↺ Padrão").clicked() {
                            apply_config_dir = Some(None);
                        }
                    });
                    if let Some(ptr) = location_pointer_path() {
                        ui.add_space(4.0);
                        ui.small(
                            egui::RichText::new(format!(
                                "Ponteiro: {} • Prioridade: --config-dir > VELUDO_CONFIG_DIR > location.toml > padrão",
                                ptr.display()
                            ))
                            .color(muted_color),
                        );
                    }
                });

            draw_pref_divider(ui, divider_color);

            // 2. Presets EQ (.ini)
            egui::Frame::NONE
                .inner_margin(egui::Margin::symmetric(16, 12))
                .show(ui, |ui| {
                    let default_hint = default_eq_presets_file_path()
                        .map(|p| format!("Padrão: {}", p.display()))
                        .unwrap_or_else(|| "Padrão do sistema".to_string());
                    let effective = resolve_eq_presets_path(app.eq_presets_path.as_deref());
                    let current_saved = app.eq_presets_path.as_deref().unwrap_or("");
                    let is_dirty = app.eq_presets_path_input.trim() != current_saved.trim();
                    let is_custom = app.eq_presets_path.is_some();

                    ui.label(egui::RichText::new("Presets do Equalizador (.ini)").strong());
                    ui.small(
                        egui::RichText::new(
                            "Se escolheres um ficheiro novo, os presets atuais são gravados lá automaticamente.",
                        )
                        .color(muted_color),
                    );
                    ui.add_space(6.0);
                    let mut pressed_enter = false;
                    egui::Frame::NONE
                        .fill(entry_bg)
                        .stroke(egui::Stroke::new(1.0_f32, border_color))
                        .corner_radius(egui::CornerRadius::same(6))
                        .inner_margin(egui::Margin::symmetric(8, 5))
                        .show(ui, |ui| {
                            let w = (ui.available_width() - 4.0).max(160.0);
                            let resp = ui.add_sized(
                                [w, 20.0],
                                egui::TextEdit::singleline(&mut app.eq_presets_path_input)
                                    .hint_text(default_hint.as_str())
                                    .frame(false),
                            );
                            if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                pressed_enter = true;
                            }
                        });
                    if pressed_enter {
                        apply_eq_path = Some(Some(app.eq_presets_path_input.clone()));
                    }
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        let apply_clicked = if is_dirty {
                            gtk4::gtk_button_suggested(ui, "Aplicar").clicked()
                        } else {
                            gtk4::gtk_button_flat(ui, "Aplicar").clicked()
                        };
                        if apply_clicked {
                            apply_eq_path = Some(Some(app.eq_presets_path_input.clone()));
                        }
                        if gtk4::gtk_button_flat(ui, "Escolher...").clicked() {
                            actions.pick_path = Some(PathTarget::EqPresets);
                        }
                        if let Some(ref eff) = effective {
                            if gtk4::gtk_button_flat(ui, "Abrir pasta").clicked() {
                                if let Err(err) = open_folder_in_system(eff) {
                                    gtk4::adw_toast(ctx, &err);
                                }
                            }
                            if gtk4::gtk_button_flat(ui, "Copiar").clicked() {
                                ctx.copy_text(eff.to_string_lossy().into_owned());
                                gtk4::adw_toast(ctx, "Caminho dos presets copiado.");
                            }
                        }
                        if is_custom && gtk4::gtk_button_flat(ui, "↺ Padrão").clicked() {
                            apply_eq_path = Some(None);
                        }
                    });
                });

            draw_pref_divider(ui, divider_color);

            // 3. Lista de sessão (.txt)
            egui::Frame::NONE
                .inner_margin(egui::Margin::symmetric(16, 12))
                .show(ui, |ui| {
                    let default_hint = default_playlist_file_path()
                        .map(|p| format!("Padrão: {}", p.display()))
                        .unwrap_or_else(|| "Padrão do sistema".to_string());
                    let effective = resolve_playlist_path(app.playlist_path.as_deref());
                    let current_saved = app.playlist_path.as_deref().unwrap_or("");
                    let is_dirty = app.playlist_path_input.trim() != current_saved.trim();
                    let is_custom = app.playlist_path.is_some();

                    ui.label(egui::RichText::new("Lista de sessão (.txt)").strong());
                    ui.small(
                        egui::RichText::new("Ficheiro usado para restaurar a fila entre sessões.")
                            .color(muted_color),
                    );
                    ui.add_space(6.0);
                    let mut pressed_enter = false;
                    egui::Frame::NONE
                        .fill(entry_bg)
                        .stroke(egui::Stroke::new(1.0_f32, border_color))
                        .corner_radius(egui::CornerRadius::same(6))
                        .inner_margin(egui::Margin::symmetric(8, 5))
                        .show(ui, |ui| {
                            let w = (ui.available_width() - 4.0).max(160.0);
                            let resp = ui.add_sized(
                                [w, 20.0],
                                egui::TextEdit::singleline(&mut app.playlist_path_input)
                                    .hint_text(default_hint.as_str())
                                    .frame(false),
                            );
                            if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                pressed_enter = true;
                            }
                        });
                    if pressed_enter {
                        apply_playlist_path = Some(Some(app.playlist_path_input.clone()));
                    }
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        let apply_clicked = if is_dirty {
                            gtk4::gtk_button_suggested(ui, "Aplicar").clicked()
                        } else {
                            gtk4::gtk_button_flat(ui, "Aplicar").clicked()
                        };
                        if apply_clicked {
                            apply_playlist_path = Some(Some(app.playlist_path_input.clone()));
                        }
                        if gtk4::gtk_button_flat(ui, "Escolher...").clicked() {
                            actions.pick_path = Some(PathTarget::Playlist);
                        }
                        if let Some(ref eff) = effective {
                            if gtk4::gtk_button_flat(ui, "Abrir pasta").clicked() {
                                if let Err(err) = open_folder_in_system(eff) {
                                    gtk4::adw_toast(ctx, &err);
                                }
                            }
                            if gtk4::gtk_button_flat(ui, "Copiar").clicked() {
                                ctx.copy_text(eff.to_string_lossy().into_owned());
                                gtk4::adw_toast(ctx, "Caminho da lista copiado.");
                            }
                        }
                        if is_custom && gtk4::gtk_button_flat(ui, "↺ Padrão").clicked() {
                            apply_playlist_path = Some(None);
                        }
                    });
                });

            draw_pref_divider(ui, divider_color);

            // 4. Pasta inicial de música
            egui::Frame::NONE
                .inner_margin(egui::Margin::symmetric(16, 12))
                .show(ui, |ui| {
                    let default_hint = default_music_dir_path()
                        .map(|p| format!("Padrão XDG: {}", p.display()))
                        .unwrap_or_else(|| "Padrão: ~/Música".to_string());
                    let effective = resolve_music_dir(app.default_music_dir.as_deref());
                    let current_saved = app.default_music_dir.as_deref().unwrap_or("");
                    let is_dirty = app.music_dir_input.trim() != current_saved.trim();
                    let is_custom = app.default_music_dir.is_some();

                    ui.label(egui::RichText::new("Pasta inicial de música").strong());
                    ui.small(
                        egui::RichText::new(
                            "Pasta sugerida ao abrir ficheiros, pastas ou importar/exportar listas .m3u.",
                        )
                        .color(muted_color),
                    );
                    ui.add_space(6.0);
                    let mut pressed_enter = false;
                    egui::Frame::NONE
                        .fill(entry_bg)
                        .stroke(egui::Stroke::new(1.0_f32, border_color))
                        .corner_radius(egui::CornerRadius::same(6))
                        .inner_margin(egui::Margin::symmetric(8, 5))
                        .show(ui, |ui| {
                            let w = (ui.available_width() - 4.0).max(160.0);
                            let resp = ui.add_sized(
                                [w, 20.0],
                                egui::TextEdit::singleline(&mut app.music_dir_input)
                                    .hint_text(default_hint.as_str())
                                    .frame(false),
                            );
                            if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                pressed_enter = true;
                            }
                        });
                    if pressed_enter {
                        apply_music_dir = Some(Some(app.music_dir_input.clone()));
                    }
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        let apply_clicked = if is_dirty {
                            gtk4::gtk_button_suggested(ui, "Aplicar").clicked()
                        } else {
                            gtk4::gtk_button_flat(ui, "Aplicar").clicked()
                        };
                        if apply_clicked {
                            apply_music_dir = Some(Some(app.music_dir_input.clone()));
                        }
                        if gtk4::gtk_button_flat(ui, "Escolher...").clicked() {
                            actions.pick_path = Some(PathTarget::MusicDir);
                        }
                        if let Some(ref eff) = effective {
                            if gtk4::gtk_button_flat(ui, "Abrir pasta").clicked() {
                                if let Err(err) = open_folder_in_system(eff) {
                                    gtk4::adw_toast(ctx, &err);
                                }
                            }
                            if gtk4::gtk_button_flat(ui, "Copiar").clicked() {
                                ctx.copy_text(eff.to_string_lossy().into_owned());
                                gtk4::adw_toast(ctx, "Caminho da pasta de música copiado.");
                            }
                        }
                        if is_custom && gtk4::gtk_button_flat(ui, "↺ Padrão").clicked() {
                            apply_music_dir = Some(None);
                        }
                    });
                });
        },
    );

    if let Some(val) = apply_config_dir {
        app.apply_config_dir(ctx, val);
    }
    if let Some(val) = apply_eq_path {
        app.apply_eq_presets_path(ctx, val);
    }
    if let Some(val) = apply_playlist_path {
        app.apply_playlist_path(ctx, val);
    }
    if let Some(val) = apply_music_dir {
        app.apply_music_dir(ctx, val);
    }
}

fn render_shortcuts(ui: &mut egui::Ui, muted_color: egui::Color32) {
    gtk4::adw_preferences_group(
        ui,
        Some("Atalhos de Teclado"),
        Some("Ativos quando a barra de pesquisa não está focada"),
        |ui| {
            egui::Frame::NONE
                .inner_margin(egui::Margin::symmetric(16, 12))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 5.0;
                    let shortcuts: &[(&str, &str)] = &[
                        ("Espaço / S / M", "Reproduzir ou Pausa / Parar / Silenciar"),
                        ("Setas Esq. / Dir.", "Recuar ou avançar 5 segundos"),
                        ("Setas Cima / Baixo", "Aumentar ou diminuir volume"),
                        ("P / N", "Faixa anterior / seguinte"),
                        ("Ctrl+L", "Localizar faixa em reprodução na lista"),
                        ("Ctrl+O / Ctrl+Shift+O", "Abrir ficheiros / pasta"),
                        ("Ctrl+, / Esc", "Abrir Preferências / Fechar painel"),
                    ];
                    for (keys, desc) in shortcuts {
                        ui.horizontal(|ui| {
                            ui.allocate_ui_with_layout(
                                egui::vec2(178.0, 18.0),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.small(egui::RichText::new(*keys).strong());
                                },
                            );
                            ui.small(egui::RichText::new(*desc).color(muted_color));
                        });
                    }
                });
        },
    );
}
