use eframe::egui;

use crate::app::VeludoPlayerApp;
use crate::config::{
    default_music_dir_path, expand_tilde, open_folder_in_system, resolve_music_dir,
};
use crate::models::{ConverterPrefsTab, PathTarget, ToolSection};
use crate::tools::{
    BITRATE_OPTIONS, ConvertFormat, ORGANIZE_TEMPLATES, OrganizeMode, QualityWarning,
    QualityWarningKind, evaluate_conversion_quality, format_source_quality_badge,
    suggest_safe_bitrate_kbps,
};
use xfce_ui::gtk4;

use super::UiActions;

fn draw_divider(ui: &mut egui::Ui, divider_color: egui::Color32) {
    let (r, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().line_segment(
        [
            egui::pos2(r.left() + 16.0, r.center().y),
            egui::pos2(r.right() - 16.0, r.center().y),
        ],
        egui::Stroke::new(1.0_f32, divider_color),
    );
}

// ────────────────────────────────────────────────────────────────────────────
// Conversor de Áudio — vista principal estilo SoundConverter (limpa, densa)
// ────────────────────────────────────────────────────────────────────────────

#[allow(clippy::too_many_arguments)]
fn render_converter_main(
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    app: &mut VeludoPlayerApp,
    divider_color: egui::Color32,
    muted_color: egui::Color32,
    entry_bg: egui::Color32,
    border_color: egui::Color32,
    warn_col: egui::Color32,
    actions: &mut UiActions,
) {
    let success_fg = app.gtk_cfg.palette.success_fg;
    let accent_fg = app.gtk_cfg.palette.accent_fg;
    let destructive_fg = app.gtk_cfg.palette.destructive_fg;
    let window_fg = app.gtk_cfg.palette.window_fg;
    let accent_bg = app.gtk_cfg.palette.accent_bg;
    let success_bg = app.gtk_cfg.palette.success_bg;
    let destructive_bg = app.gtk_cfg.palette.destructive_bg;

    // ── Header de progresso global (quando a converter) ─────────────────────
    if app.tool_running && !app.tool_active_is_organizer {
        let frac = if app.tool_total > 0 {
            app.tool_done as f32 / app.tool_total as f32
        } else {
            0.0
        };
        let pct = (frac * 100.0).round() as u32;

        egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(16, 10))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "A converter {}/{} ({pct}%)",
                            app.tool_done, app.tool_total
                        ))
                        .size(14.0)
                        .strong()
                        .color(window_fg),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if gtk4::gtk_button_destructive(ui, "Cancelar").clicked() {
                            actions.cancel_tool = true;
                        }
                    });
                });
                ui.add_space(4.0);
                ui.small(egui::RichText::new(&app.tool_current_label).color(muted_color));
                ui.add_space(6.0);
                gtk4::gtk_progress_bar(ui, frac);
            });
        ui.add_space(4.0);
    } else {
        // Resultado final após conversão.
        if !app.tool_running && app.tool_last_summary.is_some() && !app.tool_active_is_organizer {
            render_conv_done(
                ctx,
                ui,
                app,
                divider_color,
                muted_color,
                warn_col,
                success_fg,
                actions,
            );
            return;
        }
    }

    if !app.tool_running && app.tool_last_summary.is_some() && !app.tool_active_is_organizer {
        render_conv_done(
            ctx,
            ui,
            app,
            divider_color,
            muted_color,
            warn_col,
            success_fg,
            actions,
        );
        return;
    }

    // ── Vista principal: lista de ficheiros ────────────────────────────────
    egui::Frame::NONE
        .inner_margin(egui::Margin::symmetric(16, 8))
        .show(ui, |ui| {
            // Barra de ações no topo
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if gtk4::gtk_button_flat(ui, "Adicionar ficheiros").clicked() {
                    actions.tool_pick_files = Some(false);
                }
                if gtk4::gtk_button_flat(ui, "Adicionar pastas").clicked() {
                    actions.tool_pick_folder = Some(false);
                }
                if gtk4::gtk_button_flat(ui, "Fila atual").clicked() {
                    actions.tool_use_playlist = Some(false);
                }
                if !app.conv_files.is_empty() {
                    ui.add_space(8.0);
                    if gtk4::gtk_button_flat(ui, "Limpar").clicked() {
                        app.conv_files.clear();
                        app.conv_file_info.clear();
                        app.conv_preview.clear();
                        app.conv_detected_cover = None;
                    }
                }
            });

            ui.add_space(8.0);

            // Caixa da lista com altura fixa e scroll interno
            let mut remove_idx: Option<usize> = None;
            let list_id = egui::Id::new("veludo_conv_files_scroll");
            let list_height = 280.0;

            egui::Frame::NONE
                .fill(entry_bg)
                .stroke(egui::Stroke::new(1.0_f32, border_color))
                .corner_radius(egui::CornerRadius::same(8))
                .inner_margin(egui::Margin::same(4))
                .show(ui, |ui| {
                    let (_resp, _rect) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), list_height),
                        egui::Sense::hover(),
                    );

                    if app.conv_files.is_empty() {
                        ui.vertical_centered_justified(|ui| {
                            ui.add_space(list_height / 2.0 - 24.0);
                            ui.label(
                                egui::RichText::new("Largar ficheiros ou pastas aqui")
                                    .size(14.0)
                                    .color(muted_color.gamma_multiply(0.6)),
                            );
                        });
                    } else {
                        let is_converting = app.tool_running && !app.tool_active_is_organizer;
                        let current_idx = if is_converting {
                            Some(app.tool_current_index)
                        } else {
                            None
                        };
                        let done_count = if is_converting { app.tool_done } else { 0 };

                        egui::ScrollArea::vertical()
                            .id_salt(list_id)
                            .max_height(list_height)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 1.0;
                                for (idx, path) in app.conv_files.iter().enumerate() {
                                    let info = app.conv_file_info.get(path);
                                    let row_warn = info.and_then(|inf| {
                                        evaluate_conversion_quality(
                                            path,
                                            inf,
                                            app.conv_format,
                                            app.conv_bitrate_kbps,
                                        )
                                    });

                                    let is_done = idx < done_count;
                                    let is_active = current_idx == Some(idx);
                                    let has_error = is_done
                                        && !app.tool_last_errors.is_empty()
                                        && app.tool_last_errors.iter().any(|e| {
                                            path.file_name()
                                                .and_then(|n| n.to_str())
                                                .map(|n| e.contains(n))
                                                .unwrap_or(false)
                                        });

                                    // Cores usando a paleta xfce-ui
                                    let row_bg = if is_active {
                                        accent_bg.gamma_multiply(0.3)
                                    } else if is_done && !has_error {
                                        success_bg.gamma_multiply(0.15)
                                    } else if has_error {
                                        destructive_bg.gamma_multiply(0.2)
                                    } else {
                                        egui::Color32::TRANSPARENT
                                    };

                                    egui::Frame::NONE
                                        .fill(row_bg)
                                        .inner_margin(egui::Margin::symmetric(8, 2))
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                ui.add_space(4.0);
                                                let name = path
                                                    .file_name()
                                                    .and_then(|n| n.to_str())
                                                    .unwrap_or("ficheiro");

                                                let name_label = if is_active {
                                                    egui::RichText::new(name).strong().size(12.5).color(window_fg)
                                                } else if is_done && !has_error {
                                                    egui::RichText::new(format!("✓ {name}")).size(12.5).color(success_fg)
                                                } else if has_error {
                                                    egui::RichText::new(format!("✗ {name}")).size(12.5).color(destructive_fg)
                                                } else {
                                                    egui::RichText::new(name).size(12.5).color(muted_color)
                                                };
                                                ui.label(name_label)
                                                    .on_hover_text(path.display().to_string());

                                                ui.with_layout(
                                                    egui::Layout::right_to_left(egui::Align::Center),
                                                    |ui| {
                                                        ui.add_space(4.0);

                                                        // Botão remover (apenas se não estiver a converter)
                                                        if !is_converting {
                                                            if ui
                                                                .small_button("×")
                                                                .on_hover_text("Remover da lista")
                                                                .clicked()
                                                            {
                                                                remove_idx = Some(idx);
                                                            }
                                                            ui.add_space(4.0);
                                                        }

                                                        // Estado / progresso
                                                        if is_active {
                                                            let frac = if app.tool_total > 0 {
                                                                app.tool_done as f32 / app.tool_total as f32
                                                            } else {
                                                                0.0
                                                            };
                                                            let pct = (frac * 100.0).round() as u32;
                                                            ui.small(
                                                                egui::RichText::new(format!("{pct}%"))
                                                                    .strong()
                                                                    .color(accent_fg),
                                                            )
                                                            .on_hover_text("A converter...");
                                                            ui.add_space(6.0);
                                                            ui.add_sized(
                                                                [80.0, 7.0],
                                                                egui::ProgressBar::new(frac)
                                                                    .animate(true)
                                                                    .show_percentage(),
                                                            );
                                                        } else if is_done && !has_error {
                                                            ui.small(
                                                                egui::RichText::new("OK")
                                                                    .strong()
                                                                    .color(success_fg),
                                                            )
                                                            .on_hover_text("Convertido com sucesso");
                                                        } else if has_error {
                                                            ui.small(
                                                                egui::RichText::new("Erro")
                                                                    .strong()
                                                                    .color(destructive_fg),
                                                            )
                                                            .on_hover_text("Falhou na conversão");
                                                        } else if is_converting {
                                                            ui.small(
                                                                egui::RichText::new("Aguardando…")
                                                                    .color(muted_color),
                                                            );
                                                        }

                                                        // Badge de qualidade (apenas se não for a faixa ativa)
                                                        if !is_active {
                                                            if let Some(inf) = info {
                                                                let badge = format_source_quality_badge(inf);
                                                                if let Some(ref w) = row_warn {
                                                                    ui.small(
                                                                        egui::RichText::new(format!("[!] {badge}"))
                                                                            .color(warn_col),
                                                                    )
                                                                    .on_hover_text(format!(
                                                                        "Qualidade inferior ao destino ({}).",
                                                                        w.detail
                                                                    ));
                                                                } else {
                                                                    ui.small(
                                                                        egui::RichText::new(badge).color(muted_color),
                                                                    );
                                                                }
                                                            }
                                                        }

                                                        // Auto-scroll para a faixa ativa
                                                        if is_active {
                                                            let rect = ui.min_rect();
                                                            if rect.width() > 0.0 && rect.height() > 0.0 {
                                                                ui.scroll_to_rect(rect, Some(egui::Align::Center));
                                                            }
                                                        }
                                                    },
                                                );
                                            });
                                        });
                                }
                            });
                    }
                });

            if let Some(i) = remove_idx {
                let removed = app.conv_files.remove(i);
                app.conv_file_info.remove(&removed);
                app.conv_preview.clear();
                app.refresh_detected_converter_cover();
            }
        });

    draw_divider(ui, divider_color);

    // ── Preferências da conversão (botões de ação por finalidade) ──────────
    gtk4::adw_preferences_group(ui, Some("Preferências da conversão"), None, |ui| {
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.spacing_mut().button_padding = egui::vec2(12.0, 6.0);

            let tabs = [
                ConverterPrefsTab::Destination,
                ConverterPrefsTab::Format,
                ConverterPrefsTab::Folders,
            ];
            for &tab in &tabs {
                let active = app.conv_prefs_tab == tab;
                let btn = if active {
                    gtk4::gtk_button_pill(ui, tab.label(), false)
                } else {
                    gtk4::gtk_button_flat(ui, tab.label())
                };
                if btn.on_hover_text(tab.tooltip()).clicked() {
                    actions.open_conv_prefs = Some(tab);
                }
            }
        });

        // Resumo ativo numa linha própria
        ui.add_space(8.0);
        let dest = if app.conv_same_folder {
            "mesma pasta do original".to_string()
        } else if !app.conv_output_dir.trim().is_empty() {
            app.conv_output_dir.trim().to_string()
        } else {
            resolve_music_dir(app.default_music_dir.as_deref())
                .or_else(default_music_dir_path)
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "~/Música".to_string())
        };
        let quality = if app.conv_format.is_lossy() {
            format!("{} kbps", app.conv_bitrate_kbps)
        } else if app.conv_format == ConvertFormat::Flac {
            format!("FLAC nível {}", app.conv_flac_level)
        } else {
            "WAV sem compressão".to_string()
        };
        ui.label(
            egui::RichText::new(format!(
                "Destino: {}  •  Formato: {}  •  Qualidade: {}",
                dest,
                app.conv_format.label(),
                quality
            ))
            .size(12.0)
            .color(muted_color),
        );
    });

    draw_divider(ui, divider_color);

    // ── Botão Converter (sempre acessível) ─────────────────────────────────
    egui::Frame::NONE
        .inner_margin(egui::Margin::symmetric(16, 10))
        .show(ui, |ui| {
            let count = app.conv_files.len();
            let can_start = !app.tool_running && count > 0 && app.ffmpeg_version.is_some();
            let btn_label = if count == 1 {
                format!("Converter 1 ficheiro para .{}", app.conv_format.ext())
            } else {
                format!(
                    "Converter {count} ficheiros para .{}",
                    app.conv_format.ext()
                )
            };
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_enabled_ui(can_start, |ui| {
                        if gtk4::gtk_button_suggested(ui, &btn_label).clicked() {
                            actions.start_convert = true;
                        }
                    });
                    if !can_start && count > 0 && app.ffmpeg_version.is_none() {
                        ui.small(
                            egui::RichText::new("Instala o ffmpeg para ativar a conversão.")
                                .color(warn_col),
                        );
                    }
                });
            });
        });
}

