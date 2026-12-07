use eframe::egui;

use crate::app::VeludoPlayerApp;
use crate::config::{
    default_music_dir_path, expand_tilde, open_folder_in_system, resolve_music_dir,
};
use xfce_ui::gtk4;
use crate::models::{ConverterStep, PathTarget, ToolSection};
use crate::tools::{
    evaluate_conversion_quality, format_source_quality_badge, suggest_safe_bitrate_kbps,
    ConvertFormat, OrganizeMode, QualityWarning, QualityWarningKind, BITRATE_OPTIONS,
    ORGANIZE_TEMPLATES,
};

use super::UiActions;

fn draw_divider(ui: &mut egui::Ui, divider_color: egui::Color32) {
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
    actions: &mut UiActions,
) {
    let divider_color = app.gtk_cfg.palette.divider_color;
    let muted_color = app.gtk_cfg.palette.muted_fg;
    let entry_bg = app.gtk_cfg.palette.entry_bg;
    let border_color = app.gtk_cfg.palette.border_color;

    gtk4::adw_clamp(ui, 740.0, |ui| {
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.heading(egui::RichText::new("Ferramentas").size(22.0).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if gtk4::gtk_button_flat(ui, "Voltar")
                    .on_hover_text("Voltar ao leitor (Esc)")
                    .clicked()
                {
                    app.show_tools = false;
                }
            });
        });
        ui.add_space(10.0);

        match app.tool_section {
            ToolSection::Converter => {
                render_converter(
                    ctx,
                    ui,
                    app,
                    divider_color,
                    muted_color,
                    entry_bg,
                    border_color,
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

fn collect_quality_warnings(app: &VeludoPlayerApp) -> Vec<QualityWarning> {
    app.conv_files
        .iter()
        .filter_map(|p| {
            let info = app.conv_file_info.get(p)?;
            evaluate_conversion_quality(p, info, app.conv_format, app.conv_bitrate_kbps)
        })
        .collect()
}

fn render_converter_stepper(
    ui: &mut egui::Ui,
    app: &mut VeludoPlayerApp,
    muted_color: egui::Color32,
    actions: &mut UiActions,
) {
    let active_idx = app.conv_step.index();
    let has_result = !app.tool_running
        && !app.tool_active_is_organizer
        && app.tool_last_summary.is_some();

    ui.horizontal_wrapped(|ui| {
        for (i, &step) in ConverterStep::ALL.iter().enumerate() {
            if i > 0 {
                ui.small(egui::RichText::new("›").color(muted_color));
            }
            let is_active = step == app.conv_step;
            let is_completed = i < active_idx && step != ConverterStep::Done;
            let can_click = if app.tool_running {
                false
            } else {
                match step {
                    ConverterStep::FilesAndDest => true,
                    ConverterStep::FormatAndQuality => !app.conv_files.is_empty(),
                    ConverterStep::OrganizeAndCover => !app.conv_files.is_empty(),
                    ConverterStep::ReviewAndRun => !app.conv_files.is_empty(),
                    ConverterStep::Done => has_result,
                }
            };

            let label = if is_completed {
                format!("✓ {}", step.label())
            } else {
                step.label().to_string()
            };

            ui.add_enabled_ui(can_click || is_active, |ui| {
                let resp = if is_active {
                    gtk4::gtk_button_pill(ui, &label, false)
                } else {
                    gtk4::gtk_button_flat(ui, &label)
                };
                if resp.clicked() && can_click && !is_active {
                    app.conv_step = step;
                    if step == ConverterStep::ReviewAndRun && app.conv_preview.is_empty() {
                        actions.preview_convert = true;
                    }
                }
            });
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn render_converter(
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    app: &mut VeludoPlayerApp,
    divider_color: egui::Color32,
    muted_color: egui::Color32,
    entry_bg: egui::Color32,
    border_color: egui::Color32,
    actions: &mut UiActions,
) {
    let ffmpeg_desc = match &app.ffmpeg_version {
        Some(ver) => format!("Motor detetado: {ver}"),
        None => "ffmpeg não encontrado no PATH — no FreeBSD instala com: pkg install ffmpeg"
            .to_string(),
    };
    let warn_col = if app.is_dark {
        egui::Color32::from_rgb(0xF5, 0xC2, 0x11)
    } else {
        egui::Color32::from_rgb(0x9C, 0x6B, 0x00)
    };
    let warn_bg = if app.is_dark {
        egui::Color32::from_rgba_unmultiplied(0xF5, 0xC2, 0x11, 22)
    } else {
        egui::Color32::from_rgba_unmultiplied(0xE5, 0xA5, 0x0A, 28)
    };
    let warn_border = if app.is_dark {
        egui::Color32::from_rgba_unmultiplied(0xF5, 0xC2, 0x11, 110)
    } else {
        egui::Color32::from_rgba_unmultiplied(0x9C, 0x6B, 0x00, 120)
    };
    let ok_col = if app.is_dark {
        egui::Color32::from_rgb(0x57, 0xE3, 0x89)
    } else {
        egui::Color32::from_rgb(0x1E, 0x7A, 0x43)
    };

    // Garante que durante uma conversão ativa ficamos no passo de progresso.
    if app.tool_running && !app.tool_active_is_organizer {
        app.conv_step = ConverterStep::ReviewAndRun;
    }

    // Barra compacta de etapas no topo
    render_converter_stepper(ui, app, muted_color, actions);
    ui.add_space(10.0);

    let step_title = match app.conv_step {
        ConverterStep::FilesAndDest => "Etapa 1 — Origem e Destino",
        ConverterStep::FormatAndQuality => "Etapa 2 — Formato e Qualidade",
        ConverterStep::OrganizeAndCover => "Etapa 3 — Organização, Metadados e Capa",
        ConverterStep::ReviewAndRun => {
            if app.tool_running && !app.tool_active_is_organizer {
                "Etapa 4 — A converter..."
            } else {
                "Etapa 4 — Rever e Converter"
            }
        }
        ConverterStep::Done => "Etapa 5 — Resultado Final",
    };

    gtk4::adw_preferences_group(ui, Some(step_title), Some(&ffmpeg_desc), |ui| {
        if app.ffmpeg_version.is_none() {
            egui::Frame::NONE
                .inner_margin(egui::Margin::symmetric(16, 10))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new(
                                "Instala o pacote ffmpeg (ou verifica o PATH) para ativar a conversão.",
                            )
                            .color(warn_col),
                        );
                        if gtk4::gtk_button_flat(ui, "↺ Verificar").clicked() {
                            actions.recheck_ffmpeg = true;
                        }
                    });
                });
            draw_divider(ui, divider_color);
        }

        match app.conv_step {
            ConverterStep::FilesAndDest => {
                render_conv_step_files(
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
            ConverterStep::FormatAndQuality => {
                render_conv_step_format(
                    ui,
                    app,
                    divider_color,
                    muted_color,
                    warn_col,
                    warn_bg,
                    warn_border,
                );
            }
            ConverterStep::OrganizeAndCover => {
                render_conv_step_organize_cover(
                    ctx,
                    ui,
                    app,
                    divider_color,
                    muted_color,
                    entry_bg,
                    border_color,
                    actions,
                );
            }
            ConverterStep::ReviewAndRun => {
                render_conv_step_review(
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
            ConverterStep::Done => {
                render_conv_step_done(
                    ctx,
                    ui,
                    app,
                    divider_color,
                    muted_color,
                    ok_col,
                    warn_col,
                );
            }
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn render_conv_step_files(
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
    // Ficheiros / pastas de origem
    egui::Frame::NONE
        .inner_margin(egui::Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new(format!("Ficheiros de origem ({})", app.conv_files.len()))
                        .strong(),
                );
                ui.add_space(14.0);
                ui.spacing_mut().item_spacing.x = 14.0;
                if gtk4::gtk_button_flat(ui, "Usar fila atual").clicked() {
                    actions.tool_use_playlist = Some(false);
                }
                if gtk4::gtk_button_flat(ui, "Adicionar ficheiros...").clicked() {
                    actions.tool_pick_files = Some(false);
                }
                if gtk4::gtk_button_flat(ui, "Adicionar pasta...").clicked() {
                    actions.tool_pick_folder = Some(false);
                }
                if !app.conv_files.is_empty() && gtk4::gtk_button_flat(ui, "Limpar").clicked() {
                    app.conv_files.clear();
                    app.conv_file_info.clear();
                    app.conv_preview.clear();
                    app.conv_detected_cover = None;
                }
            });

            if app.conv_files.is_empty() {
                ui.add_space(6.0);
                ui.small(
                    egui::RichText::new(
                        "Seleciona músicas da fila atual ou adiciona ficheiros/pastas para avançar.",
                    )
                    .color(muted_color),
                );
            } else {
                ui.add_space(8.0);
                let mut remove_idx: Option<usize> = None;
                egui::Frame::NONE
                    .fill(entry_bg)
                    .stroke(egui::Stroke::new(1.0_f32, border_color))
                    .corner_radius(egui::CornerRadius::same(8))
                    .inner_margin(egui::Margin::same(6))
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("veludo_conv_files_scroll")
                            .max_height(180.0)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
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
                                    ui.horizontal(|ui| {
                                        let name = path
                                            .file_name()
                                            .and_then(|n| n.to_str())
                                            .unwrap_or("ficheiro");
                                        ui.small(name)
                                            .on_hover_text(path.display().to_string());
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui
                                                    .small_button("×")
                                                    .on_hover_text("Remover da lista")
                                                    .clicked()
                                                {
                                                    remove_idx = Some(idx);
                                                }
                                                if let Some(inf) = info {
                                                    let badge = format_source_quality_badge(inf);
                                                    if let Some(ref w) = row_warn {
                                                        ui.small(
                                                            egui::RichText::new(format!(
                                                                "[!] {badge}"
                                                            ))
                                                            .color(warn_col),
                                                        )
                                                        .on_hover_text(format!(
                                                            "Qualidade inferior ao destino ({}).",
                                                            w.detail
                                                        ));
                                                    } else {
                                                        ui.small(
                                                            egui::RichText::new(badge)
                                                                .color(muted_color),
                                                        );
                                                    }
                                                }
                                            },
                                        );
                                    });
                                }
                            });
                    });
                if let Some(i) = remove_idx {
                    let removed = app.conv_files.remove(i);
                    app.conv_file_info.remove(&removed);
                    app.conv_preview.clear();
                    app.refresh_detected_converter_cover();
                }
            }
        });

    draw_divider(ui, divider_color);

    // Pasta de destino
    let prev_same = app.conv_same_folder;
    gtk4::adw_switch_row(
        ui,
        "Guardar na mesma pasta do ficheiro original",
        Some("Desligado = guarda na pasta de destino abaixo (padrão: pasta de música)"),
        true,
        &mut app.conv_same_folder,
    );
    if app.conv_same_folder != prev_same {
        app.conv_preview.clear();
    }

    if !app.conv_same_folder {
        egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(16, 10))
            .show(ui, |ui| {
                let default_dir = resolve_music_dir(app.default_music_dir.as_deref())
                    .or_else(default_music_dir_path);
                let hint = default_dir
                    .as_ref()
                    .map(|p| format!("Pasta predefinida: {} (deixe vazio para usar esta)", p.display()))
                    .unwrap_or_else(|| "Pasta predefinida: ~/Música (deixe vazio para usar esta)".to_string());
                ui.label(egui::RichText::new("Pasta de destino").strong());
                ui.add_space(4.0);
                egui::Frame::NONE
                    .fill(entry_bg)
                    .stroke(egui::Stroke::new(1.0_f32, border_color))
                    .corner_radius(egui::CornerRadius::same(6))
                    .inner_margin(egui::Margin::symmetric(8, 5))
                    .show(ui, |ui| {
                        let w = (ui.available_width() - 4.0).max(160.0);
                        let resp = ui.add_sized(
                            [w, 20.0],
                            egui::TextEdit::singleline(&mut app.conv_output_dir)
                                .hint_text(hint.as_str())
                                .frame(false),
                        );
                        if resp.changed() {
                            app.conv_preview.clear();
                        }
                    });
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 14.0;
                    if gtk4::gtk_button_flat(ui, "Escolher...").clicked() {
                        actions.pick_path = Some(PathTarget::ConverterOutputDir);
                    }
                    let open_target = if app.conv_output_dir.trim().is_empty() {
                        default_dir
                    } else {
                        Some(expand_tilde(&app.conv_output_dir))
                    };
                    if let Some(target) = open_target {
                        if gtk4::gtk_button_flat(ui, "Abrir pasta").clicked() {
                            if let Err(err) = open_folder_in_system(&target) {
                                gtk4::adw_toast(ctx, &err);
                            }
                        }
                    }
                });
            });
    }

    draw_divider(ui, divider_color);

    // Rodapé de navegação
    egui::Frame::NONE
        .inner_margin(egui::Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let count = app.conv_files.len();
                let status = if count == 0 {
                    "Adiciona pelo menos 1 ficheiro".to_string()
                } else if count == 1 {
                    "1 ficheiro pronto".to_string()
                } else {
                    format!("{count} ficheiros prontos")
                };
                ui.small(egui::RichText::new(status).color(muted_color));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_enabled_ui(count > 0, |ui| {
                        if gtk4::gtk_button_suggested(ui, "Seguinte: Formato →").clicked() {
                            app.conv_step = ConverterStep::FormatAndQuality;
                        }
                    });
                });
            });
        });
}

