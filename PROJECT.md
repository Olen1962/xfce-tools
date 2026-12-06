# PROJECT.md — Suíte `xfce-tools` em Rust 2024 (Cross-Platform Linux & BSD)

## 1. Contexto e Objetivo do Projeto
Este repositório (`xfce-tools`, mantido por `Olen1962`) é um **monorepo (Cargo Workspace)** em **Rust 2024 Edition** destinado a substituir utilitários e acessórios do ecossistema XFCE4 por aplicações gráficas nativas, leves e autónomas.

### Requisitos Fundamentais
* **Portabilidade Transversal (`cargo build`):** Todo o código deve compilar de forma limpa e nativa em **Linux, FreeBSD, OpenBSD/NetBSD e outros sistemas Unix-like** através de `cargo build --release`, sem scripts externos (`cmake`, `meson`, `autotools`).
* **Zero Dependências GTK/Qt em Runtime:** As interfaces gráficas são construídas exclusivamente sobre `egui` (0.31+) e `eframe` (0.31+) utilizando a biblioteca visual interna do projeto (`xfce-ui` em `assets/libs.rs`), que emula a aparência **GTK4 / Libadwaita** (paletas Adwaita Light/Dark, *Client-Side Decorations* CSD, *HeaderBars*, *SplitViews*, *PreferencesGroups* e *Toasts*).
* **Independência do Núcleo XFCE:** As aplicações substituem apenas utilitários de espaço de utilizador (*user-space*) e acessórios, mantendo intactos os componentes centrais do ambiente (`xfwm4`, `xfce4-panel`, `xfce4-session`).

---

## 2. Arquitetura do Monorepo (`xfce-tools`)

Os nomes definitivos de cada aplicação são definidos à medida que o desenvolvimento avança. Para adicionar uma nova aplicação ou plugin, utilize `./scripts/new-app.sh`.

```text
xfce-tools/
├── Cargo.toml                 # Workspace raiz (edition = "2024")
├── PROJECT.md                 # Especificação técnica e arquitetura
├── README.md                  # Guia rápido de compilação e uso
├── .gitignore                 # Ficheiros ignorados pelo Git
├── scripts/
│   └── new-app.sh             # Script POSIX sh para criar novas apps e plugins
├── assets/
│   ├── Cargo.toml             # Crate interna `xfce-ui`
│   ├── libs.rs                # Biblioteca visual GTK4 / Libadwaita sobre egui/eframe
│   └── icons/                 # Recursos gráficos e ícones partilhados
├── apps/<app>/                     # Aplicações principais (registadas em Cargo.toml)
│   ├── Cargo.toml
│   └── src/main.rs
└── plugins/                   # Utilitários leves, applets e ferramentas auxiliares
    └── <plugin>/              # Carregados automaticamente via `plugins/*`
        ├── Cargo.toml
        └── src/main.rs
```

---

## 3. Regras de Geração de Código

1. **Edição Rust:** Utilizar sintaxe e idiomatismos da **Rust 2024 Edition** (`rust-version = "1.85"`).
2. **Uso Obrigatório da `xfce-ui` (`assets/libs.rs`):**
   * Inicializar janelas com `Gtk4Config` (ex.: `Gtk4Config::load_unix_xfce().with_csd(true)` ou `Gtk4Config::adwaita_light().with_system_dark_preference().with_csd(true)`).
   * Envolver a UI principal em `gtk4::adw_application_window(ctx, |ui| { ... })`.
   * Utilizar `gtk4::adw_header_bar` para a barra de título CSD e os widgets nativos da biblioteca (`gtk_button`, `gtk_button_suggested`, `gtk_button_destructive`, `gtk_button_flat`, `gtk_search_entry`, `gtk_sidebar_item`, `adw_navigation_split_view`, `adw_preferences_group`, `adw_switch_row`, `adw_combo_row`, `adw_toast`, `adw_status_page`).
3. **Portabilidade Linux / BSD / Unix:**
   * Nunca assumir caminhos exclusivos de um único SO (usar `fc-match` ou verificar `/usr/share/fonts`, `/usr/local/share/fonts`, `/usr/pkg/share/fonts` e `~/.local/share/fonts`).
   * Preferir *crates* em Rust puro (`image`, `sysinfo`, `walkdir`, `arboard`, `ropey`, `syntect`).
   * Isolar código específico de SO com `#[cfg(target_os = "freebsd")]` e `#[cfg(target_os = "linux")]`, mantendo sempre um *fallback* funcional.
4. **Integração Desktop (XDG):**
   * Todas as aplicações devem aceitar argumentos de ficheiro via linha de comandos (`std::env::args()`) para integração direta com gestores de ficheiros (Thunar / `bsdconqueror`) e ficheiros `.desktop`.

---

## 4. Estado Atual e Roadmap

* [x] **Workspace Raiz (`Cargo.toml`):** Estruturado em Rust 2024 com `resolver = "2"` e dependências partilhadas.
* [x] **Biblioteca Visual (`assets/libs.rs`):** Paletas Adwaita Light/Dark, CSD, HeaderBar, SplitView, PreferencesRows, Toasts e deteção de tema escuro (GTK4 e GTK3) / escala.
* [x] **Refatoração Transversal de `assets/libs.rs`:** `resolve_font_bytes` expandido para Linux (`/usr/share/fonts`), FreeBSD/OpenBSD (`/usr/local/share/fonts`), NetBSD (`/usr/pkg/share/fonts`) e fontes do utilizador (`~/.local/share/fonts` / `$XDG_DATA_HOME/fonts`).
* [ ] **App 1 — Editor de texto leve:** Nome a definir oportunamente.
* [ ] **App 2 — Visualizador de imagens:** Nome a definir oportunamente.
* [ ] **App 3 — Reprodutor multimédia:** Nome a definir oportunamente.
* [ ] **App 4 — Emulador de terminal:** Nome a definir oportunamente.
* [ ] **Plugins (`plugins/*`):** Captura de ecrã, gestor de clipboard e monitor de processos (nomes a definir).
