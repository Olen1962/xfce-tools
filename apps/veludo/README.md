# Veludo

Leitor de música de ambiente de trabalho escrito em **Rust** (`egui` / `eframe`), com estética **GTK4 / libadwaita** implementada através da crate interna `xfce-ui` (`assets/libs.rs`, sem dependência de `gtk-rs`), desenhado para **FreeBSD** e **Linux** (com suporte adicional de caminhos para Windows).

Sem dependência de GTK4/Qt em *runtime*: a interface é construída exclusivamente sobre `egui`/`eframe` e a biblioteca visual interna do monorepo (`xfce-ui`), que emula o estilo Adwaita/GTK4. O objetivo do Veludo é substituir utilitários de espaço de utilizador (*user-space*) do ambiente XFCE, mantendo intactos os componentes centrais (`xfwm4`, `xfce4-panel`, `xfce4-session`).

---

## Funcionalidades implementadas

### Reprodução e motor de áudio
- **Formatos suportados:** `.opus`, `.flac`, `.mp3`, `.ogg`, `.wav`, `.m4a`, `.aac`.
- **Descodificação:** Symphonia + Opus em *thread* dedicada com reamostragem e *ring buffer*.
- **Saídas de áudio:**
  - **FreeBSD:** *backend* nativo **OSS** (`#[cfg(target_os = "freebsd")]`).
  - **Linux / outros sistemas:** **CPAL** com enumeração e seleção de dispositivos de saída.
  - Botão de **tom de teste** nas Preferências de Áudio.
- **Processamento de som:**
  - Volume, silenciar (*mute*), balanço estéreo e pré-amplificação global.
  - **Fade suave** ao iniciar e pausar a reprodução.
  - **ReplayGain** (equilíbrio automático de volume por faixa/álbum).
  - Limitador suave (*soft clipper*) para evitar distorção.

### Equalizador gráfico de 10 bandas e presets
- **10 bandas de oitava ISO:** `31 Hz`, `62 Hz`, `125 Hz`, `250 Hz`, `500 Hz`, `1 kHz`, `2 kHz`, `4 kHz`, `8 kHz`, `16 kHz` (filtros *biquad*, `Q = 1.41`, intervalo `-12.0` a `+12.0 dB`).
- **Pré-ganho por preset (`preamp`):** `-6.0` a `+6.0 dB` para compensar reforços de graves/agudos sem distorção.
- **18 predefinições de origem** em texto legível (`.ini`), embutidas no binário e copiadas automaticamente para a pasta de configuração no primeiro arranque.
- **Gestão na interface** (**Preferências → Equalizador**):
  - Selecionar preset ou ajustar livremente (`Personalizado`).
  - **Guardar como:** guardar um novo preset ou atualizar um existente diretamente no `eq_presets.ini` (também funciona com a tecla `Enter`).
  - **Apagar:** remover o preset selecionado.
  - **↺ Recarregar:** reler `eq_presets.ini` após edição manual num editor de texto, sem reiniciar o leitor.
  - **↺ Padrões:** restaurar os 18 presets de origem.
  - **Repor Plano:** colocar todas as bandas e o pré-ganho a `0.0 dB`.
- **Compatibilidade retroativa:** configurações antigas de 5 bandas são interpoladas automaticamente para 10 bandas; IDs legados (`bass` → `bass_boost`, `voice` → `vocal`) são normalizados.

### Interface e aparência
- Estética **Adwaita / GTK4** via a crate interna `xfce-ui` (`assets/libs.rs`), com símbolos seguros para fontes padrão no FreeBSD.
- **Temas:** Sistema (deteção automática), Claro e Escuro.
- **Cores de destaque** personalizáveis.
- **Tingimento adaptativo** do fundo a partir da capa do álbum em reprodução.
- **Visualizador de espectro** em tempo real (20 barras abaixo da capa).
- **Arrastar e largar (*drag-and-drop*)** de ficheiros e pastas de áudio.
- Janela de **detalhes da faixa** (metadados, formato, *bitrate*, tamanho, ReplayGain, caminho).

### Biblioteca, listas e gestão de caminhos
- Leitura de metadados e capas embutidas com **`lofty`**, com pesquisa automática de ficheiros de capa na pasta do álbum.
- Pesquisa instantânea na fila de reprodução e menu de contexto por faixa.
- Modos de **repetição** (Desligado / Lista / Faixa) e reprodução **aleatória**.
- **Importação e exportação** de listas `.m3u` / `.m3u8` (exportação padrão `veludo_lista.m3u8`).
- **Persistência entre sessões:** guarda configurações, lista de reprodução, faixa atual e posição exata.
- **Gestão completa de caminhos (*Paths*) nas Preferências:** pasta base de configuração (via `location.toml` com migração automática), ficheiro de presets EQ (`.ini`), ficheiro da lista de sessão (`.txt`) e pasta inicial de música, com seletor nativo (`rfd::FileDialog`), expansão de `~/`, **Copiar**, **Abrir pasta** (`xdg-open`) e **↺ Padrão**.
- **Temporizador de sono:** paragem automática após o tempo escolhido ou no fim da faixa atual.