// ────────────────────────────────────────────────────────────────────────────
// Sub-janela de preferências do conversor (modal, OK/Cancelar)
// ────────────────────────────────────────────────────────────────────────────

fn render_converter_prefs_window(
    ctx: &egui::Context,
    app: &mut VeludoPlayerApp,
    _divider_color: egui::Color32,
    muted_color: egui::Color32,
    entry_bg: egui::Color32,
    border_color: egui::Color32,
    warn_col: egui::Color32,
    actions: &mut UiActions,
) {
    let tab = app.conv_prefs_tab;
    let title = format!("Preferências — {}", tab.label());

    let mut close = false;
    let mut apply = false;
    let mut cancel = false;

    egui::Window::new(&title)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .default_width(560.0)
        .show(ctx, |ui| {
            ui.add_space(4.0);

            egui::ScrollArea::vertical()
                .id_salt("veludo_conv_prefs_scroll")
                .auto_shrink([false, false])
                .max_height(380.0)
                .show(ui, |ui| match tab {
                    ConverterPrefsTab::Destination => {
                        render_conv_prefs_destination(
                            ui,
                            app,
                            muted_color,
                            entry_bg,
                            border_color,
                            warn_col,
                            actions,
                        );
                    }
                    ConverterPrefsTab::Format => {
                        render_conv_prefs_format(ui, app, warn_col, muted_color);
                    }
                    ConverterPrefsTab::Folders => {
                        render_conv_prefs_folders(
                            ui,
                            app,
                            muted_color,
                            entry_bg,
                            border_color,
                            actions,
                        );
                    }
                });

            ui.add_space(10.0);
            ui.separator();
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if gtk4::gtk_button_suggested(ui, "OK").clicked() {
                        apply = true;
                        close = true;
                    }
                    ui.add_space(8.0);
                    if gtk4::gtk_button_flat(ui, "Cancelar").clicked() {
                        cancel = true;
                        close = true;
                    }
                });
            });

            // Escape fecha apenas esta janela de preferências do conversor
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                cancel = true;
                close = true;
            }
        });

    if close {
        if apply {
            actions.apply_conv_prefs = true;
        } else if cancel {
            actions.cancel_conv_prefs = true;
        }
    }
}

