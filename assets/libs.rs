//! # lib.rs — Biblioteca Visual GTK4 / Libadwaita para Rust + egui / eframe
//!
//! Módulo autónomo e reutilizável em múltiplos projetos Rust (`egui` 0.31+ / `eframe` 0.31+)
//! para que qualquer aplicação escrita em `egui`/`eframe` (por exemplo em FreeBSD + XFCE)
//! tenha aparência, tipografia, espaçamentos e widgets idênticos ao **GTK4 / Libadwaita**.
//!
//! ## Como reutilizar em diversos projetos
//! 1. Copie este ficheiro para `src/libs.rs` (ou partilhe-o como crate local via `[lib] path = "libs.rs"`).
//! 2. No `main.rs`:
//! ```rust,ignore
//! mod libs;
//! use libs::{gtk4, AdwAccent, Gtk4Config};
//!
//! fn main() -> eframe::Result<()> {
//!     let cfg = Gtk4Config::adwaita_light()
//!         .with_accent(AdwAccent::Blue)
//!         .with_system_dark_preference() // opcional: deteta apenas claro/escuro e escala
//!         .with_csd(true);
//!
//!     let options = cfg.native_options("Minha App GTK4", [980.0, 660.0]);
//!     eframe::run_native(
//!         "Minha App GTK4",
//!         options,
//!         Box::new(move |cc| {
//!             cfg.apply(cc);
//!             Ok(Box::new(MinhaApp::default()))
//!         }),
//!     )
//! }
//! ```

#![allow(dead_code, unused_imports)]

use std::env;
use std::f32::consts::TAU;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use eframe::egui;
use egui::{
    Align, Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Id,
    Layout, Margin, Pos2, Rect, Response, Sense, Shadow, Stroke, StrokeKind, Style, TextStyle,
    Ui, Vec2, ViewportCommand, Visuals, Widget,
};

// -----------------------------------------------------------------------------
// 1. Paleta Oficial GTK4 / Libadwaita & Cores de Destaque (AdwAccentColor)
// -----------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorScheme {
    Light,
    Dark,
}

/// Cores de destaque oficiais do Libadwaita (`AdwAccentColor` — GNOME 47+)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdwAccent {
    Blue,
    Teal,
    Green,
    Yellow,
    Orange,
    Red,
    Pink,
    Purple,
    Slate,
    Custom(Color32),
}

impl AdwAccent {
    pub fn colors(self, scheme: ColorScheme) -> (Color32, Color32) {
        // Retorna (accent_bg_color, accent_color_text)
        match self {
            AdwAccent::Blue => (
                Color32::from_rgb(0x35, 0x84, 0xE4),
                match scheme {
                    ColorScheme::Light => Color32::from_rgb(0x1C, 0x71, 0xD8),
                    ColorScheme::Dark => Color32::from_rgb(0x78, 0xAE, 0xED),
                },
            ),
            AdwAccent::Teal => (
                Color32::from_rgb(0x21, 0x90, 0xA4),
                match scheme {
                    ColorScheme::Light => Color32::from_rgb(0x19, 0x74, 0x85),
                    ColorScheme::Dark => Color32::from_rgb(0x7D, 0xD3, 0xE0),
                },
            ),
            AdwAccent::Green => (
                Color32::from_rgb(0x3A, 0x94, 0x4A),
                match scheme {
                    ColorScheme::Light => Color32::from_rgb(0x2A, 0x75, 0x38),
                    ColorScheme::Dark => Color32::from_rgb(0x8F, 0xF0, 0xA4),
                },
            ),
            AdwAccent::Yellow => (
                Color32::from_rgb(0xC8, 0x88, 0x00),
                match scheme {
                    ColorScheme::Light => Color32::from_rgb(0x9C, 0x6B, 0x00),
                    ColorScheme::Dark => Color32::from_rgb(0xF8, 0xE4, 0x5C),
                },
            ),
            AdwAccent::Orange => (
                Color32::from_rgb(0xED, 0x5B, 0x00),
                match scheme {
                    ColorScheme::Light => Color32::from_rgb(0xC6, 0x46, 0x00),
                    ColorScheme::Dark => Color32::from_rgb(0xFF, 0xBE, 0x6F),
                },
            ),
            AdwAccent::Red => (
                Color32::from_rgb(0xE6, 0x2D, 0x42),
                match scheme {
                    ColorScheme::Light => Color32::from_rgb(0xC0, 0x1C, 0x28),
                    ColorScheme::Dark => Color32::from_rgb(0xF6, 0x61, 0x51),
                },
            ),
            AdwAccent::Pink => (
                Color32::from_rgb(0xD5, 0x61, 0x99),
                match scheme {
                    ColorScheme::Light => Color32::from_rgb(0xAD, 0x3B, 0x72),
                    ColorScheme::Dark => Color32::from_rgb(0xF9, 0x9F, 0xC9),
                },
            ),
            AdwAccent::Purple => (
                Color32::from_rgb(0x91, 0x41, 0xAC),
                match scheme {
                    ColorScheme::Light => Color32::from_rgb(0x81, 0x3D, 0x9C),
                    ColorScheme::Dark => Color32::from_rgb(0xDC, 0x8A, 0xDD),
                },
            ),
            AdwAccent::Slate => (
                Color32::from_rgb(0x6F, 0x83, 0x96),
                match scheme {
                    ColorScheme::Light => Color32::from_rgb(0x4E, 0x61, 0x73),
                    ColorScheme::Dark => Color32::from_rgb(0xB8, 0xC6, 0xD4),
                },
            ),
            AdwAccent::Custom(c) => (c, c),
        }
    }
}

/// Tokens semânticos exatos do Libadwaita (Adwaita Light / Dark)
#[derive(Debug, Clone, PartialEq)]
pub struct Gtk4Palette {
    pub scheme: ColorScheme,
    pub window_bg: Color32,
    pub window_fg: Color32,
    pub view_bg: Color32,
    pub view_fg: Color32,
    pub headerbar_bg: Color32,
    pub headerbar_fg: Color32,
    pub headerbar_border: Color32,
    pub sidebar_bg: Color32,
    pub sidebar_fg: Color32,
    pub card_bg: Color32,
    pub card_fg: Color32,
    pub popover_bg: Color32,
    pub dialog_bg: Color32,

    pub button_bg: Color32,
    pub button_hover_bg: Color32,
    pub button_active_bg: Color32,
    pub entry_bg: Color32,
    pub border_color: Color32,
    pub divider_color: Color32,
    pub muted_fg: Color32,

    pub accent_bg: Color32,
    pub accent_fg: Color32,
    pub accent_color: Color32,
    pub destructive_bg: Color32,
    pub destructive_fg: Color32,
    pub success_bg: Color32,
    pub success_fg: Color32,
    pub warning_bg: Color32,
    pub warning_fg: Color32,
}