### Ferramentas (Conversor de Áudio e Organizador de Biblioteca)
Acessível através do botão **⚒ Ferramentas** na barra lateral esquerda (logo acima de **⚙ Preferências**):
- **⇄ Conversor de Áudio (assistente em 5 etapas, via `ffmpeg`):** *1. Origem e Destino → 2. Formato e Qualidade → 3. Organização, Metadados e Capa → 4. Rever e Converter (com progresso) → 5. Resultado Final* (transição automática ao concluir, com atalho para abrir a pasta de destino). Sem novas dependências no `Cargo.toml` (no FreeBSD: `pkg install ffmpeg`). Padrão **Opus 192k**; suporta `.opus`, `.flac`, `.mp3`, `.ogg` (Vorbis), `.m4a` (AAC) e `.wav`, destino padrão na pasta de música do utilizador (`XDG_MUSIC_DIR` / `~/Música` / `~/Music`), organização simultânea por metadados **guardada em `config.ini`** (com **estilos personalizados** que podes criar, atualizar e apagar, partilhados com o Organizador), capa embutida via `lofty` (inclui Opus e OGG) + cópia da imagem para o destino, e aviso de qualidade fictícia/inflação com ajuste rápido.
- **▤ Organizador de Biblioteca (Rust puro):** copia (padrão seguro) ou move ficheiros (com *fallback* entre discos/partições) reorganizando pastas e nomes com base nos metadados lidos via `lofty` (`{artist}`, `{album}`, `{title}`, `{track}`, `{year}`, `{genre}`), modelos predefinidos, higienização de nomes, **pré-visualização de destinos** (*dry-run* até 60 itens), progresso em tempo real e cancelamento.

---

## Estrutura do projeto

Os ficheiros `Cargo.toml` e a crate interna `xfce-ui` (`assets/libs.rs` na raiz do monorepo) mantêm-se intactos (nenhuma nova dependência necessária). Se quiseres renomear também o binário compilado, altera apenas `name = "veludo"` em `Cargo.toml`.

```text
.
├── Cargo.toml                  # (mantido intacto; name = "veludo")
├── README.md                   # Esta documentação técnica
├── manual.txt                  # Manual prático do utilizador (uso e personalização)
├── veludo.desktop              # Atalho pronto para Thunar / menus de aplicações
├── assets/
│   └── veludo.svg              # Ícone vetorial Adwaita (V fundido com Clave de Sol)
└── src/
    ├── main.rs                 # Ponto de entrada, instância única, ícone e arranque CLI
    ├── cli.rs                  # Parser CLI sem dependências (ficheiros, pastas, file://, flags)
    ├── icon.rs                 # Ícone de janela 128×128 RGBA gerado em Rust puro
    ├── instance.rs             # Instância única via Unix socket (encaminha ficheiros do Thunar)
    ├── app.rs                  # Estado VeludoPlayerApp, eventos e ciclo eframe::App
    ├── models.rs               # Structs, enums, PathTarget, eventos e utilitários
    ├── theme.rs                # Cores de destaque, deteção de tema escuro e fontes de fallback
    ├── config.rs               # Resolução XDG/CLI/env/location.toml, migração e persistência INI
    ├── library.rs              # Leitura de pastas, .m3u/.m3u8, metadados (lofty) e capas
    ├── tools.rs                # Backend de Ferramentas: conversor (ffmpeg) e organizador de biblioteca
    ├── audio/
    │   ├── mod.rs              # AudioEngine, AudioSharedState, saídas e stream CPAL
    │   ├── dsp.rs              # EQ biquad 10 bandas, parser/serializador .ini, limitador e espectro
    │   ├── eq_presets.ini      # 18 presets de origem (embutidos via include_str!)
    │   ├── decoder.rs          # Thread Symphonia/Opus, reamostragem, ringbuf e tom de teste
    │   └── oss.rs              # Saída OSS nativa para FreeBSD
    └── ui/
        ├── mod.rs              # Declaração de submódulos e struct UiActions
        ├── player.rs           # Ecrã principal: capa, tingimento, espectro, barra e dock
        ├── sidebar.rs          # Barra lateral: pesquisa, fila, Ferramentas e Preferências
        ├── tools.rs            # Painel de Ferramentas (Conversor de Áudio e Organizador)
        ├── preferences.rs      # As 6 secções de preferências (inclui Caminhos e Ficheiros)
        └── widgets.rs          # Barra de pesquisa, truncamento, cartão de capa, drop overlay e detalhes

A biblioteca visual `xfce-ui` fica na raiz do monorepo em `assets/libs.rs` (crate interna, importada como `use xfce_ui::{gtk4, Gtk4Config};`) e não é copiada para `src/`.
```

