#!/bin/sh
# Script POSIX sh (Linux / FreeBSD / OpenBSD / NetBSD) para criar uma nova app ou plugin
set -eu

if [ "$#" -ne 2 ]; then
    echo "Uso: sh scripts/new-app.sh <app|plugin> <nome>"
    echo "Exemplo: sh scripts/new-app.sh app editor"
    echo "Exemplo: sh scripts/new-app.sh plugin clipman"
    exit 1
fi

KIND="$1"
NAME="$2"

case "$KIND" in
    app)
        DIR="apps/$NAME"
        ;;
    plugin)
        DIR="plugins/$NAME"
        ;;
    *)
        echo "Erro: tipo inválido '$KIND'. Use 'app' ou 'plugin'."
        exit 1
        ;;
esac

if [ -e "$DIR" ]; then
    echo "Erro: o diretório '$DIR' já existe."
    exit 1
fi

PKG_NAME="xfce-$NAME"
APP_TITLE="$PKG_NAME"

mkdir -p "$DIR/src"

cat > "$DIR/Cargo.toml" <<EOF
[package]
name = "$PKG_NAME"
edition.workspace = true
version.workspace = true
authors.workspace = true
license.workspace = true
repository.workspace = true

[dependencies]
eframe.workspace = true
egui.workspace = true
xfce-ui.workspace = true
EOF

cat > "$DIR/src/main.rs" <<EOF
use std::env;
use eframe::egui;
use xfce_ui::{AdwAccent, Gtk4Config, gtk4};

struct App {
    cfg: Gtk4Config,
    args: Vec<String>,
    toast: Option<String>,
}

impl App {
    fn new(cfg: Gtk4Config, args: Vec<String>) -> Self {
        Self {
            cfg,
            args,
            toast: None,
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        gtk4::adw_application_window(ctx, |ui| {
            gtk4::adw_header_bar(
                ui,
                "$APP_TITLE",
                Some("xfce-tools · Rust 2024"),
                |_start| {},
                |end| {
                    if gtk4::gtk_button_flat(end, "Tema").clicked() {
                        self.cfg.toggle_scheme();
                        self.cfg.apply_to_ctx(ctx);
                        self.toast = Some(format!("Tema ativo: {}", self.cfg.gtk_theme_name));
                    }
                },
            );

            gtk4::adw_clamp(ui, 620.0, |ui| {
                ui.add_space(24.0);
                let subtitle = if self.args.is_empty() {
                    "Pronto para começar o desenvolvimento.".to_string()
                } else {
                    format!("Argumentos recebidos: {}", self.args.join(", "))
                };
                if gtk4::adw_status_page(
                    ui,
                    "[]",
                    "$APP_TITLE",
                    &subtitle,
                    Some("Ação de exemplo"),
                ) {
                    self.toast = Some("Ação executada.".to_string());
                }
            });
        });

        if let Some(msg) = &self.toast {
            gtk4::adw_toast(ctx, msg);
        }
    }
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    let cfg = Gtk4Config::load_unix_xfce()
        .with_accent(AdwAccent::Blue)
        .with_csd(true);

    let options = cfg.native_options("$PKG_NAME", [860.0, 580.0]);
    let app_cfg = cfg.clone();

    eframe::run_native(
        "$APP_TITLE",
        options,
        Box::new(move |cc| {
            cfg.apply(cc);
            Ok(Box::new(App::new(app_cfg, args)))
        }),
    )
}
EOF

echo "Criado: $DIR/ (pacote: $PKG_NAME)"
if [ "$KIND" = "app" ]; then
    echo "Próximo passo: App detetada automaticamente por 'apps/*' em Cargo.toml.."
else
    echo "Plugin detetado automaticamente por 'plugins/*' em Cargo.toml."
fi
echo "Teste com: cargo run -p $PKG_NAME"
