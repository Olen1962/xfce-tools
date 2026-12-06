#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod audio;
mod cli;
mod config;
mod icon;
mod instance;
mod library;
mod libs;
mod models;
mod theme;
mod tools;
mod ui;

use eframe::egui;

use app::VeludoPlayerApp;
use cli::CliAction;
use instance::InstanceStart;

fn main() -> eframe::Result {
    let cli_opts = match cli::parse_args() {
        CliAction::Run(opts) => opts,
        CliAction::ExitOk(msg) => {
            println!("{msg}");
            return Ok(());
        }
        CliAction::ExitErr(err) => {
            eprintln!("Erro: {err}");
            std::process::exit(2);
        }
    };

    let single_instance = match instance::try_acquire_or_forward(&cli_opts) {
        InstanceStart::Forwarded => return Ok(()),
        InstanceStart::Primary(inst) => inst,
    };

    config::set_cli_config_dir(cli_opts.config_dir.clone());
    config::migrate_legacy_amberol_dir_if_needed();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Veludo")
            .with_app_id("veludo")
            .with_icon(icon::build_window_icon())
            .with_decorations(false)
            .with_inner_size([1200.0, 800.0])
            .with_min_inner_size([844.0, 705.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Veludo",
        options,
        Box::new(move |cc| {
            Ok(Box::new(VeludoPlayerApp::new(
                cc,
                cli_opts,
                single_instance,
            )))
        }),
    )
}