#[allow(clippy::too_many_arguments)]
fn render_conv_step_format(
    ui: &mut egui::Ui,
    app: &mut VeludoPlayerApp,
    divider_color: egui::Color32,
    muted_color: egui::Color32,
    warn_col: egui::Color32,
    warn_bg: egui::Color32,
    warn_border: egui::Color32,
) {
    // Formato e qualidade
    egui::Frame::NONE
        .inner_margin(egui::Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(128.0, 26.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.label("Formato de saída");
                    },
                );
                let mut chosen = app.conv_format;
                egui::ComboBox::from_id_salt("veludo_conv_format")
                    .width(240.0)
                    .selected_text(chosen.label())
                    .show_ui(ui, |ui| {
                        for &fmt in &ConvertFormat::ALL {
                            ui.selectable_value(&mut chosen, fmt, fmt.label());
                        }
                    });
                if chosen != app.conv_format {
                    app.conv_format = chosen;
                    app.conv_preview.clear();
                    if chosen.is_lossy() {
                        app.conv_bitrate_kbps = chosen.default_bitrate_kbps();
                    }
                }
            });

            ui.add_space(8.0);

            ui.horizontal_wrapped(|ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(128.0, 26.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.label("Qualidade");
                    },
                );
                if app.conv_format.is_lossy() {
                    for &br in BITRATE_OPTIONS {
                        let label = format!("{br}k");
                        let clicked = if app.conv_bitrate_kbps == br {
                            gtk4::gtk_button_pill(ui, &label, false).clicked()
                        } else {
                            gtk4::gtk_button_flat(ui, &label).clicked()
                        };
                        if clicked {
                            app.conv_bitrate_kbps = br;
                        }
                    }
                } else if app.conv_format == ConvertFormat::Flac {
                    ui.add(
                        egui::Slider::new(&mut app.conv_flac_level, 0..=8)
                            .text("Compressão FLAC (0 rápido — 8 menor)"),
                    );
                } else {
                    ui.small(
                        egui::RichText::new("PCM 16-bit sem compressão (sem perdas)")
                            .color(muted_color),
                    );
                }
            });

            // Aviso de qualidade inferior (inflação fictícia)
            let warnings = collect_quality_warnings(app);
            if !warnings.is_empty() {
                ui.add_space(10.0);
                let has_lossless = warnings
                    .iter()
                    .any(|w| w.kind == QualityWarningKind::LossyToLossless);
                let min_src_br = warnings
                    .iter()
                    .filter(|w| w.kind == QualityWarningKind::BitrateInflation)
                    .filter_map(|w| w.source_bitrate_kbps)
                    .min();

                egui::Frame::NONE
                    .fill(warn_bg)
                    .stroke(egui::Stroke::new(1.0_f32, warn_border))
                    .corner_radius(egui::CornerRadius::same(8))
                    .inner_margin(egui::Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        let title = if warnings.len() == 1 {
                            "Aviso: 1 ficheiro tem qualidade original inferior ao destino"
                                .to_string()
                        } else {
                            format!(
                                "Aviso: {} ficheiros têm qualidade original inferior ao destino",
                                warnings.len()
                            )
                        };
                        ui.label(egui::RichText::new(title).strong().color(warn_col));
                        let explanation = if has_lossless {
                            "Passar áudio com perdas para sem perdas aumenta muito o ficheiro sem ganho real."
                        } else {
                            "Subir o bitrate acima do original apenas inflaciona o ficheiro (qualidade fictícia)."
                        };
                        ui.small(egui::RichText::new(explanation).color(muted_color));

                        if warnings.len() <= 2 {
                            for w in &warnings {
                                ui.small(
                                    egui::RichText::new(format!("• {} ({})", w.file_name, w.detail))
                                        .color(warn_col),
                                );
                            }
                        } else {
                            egui::CollapsingHeader::new(format!(
                                "Ver {} ficheiros afetados",
                                warnings.len()
                            ))
                            .id_salt("veludo_conv_quality_warns")
                            .show(ui, |ui| {
                                for w in warnings.iter().take(25) {
                                    ui.small(
                                        egui::RichText::new(format!(
                                            "• {} ({})",
                                            w.file_name, w.detail
                                        ))
                                        .color(warn_col),
                                    );
                                }
                            });
                        }

                        if app.conv_format.is_lossy() {
                            if let Some(min_br) = min_src_br {
                                let suggested = suggest_safe_bitrate_kbps(min_br);
                                if suggested < app.conv_bitrate_kbps {
                                    ui.add_space(4.0);
                                    if gtk4::gtk_button_flat(
                                        ui,
                                        &format!("Ajustar para {suggested}k"),
                                    )
                                    .clicked()
                                    {
                                        app.conv_bitrate_kbps = suggested;
                                    }
                                }
                            }
                        }
                    });
            }
        });

    draw_divider(ui, divider_color);

    let prev_ow = app.conv_overwrite;
    gtk4::adw_switch_row(
        ui,
        "Sobrescrever ficheiros já existentes",
        Some("Desligado = ignora ficheiros de destino que já existam"),
        false,
        &mut app.conv_overwrite,
    );
    if app.conv_overwrite != prev_ow {
        app.conv_preview.clear();
    }

    draw_divider(ui, divider_color);

    // Rodapé de navegação da Etapa 2
    egui::Frame::NONE
        .inner_margin(egui::Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                if gtk4::gtk_button_flat(ui, "← Anterior").clicked() {
                    app.conv_step = ConverterStep::FilesAndDest;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if gtk4::gtk_button_suggested(ui, "Seguinte: Pastas e Capa →").clicked() {
                        app.conv_step = ConverterStep::OrganizeAndCover;
                    }
                });
            });
        });
}