// ────────────────────────────────────────────────────────────────────────────
// Aba: Destino e conflitos
// ────────────────────────────────────────────────────────────────────────────

fn render_conv_prefs_destination(
    ui: &mut egui::Ui,
    app: &mut VeludoPlayerApp,
    _muted_color: egui::Color32,
    _entry_bg: egui::Color32,
    _border_color: egui::Color32,
    _warn_col: egui::Color32,
    actions: &mut UiActions,
) {
    let default_dir =
        resolve_music_dir(app.default_music_dir.as_deref()).or_else(default_music_dir_path);
    let default_hint = default_dir
        .as_ref()
        .map(|p| format!("Padrão: {}", p.display()))
        .unwrap_or_else(|| "Padrão: ~/Música".to_string());

    let prev_same = app.conv_prefs.same_folder;
    gtk4::adw_action_row(ui, "Guardar na mesma pasta do original", None, true, |ui| {
        let resp = gtk4::gtk_switch(ui, &mut app.conv_prefs.same_folder);
        resp.on_hover_text("Quando desligado, usa a pasta de destino definida abaixo.");
    });
    if app.conv_prefs.same_folder != prev_same {
        app.conv_prefs.output_dir.clear();
    }

    if !app.conv_prefs.same_folder {
        ui.add_space(8.0);
        gtk4::adw_entry_row(
            ui,
            "Pasta de destino",
            false,
            &mut app.conv_prefs.output_dir,
            &default_hint,
        )
        .on_hover_text("Deixa vazio para usar a pasta de música predefinida.");

        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if gtk4::gtk_button_flat(ui, "Escolher...").clicked() {
                actions.pick_path = Some(PathTarget::ConverterOutputDir);
            }
            let open_target = if app.conv_prefs.output_dir.trim().is_empty() {
                default_dir
            } else {
                Some(expand_tilde(&app.conv_prefs.output_dir))
            };
            if let Some(target) = open_target {
                if gtk4::gtk_button_flat(ui, "Abrir pasta").clicked() {
                    if let Err(err) = open_folder_in_system(&target) {
                        let _ = err;
                    }
                }
            }
        });
    }

    ui.add_space(10.0);
    gtk4::adw_action_row(ui, "Sobrescrever ficheiros existentes", None, false, |ui| {
        gtk4::gtk_switch(ui, &mut app.conv_prefs.overwrite)
            .on_hover_text("Quando desligado, ficheiros de destino já existentes são ignorados.");
    });
}