impl Gtk4Palette {
    pub fn adwaita_light(accent: AdwAccent) -> Self {
        let (accent_bg, accent_color) = accent.colors(ColorScheme::Light);
        Self {
            scheme: ColorScheme::Light,
            window_bg: Color32::from_rgb(0xFA, 0xFA, 0xFB),
            window_fg: Color32::from_rgb(0x2E, 0x2E, 0x34),
            view_bg: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            view_fg: Color32::from_rgb(0x2E, 0x2E, 0x34),
            headerbar_bg: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            headerbar_fg: Color32::from_rgb(0x2E, 0x2E, 0x34),
            headerbar_border: Color32::from_rgba_unmultiplied(0x00, 0x00, 0x06, 0x1A),
            sidebar_bg: Color32::from_rgb(0xEB, 0xEB, 0xED),
            sidebar_fg: Color32::from_rgb(0x2E, 0x2E, 0x34),
            card_bg: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            card_fg: Color32::from_rgb(0x2E, 0x2E, 0x34),
            popover_bg: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            dialog_bg: Color32::from_rgb(0xFA, 0xFA, 0xFB),

            button_bg: Color32::from_rgb(0xEB, 0xEB, 0xED),
            button_hover_bg: Color32::from_rgb(0xE1, 0xE1, 0xE5),
            button_active_bg: Color32::from_rgb(0xD5, 0xD5, 0xDC),
            entry_bg: Color32::from_rgb(0xEF, 0xEF, 0xF2),
            border_color: Color32::from_rgba_unmultiplied(0x00, 0x00, 0x06, 0x1E),
            divider_color: Color32::from_rgba_unmultiplied(0x00, 0x00, 0x06, 0x12),
            muted_fg: Color32::from_rgb(0x63, 0x62, 0x6A),

            accent_bg,
            accent_fg: Color32::WHITE,
            accent_color,
            destructive_bg: Color32::from_rgb(0xE0, 0x1B, 0x24),
            destructive_fg: Color32::WHITE,
            success_bg: Color32::from_rgb(0x2E, 0xC2, 0x7E),
            success_fg: Color32::WHITE,
            warning_bg: Color32::from_rgb(0xE5, 0xA5, 0x0A),
            warning_fg: Color32::from_rgb(0x1E, 0x1E, 0x24),
        }
    }

    pub fn adwaita_dark(accent: AdwAccent) -> Self {
        let (accent_bg, accent_color) = accent.colors(ColorScheme::Dark);
        Self {
            scheme: ColorScheme::Dark,
            window_bg: Color32::from_rgb(0x22, 0x22, 0x26),
            window_fg: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            view_bg: Color32::from_rgb(0x1D, 0x1D, 0x20),
            view_fg: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            headerbar_bg: Color32::from_rgb(0x2E, 0x2E, 0x32),
            headerbar_fg: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            headerbar_border: Color32::from_rgba_unmultiplied(0x00, 0x00, 0x00, 0x5A),
            sidebar_bg: Color32::from_rgb(0x2E, 0x2E, 0x32),
            sidebar_fg: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            card_bg: Color32::from_rgb(0x30, 0x30, 0x35),
            card_fg: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            popover_bg: Color32::from_rgb(0x38, 0x38, 0x3D),
            dialog_bg: Color32::from_rgb(0x2C, 0x2C, 0x31),

            button_bg: Color32::from_rgb(0x3A, 0x3A, 0x40),
            button_hover_bg: Color32::from_rgb(0x45, 0x45, 0x4C),
            button_active_bg: Color32::from_rgb(0x52, 0x52, 0x5A),
            entry_bg: Color32::from_rgb(0x33, 0x33, 0x38),
            border_color: Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 0x1E),
            divider_color: Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 0x12),
            muted_fg: Color32::from_rgb(0x9A, 0x99, 0x9E),

            accent_bg,
            accent_fg: Color32::WHITE,
            accent_color,
            destructive_bg: Color32::from_rgb(0xE0, 0x1B, 0x24),
            destructive_fg: Color32::WHITE,
            success_bg: Color32::from_rgb(0x26, 0xA2, 0x69),
            success_fg: Color32::WHITE,
            warning_bg: Color32::from_rgb(0xCD, 0x93, 0x09),
            warning_fg: Color32::BLACK,
        }
    }
}

// -----------------------------------------------------------------------------
// 2. Configuração Global Reutilizável (`Gtk4Config`)
// -----------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowButton {
    Menu,
    Minimize,
    Maximize,
    Close,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecorationLayout {
    pub left: Vec<WindowButton>,
    pub right: Vec<WindowButton>,
}

impl Default for DecorationLayout {
    fn default() -> Self {
        Self {
            left: vec![],
            right: vec![
                WindowButton::Minimize,
                WindowButton::Maximize,
                WindowButton::Close,
            ],
        }
    }
}

impl DecorationLayout {
    pub fn parse(raw: &str) -> Self {
        let mut parts = raw.splitn(2, ':');
        let left_str = parts.next().unwrap_or("");
        let right_str = parts.next().unwrap_or("");
        let parse_side = |s: &str| -> Vec<WindowButton> {
            s.split(',')
                .filter_map(|tok| match tok.trim().to_ascii_lowercase().as_str() {
                    "menu" | "icon" => Some(WindowButton::Menu),
                    "minimize" => Some(WindowButton::Minimize),
                    "maximize" => Some(WindowButton::Maximize),
                    "close" => Some(WindowButton::Close),
                    _ => None,
                })
                .collect()
        };
        let left = parse_side(left_str);
        let right = parse_side(right_str);
        if left.is_empty() && right.is_empty() {
            Self::default()
        } else {
            Self { left, right }
        }
    }
}

/// Configuração completa GTK4/Libadwaita pronta a partilhar entre projetos Rust
#[derive(Debug, Clone)]
pub struct Gtk4Config {
    pub scheme: ColorScheme,
    pub gtk_theme_name: String,
    pub accent: AdwAccent,
    pub use_csd: bool,
    pub flat_headerbar: bool,
    pub decoration_layout: DecorationLayout,
    pub font_family: String,
    pub font_size_pt: f32,
    pub monospace_family: String,
    pub monospace_size_pt: f32,
    pub scale_factor: f32,
    pub window_radius: u8,
    pub widget_radius: u8,
    pub animations: bool,
    pub overlay_scrollbars: bool,
    pub palette: Gtk4Palette,
}

impl Default for Gtk4Config {
    fn default() -> Self {
        Self::adwaita_light()
    }
}

impl Gtk4Config {
    /// Configuração oficial Adwaita Light (GTK4 / Libadwaita)
    pub fn adwaita_light() -> Self {
        Self {
            scheme: ColorScheme::Light,
            gtk_theme_name: "Adwaita".to_string(),
            accent: AdwAccent::Blue,
            use_csd: true,
            flat_headerbar: false,
            decoration_layout: DecorationLayout::default(),
            font_family: "Cantarell".to_string(),
            font_size_pt: 11.0,
            monospace_family: "JetBrains Mono".to_string(),
            monospace_size_pt: 10.0,
            scale_factor: 1.0,
            window_radius: 12,
            widget_radius: 6,
            animations: true,
            overlay_scrollbars: true,
            palette: Gtk4Palette::adwaita_light(AdwAccent::Blue),
        }
    }

    /// Configuração oficial Adwaita Dark (GTK4 / Libadwaita)
    pub fn adwaita_dark() -> Self {
        Self {
            scheme: ColorScheme::Dark,
            gtk_theme_name: "Adwaita-dark".to_string(),
            accent: AdwAccent::Blue,
            use_csd: true,
            flat_headerbar: false,
            decoration_layout: DecorationLayout::default(),
            font_family: "Cantarell".to_string(),
            font_size_pt: 11.0,
            monospace_family: "JetBrains Mono".to_string(),
            monospace_size_pt: 10.0,
            scale_factor: 1.0,
            window_radius: 12,
            widget_radius: 6,
            animations: true,
            overlay_scrollbars: true,
            palette: Gtk4Palette::adwaita_dark(AdwAccent::Blue),
        }
    }

    pub fn with_scheme(mut self, scheme: ColorScheme) -> Self {
        self.scheme = scheme;
        self.rebuild_palette();
        self
    }

    pub fn with_accent(mut self, accent: AdwAccent) -> Self {
        self.accent = accent;
        self.rebuild_palette();
        self
    }

    pub fn with_csd(mut self, use_csd: bool) -> Self {
        self.use_csd = use_csd;
        self
    }

