# Fila de tarefas do port

Uma tarefa = uma execução de agente (alvo: ~150 chamadas de ferramenta). Tamanho: **S** < 40 chamadas, **M** ≤ 100, **L** ≤ 150. Maior que isso se divide.

Regras da fila:

- Só começa tarefa cujas dependências estão `done`.
- Um agente tem **uma** tarefa `doing`. Quem termina pega a próxima da sua área.
- Tarefa de `craft-libs` (prefixo `L`) entra em `next` **antes** da tarefa do app que a espera.
- Tarefa que descobre lacuna de framework **para**, registra em `## Aberto` do relatório e abre uma `L-` nova.
- Nada de tarefa "arrumar tudo de X": se não cabe em 150 chamadas, está mal cortada.

Estados: `todo` · `doing` · `review` · `blocked` · `done`.

---

## P0 — Preparação (sequencial)

| ID | Área | Repo | Tarefa | Tam. | Depende | Done-when |
|---|---|---|---|---|---|---|
| P0.1 | lead | app | Branch `port`; `docs/port/` com os 6 documentos; job de CI mínimo | S | — | `port` existe, CI roda `cargo check`, docs commitados |
| P0.2 | lead | app | egui 0.33 → fork `storytold/egui` 0.37; `[patch.crates-io]` de egui **e** winit; `xtask check-lockfile` | L | P0.1 | `cargo check` desktop + wasm verdes; `Cargo.lock` só tem egui/winit dos forks; `check-lockfile` verde; **nenhuma** mudança de comportamento |
| P0.3a | lead | app | Dependência `craft` em `craft-libs` `main` (rev `bd74360`), feature `ui`; lock re-resolvido; `check-lockfile` verde | M | P0.2 | `cargo check` desktop e wasm verdes; suíte intacta; 85 crates do craft no grafo |
| P0.3b | lead | app | `Host::install` mínimo (jobs de thread, seções em memória, `NoCommands`, `NoPickFiles`) + hooks `embed::{install,before_input,logic,before_ui}` + `FrameInput`/`RootEnv`; `unsafe_code = "forbid"` e o `unsafe` restante vai para adapter | L | P0.3a | app abre a mesma janela; `Host::of(ui)` responde; `unsafe` = 0 em `src/`; Tab/F6/Esc/F10/⌘Q chegam pelo runtime |
| P0.4 | lead | app | Dividir `app.rs` (1570 linhas) e `actions.rs` (744) em `app/state/*.rs` + sub-estruturas por área; `ui.rs` só chama `body()` de cada área | L | P0.3 | todas as áreas com arquivo próprio; comporta o mesmo; `selftest` verde; `ui.rs` sem lógica de área; testes verdes |
| P0.5 | app | app | Canal de controle `craft-automation`: `ui.inspect`, `ui.click/key/drag`, `ui.screenshot`, `ui.resize`, `ui.set`; `xtask screens`; estados em `docs/port/states/` | M | P0.3 | captura por método, não por env var; cliente salva `new-<estado>.png`; `--selftest shot` ainda passa |
| P0.6 | app | app | **Capturas do app antigo** para todos os estados do `INVENTORY.md` (antes de qualquer mudança visual) | M | P0.5 | `docs/port/shots/<área>/old-<estado>.png` completo; revisão humana confirmou que nada visível ficou de fora |
| P0.7 | lead | app | Portões no CI: `craft-design-lint`, conformance, clippy, `check-lockfile`, wasm | S | P0.2 | 5 jobs rodando; baseline de lint registrada (pode falhar, com número) |

## P1 — Fundação compartilhada