// ────────────────────────────────────────────────────────────────────────────
// Aba: Formato e qualidade
// ────────────────────────────────────────────────────────────────────────────

fn render_conv_prefs_format(
    ui: &mut egui::Ui,
    app: &mut VeludoPlayerApp,
    warn_col: egui::Color32,
    muted_color: egui::Color32,
) {
    let current_fmt =
        ConvertFormat::from_label(&app.conv_prefs.format).unwrap_or(ConvertFormat::Opus);

    // ComboBox para formato de saída
    let mut selected = current_fmt;
    egui::ComboBox::from_id_salt("veludo_conv_format_combo")
        .width(320.0)
        .selected_text(current_fmt.label())
        .show_ui(ui, |ui| {
            for &fmt in &ConvertFormat::ALL {
                let resp = ui.selectable_value(&mut selected, fmt, fmt.label());
                let tip = match fmt {
                    ConvertFormat::Opus => {
                        "Compressão eficiente, boa qualidade em bitrates baixos."
                    }
                    ConvertFormat::Flac => "Sem perdas, ficheiros maiores.",
                    ConvertFormat::Mp3 => "Compatibilidade ampla.",
                    ConvertFormat::OggVorbis => "Compressão com perdas, alternativa aberta.",
                    ConvertFormat::Aac => "Compressão com perdas em contentor M4A.",
                    ConvertFormat::Wav => "Sem compressão, sem perdas.",
                };
                resp.on_hover_text(tip);
            }
        });
    if selected != current_fmt {
        app.conv_prefs.format = selected.label().to_string();
        if selected.is_lossy() {
            app.conv_prefs.bitrate_kbps = selected.default_bitrate_kbps();
        }
    }

    ui.add_space(10.0);
    let current_fmt =
        ConvertFormat::from_label(&app.conv_prefs.format).unwrap_or(ConvertFormat::Opus);

    if current_fmt.is_lossy() {
        // Botões de bitrate
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for &br in BITRATE_OPTIONS {
                let label = format!("{br}k");
                let is_sel = app.conv_prefs.bitrate_kbps == br;
                let btn = if is_sel {
                    gtk4::gtk_button_pill(ui, &label, false)
                } else {
                    gtk4::gtk_button_flat(ui, &label)
                };
                if btn.on_hover_text("Taxa de bits alvo").clicked() {
                    app.conv_prefs.bitrate_kbps = br;
                }
            }
        });
    } else if current_fmt == ConvertFormat::Flac {
        ui.horizontal(|ui| {
            ui.label("Compressão FLAC")
                .on_hover_text("0 é mais rápido; 8 produz ficheiros menores.");
            ui.add(
                egui::Slider::new(&mut app.conv_prefs.flac_level, 0..=8)
                    .text("0–8")
                    .show_value(true),
            );
        });
    } else {
        ui.small(egui::RichText::new("WAV: PCM 16-bit, sem compressão.").color(muted_color))
            .on_hover_text("O ficheiro de saída mantém áudio sem perdas e sem compressão.");
    }

    // Aviso de qualidade inferior
    let warnings = collect_quality_warnings_from_prefs(app);
    if !warnings.is_empty() {
        ui.add_space(10.0);
        let has_lossless = warnings
            .iter()
            .any(|w| w.kind == QualityWarningKind::LossyToLossless);
        let explanation = if has_lossless {
            "Passar áudio com perdas para sem perdas aumenta muito o ficheiro sem ganho real."
        } else {
            "Subir o bitrate acima do original apenas inflaciona o ficheiro."
        };
        let p = &app.gtk_cfg.palette;
        egui::Frame::NONE
            .fill(p.destructive_bg.gamma_multiply(0.1))
            .stroke(egui::Stroke::new(
                1.0_f32,
                p.destructive_bg.gamma_multiply(0.3),
            ))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(egui::Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "Aviso: {} ficheiro(s) com qualidade original inferior ao destino",
                        warnings.len()
                    ))
                    .strong()
                    .color(warn_col),
                );
                ui.small(egui::RichText::new(explanation).color(muted_color));
                for w in warnings.iter().take(5) {
                    ui.small(
                        egui::RichText::new(format!("• {} ({})", w.file_name, w.detail))
                            .color(warn_col),
                    );
                }
                if warnings.len() > 5 {
                    ui.small(
                        egui::RichText::new(format!("… e mais {}", warnings.len() - 5))
                            .color(muted_color),
                    );
                }
                if current_fmt.is_lossy() {
                    let min_br = warnings.iter().filter_map(|w| w.source_bitrate_kbps).min();
                    if let Some(min_br) = min_br {
                        let suggested = suggest_safe_bitrate_kbps(min_br);
                        if suggested < app.conv_prefs.bitrate_kbps {
                            ui.add_space(4.0);
                            if gtk4::gtk_button_flat(ui, &format!("Ajustar para {suggested}k"))
                                .clicked()
                            {
                                app.conv_prefs.bitrate_kbps = suggested;
                            }
                        }
                    }
                }
            });
    }
}

// ────────────────────────────────────────────────────────────────────────────
// Aba: Pastas, etiquetas e capa
// ────────────────────────────────────────────────────────────────────────────

