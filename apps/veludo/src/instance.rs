#[cfg(unix)]
use std::path::PathBuf;
use std::sync::{Arc, Mutex, mpsc};

use eframe::egui;

use crate::cli::CliOptions;

pub struct SingleInstance {
    pub rx: mpsc::Receiver<CliOptions>,
    ui_ctx: Arc<Mutex<Option<egui::Context>>>,
    #[cfg(unix)]
    socket_path: Option<PathBuf>,
}

impl SingleInstance {
    pub fn attach_egui_context(&self, ctx: egui::Context) {
        if let Ok(mut guard) = self.ui_ctx.lock() {
            *guard = Some(ctx);
        }
    }
}

#[cfg(unix)]
impl Drop for SingleInstance {
    fn drop(&mut self) {
        if let Some(ref path) = self.socket_path {
            let _ = std::fs::remove_file(path);
        }
    }
}

pub enum InstanceStart {
    /// Esta é a instância principal do Veludo (socket criado com sucesso ou fallback local).
    Primary(SingleInstance),
    /// Já existe uma instância aberta e os argumentos/ficheiros foram encaminhados com sucesso.
    Forwarded,
}

#[cfg(not(unix))]
pub fn try_acquire_or_forward(_opts: &CliOptions) -> InstanceStart {
    let (_tx, rx) = mpsc::channel();
    InstanceStart::Primary(SingleInstance {
        rx,
        ui_ctx: Arc::new(Mutex::new(None)),
    })
}

#[cfg(unix)]
fn try_forward(sock_path: &std::path::Path, opts: &CliOptions) -> Result<(), std::io::ErrorKind> {
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::UnixStream;
    use std::time::Duration;

    let mut stream = UnixStream::connect(sock_path).map_err(|e| e.kind())?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(2000)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(2000)));

    let payload = encode_cli_options(opts);
    stream
        .write_all(payload.as_bytes())
        .and_then(|_| stream.flush())
        .map_err(|e| e.kind())?;

    let mut reader = BufReader::new(stream);
    let mut ack = String::new();
    match reader.read_line(&mut ack) {
        Ok(n) if n > 0 && ack.trim() == "OK" => Ok(()),
        Ok(_) => Err(std::io::ErrorKind::UnexpectedEof),
        Err(e) => Err(e.kind()),
    }
}

#[cfg(unix)]
pub fn try_acquire_or_forward(opts: &CliOptions) -> InstanceStart {
    use std::io::{BufRead, BufReader, ErrorKind, Write};
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::UnixListener;
    use std::thread;
    use std::time::Duration;

    let sock_path = resolve_socket_path(opts.config_dir.as_deref());
    let mut refused_count = 0_u8;

    // Loop atómico: evita condições de corrida quando o Thunar abre vários ficheiros
    // ao mesmo tempo e nunca apaga o socket de uma instância ainda ativa.
    for _attempt in 0..10 {
        // 1. Tenta encaminhar para uma instância já em execução.
        match try_forward(&sock_path, opts) {
            Ok(()) => return InstanceStart::Forwarded,
            Err(ErrorKind::ConnectionRefused) => {
                refused_count = refused_count.saturating_add(1);
            }
            Err(ErrorKind::NotFound) => {
                refused_count = 0;
            }
            Err(_) => {
                // Socket ocupado ou a iniciar — aguarda ligeiramente e tenta outra vez.
                thread::sleep(Duration::from_millis(60));
                continue;
            }
        }

        // 2. Tenta assumir liderança atomicamente via bind().
        match UnixListener::bind(&sock_path) {
            Ok(listener) => {
                let _ =
                    std::fs::set_permissions(&sock_path, std::fs::Permissions::from_mode(0o600));
                let (tx, rx) = mpsc::channel::<CliOptions>();
                let ui_ctx: Arc<Mutex<Option<egui::Context>>> = Arc::new(Mutex::new(None));
                let ctx_ref = Arc::clone(&ui_ctx);

                thread::spawn(move || {
                    for incoming in listener.incoming() {
                        let Ok(stream) = incoming else {
                            continue;
                        };
                        let _ = stream.set_read_timeout(Some(Duration::from_millis(2000)));
                        let _ = stream.set_write_timeout(Some(Duration::from_millis(2000)));

                        let mut reader = BufReader::new(stream);
                        let mut raw = String::new();
                        let mut line = String::new();
                        while let Ok(n) = reader.read_line(&mut line) {
                            if n == 0 || line.trim() == "END" {
                                break;
                            }
                            raw.push_str(&line);
                            line.clear();
                            if raw.len() > 256 * 1024 {
                                break;
                            }
                        }

                        let mut writer = reader.into_inner();
                        let _ = writer.write_all(b"OK\n");
                        let _ = writer.flush();

                        let cmd = decode_cli_options(&raw);
                        if tx.send(cmd).is_err() {
                            break;
                        }
                        if let Ok(guard) = ctx_ref.lock() {
                            if let Some(ref ctx) = *guard {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                                ctx.request_repaint();
                            }
                        }
                    }
                });

                return InstanceStart::Primary(SingleInstance {
                    rx,
                    ui_ctx,
                    socket_path: Some(sock_path),
                });
            }
            Err(e) if e.kind() == ErrorKind::AddrInUse => {
                // Só remove como órfão após 2 recusas consecutivas (evita apagar durante arranque simultâneo).
                if refused_count >= 2 {
                    let _ = std::fs::remove_file(&sock_path);
                    refused_count = 0;
                } else {
                    thread::sleep(Duration::from_millis(60));
                }
            }
            Err(e) => {
                eprintln!(
                    "Aviso (instância única): não foi possível criar {}: {e}",
                    sock_path.display()
                );
                break;
            }
        }
    }

    // Última tentativa de encaminhar antes de abrir fallback local.
    if try_forward(&sock_path, opts).is_ok() {
        return InstanceStart::Forwarded;
    }

    let (_tx, rx) = mpsc::channel();
    InstanceStart::Primary(SingleInstance {
        rx,
        ui_ctx: Arc::new(Mutex::new(None)),
        socket_path: None,
    })
}

