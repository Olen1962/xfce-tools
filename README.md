# xfce-tools

Monorepo (Cargo Workspace) em **Rust 2024 Edition** para utilitários e acessórios gráficos leves compatíveis com o ambiente XFCE4 em **Linux, FreeBSD, OpenBSD e NetBSD**.

As interfaces são construídas exclusivamente com `egui` / `eframe` (0.31+) sobre a crate interna `xfce-ui` (`assets/libs.rs`), que reproduz o estilo **GTK4 / Libadwaita** sem depender de bibliotecas GTK ou Qt em *runtime*.

## Pré-requisitos

- **Rust 1.85+** (com suporte a `edition = "2024"`): instale via [rustup](https://rustup.rs/) ou gestor de pacotes do sistema (`pkg install rust` no FreeBSD).
- **Fontconfig** (`fc-match`, opcional mas recomendado para deteção automática de fontes do sistema).
- Em **Linux (X11/Wayland)**, bibliotecas gráficas padrão de desenvolvimento (`libxkbcommon`, `libGL` / Mesa, `fontconfig`).

## Compilação

```sh
# Verificar todo o workspace
cargo check --workspace

# Compilar em modo release
cargo build --release --workspace

# Compilar uma aplicação específica
cargo build --release -p xfce-<nome>
```

## Criar uma nova aplicação ou plugin

Utilize o script POSIX incluído (compatível com `/bin/sh` no FreeBSD e Linux):

```sh
# Criar uma aplicação principal na raiz do workspace
sh scripts/new-app.sh app <nome> # cria em apps/<nome>/

# Criar um plugin em plugins/<nome> (detetado automaticamente por plugins/*)
sh scripts/new-app.sh plugin <nome>
```

Ao criar uma `app`, adicione `"<nome>"` à lista `members` no `Cargo.toml` da raiz.

## Licença

Dupla licença **MIT OR Apache-2.0**.