fn render_conv_prefs_folders(
    ui: &mut egui::Ui,
    app: &mut VeludoPlayerApp,
    _muted_color: egui::Color32,
    entry_bg: egui::Color32,
    border_color: egui::Color32,
    actions: &mut UiActions,
) {
    gtk4::adw_action_row(ui, "Organizar em pastas por metadados", None, true, |ui| {
        gtk4::gtk_switch(ui, &mut app.conv_prefs.organize)
            .on_hover_text("Cria subpasta com o nome do álbum (ou modelo escolhido) ao converter.");
    });

    if app.conv_prefs.organize {
        ui.add_space(4.0);
        let current_label = ORGANIZE_TEMPLATES
            .iter()
            .find(|(_, tpl)| *tpl == app.conv_prefs.template)
            .map(|(lbl, _)| (*lbl).to_string())
            .unwrap_or_else(|| "Personalizado".to_string());

        egui::ComboBox::from_id_salt("veludo_conv_prefs_tpl")
            .width(320.0)
            .selected_text(&current_label)
            .show_ui(ui, |ui| {
                for &(lbl, tpl) in ORGANIZE_TEMPLATES {
                    if ui
                        .selectable_label(app.conv_prefs.template == tpl, lbl)
                        .clicked()
                    {
                        app.conv_prefs.template = tpl.to_string();
                    }
                }
                if !app.custom_org_templates.is_empty() {
                    ui.separator();
                    for (name, tpl) in &app.custom_org_templates {
                        let label = format!("★ {name}");
                        if ui
                            .selectable_label(app.conv_prefs.template == tpl.trim(), &label)
                            .on_hover_text(tpl)
                            .clicked()
                        {
                            app.conv_prefs.template = tpl.clone();
                        }
                    }
                }
            });
    }

    ui.add_space(4.0);
    gtk4::adw_action_row(ui, "Preservar metadados", None, true, |ui| {
        gtk4::gtk_switch(ui, &mut app.conv_prefs.preserve_metadata)
            .on_hover_text("Copia etiquetas (artista, álbum, título) da faixa original.");
    });
    gtk4::adw_action_row(
        ui,
        "Anexar imagem de capa à música convertida",
        None,
        true,
        |ui| {
            gtk4::gtk_switch(ui, &mut app.conv_prefs.embed_cover)
                .on_hover_text("Embute a capa no ficheiro de saída (Opus, OGG, FLAC, MP3, M4A).");
        },
    );
    gtk4::adw_action_row(
        ui,
        "Copiar imagem de capa para a pasta de destino",
        None,
        false,
        |ui| {
            gtk4::gtk_switch(ui, &mut app.conv_prefs.copy_cover)
                .on_hover_text("Guarda também o ficheiro de imagem junto das faixas convertidas.");
        },
    );

    if app.conv_prefs.embed_cover || app.conv_prefs.copy_cover {
        ui.add_space(4.0);
        let cover_hint = if !app.conv_prefs.cover_path.trim().is_empty() {
            format!("Personalizada: {}", app.conv_prefs.cover_path)
        } else {
            "Padrão: imagem na pasta dos originais (cover/folder/front/...)".to_string()
        };
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(140.0, 26.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.label("Imagem de capa")
                        .on_hover_text("Imagem a embutir/copiar como capa.");
                },
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !app.conv_prefs.cover_path.trim().is_empty()
                    && gtk4::gtk_button_flat(ui, "↺ Original").clicked()
                {
                    app.conv_prefs.cover_path.clear();
                }
                if gtk4::gtk_button_flat(ui, "Escolher imagem").clicked() {
                    actions.pick_path = Some(PathTarget::ConverterCoverImage);
                }
            });
        });
        ui.add_space(2.0);
        egui::Frame::NONE
            .fill(entry_bg)
            .stroke(egui::Stroke::new(1.0_f32, border_color))
            .corner_radius(egui::CornerRadius::same(6))
            .inner_margin(egui::Margin::symmetric(8, 5))
            .show(ui, |ui| {
                let w = (ui.available_width() - 4.0).max(160.0);
                ui.add_sized(
                    [w, 20.0],
                    egui::TextEdit::singleline(&mut app.conv_prefs.cover_path)
                        .hint_text(cover_hint.as_str())
                        .frame(false),
                );
            });
    }
}

// ────────────────────────────────────────────────────────────────────────────
// Aviso de qualidade a partir das prefs temporárias
// ────────────────────────────────────────────────────────────────────────────

fn collect_quality_warnings_from_prefs(app: &VeludoPlayerApp) -> Vec<QualityWarning> {
    let fmt = ConvertFormat::from_label(&app.conv_prefs.format).unwrap_or(ConvertFormat::Opus);
    app.conv_files
        .iter()
        .filter_map(|p| {
            let info = app.conv_file_info.get(p)?;
            evaluate_conversion_quality(p, info, fmt, app.conv_prefs.bitrate_kbps)
        })
        .collect()
}

// ────────────────────────────────────────────────────────────────────────────
// Resultado final da conversão
// ────────────────────────────────────────────────────────────────────────────