    pub fn with_flat_headerbar(mut self, flat: bool) -> Self {
        self.flat_headerbar = flat;
        self
    }

    pub fn with_scale(mut self, scale: f32) -> Self {
        self.scale_factor = scale.clamp(0.75, 3.0);
        self
    }

    pub fn with_font(mut self, family: impl Into<String>, size_pt: f32) -> Self {
        self.font_family = family.into();
        self.font_size_pt = size_pt.clamp(8.0, 20.0);
        self
    }

    pub fn with_window_radius(mut self, radius: u8) -> Self {
        self.window_radius = radius.clamp(0, 24);
        self
    }

    pub fn with_decoration_layout(mut self, layout: &str) -> Self {
        self.decoration_layout = DecorationLayout::parse(layout);
        self
    }

    /// Opcional: deteta apenas se o ambiente (FreeBSD/XFCE/GTK) está em modo escuro e a escala
    /// de ecrã (`GDK_SCALE`), mantendo 100% a aparência visual Libadwaita/GTK4.
    pub fn with_system_dark_preference(mut self) -> Self {
        let mut dark = false;
        if let Ok(gtk_theme) = env::var("GTK_THEME") {
            let lower = gtk_theme.to_ascii_lowercase();
            if lower.contains("dark") || lower.contains("noir") {
                dark = true;
            }
        }
        if !dark {
            let config_base = env::var("XDG_CONFIG_HOME")
                .ok()
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
                .or_else(|| env::var("HOME").ok().map(|h| PathBuf::from(h).join(".config")));

            if let Some(base) = config_base {
                for rel in ["gtk-4.0/settings.ini", "gtk-3.0/settings.ini"] {
                    if let Ok(txt) = fs::read_to_string(base.join(rel)) {
                        let lower = txt.to_ascii_lowercase();
                        if lower.contains("gtk-application-prefer-dark-theme=1")
                            || lower.contains("gtk-application-prefer-dark-theme=true")
                        {
                            dark = true;
                            break;
                        }
                    }
                }
            }
        }
        if let Ok(scale) = env::var("GDK_SCALE") {
            if let Ok(s) = scale.trim().parse::<f32>() {
                if (0.5..=4.0).contains(&s) {
                    self.scale_factor = s;
                }
            }
        }
        self.scheme = if dark { ColorScheme::Dark } else { ColorScheme::Light };
        self.rebuild_palette();
        self
    }

    pub fn toggle_scheme(&mut self) {
        self.scheme = match self.scheme {
            ColorScheme::Light => ColorScheme::Dark,
            ColorScheme::Dark => ColorScheme::Light,
        };
        self.rebuild_palette();
    }

    fn rebuild_palette(&mut self) {
        self.gtk_theme_name = match self.scheme {
            ColorScheme::Light => "Adwaita".to_string(),
            ColorScheme::Dark => "Adwaita-dark".to_string(),
        };
        self.palette = match self.scheme {
            ColorScheme::Light => Gtk4Palette::adwaita_light(self.accent),
            ColorScheme::Dark => Gtk4Palette::adwaita_dark(self.accent),
        };
    }

    /// Opções prontas para `eframe::run_native` com janela GTK4 CSD (sem barra do XFWM4)
    pub fn native_options(&self, app_id: &str, inner_size: [f32; 2]) -> eframe::NativeOptions {
        let mut viewport = egui::ViewportBuilder::default()
            .with_app_id(app_id)
            .with_inner_size(inner_size)
            .with_min_inner_size([480.0, 360.0])
            .with_decorations(!self.use_csd);

        if self.use_csd {
            viewport = viewport.with_transparent(true);
        }

        eframe::NativeOptions {
            viewport,
            ..Default::default()
        }
    }

    /// Aplica fontes GTK4 e todo o estilo visual Libadwaita no arranque do `eframe`
    pub fn apply(&self, cc: &eframe::CreationContext<'_>) {
        self.install_fonts(&cc.egui_ctx);
        self.apply_to_ctx(&cc.egui_ctx);
    }

    /// Alias cross-platform (Linux, FreeBSD, OpenBSD, NetBSD) para `Gtk4Config::adwaita_light().with_system_dark_preference()`
    pub fn load_unix_xfce() -> Self {
        Self::adwaita_light().with_system_dark_preference()
    }

    /// Alias compatível para `Gtk4Config::adwaita_light().with_system_dark_preference()`
    pub fn load_freebsd_xfce() -> Self {
        Self::load_unix_xfce()
    }

    /// Alias compatível para `apply`
    pub fn setup_eframe(&self, cc: &eframe::CreationContext<'_>) {
        self.apply(cc);
    }

    /// Alias compatível para `apply_to_ctx`
    pub fn apply_to_egui(&self, ctx: &Context) {
        self.apply_to_ctx(ctx);
    }