---

## Caminhos e hierarquia de configuração

O **Veludo** segue o padrão **XDG Base Directory** (implementado diretamente sem dependências extras no `Cargo.toml`: `$XDG_CONFIG_HOME` → `~/.config` em FreeBSD/Linux; `%APPDATA%` em Windows).

### Ordem de prioridade da pasta de configuração
1. **Argumento CLI:** `--config-dir /caminho/para/pasta` (ou `--config-dir=/caminho/para/pasta`).
2. **Variável de ambiente:** `VELUDO_CONFIG_DIR=/caminho/para/pasta`.
3. **Ficheiro ponteiro global:** `~/.config/veludo/location.toml`, criado automaticamente quando escolhes outra pasta nas Preferências:
   ```toml
   # Localização personalizada da pasta de configuração — Veludo
   config_dir = "/caminho/escolhido"
   ```
4. **Diretório padrão:** `~/.config/veludo/` (ou `%APPDATA%\veludo\` em Windows).

> **Migração automática de versões anteriores:** no primeiro arranque em modo padrão, se `~/.config/veludo/` ainda não tiver `config.ini` nem `eq_presets.ini` e existir `~/.config/amberol_rs/`, os ficheiros `config.ini`, `eq_presets.ini` e `playlist.txt` são copiados automaticamente (mantendo a pasta antiga como cópia de segurança).

### Ficheiros geridos
| Ficheiro / Pasta | Configurável nas Preferências? | Descrição |
| :--- | :---: | :--- |
| Pasta de configuração base | Sim (`location.toml`) | Altera onde ficam `config.ini`, `eq_presets.ini` e `playlist.txt`, migrando os ficheiros existentes sem sobrescrever. |
| `config.ini` | Dentro da pasta ativa | Preferências gerais, estado do EQ, última faixa/posição e caminhos individuais (`eq_presets_path`, `playlist_path`, `default_music_dir`). |
| `eq_presets.ini` | Sim (override individual) | Predefinições do equalizador de 10 bandas (18 de origem + presets personalizados). |
| `playlist.txt` | Sim (override individual) | Lista de reprodução guardada entre sessões (um caminho por linha). |
| Pasta inicial de música | Sim | Diretório sugerido ao abrir ficheiros, pastas ou importar/exportar listas `.m3u`. Padrão: `XDG_MUSIC_DIR` (variável ou `~/.config/user-dirs.dirs`, respeitando o idioma do sistema; fallback `~/Música` / `~/Music`). |

Em **Preferências → Biblioteca e Listas → Caminhos e Ficheiros** podes ver a origem ativa (`padrão XDG`, `location.toml`, `VELUDO_CONFIG_DIR` ou `--config-dir`), editar qualquer caminho manualmente (com suporte a `~/`), escolher com diálogo nativo (**Escolher...**), **Abrir pasta**, **Copiar** ou voltar a **↺ Padrão**.

### Formato do `eq_presets.ini`

O ficheiro pode ser editado diretamente em qualquer editor de texto. Depois de gravar, clica em **↺ Recarregar** em **Preferências → Equalizador**.

```ini
# Predefinições do Equalizador de 10 Bandas — Veludo
# Frequências (Hz): 31, 62, 125, 250, 500, 1k, 2k, 4k, 8k, 16k
# Valores em dB: [-12.0, +12.0]
# preamp (opcional) em dB: [-6.0, +6.0]

[meu_preset]
name = Meu Preset
preamp = -1.5
bands = 4.0, 3.0, 1.5, 0.0, -0.5, 0.5, 1.5, 2.5, 3.0, 2.0
```

### Presets de origem incluídos (18)
`flat` (Plano), `bass_boost` (Reforço de Graves, `preamp = -2.0`), `bass_reducer` (Redutor de Graves), `treble_boost` (Reforço de Agudos), `vocal` (Voz / Podcast), `rock` (Rock), `metal` (Metal), `pop` (Pop), `electronic` (Eletrónica), `dance` (Dance / Club), `hiphop` (Hip-Hop), `jazz` (Jazz), `blues` (Blues), `classical` (Clássica), `acoustic` (Acústica), `lounge` (Lounge / Suave), `headphones` (Auscultadores Harman) e `night` (Modo Noturno).

---

## Atalhos de teclado

Ativos quando a barra de pesquisa não está focada:

| Atalho | Ação |
| :--- | :--- |
| `Espaço` / `S` / `M` | Reproduzir ou Pausa / Parar / Silenciar |
| `Seta Esq.` / `Seta Dir.` | Recuar ou avançar 5 segundos |
| `Seta Cima` / `Seta Baixo` | Aumentar ou diminuir volume |
| `P` / `N` | Faixa anterior / seguinte |
| `Ctrl+L` | Localizar faixa em reprodução na lista |
| `Ctrl+O` / `Ctrl+Shift+O` | Abrir ficheiros / abrir pasta |
| `Ctrl+,` / `Esc` | Abrir Preferências / Fechar painel |

---

## Linha de comandos (CLI) e "Abrir com Veludo"

Aceita ficheiros de áudio, pastas (pesquisa recursiva), listas `.m3u`/`.m3u8` e URIs `file://...` (incluindo caracteres acentuados percent-encoded passados por gestores de ficheiros).

| Opção | Descrição |
| :--- | :--- |
| `-h`, `--help` | Mostra a ajuda e termina |
| `-V`, `--version` | Mostra a versão e termina |
| `--config-dir <PASTA>` | Usa uma pasta de configuração personalizada (prioridade máxima) |
| `--replace` | Ignora a lista guardada da sessão anterior e carrega apenas os itens CLI |
| `--play` | Inicia reprodução automaticamente (também retoma a sessão se usado sem ficheiros) |
| `--enqueue`, `--no-play` | Adiciona os itens à fila sem iniciar reprodução |
| `--shuffle` / `--no-shuffle` | Ativa ou desativa reprodução aleatória ao arrancar |
| `--repeat <off\|track\|playlist>` | Define o modo de repetição ao arrancar |
| `--eq <PRESET\|off>` | Ativa preset EQ por ID/nome (ex: `rock`, `night`) ou desativa (`off`) |
| `--volume <0..100>` | Define volume inicial em percentagem |
| `--` | Trata todos os argumentos seguintes como caminhos literais |

```sh
# Exemplos
veludo ~/Música/album/
veludo --replace --shuffle --volume 60 lista.m3u8
veludo --enqueue --eq night faixa1.flac faixa2.opus
veludo --play
veludo --config-dir ~/meu_veludo
```

### Instância única e integração no Thunar (`veludo.desktop` + ícone)
O **Veludo** mantém **apenas uma instância aberta** por utilizador (via *Unix domain socket* em `/tmp/veludo-uid<UID>.sock` no FreeBSD ou `/tmp/veludo-<USER>.sock` no Linux, idêntico entre terminal e Thunar mesmo que `XDG_RUNTIME_DIR` varie). Ao abrir uma música pelo Thunar (**Abrir com Veludo**) ou pela CLI com o leitor já aberto, o ficheiro é enviado diretamente para a janela ativa, trazendo-a para a frente e iniciando a reprodução (usa `--enqueue` para adicionar à fila sem interromper). Instâncias lançadas com `--config-dir` personalizado usam um *socket* separado para testes isolados.

Para instalar o ícone vetorial (`assets/veludo.svg`) e o atalho `veludo.desktop`:

```sh
mkdir -p ~/.local/share/icons/hicolor/scalable/apps ~/.local/share/applications
cp assets/veludo.svg ~/.local/share/icons/hicolor/scalable/apps/veludo.svg
cp veludo.desktop ~/.local/share/applications/veludo.desktop
# Se o binário não estiver no PATH, edita a linha Exec= em veludo.desktop
update-desktop-database ~/.local/share/applications 2>/dev/null || true
gtk-update-icon-cache ~/.local/share/icons/hicolor 2>/dev/null || true
```

---

## Compilação e execução

Na raiz do projeto (onde está o `Cargo.toml` do workspace):

```sh
# Verificar que compila limpo (sem dependência GTK4/Qt em runtime)
cargo check -p veludo

# Compilar em modo release
cargo build --release -p veludo

# Executar diretamente
cargo run -p veludo
```

---

## Próximos passos planeados

- **MPRIS2 / teclas multimédia (opcional):** adiado para evitar adicionar `zbus` ao `Cargo.toml` sem hardware para testar; pode ser acrescentado mais tarde atrás de uma *feature* opcional.