fn render_conv_done(
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    app: &mut VeludoPlayerApp,
    divider_color: egui::Color32,
    muted_color: egui::Color32,
    warn_col: egui::Color32,
    ok_col: egui::Color32,
    _actions: &mut UiActions,
) {
    let summary = app
        .tool_last_summary
        .clone()
        .unwrap_or_else(|| "Conversão concluída.".to_string());
    let has_errors = !app.tool_last_errors.is_empty();
    let was_cancelled = summary.contains("cancelada");
    let badge_color = if has_errors || was_cancelled {
        warn_col
    } else {
        ok_col
    };
    let headline = if was_cancelled {
        "Conversão cancelada"
    } else if has_errors {
        "Conversão concluída com avisos/erros"
    } else {
        "Conversão concluída com sucesso"
    };

    egui::Frame::NONE
        .inner_margin(egui::Margin::symmetric(16, 14))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(headline)
                        .size(15.0)
                        .strong()
                        .color(badge_color),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some(ref dir) = app.conv_last_output_dir {
                        if gtk4::gtk_button_suggested(ui, "Abrir pasta").clicked() {
                            if let Err(err) = open_folder_in_system(dir) {
                                gtk4::adw_toast(ctx, &err);
                            }
                        }
                    }
                });
            });
            ui.add_space(6.0);
            ui.label(&summary);

            if has_errors {
                ui.add_space(10.0);
                egui::CollapsingHeader::new(format!("Ver {} erro(s)", app.tool_last_errors.len()))
                    .id_salt("veludo_conv_done_errors")
                    .default_open(app.tool_last_errors.len() <= 5)
                    .show(ui, |ui| {
                        for err in app.tool_last_errors.iter().take(25) {
                            ui.small(egui::RichText::new(err).color(muted_color));
                        }
                    });
            }
        });

    draw_divider(ui, divider_color);

    egui::Frame::NONE
        .inner_margin(egui::Margin::symmetric(16, 8))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if gtk4::gtk_button_flat(ui, "Nova conversão (limpar lista)").clicked() {
                    app.conv_files.clear();
                    app.conv_file_info.clear();
                    app.conv_preview.clear();
                    app.conv_detected_cover = None;
                    app.tool_last_summary = None;
                    app.tool_last_errors.clear();
                }
                if gtk4::gtk_button_flat(ui, "Manter lista e ajustar").clicked() {
                    app.tool_last_summary = None;
                    app.tool_last_errors.clear();
                }
            });
        });
}

// ────────────────────────────────────────────────────────────────────────────
// Dispatch principal da secção Ferramentas
// ────────────────────────────────────────────────────────────────────────────

pub fn render(
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    app: &mut VeludoPlayerApp,
    actions: &mut UiActions,
) {
    let divider_color = app.gtk_cfg.palette.divider_color;
    let muted_color = app.gtk_cfg.palette.muted_fg;
    let entry_bg = app.gtk_cfg.palette.entry_bg;
    let border_color = app.gtk_cfg.palette.border_color;
    let warn_col = app.gtk_cfg.palette.destructive_bg;

    gtk4::adw_clamp(ui, 740.0, |ui| {
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.heading(egui::RichText::new("Ferramentas").size(22.0).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if gtk4::gtk_button_flat(ui, "Voltar")
                    .on_hover_text("Voltar ao leitor (Esc)")
                    .clicked()
                {
                    if app.conv_prefs_open {
                        actions.cancel_conv_prefs = true;
                    }
                    app.show_tools = false;
                }
            });
        });
        ui.add_space(10.0);

        // Sub-janela modal de preferências do conversor
        if app.conv_prefs_open {
            render_converter_prefs_window(
                ctx,
                app,
                divider_color,
                muted_color,
                entry_bg,
                border_color,
                warn_col,
                actions,
            );
        }

        match app.tool_section {
            ToolSection::Converter => {
                render_converter_main(
                    ctx,
                    ui,
                    app,
                    divider_color,
                    muted_color,
                    entry_bg,
                    border_color,
                    warn_col,
                    actions,
                );
            }
            ToolSection::Organizer => {
                render_organizer(
                    ctx,
                    ui,
                    app,
                    divider_color,
                    muted_color,
                    entry_bg,
                    border_color,
                    actions,
                );
                if (app.tool_running && app.tool_active_is_organizer)
                    || (!app.tool_running
                        && app.tool_active_is_organizer
                        && (app.tool_last_summary.is_some() || !app.tool_last_errors.is_empty()))
                {
                    ui.add_space(14.0);
                    render_progress_card(ui, app, muted_color, actions);
                }
            }
        }

        ui.add_space(16.0);
    });
}

// ────────────────────────────────────────────────────────────────────────────
// Organizador de Biblioteca (inalterado, exceto estilo)
// ────────────────────────────────────────────────────────────────────────────