    /// Reaplica dinamicamente o tema GTK4 ao `egui::Context` (ex: ao alternar Claro/Escuro)
    pub fn apply_to_ctx(&self, ctx: &Context) {
        let mut style = Style::default();
        let p = &self.palette;
        let win_r = CornerRadius::same(self.window_radius);
        let w_r = CornerRadius::same(self.widget_radius);

        let mut visuals = match p.scheme {
            ColorScheme::Light => Visuals::light(),
            ColorScheme::Dark => Visuals::dark(),
        };

        visuals.dark_mode = p.scheme == ColorScheme::Dark;
        visuals.override_text_color = Some(p.window_fg);
        visuals.window_fill = p.window_bg;
        visuals.panel_fill = p.sidebar_bg;
        visuals.faint_bg_color = p.card_bg;
        visuals.extreme_bg_color = p.entry_bg;
        visuals.code_bg_color = match p.scheme {
            ColorScheme::Light => Color32::from_rgb(0xEF, 0xEF, 0xF2),
            ColorScheme::Dark => Color32::from_rgb(0x29, 0x29, 0x2E),
        };

        visuals.window_corner_radius = win_r;
        visuals.menu_corner_radius = CornerRadius::same(12);
        visuals.window_stroke = Stroke::new(1.0_f32, p.border_color);
        visuals.window_shadow = Shadow {
            offset: [0, 8],
            blur: 24,
            spread: 0,
            color: Color32::from_rgba_unmultiplied(0, 0, 0, if visuals.dark_mode { 115 } else { 32 }),
        };
        visuals.popup_shadow = Shadow {
            offset: [0, 4],
            blur: 16,
            spread: 0,
            color: Color32::from_rgba_unmultiplied(0, 0, 0, if visuals.dark_mode { 95 } else { 26 }),
        };

        // Estados de widget estilo Libadwaita (superfícies limpas, sem bordas pesadas)
        visuals.widgets.noninteractive.bg_fill = p.window_bg;
        visuals.widgets.noninteractive.weak_bg_fill = p.card_bg;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.divider_color);
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.window_fg);
        visuals.widgets.noninteractive.corner_radius = w_r;

        visuals.widgets.inactive.bg_fill = p.button_bg;
        visuals.widgets.inactive.weak_bg_fill = p.button_bg;
        visuals.widgets.inactive.bg_stroke = Stroke::NONE;
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.window_fg);
        visuals.widgets.inactive.corner_radius = w_r;

        visuals.widgets.hovered.bg_fill = p.button_hover_bg;
        visuals.widgets.hovered.weak_bg_fill = p.button_hover_bg;
        visuals.widgets.hovered.bg_stroke = Stroke::NONE;
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.2_f32, p.window_fg);
        visuals.widgets.hovered.corner_radius = w_r;
        visuals.widgets.hovered.expansion = 0.0;

        visuals.widgets.active.bg_fill = p.button_active_bg;
        visuals.widgets.active.weak_bg_fill = p.button_active_bg;
        visuals.widgets.active.bg_stroke = Stroke::new(1.5_f32, p.accent_bg);
        visuals.widgets.active.fg_stroke = Stroke::new(1.4_f32, p.window_fg);
        visuals.widgets.active.corner_radius = w_r;

        visuals.widgets.open.bg_fill = p.button_hover_bg;
        visuals.widgets.open.weak_bg_fill = p.button_hover_bg;
        visuals.widgets.open.bg_stroke = Stroke::new(1.5_f32, p.accent_bg);
        visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, p.window_fg);
        visuals.widgets.open.corner_radius = w_r;

        visuals.selection.bg_fill = p.accent_bg;
        visuals.selection.stroke = Stroke::new(1.5_f32, p.accent_fg);
        visuals.hyperlink_color = p.accent_color;
        visuals.warn_fg_color = p.warning_bg;
        visuals.error_fg_color = p.destructive_bg;
        visuals.text_cursor.stroke = Stroke::new(2.0_f32, p.accent_bg);
        visuals.slider_trailing_fill = true;
        visuals.striped = false;

        style.visuals = visuals;

        // Métricas e espaçamento HIG GNOME / Libadwaita
        style.spacing.item_spacing = Vec2::new(8.0, 8.0);
        style.spacing.window_margin = Margin::same(18);
        style.spacing.button_padding = Vec2::new(14.0, 7.0);
        style.spacing.menu_margin = Margin::same(6);
        style.spacing.indent = 18.0;
        style.spacing.interact_size = Vec2::new(36.0, 34.0);
        style.spacing.slider_width = 190.0;
        style.spacing.text_edit_width = 240.0;
        style.spacing.icon_width = 16.0;
        style.spacing.icon_spacing = 8.0;
        style.spacing.scroll.floating = self.overlay_scrollbars;
        style.spacing.scroll.bar_width = if self.overlay_scrollbars { 5.0 } else { 9.0 };
        style.spacing.scroll.bar_inner_margin = 3.0;
        style.spacing.scroll.bar_outer_margin = 3.0;
        style.animation_time = if self.animations { 0.16 } else { 0.0 };

        // Escala tipográfica GTK4 / Libadwaita
        let base = (self.font_size_pt * (96.0 / 72.0)).clamp(12.0, 22.0);
        let mono = (self.monospace_size_pt * (96.0 / 72.0)).clamp(11.0, 20.0);

        style.text_styles = [
            (TextStyle::Small, FontId::new(base * 0.85, FontFamily::Proportional)),
            (TextStyle::Body, FontId::new(base, FontFamily::Proportional)),
            (TextStyle::Button, FontId::new(base, FontFamily::Proportional)),
            (TextStyle::Heading, FontId::new(base * 1.15, FontFamily::Proportional)),
            (TextStyle::Monospace, FontId::new(mono, FontFamily::Monospace)),
            (TextStyle::Name("Title1".into()), FontId::new(base * 1.75, FontFamily::Proportional)),
            (TextStyle::Name("Title2".into()), FontId::new(base * 1.40, FontFamily::Proportional)),
            (TextStyle::Name("Title3".into()), FontId::new(base * 1.20, FontFamily::Proportional)),
            (TextStyle::Name("Title4".into()), FontId::new(base * 1.07, FontFamily::Proportional)),
            (TextStyle::Name("Caption".into()), FontId::new(base * 0.82, FontFamily::Proportional)),
        ]
        .into();

        ctx.data_mut(|d| d.insert_temp(Id::new("gtk4_lib_config"), self.clone()));
        ctx.set_style(style);
        ctx.set_pixels_per_point(self.scale_factor);
    }

    /// Devolve um estilo para aplicar à ScrollArea, colorindo a scrollbar com o destaque actual.
    /// O conteúdo da ScrollArea deve repor o estilo original para não alterar os restantes controlos.
    pub fn scrollbar_style(&self, base: &Style) -> Style {
        let mut style = base.clone();
        style.spacing.scroll.foreground_color = true;
        style.spacing.scroll.bar_width = if self.overlay_scrollbars { 6.0 } else { 9.0 };
        style.visuals.widgets.inactive.fg_stroke.color = self.palette.accent_color;
        style.visuals.widgets.hovered.fg_stroke.color = self.palette.accent_color;
        style.visuals.widgets.active.fg_stroke.color = self.palette.accent_color;
        style
    }

    /// Instala a fonte Cantarell / Adwaita Sans (se disponível no sistema FreeBSD/Linux)
    pub fn install_fonts(&self, ctx: &Context) {
        let mut fonts = FontDefinitions::default();

        if let Some(bytes) = resolve_font_bytes(&self.font_family, false) {
            fonts
                .font_data
                .insert("gtk4_sans".to_string(), Arc::new(FontData::from_owned(bytes)));
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, "gtk4_sans".to_string());
        }

        if let Some(bytes) = resolve_font_bytes(&self.monospace_family, true) {
            fonts
                .font_data
                .insert("gtk4_mono".to_string(), Arc::new(FontData::from_owned(bytes)));
            fonts
                .families
                .entry(FontFamily::Monospace)
                .or_default()
                .insert(0, "gtk4_mono".to_string());
        }

        ctx.set_fonts(fonts);
    }
}

pub fn active_config(ctx: &Context) -> Gtk4Config {
    ctx.data(|d| d.get_temp::<Gtk4Config>(Id::new("gtk4_lib_config")))
        .unwrap_or_default()
}

fn resolve_font_bytes(family: &str, monospace: bool) -> Option<Vec<u8>> {
    if let Ok(out) = Command::new("fc-match")
        .args(["-f", "%{file}", family])
        .output()
    {
        if out.status.success() {
            let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let path = Path::new(&p);
            if path.exists()
                && matches!(
                    path.extension().and_then(|e| e.to_str()).map(|s| s.to_ascii_lowercase()).as_deref(),
                    Some("ttf") | Some("otf")
                )
            {
                if let Ok(bytes) = fs::read(path) {
                    return Some(bytes);
                }
            }
        }
    }

    // 1. Fontes do utilizador ($XDG_DATA_HOME/fonts ou ~/.local/share/fonts)
    let user_fonts_dir = env::var("XDG_DATA_HOME")
        .ok()
        .filter(|v| !v.is_empty())
        .map(|d| PathBuf::from(d).join("fonts"))
        .or_else(|| {
            env::var("HOME")
                .ok()
                .map(|h| PathBuf::from(h).join(".local/share/fonts"))
        });

    if let Some(dir) = user_fonts_dir {
        let user_candidates: &[&str] = if monospace {
            &[
                "JetBrainsMono-Regular.ttf",
                "JetBrainsMono/JetBrainsMono-Regular.ttf",
                "FiraCode-Regular.ttf",
                "DejaVuSansMono.ttf",
            ]
        } else {
            &[
                "AdwaitaSans-Regular.ttf",
                "Cantarell-Regular.otf",
                "NotoSans-Regular.ttf",
                "DejaVuSans.ttf",
            ]
        };
        for rel in user_candidates {
            if let Ok(bytes) = fs::read(dir.join(rel)) {
                return Some(bytes);
            }
        }
    }

    // 2. Caminhos padrão Linux (/usr/share/fonts), FreeBSD/OpenBSD (/usr/local/share/fonts) e NetBSD (/usr/pkg/share/fonts)
    let fallbacks: &[&str] = if monospace {
        &[
            // Linux
            "/usr/share/fonts/TTF/JetBrainsMono-Regular.ttf",
            "/usr/share/fonts/truetype/jetbrains-mono/JetBrainsMono-Regular.ttf",
            "/usr/share/fonts/jetbrains-mono/JetBrainsMono-Regular.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
            "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
            "/usr/share/fonts/dejavu-sans-mono-fonts/DejaVuSansMono.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationMono-Regular.ttf",
            "/usr/share/fonts/liberation-mono/LiberationMono-Regular.ttf",
            // FreeBSD / OpenBSD
            "/usr/local/share/fonts/JetBrainsMono/JetBrainsMono-Regular.ttf",
            "/usr/local/share/fonts/dejavu/DejaVuSansMono.ttf",
            "/usr/local/share/fonts/Liberation/LiberationMono-Regular.ttf",
            "/usr/X11R6/lib/X11/fonts/TTF/DejaVuSansMono.ttf",
            // NetBSD (pkgsrc)
            "/usr/pkg/share/fonts/X11/TTF/DejaVuSansMono.ttf",
        ]
    } else {
        &[
            // Linux
            "/usr/share/fonts/adwaita-sans-fonts/AdwaitaSans-Regular.ttf",
            "/usr/share/fonts/cantarell/Cantarell-Regular.otf",
            "/usr/share/fonts/abattis-cantarell-fonts/Cantarell-Regular.otf",
            "/usr/share/fonts/abattis-cantarell-vf-fonts/Cantarell-VF.otf",
            "/usr/share/fonts/opentype/cantarell/Cantarell-Regular.otf",
            "/usr/share/fonts/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/google-noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
            "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
            // FreeBSD / OpenBSD
            "/usr/local/share/fonts/cantarell/Cantarell-Regular.otf",
            "/usr/local/share/fonts/noto/NotoSans-Regular.ttf",
            "/usr/local/share/fonts/dejavu/DejaVuSans.ttf",
            "/usr/local/share/fonts/Liberation/LiberationSans-Regular.ttf",
            "/usr/X11R6/lib/X11/fonts/TTF/DejaVuSans.ttf",
            // NetBSD (pkgsrc)
            "/usr/pkg/share/fonts/X11/TTF/DejaVuSans.ttf",
        ]
    };

    for candidate in fallbacks {
        if let Ok(bytes) = fs::read(candidate) {
            return Some(bytes);
        }
    }
    None
}