#[allow(clippy::too_many_arguments)]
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
        app.conv_template.trim().to_string()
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
            app.conv_template = new_tpl;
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
                &mut app.conv_template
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
            app.conv_template.clone()
        };
        app.save_custom_org_template(ctx, &tpl_snapshot);
    }

    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(
                "Etiquetas disponíveis: {artist}, {album}, {title}, {track}, {year}, {genre}, {file} (auto)",
            )
            .small()
            .color(muted_color),
        );
    });
}

#[allow(clippy::too_many_arguments)]
fn render_conv_step_organize_cover(
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    app: &mut VeludoPlayerApp,
    divider_color: egui::Color32,
    muted_color: egui::Color32,
    entry_bg: egui::Color32,
    border_color: egui::Color32,
    actions: &mut UiActions,
) {
    // Organização por metadados
    let prev_org = app.conv_organize;
    gtk4::adw_switch_row(
        ui,
        "Organizar em pastas por metadados",
        Some("Cria subpasta com o nome do álbum (ou modelo escolhido) ao converter"),
        true,
        &mut app.conv_organize,
    );
    if app.conv_organize != prev_org {
        app.conv_preview.clear();
        app.config_dirty = true;
    }

    if app.conv_organize {
        egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(16, 8))
            .show(ui, |ui| {
                render_template_selector(
                    ctx,
                    ui,
                    "veludo_conv_tpl",
                    "{album}/{track} - {title}",
                    false,
                    app,
                    muted_color,
                    entry_bg,
                    border_color,
                );
            });
    }

    draw_divider(ui, divider_color);

    // Metadados e capa
    gtk4::adw_switch_row(
        ui,
        "Preservar metadados",
        Some("Copia etiquetas (artista, álbum, título) da faixa original"),
        true,
        &mut app.conv_preserve_metadata,
    );

    gtk4::adw_switch_row(
        ui,
        "Anexar imagem de capa à música convertida",
        Some("Embute a capa no ficheiro de saída (Opus, OGG, FLAC, MP3 e M4A)"),
        true,
        &mut app.conv_embed_cover,
    );

    gtk4::adw_switch_row(
        ui,
        "Copiar imagem de capa para a pasta de destino",
        Some("Guarda também o ficheiro de imagem junto das faixas convertidas"),
        true,
        &mut app.conv_copy_cover,
    );

    if app.conv_embed_cover || app.conv_copy_cover {
        egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(16, 8))
            .show(ui, |ui| {
                let cover_hint = match &app.conv_detected_cover {
                    Some(name) => format!("Padrão (pasta original): {name}"),
                    None => "Padrão: imagem na pasta dos originais (cover/folder/front/...)"
                        .to_string(),
                };
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Imagem de capa").strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if !app.conv_cover_path.trim().is_empty()
                            && gtk4::gtk_button_flat(ui, "↺ Original").clicked()
                        {
                            app.conv_cover_path.clear();
                        }
                        if gtk4::gtk_button_flat(ui, "Escolher imagem...").clicked() {
                            actions.pick_path = Some(PathTarget::ConverterCoverImage);
                        }
                    });
                });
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
                            egui::TextEdit::singleline(&mut app.conv_cover_path)
                                .hint_text(cover_hint.as_str())
                                .frame(false),
                        );
                    });
            });
    }

    draw_divider(ui, divider_color);

    // Rodapé de navegação da Etapa 3
    egui::Frame::NONE
        .inner_margin(egui::Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                if gtk4::gtk_button_flat(ui, "← Anterior").clicked() {
                    app.conv_step = ConverterStep::FormatAndQuality;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if gtk4::gtk_button_suggested(ui, "Seguinte: Rever e Converter →").clicked() {
                        app.conv_step = ConverterStep::ReviewAndRun;
                        actions.preview_convert = true;
                    }
                });
            });
        });
}