fn render_template_selector(
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    combo_id: &str,
    hint: &str,
    for_organizer: bool,
    app: &mut VeludoPlayerApp,
    muted_color: egui::Color32,
    entry_bg: egui::Color32,
    border_color: egui::Color32,
) {
    let active_tpl = if for_organizer {
        app.org_template.trim().to_string()
    } else {
        app.conv_prefs.template.clone()
    };

    let matched_custom_name = app
        .custom_org_templates
        .iter()
        .find(|(_, tpl)| tpl.trim() == active_tpl)
        .map(|(name, _)| name.clone());

    let current_label: String = ORGANIZE_TEMPLATES
        .iter()
        .find(|(_, tpl)| *tpl == active_tpl)
        .map(|(lbl, _)| (*lbl).to_string())
        .or_else(|| matched_custom_name.clone())
        .unwrap_or_else(|| "Personalizado".to_string());

    let mut chosen_tpl: Option<String> = None;
    let mut delete_name: Option<String> = None;

    ui.horizontal_wrapped(|ui| {
        ui.label(egui::RichText::new("Modelo").strong());
        egui::ComboBox::from_id_salt(combo_id)
            .width(270.0)
            .selected_text(&current_label)
            .show_ui(ui, |ui| {
                for &(lbl, tpl) in ORGANIZE_TEMPLATES {
                    if ui.selectable_label(active_tpl == tpl, lbl).clicked() {
                        chosen_tpl = Some(tpl.to_string());
                    }
                }
                if !app.custom_org_templates.is_empty() {
                    ui.separator();
                    for (name, tpl) in &app.custom_org_templates {
                        let label = format!("★ {name}");
                        if ui
                            .selectable_label(active_tpl == tpl.trim(), &label)
                            .on_hover_text(tpl)
                            .clicked()
                        {
                            chosen_tpl = Some(tpl.clone());
                        }
                    }
                }
            });
        if let Some(ref cname) = matched_custom_name {
            if gtk4::gtk_button_flat(ui, "Apagar")
                .on_hover_text(format!("Remover estilo personalizado '{cname}'"))
                .clicked()
            {
                delete_name = Some(cname.clone());
            }
        }
    });

    if let Some(new_tpl) = chosen_tpl {
        if for_organizer {
            app.org_template = new_tpl;
            app.org_preview.clear();
        } else {
            app.conv_prefs.template = new_tpl;
            app.conv_preview.clear();
        }
        app.config_dirty = true;
    }
    if let Some(name) = delete_name {
        app.delete_custom_org_template(ctx, &name);
    }

    ui.add_space(4.0);
    let mut edited = false;
    egui::Frame::NONE
        .fill(entry_bg)
        .stroke(egui::Stroke::new(1.0_f32, border_color))
        .corner_radius(egui::CornerRadius::same(6))
        .inner_margin(egui::Margin::symmetric(8, 5))
        .show(ui, |ui| {
            let w = (ui.available_width() - 4.0).max(160.0);
            let target = if for_organizer {
                &mut app.org_template
            } else {
                &mut app.conv_prefs.template
            };
            let resp = ui.add_sized(
                [w, 20.0],
                egui::TextEdit::singleline(target)
                    .hint_text(hint)
                    .frame(false),
            );
            if resp.changed() {
                edited = true;
            }
        });
    if edited {
        if for_organizer {
            app.org_preview.clear();
        } else {
            app.conv_preview.clear();
        }
        app.config_dirty = true;
    }

    ui.add_space(6.0);
    let mut trigger_save = false;
    ui.horizontal_wrapped(|ui| {
        egui::Frame::NONE
            .fill(entry_bg)
            .stroke(egui::Stroke::new(1.0_f32, border_color))
            .corner_radius(egui::CornerRadius::same(6))
            .inner_margin(egui::Margin::symmetric(8, 4))
            .show(ui, |ui| {
                let resp = ui.add_sized(
                    [200.0, 19.0],
                    egui::TextEdit::singleline(&mut app.new_template_name)
                        .hint_text("Nome do novo estilo...")
                        .frame(false),
                );
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    trigger_save = true;
                }
            });
        let can_save = !app.new_template_name.trim().is_empty();
        ui.add_enabled_ui(can_save, |ui| {
            if gtk4::gtk_button_flat(ui, "Guardar estilo")
                .on_hover_text("Guarda o modelo atual em config.ini para reutilizar")
                .clicked()
            {
                trigger_save = true;
            }
        });
    });
    if trigger_save {
        let tpl_snapshot = if for_organizer {
            app.org_template.clone()
        } else {
            app.conv_prefs.template.clone()
        };
        app.save_custom_org_template(ctx, &tpl_snapshot);
    }

    ui.add_space(3.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.label(
            egui::RichText::new(
                "Etiquetas: {artist}, {album}, {title}, {track}, {year}, {genre}, {file} (auto)",
            )
            .small()
            .color(muted_color),
        );
    });
}