// -----------------------------------------------------------------------------
// 3. Biblioteca de Widgets GTK4 / Libadwaita (`gtk4`)
// -----------------------------------------------------------------------------

pub mod gtk4 {
    use super::*;

    /// Envolve o conteúdo da janela com borda arredondada e fundo `window_bg` para CSD perfeito
    pub fn adw_application_window(
        ctx: &Context,
        add_contents: impl FnOnce(&mut Ui),
    ) {
        let cfg = active_config(ctx);
        let p = &cfg.palette;
        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(p.window_bg)
                    .stroke(Stroke::new(1.0_f32, p.border_color))
                    .corner_radius(if cfg.use_csd {
                        CornerRadius::same(cfg.window_radius)
                    } else {
                        CornerRadius::ZERO
                    }),
            )
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                add_contents(ui);
            });
    }

    /// `AdwHeaderBar` autêntica com `AdwWindowTitle` centrado, arrasto da janela e botões CSD
    pub fn adw_header_bar(
        ui: &mut Ui,
        title: &str,
        subtitle: Option<&str>,
        add_start: impl FnOnce(&mut Ui),
        add_end: impl FnOnce(&mut Ui),
    ) {
        let cfg = active_config(ui.ctx());
        let p = &cfg.palette;
        let height = 47.0;

        let (rect, drag_resp) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), height),
            Sense::click_and_drag(),
        );

        if cfg.use_csd && drag_resp.drag_started() {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }
        if cfg.use_csd && drag_resp.double_clicked() {
            let is_max = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
            ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!is_max));
        }

        let top_radius = if cfg.use_csd {
            CornerRadius {
                nw: cfg.window_radius,
                ne: cfg.window_radius,
                sw: 0,
                se: 0,
            }
        } else {
            CornerRadius::ZERO
        };

        let bg = if cfg.flat_headerbar {
            p.window_bg
        } else {
            p.headerbar_bg
        };

        ui.painter().rect_filled(rect, top_radius, bg);
        if !cfg.flat_headerbar {
            ui.painter().line_segment(
                [
                    Pos2::new(rect.left(), rect.bottom()),
                    Pos2::new(rect.right(), rect.bottom()),
                ],
                Stroke::new(1.0_f32, p.headerbar_border),
            );
        }

        let inner = rect.shrink2(Vec2::new(10.0, 6.0));
        let mut row_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(inner)
                .layout(Layout::left_to_right(Align::Center)),
        );

        if cfg.use_csd {
            for btn in &cfg.decoration_layout.left {
                csd_window_button(&mut row_ui, *btn, p);
            }
        }
        add_start(&mut row_ui);

        row_ui.with_layout(Layout::right_to_left(Align::Center), |rui| {
            if cfg.use_csd {
                for btn in cfg.decoration_layout.right.iter().rev() {
                    csd_window_button(rui, *btn, p);
                }
            }
            add_end(rui);
        });

        // AdwWindowTitle centrado
        let title_galley = ui.painter().layout_no_wrap(
            title.to_string(),
            FontId::new(14.5, FontFamily::Proportional),
            p.headerbar_fg,
        );
        if let Some(sub) = subtitle {
            let sub_galley = ui.painter().layout_no_wrap(
                sub.to_string(),
                FontId::new(11.0, FontFamily::Proportional),
                p.muted_fg,
            );
            let total_h = title_galley.size().y + sub_galley.size().y + 1.0;
            let top_y = rect.center().y - total_h * 0.5;
            ui.painter().galley(
                Pos2::new(rect.center().x - title_galley.size().x * 0.5, top_y),
                title_galley,
                p.headerbar_fg,
            );
            ui.painter().galley(
                Pos2::new(rect.center().x - sub_galley.size().x * 0.5, top_y + 17.0),
                sub_galley,
                p.muted_fg,
            );
        } else {
            ui.painter().galley(
                Pos2::new(
                    rect.center().x - title_galley.size().x * 0.5,
                    rect.center().y - title_galley.size().y * 0.5,
                ),
                title_galley,
                p.headerbar_fg,
            );
        }
    }

    fn csd_window_button(ui: &mut Ui, kind: WindowButton, p: &Gtk4Palette) {
        let (rect, resp) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
        let bg = if resp.is_pointer_button_down_on() {
            p.button_active_bg
        } else if resp.hovered() {
            p.button_hover_bg
        } else {
            p.button_bg
        };

        ui.painter().circle_filled(rect.center(), 11.0, bg);
        let stroke = Stroke::new(1.35_f32, p.headerbar_fg);
        let c = rect.center();

        match kind {
            WindowButton::Close => {
                let d = 3.5;
                ui.painter().line_segment([c + Vec2::new(-d, -d), c + Vec2::new(d, d)], stroke);
                ui.painter().line_segment([c + Vec2::new(d, -d), c + Vec2::new(-d, d)], stroke);
                if resp.clicked() {
                    ui.ctx().send_viewport_cmd(ViewportCommand::Close);
                }
            }
            WindowButton::Maximize => {
                let b = Rect::from_center_size(c, Vec2::splat(7.2));
                ui.painter().rect_stroke(b, CornerRadius::same(1), stroke, StrokeKind::Inside);
                if resp.clicked() {
                    let is_max = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
                    ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!is_max));
                }
            }
            WindowButton::Minimize => {
                ui.painter().line_segment(
                    [c + Vec2::new(-3.8, 3.0), c + Vec2::new(3.8, 3.0)],
                    stroke,
                );
                if resp.clicked() {
                    ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true));
                }
            }
            WindowButton::Menu => {
                for dy in [-3.0, 0.0, 3.0] {
                    ui.painter().line_segment(
                        [c + Vec2::new(-4.0, dy), c + Vec2::new(4.0, dy)],
                        stroke,
                    );
                }
            }
        }
    }

    /// `AdwSplitView` — permite desenhar `sidebar` e `content` sequencialmente sem conflitos de borrow `&mut self`
    pub struct AdwSplitView<'a> {
        parent: &'a mut Ui,
        sidebar_rect: Rect,
        content_rect: Rect,
    }

    impl<'a> AdwSplitView<'a> {
        pub fn begin(ui: &'a mut Ui, sidebar_width: f32) -> Self {
            let cfg = active_config(ui.ctx());
            let p = &cfg.palette;
            let full_rect = ui.available_rect_before_wrap();
            let sw = sidebar_width.min((full_rect.width() * 0.4).max(160.0));

            let sidebar_rect = Rect::from_min_max(
                full_rect.min,
                Pos2::new(full_rect.left() + sw, full_rect.bottom()),
            );
            let content_rect = Rect::from_min_max(
                Pos2::new(full_rect.left() + sw + 1.0, full_rect.top()),
                full_rect.max,
            );

            let sb_radius = if cfg.use_csd {
                CornerRadius {
                    nw: 0,
                    ne: 0,
                    sw: cfg.window_radius,
                    se: 0,
                }
            } else {
                CornerRadius::ZERO
            };

            ui.painter().rect_filled(sidebar_rect, sb_radius, p.sidebar_bg);
            ui.painter().line_segment(
                [
                    Pos2::new(sidebar_rect.right(), sidebar_rect.top()),
                    Pos2::new(sidebar_rect.right(), sidebar_rect.bottom()),
                ],
                Stroke::new(1.0_f32, p.divider_color),
            );

            ui.allocate_rect(full_rect, Sense::hover());

            Self {
                parent: ui,
                sidebar_rect,
                content_rect,
            }
        }

        pub fn sidebar(&mut self, add_sidebar: impl FnOnce(&mut Ui)) {
            let mut sb_ui = self.parent.new_child(
                egui::UiBuilder::new()
                    .max_rect(self.sidebar_rect.shrink(10.0))
                    .layout(Layout::top_down(Align::LEFT)),
            );
            sb_ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
            add_sidebar(&mut sb_ui);
        }

        pub fn content(&mut self, add_content: impl FnOnce(&mut Ui)) {
            let mut ct_ui = self.parent.new_child(
                egui::UiBuilder::new()
                    .max_rect(self.content_rect)
                    .layout(Layout::top_down(Align::LEFT)),
            );
            ct_ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
            egui::ScrollArea::vertical()
                .id_salt("adw_split_content_scroll")
                .auto_shrink([false, false])
                .show(&mut ct_ui, |ui| {
                    add_content(ui);
                });
        }
    }

    /// `AdwNavigationSplitView` — barra lateral `#EBEBED` / `#2E2E32` à esquerda + conteúdo principal à direita
    pub fn adw_navigation_split_view(
        ui: &mut Ui,
        sidebar_width: f32,
        add_sidebar: impl FnOnce(&mut Ui),
        add_content: impl FnOnce(&mut Ui),
    ) {
        let mut split = AdwSplitView::begin(ui, sidebar_width);
        split.sidebar(add_sidebar);
        split.content(add_content);
    }

    /// `AdwClamp` — limita a largura máxima e centra o conteúdo (padrão 620px)
    pub fn adw_clamp(ui: &mut Ui, max_width: f32, add_contents: impl FnOnce(&mut Ui)) {
        let avail = ui.available_width();
        let target = avail.min(max_width);
        let side_pad = ((avail - target) * 0.5).max(0.0);

        ui.horizontal(|ui| {
            ui.add_space(side_pad);
            ui.vertical(|ui| {
                ui.set_width(target);
                add_contents(ui);
            });
        });
    }

    /// `AdwPreferencesGroup` — cartão branco/escuro com cantos `12px` e classe `.boxed-list`
    pub fn adw_preferences_group(
        ui: &mut Ui,
        title: Option<&str>,
        description: Option<&str>,
        add_rows: impl FnOnce(&mut Ui),
    ) {
        let cfg = active_config(ui.ctx());
        let p = &cfg.palette;

        ui.vertical(|ui| {
            if let Some(t) = title {
                ui.label(egui::RichText::new(t).strong().size(15.0).color(p.window_fg));
            }
            if let Some(d) = description {
                ui.label(egui::RichText::new(d).size(12.5).color(p.muted_fg));
            }
            if title.is_some() || description.is_some() {
                ui.add_space(8.0);
            }

            egui::Frame::NONE
                .fill(p.card_bg)
                .stroke(Stroke::new(1.0_f32, p.border_color))
                .corner_radius(CornerRadius::same(cfg.window_radius))
                .inner_margin(Margin::symmetric(0, 2))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 0.0;
                    add_rows(ui);
                });
        });
    }

    /// `AdwActionRow` com suporte a separador inferior opcional (`is_last`)
    pub fn adw_action_row(
        ui: &mut Ui,
        title: &str,
        subtitle: Option<&str>,
        is_last: bool,
        add_suffix: impl FnOnce(&mut Ui),
    ) {
        let cfg = active_config(ui.ctx());
        let p = &cfg.palette;

        egui::Frame::NONE
            .inner_margin(Margin::symmetric(16, 12))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new(title).size(14.0).color(p.card_fg));
                        if let Some(sub) = subtitle {
                            ui.label(egui::RichText::new(sub).size(12.0).color(p.muted_fg));
                        }
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        add_suffix(ui);
                    });
                });
            });

        if !is_last {
            draw_row_divider(ui, p.divider_color);
        }
    }

    /// `AdwSwitchRow`
    pub fn adw_switch_row(
        ui: &mut Ui,
        title: &str,
        subtitle: Option<&str>,
        is_last: bool,
        value: &mut bool,
    ) -> bool {
        let mut changed = false;
        adw_action_row(ui, title, subtitle, is_last, |ui| {
            if gtk_switch(ui, value).changed() {
                changed = true;
            }
        });
        changed
    }

    /// `AdwComboRow`
    pub fn adw_combo_row(
        ui: &mut Ui,
        id_salt: &str,
        title: &str,
        subtitle: Option<&str>,
        is_last: bool,
        selected: &mut usize,
        options: &[&str],
    ) -> bool {
        let mut changed = false;
        let label = options.get(*selected).copied().unwrap_or("-");
        adw_action_row(ui, title, subtitle, is_last, |ui| {
            egui::ComboBox::from_id_salt(id_salt)
                .selected_text(label)
                .show_ui(ui, |ui| {
                    for (idx, opt) in options.iter().enumerate() {
                        if ui.selectable_value(selected, idx, *opt).changed() {
                            changed = true;
                        }
                    }
                });
        });
        changed
    }

    /// `AdwSpinRow` (incremento/decremento numérico estilo GTK4)
    pub fn adw_spin_row(
        ui: &mut Ui,
        title: &str,
        subtitle: Option<&str>,
        is_last: bool,
        value: &mut i32,
        min: i32,
        max: i32,
    ) -> bool {
        let mut changed = false;
        adw_action_row(ui, title, subtitle, is_last, |ui| {
            ui.horizontal(|ui| {
                if gtk_button_flat(ui, "−").clicked() && *value > min {
                    *value -= 1;
                    changed = true;
                }
                ui.label(egui::RichText::new(value.to_string()).monospace().size(13.5));
                if gtk_button_flat(ui, "+").clicked() && *value < max {
                    *value += 1;
                    changed = true;
                }
            });
        });
        changed
    }

    /// `AdwEntryRow`
    pub fn adw_entry_row(
        ui: &mut Ui,
        title: &str,
        is_last: bool,
        text: &mut String,
        hint: &str,
    ) -> Response {
        let cfg = active_config(ui.ctx());
        let p = &cfg.palette;
        let mut resp_opt = None;

        egui::Frame::NONE
            .inner_margin(Margin::symmetric(16, 10))
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new(title).size(11.5).color(p.muted_fg));
                    ui.add_space(2.0);
                    let resp = ui.add_sized(
                        [ui.available_width(), 24.0],
                        egui::TextEdit::singleline(text)
                            .hint_text(hint)
                            .margin(Margin::ZERO)
                            .frame(false),
                    );
                    resp_opt = Some(resp);
                });
            });

        if !is_last {
            draw_row_divider(ui, p.divider_color);
        }

        resp_opt.expect("AdwEntryRow TextEdit")
    }

    /// `AdwExpanderRow` (linha expansível estilo Libadwaita)
    pub fn adw_expander_row(
        ui: &mut Ui,
        id_salt: &str,
        title: &str,
        subtitle: Option<&str>,
        is_last: bool,
        add_nested: impl FnOnce(&mut Ui),
    ) {
        let cfg = active_config(ui.ctx());
        let p = &cfg.palette;
        let state_id = ui.make_persistent_id(id_salt);
        let mut open = ui.ctx().data(|d| d.get_temp::<bool>(state_id)).unwrap_or(false);

        egui::Frame::NONE
            .inner_margin(Margin::symmetric(16, 12))
            .show(ui, |ui| {
                let resp = ui
                    .horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new(title).size(14.0).color(p.card_fg));
                            if let Some(sub) = subtitle {
                                ui.label(egui::RichText::new(sub).size(12.0).color(p.muted_fg));
                            }
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let chevron = if open { "▾" } else { "▸" };
                            if gtk_button_flat(ui, chevron).clicked() {
                                open = !open;
                            }
                        });
                    })
                    .response;

                if resp.interact(Sense::click()).clicked() {
                    open = !open;
                }
            });

        ui.ctx().data_mut(|d| d.insert_temp(state_id, open));

        if open {
            draw_row_divider(ui, p.divider_color);
            egui::Frame::NONE
                .fill(p.window_bg.linear_multiply(0.97))
                .inner_margin(Margin::symmetric(24, 10))
                .show(ui, |ui| {
                    add_nested(ui);
                });
        }

        if !is_last {
            draw_row_divider(ui, p.divider_color);
        }
    }

    fn draw_row_divider(ui: &mut Ui, color: Color32) {
        let (sep_rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
        ui.painter().line_segment(
            [sep_rect.left_center(), sep_rect.right_center()],
            Stroke::new(1.0_f32, color),
        );
    }

    /// `GtkSwitch` em cápsula com animação elástica idêntica ao GTK4
    pub fn gtk_switch(ui: &mut Ui, on: &mut bool) -> Response {
        let cfg = active_config(ui.ctx());
        let p = &cfg.palette;

        let (rect, mut response) = ui.allocate_exact_size(Vec2::new(46.0, 26.0), Sense::click());
        if response.clicked() {
            *on = !*on;
            response.mark_changed();
        }

        let t = ui.ctx().animate_bool_responsive(response.id, *on);
        let track = if *on { p.accent_bg } else { p.button_active_bg };

        ui.painter().rect_filled(rect, CornerRadius::same(13), track);

        let knob_r = 10.0;
        let x = egui::lerp((rect.left() + 13.0)..=(rect.right() - 13.0), t);
        let center = Pos2::new(x, rect.center().y);

        ui.painter().circle_filled(
            center + Vec2::new(0.0, 1.0),
            knob_r,
            Color32::from_rgba_unmultiplied(0, 0, 0, 38),
        );
        ui.painter().circle_filled(center, knob_r, Color32::WHITE);

        response
    }

    /// `GtkButton` padrão
    pub fn gtk_button(ui: &mut Ui, label: &str) -> Response {
        let cfg = active_config(ui.ctx());
        let p = &cfg.palette;
        egui::Button::new(egui::RichText::new(label).color(p.window_fg))
            .fill(p.button_bg)
            .corner_radius(CornerRadius::same(cfg.widget_radius))
            .min_size(Vec2::new(82.0, 34.0))
            .ui(ui)
    }

    /// `GtkButton.suggested-action`
    pub fn gtk_button_suggested(ui: &mut Ui, label: &str) -> Response {
        let cfg = active_config(ui.ctx());
        let p = &cfg.palette;
        egui::Button::new(egui::RichText::new(label).color(p.accent_fg).strong())
            .fill(p.accent_bg)
            .corner_radius(CornerRadius::same(cfg.widget_radius))
            .min_size(Vec2::new(88.0, 34.0))
            .ui(ui)
    }

    /// `GtkButton.destructive-action`
    pub fn gtk_button_destructive(ui: &mut Ui, label: &str) -> Response {
        let cfg = active_config(ui.ctx());
        let p = &cfg.palette;
        egui::Button::new(egui::RichText::new(label).color(p.destructive_fg).strong())
            .fill(p.destructive_bg)
            .corner_radius(CornerRadius::same(cfg.widget_radius))
            .min_size(Vec2::new(88.0, 34.0))
            .ui(ui)
    }

    /// `GtkButton.pill`
    pub fn gtk_button_pill(ui: &mut Ui, label: &str, suggested: bool) -> Response {
        let cfg = active_config(ui.ctx());
        let p = &cfg.palette;
        let (fill, fg) = if suggested {
            (p.accent_bg, p.accent_fg)
        } else {
            (p.button_bg, p.window_fg)
        };
        egui::Button::new(egui::RichText::new(label).color(fg).strong())
            .fill(fill)
            .corner_radius(CornerRadius::same(18))
            .min_size(Vec2::new(116.0, 36.0))
            .ui(ui)
    }

    /// `GtkButton.flat`
    pub fn gtk_button_flat(ui: &mut Ui, label: &str) -> Response {
        let cfg = active_config(ui.ctx());
        let p = &cfg.palette;
        egui::Button::new(egui::RichText::new(label).color(p.window_fg))
            .frame(false)
            .corner_radius(CornerRadius::same(cfg.widget_radius))
            .min_size(Vec2::new(32.0, 32.0))
            .ui(ui)
    }

    /// Grupo de botões unidos `.linked` (ex: alternadores de vista na HeaderBar)
    pub fn gtk_linked_tabs(ui: &mut Ui, selected: &mut usize, labels: &[&str]) -> bool {
        let cfg = active_config(ui.ctx());
        let p = &cfg.palette;
        let mut changed = false;

        egui::Frame::NONE
            .fill(p.button_bg)
            .corner_radius(CornerRadius::same(cfg.widget_radius + 2))
            .inner_margin(Margin::same(2))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for (idx, lbl) in labels.iter().enumerate() {
                        let active = *selected == idx;
                        let fill = if active { p.card_bg } else { Color32::TRANSPARENT };
                        let txt = if active { p.window_fg } else { p.muted_fg };
                        let btn = egui::Button::new(egui::RichText::new(*lbl).color(txt).size(13.0))
                            .fill(fill)
                            .stroke(Stroke::NONE)
                            .corner_radius(CornerRadius::same(cfg.widget_radius))
                            .min_size(Vec2::new(68.0, 28.0))
                            .ui(ui);
                        if btn.clicked() && !active {
                            *selected = idx;
                            changed = true;
                        }
                    }
                });
            });

        changed
    }

    /// Item da barra lateral `.navigation-sidebar`
    pub fn gtk_sidebar_item(ui: &mut Ui, label: &str, selected: bool) -> Response {
        let cfg = active_config(ui.ctx());
        let p = &cfg.palette;
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 36.0), Sense::click());

        let bg = if selected {
            p.button_active_bg
        } else if resp.hovered() {
            p.button_hover_bg
        } else {
            Color32::TRANSPARENT
        };

        if bg != Color32::TRANSPARENT {
            ui.painter().rect_filled(rect, CornerRadius::same(8), bg);
        }

        let color = if selected { p.sidebar_fg } else { p.muted_fg };
        let galley = ui.painter().layout_no_wrap(
            label.to_string(),
            FontId::new(14.0, FontFamily::Proportional),
            color,
        );
        ui.painter().galley(
            Pos2::new(rect.left() + 12.0, rect.center().y - galley.size().y * 0.5),
            galley,
            color,
        );

        resp
    }

    /// `GtkSearchEntry`
    pub fn gtk_search_entry(ui: &mut Ui, query: &mut String, placeholder: &str) -> Response {
        let cfg = active_config(ui.ctx());
        let p = &cfg.palette;
        let mut resp_out = None;

        egui::Frame::NONE
            .fill(p.entry_bg)
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("⌕").color(p.muted_fg));
                    let resp = ui.add_sized(
                        [ui.available_width() - 26.0, 22.0],
                        egui::TextEdit::singleline(query)
                            .hint_text(placeholder)
                            .frame(false),
                    );
                    if !query.is_empty() && gtk_button_flat(ui, "✕").clicked() {
                        query.clear();
                    }
                    resp_out = Some(resp);
                });
            });

        resp_out.expect("SearchEntry")
    }

    /// `GtkProgressBar` estilo fino Libadwaita
    pub fn gtk_progress_bar(ui: &mut Ui, fraction: f32) {
        let cfg = active_config(ui.ctx());
        let p = &cfg.palette;
        let clamped = fraction.clamp(0.0, 1.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 6.0), Sense::hover());
        ui.painter().rect_filled(rect, CornerRadius::same(3), p.button_bg);
        if clamped > 0.0 {
            let mut fill_rect = rect;
            fill_rect.set_width(rect.width() * clamped);
            ui.painter().rect_filled(fill_rect, CornerRadius::same(3), p.accent_bg);
        }
    }

    /// `AdwSpinner` animado estilo GTK4
    pub fn adw_spinner(ui: &mut Ui, diameter: f32) {
        let cfg = active_config(ui.ctx());
        let p = &cfg.palette;
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(diameter), Sense::hover());
        let time = ui.input(|i| i.time) as f32;
        ui.ctx().request_repaint();

        let center = rect.center();
        let radius = diameter * 0.4;
        let segments = 20;
        let start_angle = time * 4.5;
        let arc_len = TAU * 0.65;

        ui.painter().circle_stroke(center, radius, Stroke::new(2.5_f32, p.button_bg));
        let pts: Vec<Pos2> = (0..=segments)
            .map(|i| {
                let a = start_angle + (i as f32 / segments as f32) * arc_len;
                center + Vec2::new(a.cos(), a.sin()) * radius
            })
            .collect();
        ui.painter().add(egui::Shape::line(pts, Stroke::new(2.5_f32, p.accent_bg)));
    }

    /// `AdwStatusPage` (página de boas-vindas / estado vazio estilo GNOME)
    pub fn adw_status_page(
        ui: &mut Ui,
        icon_text: &str,
        title: &str,
        description: &str,
        cta_label: Option<&str>,
    ) -> bool {
        let cfg = active_config(ui.ctx());
        let p = &cfg.palette;
        let mut clicked = false;

        ui.vertical_centered(|ui| {
            ui.add_space(28.0);
            ui.label(egui::RichText::new(icon_text).size(42.0).color(p.muted_fg));
            ui.add_space(10.0);
            ui.label(
                egui::RichText::new(title)
                    .strong()
                    .size(22.0)
                    .color(p.window_fg),
            );
            ui.add_space(6.0);
            ui.label(egui::RichText::new(description).size(14.0).color(p.muted_fg));
            if let Some(lbl) = cta_label {
                ui.add_space(16.0);
                if gtk_button_pill(ui, lbl, true).clicked() {
                    clicked = true;
                }
            }
            ui.add_space(28.0);
        });

        clicked
    }

    /// `AdwBanner`
    pub fn adw_banner(ui: &mut Ui, text: &str, action_label: Option<&str>) -> bool {
        let cfg = active_config(ui.ctx());
        let p = &cfg.palette;
        let mut clicked = false;

        egui::Frame::NONE
            .fill(p.accent_bg.linear_multiply(0.14))
            .stroke(Stroke::new(1.0_f32, p.accent_bg.linear_multiply(0.28)))
            .inner_margin(Margin::symmetric(16, 10))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(text).color(p.window_fg).size(13.5));
                    if let Some(lbl) = action_label {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if gtk_button_suggested(ui, lbl).clicked() {
                                clicked = true;
                            }
                        });
                    }
                });
            });

        clicked
    }

    /// `AdwToastOverlay`
    pub fn adw_toast(ctx: &Context, message: &str) {
        egui::Area::new(Id::new("adw_toast_overlay"))
            .anchor(egui::Align2::CENTER_BOTTOM, Vec2::new(0.0, -24.0))
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(Color32::from_rgba_unmultiplied(0x1E, 0x1E, 0x24, 0xEC))
                    .corner_radius(CornerRadius::same(20))
                    .inner_margin(Margin::symmetric(18, 10))
                    .shadow(Shadow {
                        offset: [0, 4],
                        blur: 14,
                        spread: 0,
                        color: Color32::from_rgba_unmultiplied(0, 0, 0, 80),
                    })
                    .show(ui, |ui| {
                        ui.label(egui::RichText::new(message).color(Color32::WHITE).size(13.5));
                    });
            });
    }
}