/// Usa um caminho determinístico em `/tmp` (sempre curto para o limite de 104 bytes
/// de `AF_UNIX` no FreeBSD e idêntico entre terminal, Thunar e menu XFCE, mesmo quando
/// `XDG_RUNTIME_DIR` ou `TMPDIR` diferem entre processos).
#[cfg(unix)]
fn resolve_socket_path(custom_config_dir: Option<&std::path::Path>) -> PathBuf {
    let suffix = match custom_config_dir {
        Some(dir) => {
            let mut h: u64 = 0xcbf2_9ce4_8422_2325;
            for b in dir.to_string_lossy().as_bytes() {
                h ^= *b as u64;
                h = h.wrapping_mul(0x0000_0100_0000_01b3);
            }
            format!("-{:08x}", h as u32)
        }
        None => String::new(),
    };

    #[cfg(target_os = "freebsd")]
    let id = {
        let uid = unsafe { libc::geteuid() };
        format!("uid{uid}")
    };

    #[cfg(not(target_os = "freebsd"))]
    let id = {
        let user = std::env::var("USER")
            .or_else(|_| std::env::var("LOGNAME"))
            .unwrap_or_else(|_| "user".to_string());
        user.chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect::<String>()
    };

    let tmp = std::path::Path::new("/tmp");
    let base = if tmp.is_dir() {
        tmp.to_path_buf()
    } else {
        std::env::temp_dir()
    };
    base.join(format!("veludo-{id}{suffix}.sock"))
}

#[cfg(unix)]
fn escape_line(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '%' => out.push_str("%25"),
            '\n' => out.push_str("%0A"),
            '\r' => out.push_str("%0D"),
            _ => out.push(ch),
        }
    }
    out
}

#[cfg(unix)]
fn unescape_line(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (
                (bytes[i + 1] as char).to_digit(16),
                (bytes[i + 2] as char).to_digit(16),
            ) {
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

#[cfg(unix)]
fn encode_cli_options(opts: &CliOptions) -> String {
    use crate::models::RepeatMode;

    let mut out = String::new();
    if opts.replace_playlist {
        out.push_str("REPLACE=1\n");
    }
    if let Some(ap) = opts.autoplay_override {
        out.push_str(if ap { "AUTOPLAY=1\n" } else { "AUTOPLAY=0\n" });
    }
    if let Some(sh) = opts.shuffle {
        out.push_str(if sh { "SHUFFLE=1\n" } else { "SHUFFLE=0\n" });
    }
    if let Some(rep) = opts.repeat {
        let v = match rep {
            RepeatMode::Off => "off",
            RepeatMode::Track => "track",
            RepeatMode::Playlist => "playlist",
        };
        out.push_str(&format!("REPEAT={v}\n"));
    }
    if let Some(ref eq) = opts.eq_preset {
        out.push_str(&format!("EQ={}\n", escape_line(eq)));
    }
    if let Some(vol) = opts.volume {
        out.push_str(&format!("VOLUME={vol:.4}\n"));
    }

    let cwd = std::env::current_dir().ok();
    for p in &opts.inputs {
        let abs = if p.is_absolute() {
            p.clone()
        } else if let Some(ref base) = cwd {
            base.join(p)
        } else {
            p.clone()
        };
        out.push_str(&format!("PATH={}\n", escape_line(&abs.to_string_lossy())));
    }
    out.push_str("END\n");
    out
}

#[cfg(unix)]
fn decode_cli_options(raw: &str) -> CliOptions {
    use crate::models::RepeatMode;

    let mut opts = CliOptions::default();
    for line in raw.lines() {
        let trimmed = line.trim_end_matches('\r');
        if let Some((key, val)) = trimmed.split_once('=') {
            match key {
                "REPLACE" => opts.replace_playlist = val == "1",
                "AUTOPLAY" => {
                    opts.autoplay_override = match val {
                        "1" => Some(true),
                        "0" => Some(false),
                        _ => None,
                    };
                }
                "SHUFFLE" => {
                    opts.shuffle = match val {
                        "1" => Some(true),
                        "0" => Some(false),
                        _ => None,
                    };
                }
                "REPEAT" => {
                    opts.repeat = match val {
                        "off" => Some(RepeatMode::Off),
                        "track" => Some(RepeatMode::Track),
                        "playlist" => Some(RepeatMode::Playlist),
                        _ => None,
                    };
                }
                "EQ" => {
                    let s = unescape_line(val);
                    if !s.is_empty() {
                        opts.eq_preset = Some(s);
                    }
                }
                "VOLUME" => {
                    if let Ok(v) = val.parse::<f32>() {
                        if v.is_finite() && (0.0..=1.0).contains(&v) {
                            opts.volume = Some(v);
                        }
                    }
                }
                "PATH" => {
                    let s = unescape_line(val);
                    if !s.is_empty() {
                        opts.inputs.push(PathBuf::from(s));
                    }
                }
                _ => {}
            }
        }
    }
    opts
}