#[allow(clippy::too_many_arguments)]
fn render_organizer(
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    app: &mut VeludoPlayerApp,
    divider_color: egui::Color32,
    muted_color: egui::Color32,
    entry_bg: egui::Color32,
    border_color: egui::Color32,
    actions: &mut UiActions,
) {
    gtk4::adw_preferences_group(
        ui,
        Some("Organizador de Biblioteca"),
        Some("Copia ou move faixas reorganizando pastas a partir dos metadados (lofty)"),
        |ui| {
            // Ficheiros de origem
            egui::Frame::NONE
                .inner_margin(egui::Margin::symmetric(16, 12))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        ui.label(
                            egui::RichText::new(format!("Ficheiros de origem ({})", app.org_files.len()))
                                .strong(),
                        );
                        if gtk4::gtk_button_flat(ui, "Usar fila atual").clicked() {
                            actions.tool_use_playlist = Some(true);
                        }
                        if gtk4::gtk_button_flat(ui, "Adicionar ficheiros...").clicked() {
                            actions.tool_pick_files = Some(true);
                        }
                        if gtk4::gtk_button_flat(ui, "Adicionar pasta...").clicked() {
                            actions.tool_pick_folder = Some(true);
                        }
                        if !app.org_files.is_empty() && gtk4::gtk_button_flat(ui, "Limpar").clicked() {
                            app.org_files.clear();
                            app.org_preview.clear();
                        }
                    });
                    if app.org_files.is_empty() {
                        ui.add_space(4.0);
                        ui.small(
                            egui::RichText::new(
                                "Nenhum ficheiro selecionado. Usa a fila atual ou escolhe ficheiros/pastas.",
                            )
                            .color(muted_color),
                        );
                    }
                });

            draw_divider(ui, divider_color);

            // Modo + pasta destino + modelo
            egui::Frame::NONE
                .inner_margin(egui::Margin::symmetric(16, 12))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        ui.allocate_ui_with_layout(
                            egui::vec2(128.0, 26.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.label("Operação");
                            },
                        );
                        let copy_btn = if app.org_mode == OrganizeMode::Copy {
                            gtk4::gtk_button_pill(ui, "Copiar (seguro)", false)
                        } else {
                            gtk4::gtk_button_flat(ui, "Copiar (seguro)")
                        };
                        if copy_btn.clicked() {
                            app.org_mode = OrganizeMode::Copy;
                        }
                        let move_btn = if app.org_mode == OrganizeMode::Move {
                            gtk4::gtk_button_pill(ui, "Mover", false)
                        } else {
                            gtk4::gtk_button_flat(ui, "Mover")
                        };
                        if move_btn.clicked() {
                            app.org_mode = OrganizeMode::Move;
                        }
                    });

                    ui.add_space(10.0);

                    let default_dir = resolve_music_dir(app.default_music_dir.as_deref())
                        .or_else(default_music_dir_path);
                    let default_hint = default_dir
                        .as_ref()
                        .map(|p| format!("Padrão: {}", p.display()))
                        .unwrap_or_else(|| "Padrão: ~/Música".to_string());
                    ui.label(egui::RichText::new("Pasta raiz de destino").strong());
                    ui.add_space(4.0);
                    egui::Frame::NONE
                        .fill(entry_bg)
                        .stroke(egui::Stroke::new(1.0_f32, border_color))
                        .corner_radius(egui::CornerRadius::same(6))
                        .inner_margin(egui::Margin::symmetric(8, 5))
                        .show(ui, |ui| {
                            let w = (ui.available_width() - 4.0).max(160.0);
                            ui.add_sized(
                                [w, 20.0],
                                egui::TextEdit::singleline(&mut app.org_output_dir)
                                    .hint_text(default_hint.as_str())
                                    .frame(false),
                            );
                        });
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if gtk4::gtk_button_flat(ui, "Escolher...").clicked() {
                            actions.pick_path = Some(PathTarget::OrganizerOutputDir);
                        }
                        let open_target = if app.org_output_dir.trim().is_empty() {
                            default_dir
                        } else {
                            Some(expand_tilde(&app.org_output_dir))
                        };
                        if let Some(target) = open_target {
                            if gtk4::gtk_button_flat(ui, "Abrir pasta").clicked() {
                                if let Err(err) = open_folder_in_system(&target) {
                                    gtk4::adw_toast(ctx, &err);
                                }
                            }
                        }
                    });

                    ui.add_space(10.0);

                    render_template_selector(
                        ctx,
                        ui,
                        "veludo_org_tpl",
                        "{artist}/{album}/{track} - {title}",
                        true,
                        app,
                        muted_color,
                        entry_bg,
                        border_color,
                    );
                });

            gtk4::adw_action_row(
                ui,
                "Sobrescrever ficheiros já existentes no destino",
                Some("Desligado = ignora ficheiros que já existam"),
                false,
                |ui| {
                    gtk4::gtk_switch(ui, &mut app.org_overwrite);
                },
            );

            draw_divider(ui, divider_color);

            // Pré-visualização e execução
            egui::Frame::NONE
                .inner_margin(egui::Margin::symmetric(16, 12))
                .show(ui, |ui| {
                    let count = app.org_files.len();
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        ui.add_enabled_ui(!app.tool_running && count > 0, |ui| {
                            if gtk4::gtk_button_flat(ui, "Pré-visualizar destinos").clicked() {
                                actions.preview_organize = true;
                            }
                            let verb = match app.org_mode {
                                OrganizeMode::Copy => "Copiar",
                                OrganizeMode::Move => "Mover",
                            };
                            let lbl = if count == 0 {
                                verb.to_string()
                            } else if count == 1 {
                                format!("{verb} 1 ficheiro")
                            } else {
                                format!("{verb} {count} ficheiros")
                            };
                            let clicked = match app.org_mode {
                                OrganizeMode::Copy => {
                                    gtk4::gtk_button_suggested(ui, &lbl).clicked()
                                }
                                OrganizeMode::Move => {
                                    gtk4::gtk_button_destructive(ui, &lbl).clicked()
                                }
                            };
                            if clicked {
                                actions.start_organize = true;
                            }
                        });
                        if app.tool_running
                            && app.tool_active_is_organizer
                            && gtk4::gtk_button_destructive(ui, "Cancelar").clicked()
                        {
                            actions.cancel_tool = true;
                        }
                    });

                    if !app.org_preview.is_empty() {
                        ui.add_space(8.0);
                        ui.small(
                            egui::RichText::new(format!(
                                "Pré-visualização ({} itens):",
                                app.org_preview.len()
                            ))
                            .strong(),
                        );
                        ui.add_space(4.0);
                        egui::Frame::NONE
                            .fill(entry_bg)
                            .stroke(egui::Stroke::new(1.0_f32, border_color))
                            .corner_radius(egui::CornerRadius::same(8))
                            .inner_margin(egui::Margin::same(8))
                            .show(ui, |ui| {
                                egui::ScrollArea::vertical()
                                    .id_salt("veludo_org_preview_scroll")
                                    .max_height(150.0)
                                    .auto_shrink([false, true])
                                    .show(ui, |ui| {
                                        for item in &app.org_preview {
                                            let line = if let Some(ref note) = item.note {
                                                format!(
                                                    "{}  →  {}  [{}]",
                                                    item.src_name, item.dst_rel, note
                                                )
                                            } else {
                                                format!("{}  →  {}", item.src_name, item.dst_rel)
                                            };
                                            ui.small(egui::RichText::new(line).color(muted_color));
                                        }
                                    });
                            });
                    }
                });
        },
    );
}

fn render_progress_card(
    ui: &mut egui::Ui,
    app: &VeludoPlayerApp,
    muted_color: egui::Color32,
    actions: &mut UiActions,
) {
    gtk4::adw_preferences_group(ui, Some("Progresso"), None, |ui| {
        egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(16, 12))
            .show(ui, |ui| {
                if app.tool_running {
                    let frac = if app.tool_total > 0 {
                        app.tool_done as f32 / app.tool_total as f32
                    } else {
                        0.0
                    };
                    ui.horizontal(|ui| {
                        ui.label(format!(
                            "A processar {}/{} — {}",
                            app.tool_done, app.tool_total, app.tool_current_label
                        ));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if gtk4::gtk_button_destructive(ui, "Cancelar").clicked() {
                                actions.cancel_tool = true;
                            }
                        });
                    });
                    ui.add_space(6.0);
                    gtk4::gtk_progress_bar(ui, frac);
                } else if let Some(ref summary) = app.tool_last_summary {
                    ui.label(summary);
                }

                if !app.tool_last_errors.is_empty() {
                    ui.add_space(6.0);
                    egui::CollapsingHeader::new(format!(
                        "Ver {} erro(s)",
                        app.tool_last_errors.len()
                    ))
                    .show(ui, |ui| {
                        for err in app.tool_last_errors.iter().take(25) {
                            ui.small(egui::RichText::new(err).color(muted_color));
                        }
                    });
                }
            });
    });
}