// -----------------------------------------------------------------------------
// 4. Compatibilidade (caso um projeto use `Gtk4AppConfig` / `gtk4_widgets`)
// -----------------------------------------------------------------------------

pub type Gtk4AppConfig = Gtk4Config;

pub mod gtk4_widgets {
    pub use super::gtk4::{
        adw_application_window, adw_banner, adw_clamp, adw_expander_row, adw_header_bar,
        adw_navigation_split_view, adw_preferences_group, adw_spinner, adw_status_page,
        adw_toast, adw_toast as gtk_toast, gtk_button, gtk_button_destructive, gtk_button_flat,
        gtk_button_pill, gtk_button_suggested, gtk_linked_tabs, gtk_progress_bar,
        gtk_search_entry, gtk_sidebar_item, gtk_switch, AdwSplitView,
    };

    use eframe::egui;

    pub fn adw_action_row(
        ui: &mut egui::Ui,
        title: &str,
        subtitle: Option<&str>,
        add_suffix: impl FnOnce(&mut egui::Ui),
    ) {
        super::gtk4::adw_action_row(ui, title, subtitle, false, add_suffix);
    }

    pub fn adw_switch_row(
        ui: &mut egui::Ui,
        title: &str,
        subtitle: Option<&str>,
        value: &mut bool,
    ) -> bool {
        super::gtk4::adw_switch_row(ui, title, subtitle, false, value)
    }

    pub fn adw_combo_row(
        ui: &mut egui::Ui,
        id_salt: &str,
        title: &str,
        subtitle: Option<&str>,
        selected: &mut usize,
        options: &[&str],
    ) -> bool {
        super::gtk4::adw_combo_row(ui, id_salt, title, subtitle, false, selected, options)
    }

    pub fn adw_entry_row(
        ui: &mut egui::Ui,
        title: &str,
        text: &mut String,
        hint: &str,
    ) -> egui::Response {
        super::gtk4::adw_entry_row(ui, title, false, text, hint)
    }
}