#[allow(clippy::too_many_arguments)]
fn render_conv_step_review(
    ui: &mut egui::Ui,
    app: &mut VeludoPlayerApp,
    divider_color: egui::Color32,
    muted_color: egui::Color32,
    entry_bg: egui::Color32,
    border_color: egui::Color32,
    warn_col: egui::Color32,
    actions: &mut UiActions,
) {
    let is_converting = app.tool_running && !app.tool_active_is_organizer;

    if is_converting {
        // Vista de progresso limpa e focada (avança automaticamente para Etapa 4 ao terminar)
        egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(16, 20))
            .show(ui, |ui| {
                let frac = if app.tool_total > 0 {
                    app.tool_done as f32 / app.tool_total as f32
                } else {
                    0.0
                };
                let pct = (frac * 100.0).round() as u32;
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "A converter {}/{} ({pct}%)",
                            app.tool_done, app.tool_total
                        ))
                        .size(15.0)
                        .strong(),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if gtk4::gtk_button_destructive(ui, "Cancelar").clicked() {
                            actions.cancel_tool = true;
                        }
                    });
                });
                ui.add_space(6.0);
                ui.small(egui::RichText::new(&app.tool_current_label).color(muted_color));
                ui.add_space(10.0);
                gtk4::gtk_progress_bar(ui, frac);
                ui.add_space(8.0);
                ui.small(
                    egui::RichText::new(
                        "Ao terminar, será mostrado automaticamente o resultado final.",
                    )
                    .color(muted_color),
                );
            });
        return;
    }

    // Resumo compacto antes de converter
    let quality_desc = if app.conv_format.is_lossy() {
        format!(
            "{} • {}k",
            app.conv_format.ext().to_ascii_uppercase(),
            app.conv_bitrate_kbps
        )
    } else if app.conv_format == ConvertFormat::Flac {
        format!("FLAC • nível {}", app.conv_flac_level)
    } else {
        "WAV • PCM 16-bit".to_string()
    };
    let dest_desc = if app.conv_same_folder {
        "Mesma pasta dos originais".to_string()
    } else if !app.conv_output_dir.trim().is_empty() {
        app.conv_output_dir.trim().to_string()
    } else {
        resolve_music_dir(app.default_music_dir.as_deref())
            .or_else(default_music_dir_path)
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "~/Música".to_string())
    };
    let org_desc = if app.conv_organize {
        let t = app.conv_template.trim();
        if t.is_empty() {
            "{album}/{track} - {title}".to_string()
        } else {
            t.to_string()
        }
    } else {
        "Sem subpastas (nome original)".to_string()
    };
    let cover_desc = match (app.conv_embed_cover, app.conv_copy_cover) {
        (true, true) => "Anexar + copiar para destino",
        (true, false) => "Apenas anexar à música",
        (false, true) => "Apenas copiar para destino",
        (false, false) => "Desligado",
    };

    egui::Frame::NONE
        .inner_margin(egui::Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.label(egui::RichText::new("Resumo da conversão").strong());
            ui.add_space(6.0);
            egui::Grid::new("veludo_conv_summary_grid")
                .num_columns(2)
                .spacing([14.0, 5.0])
                .show(ui, |ui| {
                    ui.small(egui::RichText::new("Ficheiros:").color(muted_color));
                    ui.small(format!("{}", app.conv_files.len()));
                    ui.end_row();

                    ui.small(egui::RichText::new("Formato:").color(muted_color));
                    ui.small(&quality_desc);
                    ui.end_row();

                    ui.small(egui::RichText::new("Destino:").color(muted_color));
                    ui.small(&dest_desc);
                    ui.end_row();

                    ui.small(egui::RichText::new("Organização:").color(muted_color));
                    ui.small(&org_desc);
                    ui.end_row();

                    ui.small(egui::RichText::new("Metadados:").color(muted_color));
                    ui.small(if app.conv_preserve_metadata {
                        "Preservar etiquetas"
                    } else {
                        "Remover etiquetas"
                    });
                    ui.end_row();

                    ui.small(egui::RichText::new("Capa:").color(muted_color));
                    let cover_src_note = if !app.conv_embed_cover && !app.conv_copy_cover {
                        String::new()
                    } else if !app.conv_cover_path.trim().is_empty() {
                        format!(" ({})", app.conv_cover_path.trim())
                    } else if let Some(ref det) = app.conv_detected_cover {
                        format!(" (auto: {det})")
                    } else {
                        " (pasta original)".to_string()
                    };
                    ui.small(format!("{cover_desc}{cover_src_note}"));
                    ui.end_row();
                });

            let warnings = collect_quality_warnings(app);
            if !warnings.is_empty() {
                ui.add_space(8.0);
                ui.small(
                    egui::RichText::new(format!(
                        "[!] {} ficheiro(s) têm qualidade original inferior a {} (podes ajustar na Etapa 2).",
                        warnings.len(),
                        quality_desc
                    ))
                    .color(warn_col),
                );
            }
        });

    draw_divider(ui, divider_color);

    // Pré-visualização de destinos
    egui::Frame::NONE
        .inner_margin(egui::Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "Destinos previstos ({})",
                        app.conv_preview.len()
                    ))
                    .strong(),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if gtk4::gtk_button_flat(ui, "↺ Atualizar").clicked() {
                        actions.preview_convert = true;
                    }
                });
            });
            ui.add_space(6.0);
            if app.conv_preview.is_empty() {
                ui.small(
                    egui::RichText::new("Clica em '↺ Atualizar' para ver os caminhos de destino.")
                        .color(muted_color),
                );
            } else {
                egui::Frame::NONE
                    .fill(entry_bg)
                    .stroke(egui::Stroke::new(1.0_f32, border_color))
                    .corner_radius(egui::CornerRadius::same(8))
                    .inner_margin(egui::Margin::same(8))
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("veludo_conv_preview_scroll")
                            .max_height(155.0)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                for item in &app.conv_preview {
                                    let line = if let Some(ref note) = item.note {
                                        format!("{}  →  {}  [{}]", item.src_name, item.dst_rel, note)
                                    } else {
                                        format!("{}  →  {}", item.src_name, item.dst_rel)
                                    };
                                    ui.small(egui::RichText::new(line).color(muted_color));
                                }
                            });
                    });
            }
        });

    draw_divider(ui, divider_color);

    // Rodapé de navegação + iniciar conversão
    egui::Frame::NONE
        .inner_margin(egui::Margin::symmetric(16, 12))
        .show(ui, |ui| {
            let count = app.conv_files.len();
            let can_start = !app.tool_running && count > 0 && app.ffmpeg_version.is_some();
            let btn_label = if count == 1 {
                format!("Converter 1 ficheiro para .{}", app.conv_format.ext())
            } else {
                format!("Converter {count} ficheiros para .{}", app.conv_format.ext())
            };
            ui.horizontal(|ui| {
                if gtk4::gtk_button_flat(ui, "← Anterior").clicked() {
                    app.conv_step = ConverterStep::OrganizeAndCover;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_enabled_ui(can_start, |ui| {
                        if gtk4::gtk_button_suggested(ui, &btn_label).clicked() {
                            actions.start_convert = true;
                        }
                    });
                });
            });
        });
}