| ID | Área | Repo | Tarefa | Tam. | Depende | Done-when |
|---|---|---|---|---|---|---|
| P1.1 | H | app | Tema `matcraft` (seeds MATLAB, `shape` radius 0 + bevel, seção `apps.matcraft`), `sizes.json` dentro dos limites, `AppDefaults` com tema/modo/densidade, `craft-theme-store` ligado | M | P0.3 | app abre com o tema `matcraft`; troca de tema em tempo real funciona; `craft-theme check` sem erro; dumps de token gerados |
| P1.2 | H | app | Acessores de token no lugar da paleta de `widgets.rs`; apagar as `const` de cor; `raw-colour/const` = 0 no tocado | M | P1.1 | `widgets.rs` sem cor literal; lint limpo no tocado; aparência igual à do tema |
| L3 | L | craft-libs | Capacidade de pacote de ícones: glifo com geometria própria e cor por parte; documentar em `authoring.md`; trial no crate | L | W3 | um ícone de teste com 3 cores renderiza na galeria |
| P1.4 | H | app | `enum Icon` → ids do pacote `matcraft.matlab`; apagar o desenho de `icons.rs`; mapear os ~N glifos | M | L3, P1.2 | nenhum ícone desenhado em `app/src`; galeria de ícones do app confere com `old-*` |
| P1.5 | H | app | i18n: catálogo do app (`common.tsv` + palavras), tradutor no `Host`, palavras do framework herdadas; nenhuma string PT embutida nova | M | P0.3 | texturas de UI vêm do catálogo; trocar idioma repinta; nenhum `format!(...)` com palavra de UI nova |
| P1.6 | H | app | Keymap: 108 bindings → comandos com id estável; overrides para F6/F10/Esc/Tab/⌘Q/zoom; apagar `shortcuts()`; favoritos como comandos | M | P1.5 | `Key::` = 0 fora de app-only; `CommandPalette` lista os comandos; conflito de chord é erro de teste |
| P1.7 | C | app | `DialogHost` + `DialogStack` + `DialogResult<T>`; guarda de "não salvo"; roteamento de Esc/foco; apagar o roteamento próprio de diálogo | M | P0.4 | 28 `egui::Window::new` viram valores no host (mecanismo pronto, janelas migradas nas tarefas C) |
| P1.8 | G | app | Serviços no `Host`: identidade, settings (seções), arquivos, jobs; `Remembered<T>`; apagar `host-core::settings` e o `state_dirty` | M | P0.3 | settings salvam pelo `SettingsStore`; nada de thread própria para job; `host-core` sem settings |

## L — craft-libs (outro repositório, `next`)

| ID | Área | Repo | Tarefa | Tam. | Depende | Done-when |
|---|---|---|---|---|---|---|
| L1 | L | craft-libs | **Ribbon Office-style** (passo 8): spec + componente no slot superior, grupos, botões grandes/ Split/Toggle, keytips, preset office | L | W2 | story do ribbon na galeria; stories obrigatórias; conformance limpo |
| L2 | L | craft-libs | **`craft-code`**: editor (realce, folding, find) e console (REPL contínuo) | L | W4 | crate novo com `ui`, `tests/it`, stories; doc da família (passo §9.6) |
| L4 | L | craft-libs | Navegador de arquivos (árvore + lista + renomear + arrastar + menus) | M | W8 | componente registrado, stories, conformance |
| L5 | L | craft-libs | Editor de teclas de atalho (keymap editor) público | S | W10 | componente registrado, stories, conformance |

## P2 — Áreas

### A — Chrome

| ID | Repo | Tarefa | Tam. | Depende | Done-when |
|---|---|---|---|---|---|
| A1 | app | `AppShell` + barra de título + abas do topo + esqueleto do ribbon | L | L1, P0.4 | casca desenha; abas trocam; estados `default`/`aba ativa` comparados |
| A2 | app | Conteúdo do ribbon: 5 abas (Home/Plots/Apps/Editor/View), grupos, botões grandes, Split, Toggle, setas de menu | L | A1 | cada aba comparada com `old-*`; nenhum botão desenhado à mão; `MENU` por `craft-menu` |
| A3 | app | Barra de endereço (`BreadcrumbBar`) e barra de status (`Bar` + `StatusMessage`/`StatusProgress`/`StatusReadout`) | M | A2 | caminho, status do kernel, progresso e mensagem comparados |
| A4 | app | Fecho do chrome: tooltips/`Kbd`, foco visível, a11y (AccessKit) e i18n do chrome, lint limpo | S | A3 | lint 0 no chrome; AccessKit com nome em todo controle; comparação aprovada |

### B — Dock e painéis

