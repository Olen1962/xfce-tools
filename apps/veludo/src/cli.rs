use std::path::PathBuf;

use crate::config::expand_tilde;
use crate::models::RepeatMode;

#[derive(Clone, Default)]
pub struct CliOptions {
    pub config_dir: Option<PathBuf>,
    pub inputs: Vec<PathBuf>,
    pub replace_playlist: bool,
    /// `Some(true)` = `--play`, `Some(false)` = `--no-play` / `--enqueue`, `None` = comportamento padrão.
    pub autoplay_override: Option<bool>,
    pub shuffle: Option<bool>,
    pub repeat: Option<RepeatMode>,
    /// `Some("off")` desativa EQ; qualquer outro valor procura o preset por ID ou nome.
    pub eq_preset: Option<String>,
    /// Volume inicial em `[0.0, 1.0]` (convertido de `0..=100`).
    pub volume: Option<f32>,
}

pub enum CliAction {
    Run(CliOptions),
    ExitOk(String),
    ExitErr(String),
}

fn percent_decode_utf8(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = (bytes[i + 1] as char).to_digit(16);
            let lo = (bytes[i + 2] as char).to_digit(16);
            if let (Some(h), Some(l)) = (hi, lo) {
                out.push(((h << 4) | l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn parse_input_path(raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("file://localhost") {
        return PathBuf::from(percent_decode_utf8(rest));
    }
    if let Some(rest) = trimmed.strip_prefix("file://") {
        return PathBuf::from(percent_decode_utf8(rest));
    }
    if let Some(rest) = trimmed.strip_prefix("file:/") {
        return PathBuf::from(format!("/{}", percent_decode_utf8(rest)));
    }
    expand_tilde(trimmed)
}

fn parse_repeat(val: &str) -> Result<RepeatMode, String> {
    match val.trim().to_ascii_lowercase().as_str() {
        "off" | "desligado" | "none" | "0" => Ok(RepeatMode::Off),
        "track" | "faixa" | "one" | "1" => Ok(RepeatMode::Track),
        "playlist" | "lista" | "all" => Ok(RepeatMode::Playlist),
        other => Err(format!(
            "Valor inválido para --repeat: '{other}'. Usa: off, track ou playlist."
        )),
    }
}

fn parse_volume(val: &str) -> Result<f32, String> {
    let cleaned = val.trim().trim_end_matches('%');
    let pct = cleaned
        .parse::<f32>()
        .map_err(|_| format!("Valor inválido para --volume: '{val}'. Usa um número de 0 a 100."))?;
    if !pct.is_finite() || !(0.0..=100.0).contains(&pct) {
        return Err(format!(
            "Volume fora do intervalo: '{val}'. Usa um valor entre 0 e 100."
        ));
    }
    Ok(pct / 100.0)
}

pub fn help_text() -> String {
    format!(
        "Veludo {} — Leitor de música em Rust (GTK4/Adwaita via src/libs.rs)\n\
         \n\
         UTILIZAÇÃO:\n\
         \x20 veludo [OPÇÕES] [FICHEIROS | PASTAS | LISTAS .m3u/.m3u8 | file://...]\n\
         \n\
         OPÇÕES:\n\
         \x20 -h, --help                 Mostra esta ajuda e termina\n\
         \x20 -V, --version              Mostra a versão e termina\n\
         \x20 --config-dir <PASTA>       Usa pasta de configuração personalizada\n\
         \x20 --replace                  Ignora a lista guardada e carrega só os itens CLI\n\
         \x20 --play                     Inicia reprodução automaticamente ao abrir\n\
         \x20 --enqueue, --no-play       Adiciona à fila sem iniciar reprodução\n\
         \x20 --shuffle                  Ativa reprodução aleatória ao arrancar\n\
         \x20 --no-shuffle               Desativa reprodução aleatória ao arrancar\n\
         \x20 --repeat <MODO>            Define repetição: off | track | playlist\n\
         \x20 --eq <PRESET|off>          Ativa preset EQ (ID ou nome) ou desativa (off)\n\
         \x20 --volume <0..100>          Define volume inicial em percentagem\n\
         \x20 --                         Trata os argumentos seguintes como caminhos\n\
         \n\
         VARIÁVEIS DE AMBIENTE:\n\
         \x20 VELUDO_CONFIG_DIR          Pasta de configuração (sobrepõe location.toml)\n\
         \x20 XDG_CONFIG_HOME            Base XDG para ~/.config/veludo\n\
         \x20 XDG_MUSIC_DIR              Pasta inicial de música padrão\n",
        env!("CARGO_PKG_VERSION")
    )
}

pub fn parse_args() -> CliAction {
    let mut opts = CliOptions::default();
    let mut args = std::env::args().skip(1);
    let mut literal_only = false;

    while let Some(arg) = args.next() {
        if literal_only {
            if !arg.trim().is_empty() {
                opts.inputs.push(parse_input_path(&arg));
            }
            continue;
        }

        if arg == "--" {
            literal_only = true;
            continue;
        }

        match arg.as_str() {
            "-h" | "--help" => return CliAction::ExitOk(help_text()),
            "-V" | "--version" => {
                return CliAction::ExitOk(format!("veludo {}", env!("CARGO_PKG_VERSION")));
            }
            "--replace" => opts.replace_playlist = true,
            "--play" => opts.autoplay_override = Some(true),
            "--no-play" | "--enqueue" => opts.autoplay_override = Some(false),
            "--shuffle" => opts.shuffle = Some(true),
            "--no-shuffle" => opts.shuffle = Some(false),
            "--config-dir" => {
                let Some(val) = args.next().filter(|s| !s.trim().is_empty()) else {
                    return CliAction::ExitErr("Falta o caminho após --config-dir.".into());
                };
                opts.config_dir = Some(expand_tilde(&val));
            }
            "--repeat" => {
                let Some(val) = args.next() else {
                    return CliAction::ExitErr(
                        "Falta o modo após --repeat (off | track | playlist).".into(),
                    );
                };
                match parse_repeat(&val) {
                    Ok(mode) => opts.repeat = Some(mode),
                    Err(e) => return CliAction::ExitErr(e),
                }
            }
            "--eq" => {
                let Some(val) = args.next().filter(|s| !s.trim().is_empty()) else {
                    return CliAction::ExitErr("Falta o nome/ID do preset após --eq.".into());
                };
                opts.eq_preset = Some(val.trim().to_string());
            }
            "--volume" => {
                let Some(val) = args.next() else {
                    return CliAction::ExitErr("Falta o valor (0..100) após --volume.".into());
                };
                match parse_volume(&val) {
                    Ok(v) => opts.volume = Some(v),
                    Err(e) => return CliAction::ExitErr(e),
                }
            }
            _ if arg.starts_with("--config-dir=") => {
                let val = arg.trim_start_matches("--config-dir=").trim();
                if val.is_empty() {
                    return CliAction::ExitErr("Caminho vazio em --config-dir=.".into());
                }
                opts.config_dir = Some(expand_tilde(val));
            }
            _ if arg.starts_with("--repeat=") => {
                let val = arg.trim_start_matches("--repeat=");
                match parse_repeat(val) {
                    Ok(mode) => opts.repeat = Some(mode),
                    Err(e) => return CliAction::ExitErr(e),
                }
            }
            _ if arg.starts_with("--eq=") => {
                let val = arg.trim_start_matches("--eq=").trim();
                if val.is_empty() {
                    return CliAction::ExitErr("Valor vazio em --eq=.".into());
                }
                opts.eq_preset = Some(val.to_string());
            }
            _ if arg.starts_with("--volume=") => {
                let val = arg.trim_start_matches("--volume=");
                match parse_volume(val) {
                    Ok(v) => opts.volume = Some(v),
                    Err(e) => return CliAction::ExitErr(e),
                }
            }
            _ if arg.starts_with('-') && arg != "-" => {
                return CliAction::ExitErr(format!(
                    "Opção desconhecida: '{arg}'. Usa --help para ver as opções disponíveis."
                ));
            }
            _ => {
                if !arg.trim().is_empty() {
                    opts.inputs.push(parse_input_path(&arg));
                }
            }
        }
    }

    CliAction::Run(opts)
}