fn render_conv_step_done(
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    app: &mut VeludoPlayerApp,
    divider_color: egui::Color32,
    muted_color: egui::Color32,
    ok_col: egui::Color32,
    warn_col: egui::Color32,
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
        "✓ Conversão concluída com sucesso"
    };

    egui::Frame::NONE
        .inner_margin(egui::Margin::symmetric(16, 18))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(headline).size(16.0).strong().color(badge_color));
            ui.add_space(6.0);
            ui.label(&summary);

            if let Some(ref dir) = app.conv_last_output_dir {
                ui.add_space(4.0);
                ui.small(
                    egui::RichText::new(format!("Pasta de destino: {}", dir.display()))
                        .color(muted_color),
                );
            }

            if has_errors {
                ui.add_space(10.0);
                egui::CollapsingHeader::new(format!(
                    "Ver {} erro(s)",
                    app.tool_last_errors.len()
                ))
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
        .inner_margin(egui::Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if let Some(ref dir) = app.conv_last_output_dir.clone() {
                    if gtk4::gtk_button_suggested(ui, "Abrir pasta de destino").clicked() {
                        if let Err(err) = open_folder_in_system(dir) {
                            gtk4::adw_toast(ctx, &err);
                        }
                    }
                }
                if gtk4::gtk_button_flat(ui, "Nova conversão (limpar lista)").clicked() {
                    app.conv_files.clear();
                    app.conv_file_info.clear();
                    app.conv_preview.clear();
                    app.conv_detected_cover = None;
                    app.tool_last_summary = None;
                    app.tool_last_errors.clear();
                    app.conv_step = ConverterStep::FilesAndDest;
                }
                if gtk4::gtk_button_flat(ui, "Manter lista e ajustar").clicked() {
                    app.tool_last_summary = None;
                    app.tool_last_errors.clear();
                    app.conv_step = ConverterStep::FormatAndQuality;
                }
            });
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
                        ui.label(
                            egui::RichText::new(format!(
                                "Ficheiros de origem ({})",
                                app.org_files.len()
                            ))
                            .strong(),
                        );
                        ui.add_space(8.0);
                        if gtk4::gtk_button_flat(ui, "Usar fila atual").clicked() {
                            actions.tool_use_playlist = Some(true);
                        }
                        ui.add_space(10.0);
                        if gtk4::gtk_button_flat(ui, "Adicionar ficheiros...").clicked() {
                            actions.tool_pick_files = Some(true);
                        }
                        ui.add_space(10.0);
                        if gtk4::gtk_button_flat(ui, "Adicionar pasta...").clicked() {
                            actions.tool_pick_folder = Some(true);
                        }
                        if !app.org_files.is_empty()
                            && gtk4::gtk_button_flat(ui, "Limpar").clicked()
                        {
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
                        if gtk4::gtk_button_flat(ui, "Escolher...").clicked() {
                            actions.pick_path = Some(PathTarget::OrganizerOutputDir);
                        }
                        ui.add_space(10.0);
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

            gtk4::adw_switch_row(
                ui,
                "Sobrescrever ficheiros já existentes no destino",
                Some("Desligado = ignora ficheiros que já existam"),
                false,
                &mut app.org_overwrite,
            );

            draw_divider(ui, divider_color);

            // Pré-visualização e execução
            egui::Frame::NONE
                .inner_margin(egui::Margin::symmetric(16, 12))
                .show(ui, |ui| {
                    let count = app.org_files.len();
                    ui.horizontal_wrapped(|ui| {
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
                                OrganizeMode::Copy => gtk4::gtk_button_suggested(ui, &lbl).clicked(),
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