| ID | Repo | Tarefa | Tam. | Depende | Done-when |
|---|---|---|---|---|---|
| B1 | app | Dock → `DockRoot`/`DockColumn`/`DockGroup`/`IconicColumn`/`FloatingGroup`/`SplitArea`; apagar `dock.rs` e seus testes | L | P0.4 | arrastar, soltar, flutuar, coluna icônica e redimensionar comparados; `dock.rs` deletado com motivo |
| B2 | app | Workspaces nomeados → `WorkspaceSwitcher` + `New/Edit/DeleteWorkspaceDialog`; apagar `named_layouts`/`presets` | M | B1 | criar/renomear/apagar workspace persiste no suite/store; telas comparadas |
| B3 | app | Painel Files/Current Folder (lacuna G4): árvore, lista, renomear no lugar, arrastar, menu de contexto, operações de arquivo | L | L4, B1 | navegar/criar/renomear/apagar/mover comparados; operações passam pelo `FileService` |
| B4 | app | Painel Workspace (`Table`) + editor de variável + importar/exportar `.mat` | M | B1, P1.8 | variável abre em tabela, célula edita, `.mat` importa/exporta; comparado |
| B5 | app | Command History (`List`) + favoritos + menus de contexto | S | B4 | histórico e menu comparados |
| B6 | app | Painel Tools/Search (find in files) + Add-ons | M | B5 | busca com resultados e estados vazio/erro comparados |
| B7 | app | Run and Time / Profiler (app-only sobre `Table`/`Bar`/`Progress`) | M | B6 | perfil de script comparado; undo/lint ok |
| B8 | app | Kernel Manager + diagnósticos (`Table`/`Notice`/`Prompt`) | M | B7 | lista, problemas e comando de correção comparados |
| B9 | app | Fecho da área B: a11y, i18n, lint, stories do que for app-only | S | B8 | lint 0 na área; todas as comparações aprovadas |

### C — Diálogos

| ID | Repo | Tarefa | Tam. | Depende | Done-when |
|---|---|---|---|---|---|
| C1 | app | Preferences → `PreferencesWindow`/`PreferencesPage`; apagar UI própria de settings | M | P1.7, P1.8 | preferências por página, busca e reset comparadas |
| C2 | app | Diálogos de formulário → `FormDialog`/`ParamDialog`/`PropertiesDialog`/`ReportDialog` | M | P1.7 | cada diálogo comparado; ordem de botões por plataforma |
| C3 | app | Prompts → `StandardPrompt`/`Alert`/`UnsavedChangesDialog`/`RecoveryDialog` | M | P1.7 | guarda de não salvo com "aplicar a todos" comparada |
| C4 | app | About + Report a Bug → `AboutDialog`/`BugReportDialog` | S | C3 | telas comparadas |
| C5 | app | Editor de atalhos + favoritos (lacuna G7) → componente L5 | M | L5, P1.6 | editar atalho, conflito e restaurar comparados |
| C6 | app | Fecho da área C: a11y, i18n, lint, comparações | S | C5 | lint 0; `egui::Window::new` = 0 |

### D — Documentos e editor

| ID | Repo | Tarefa | Tam. | Depende | Done-when |
|---|---|---|---|---|---|
| D1 | app | Abas de documento → `DocumentTabs`/`TabStrip`; janela de documento por viewport quando destacado | M | P0.4 | abrir/reordenar/fechar/destacar comparados |
| D2 | app | Editor sobre `craft-code` (lacuna G2): realce, folding, margem, cursor, seleção | L | L2 | editar os 6 arquivos de `testes/` comparado; undo passo único por digitação |
| D3 | app | Find/Replace → diálogo + `TextField`/`Checkbox` + marcas | M | D2 | buscar, substituir, destacar e "sem resultado" comparados |
| D4 | app | Abrir/salvar/novo + recentes (`RecentList`) + guarda de não salvo no fechar | M | D2, P1.8 | erro de disco não perde texto; recentes persistem |
| D5 | app | Execução de script (F5/F9/Ctrl+Enter, `%%`, seleção) como comandos | M | P1.6, D2 | os 3 caminhos de execução comparados; um só mecanismo |
| D6 | app | Fecho da área D: a11y do editor, i18n, lint, testes de digitação | S | D5 | lint 0; suíte de digitação verde |

### E — Console e terminal

| ID | Repo | Tarefa | Tam. | Depende | Done-when |
|---|---|---|---|---|---|
| E1 | app | Command Window (app-only sobre componentes + `List`/texto): eco, prompt, erro, resultado, `clc`/`clear` | L | L2 | bloco multi-linha, erro, resultado e histórico comparados |
| E2 | app | Visão do terminal: grade, seleção, teclas, rolagem sobre `TerminalGrid` | L | P0.4 | grade e seleção comparadas; mesmo código nos dois alvos |
| E3 | app | Motor do console (PTY, arquivo de conexão, travas) como serviço do `Host` | M | P1.8 | abrir/fechar console sem sobra; teste de SIGTERM verde |
| E4 | app | Pedido de entrada (senha/prompt), histórico e completação como comandos | M | E1 | `input()` e Tab comparados |
| E5 | app | Fecho da área E: a11y, i18n, lint, paridade web | S | E4 | lint 0; console funciona no navegador |

### F — Figuras

| ID | Repo | Tarefa | Tam. | Depende | Done-when |
|---|---|---|---|---|---|
| F1 | app | Modelo `Fig` + integração com `Canvas` (tool host, overlays) | L | P0.4 | abrir figura do Workspace comparado |
| F2 | app | Pintura 2D: eixos, marcas, legenda, grade, rótulos, 7 cores em `data.*` | L | F1 | 4 tipos 2D comparados com `old-*` (linha, barra, área, histograma) |
| F3 | app | 3D: `surf`, `contour`, `heatmap`, colormap, colorbar, girar | L | F2 | os 3 tipos 3D comparados |
| F4 | app | Ribbon da janela Figures (FIGURE/FORMAT/TOOLS/LAYOUT) + abas de figura | L | L1, F3 | cada menu editando ao vivo, comparado |
| F5 | app | Basic Fitting + Data Statistics → `ParamDialog`/`Table` | M | F4 | ajuste e estatísticas comparados |
| F6 | app | Renderizadores do kernel (matplotlib/CairoMakie/Plots.jl/R) + fluxo de biblioteca ausente | M | F1 | PNG do kernel aparece; oferta de instalar comparada |
| F7 | app | Figura interativa (Plotly): webview/iframe por `craft-window`/`craft-web-api` | M | F6 | cena WebGL gira no desktop e no navegador |
| F8 | app | Exportar PNG/SVG/PDF por `craft-print`/`craft-pdf` | M | F4 | 3 formatos exportados e reabertos |
| F9 | app | Fecho da área F: apagar `chart.rs` (dobrado em F2), a11y, i18n, lint | M | F8 | `chart.rs` deletado com motivo; lint 0 |

### G — Serviços

| ID | Repo | Tarefa | Tam. | Depende | Done-when |
|---|---|---|---|---|---|
| G1 | app | Sessão de kernel como serviço do `Host` em `Jobs`; `Bridge`/`WebSession` sobre o mesmo contrato | L | P1.8 | iniciar, executar, interromper, reiniciar comparados; kernel órfão = 0 |
| G2 | app | Plataforma → `craft-platform`/`craft-dialogs` (diálogos nativos, ambiente, links) | M | P1.8 | abrir/salvar nativo e "abrir no navegador" comparados |
| G3 | app | Web/wasm: `craft-web-api`/`PageApi`; decidir o destino de `matcraft-serve` (G9) e registrar | L | G2 | paridade de recursos no navegador; diferenças de `cfg` documentadas |
| G4 | app | `-batch`, `-sd`, `-r`, `-logfile` e `--selftest` sobre o canal de controle (R9) | M | P0.5, G1 | os 5 códigos de saída do `-batch` verdes; `--screenshot` antigo removido |
| G5 | app | Webview interativo (wry) → `craft-window`; remover `unsafe` de X11 | M | G2, F7 | Plotly abre em janela filha; `unsafe` = 0 |
| G6 | app | Motor de PTY do terminal como serviço de plataforma | M | E3 | terminal sobrevive a resize e a SIGTERM |

## P3 — Integração

| ID | Área | Tarefa | Tam. | Depende | Done-when |
|---|---|---|---|---|---|
| I1 | lead | Repin final + suíte inteira + conformance | M | todas | `cargo test --workspace` verde; `check-lockfile` verde |
| I2 | G | Cada plataforma: Linux X11, Wayland, macOS, Windows, wasm | M | I1 | build e execução em cada uma; comportamento de plataforma conferido a olho |
| I3 | lead | Revisão de todas as comparações + decisões registradas | M | I1 | nenhuma diferença sem decisão escrita |
| I4 | lead | Auditoria de sobras: `Color32::from_rgb`, `egui::Window::new`, `Key::`, `use super::*`, `unsafe`, `dock.rs`, `icons.rs`, `widgets.rs` | M | I2 | contadores da §7 do PLAN zerados (fora de app-only justificado) |
| I5 | lead | Docs: README, `COMO_RODAR.md`, `MECHANICS.md`, `NOTICE` (MIT/Apache da craft-libs), AGPL | S | I4 | docs descrevem o app novo; aviso de licença correto |
