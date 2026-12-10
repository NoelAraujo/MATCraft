# Mapa: cada parte → o que ela vira

Formato do §4 do porting. Uma seção por tarefa de [`TASKS.md`](TASKS.md); as partes vêm do [`INVENTORY.md`](INVENTORY.md).

| Campo | Valores |
|---|---|
| **Fit** | `direct` (usar como está) · `needs props` (falta opção; listar) · `missing component` (descrever) · `app-only` (fica no app, feito de componentes do framework) |
| **Gaps** | Mudanças necessárias no framework, cada uma uma tarefa `L-` em `next` |
| **Glue** | O que o app continua fazendo: comandos que envia, estado que possui, settings que salva |
| **Testes** | Por arquivo: `delete` / `table` / `keep` / `new` |
| **Tam.** | S / M / L (chamadas de agente) |

---

## Fundação

| Tarefa | Partes | Framework | Fit | Gaps | Glue do app | Testes | Deps | Tam. |
|---|---|---|---|---|---|---|---|---|
| P0.4 | A1, A2 | `AppShell`, `ShellRegion`; estado em sub-estruturas | direct + refactor | — | a divisão de `MATCraft` em `*State` é pré-requisito de tudo | `app.rs`: keep (0 testes hoje; os ids de `Action` sobrevivem) | P0.3 | L |
| P1.1 | A17, A2 | `Tokens`, `ThemeDef`, `SuiteChoice`, `AppDefaults`, `AppSizes` | direct | G8 (limites do validador de `sizes.json`) | tema `matcraft` (seeds MATLAB, `shape` radius 0 + bevel, `apps.matcraft`); densidade default; persistência da escolha | `widgets.rs`: delete (paleta); `Saved`: keep (o que persiste vira settings) | P0.3 | M |
| P1.2 | A17 | `craft_ui::style`, `Tokens::of(ui)` | direct | — | nenhum: só a troca de leitura | `widgets.rs`: delete | P1.1 | M |
| P1.3/P1.4 | A16 | `Icon`, `icon_pack` | needs props | **G3** (glifo multicolor + geometria própria no contrato do pacote) | lista de glifos do app (nomes semânticos), mapa extensão→ícone de arquivo | `icons.rs`: delete (desenho); `FileKind::of`: keep | L3 | M |
| P1.5 | todas | `craft-i18n` (`common.tsv`), tradutor no `Host` | direct | — | catálogo de palavras do app; `lang.rs` (prompt, extensão, keywords) é dado, não UI | strings PT embutidas: delete (viram catálogo) | P0.3 | M |
| P1.6 | A5, C5 | `craft-keymap`, `craft-menu`, `CommandPalette` | direct | — | tabela comando→id (`Action` → comandos); overrides do app; favoritos | `ui.rs:397–518`: table (vira tabela de comandos) | P1.5 | M |
| P1.7 | C2, C3, C9 | `DialogHost`, `DialogStack`, `DialogResult<T>`, `UnsavedChangesDialog` | direct | — | quais diálogos existem e o que cada resultado faz | `menus.rs` (janelas): delete | P0.4 | M |
| P1.8 | G2, G6, G7, G26, G27 | `craft-host` (`Host`), `SettingsStore`, `ProjectFs`, `Jobs`/`JobQueue` | direct | — | seções de settings, chaves salvas, comandos de arquivo | `host-core/settings.rs`: delete; `host-core` (fs/host): delete | P0.3 | M |

---

## A — Chrome

| Tarefa | Partes | Framework | Fit | Gaps | Glue do app | Testes | Deps | Tam. |
|---|---|---|---|---|---|---|---|---|
| A1 | A1, A2, A3 | `AppShell`, `ShellRegion`, `TitleBar` (se a moldura for desenhada) | missing component (slot do ribbon) | **G1** | ordem da casca, slot do ribbon, viewports de painel | `ui.rs:62–380`: delete | L1, P0.4 | L |
| A2 | A4, A7–A13 | `Button`, `IconButton`, `SplitButton`, `ToggleButton`, `Segmented`, `Bar`, `BarItems`, `Menu`, `MenuBar` | missing component (ribbon) + needs props (botão grande de 2 linhas) | **G1**, G8 | os 5 grupos do MATLAB e o conteúdo de cada um; `enabled` por estado do kernel | `ui.rs:618–1152`: table (estado→habilitado); `widgets.rs:20–191`: delete | A1 | L |
| A3 | A14, A15 | `BreadcrumbBar`, `Bar`, `StatusMessage`, `StatusProgress`, `StatusReadout` | direct | — | segmentos do caminho, Ln/Col, linguagem, LF, UTF-8, zoom do editor | `panels.rs:8–180`: delete | A2 | M |
| A5 | A6, A17, A18 | `Menu`/`Popover` (estado aberto é do framework) | direct | — | nada: o estado do menu deixa de ser campo | `ui.rs:520–527`: delete; `look.rs`: delete | A3 | S |

---

## B — Dock e painéis

| Tarefa | Partes | Framework | Fit | Gaps | Glue do app | Testes | Deps | Tam. |
|---|---|---|---|---|---|---|---|---|
| B1 | B1, B2, B3, B13 | `DockRoot`, `DockColumn`, `DockGroup`, `IconicColumn`, `FloatingGroup`, `SplitArea`, `Splitter`, `GroupGrip`, `Panel`, `TitleRow`, `PaneArea`, `PaneFrame` | direct | — | quais painéis existem, em que zona começam, presets nomeados | `dock.rs`: delete + `keep` do modelo (mover/ocultar/presets); `panels.rs:183–397`: table | P0.4 | L |
| B2 | B2 (workspaces) | `WorkspaceSwitcher`, `New/Edit/DeleteWorkspaceDialog`, `SectionLayout` | direct | — | nomes e conteúdo dos workspaces do MATLAB | `named_layouts`/`presets`: delete | B1 | M |
| B3 | B5, B12 | Árvore + lista + renomear + arrastar | missing component | **G4** | raiz do projeto, operações, ordenação, ícone por extensão | `panels.rs:399–693`: table; `file_ops.rs`: table | L4, B1 | L |
| B4 | B6, C16 | `Table` | needs props (edição de célula, tipos mistos) | — | colunas Name/Size/Bytes/Class, menu de plot por tipo, import/export `.mat` | `panels.rs:695–956`: keep; `octave_mat.rs`: keep | B1, P1.8 | M |
| B5 | B7 | `List`, `ListRow` | direct | — | busca, duplo clique reexecuta, marca | `panels.rs:958–1044`: table | B4 | S |
| B6 | B8, B9, B11 | `TextField`, `List`/`Table`, `Popover`, `Grid`, `Checkbox` | direct + needs props (filtros em grelha) | — | presets de busca, substituir, exportar | `tools_panel.rs:488–767`: keep (motor); UI: new | B5 | M |
| B7 | B14–B16 | `ViewportWindow`/`FullWindowDialog`, `Table`, barras; ribbon depende de G1 | app-only (flame graph) | **G1** (ribbon do profiler) | modelo de perfil, amostras, benchmark | `profiling.rs`: keep; `profiling_view.rs`: keep (testes headless são modelo a copiar) | B6 | M |
| B8 | C5, C11 (Kernel Manager) | `Table`/`List`, `Notice`, `Prompt` | direct | — | diagnóstico por kernelspec, comando que corrige | `menus.rs:830–920`: delete → new | B7 | M |
| B9 | B4 | `ToolRail`, `ToolbarDrawer`, `FlyoutButton` | needs props (grupos arrastáveis) | — | grupos, ordem, largura | `tools_panel.rs:312–416`: table | B8 | S |

---

## C — Diálogos e menus

| Tarefa | Partes | Framework | Fit | Gaps | Glue do app | Testes | Deps | Tam. |
|---|---|---|---|---|---|---|---|---|
| C1 | C8 | `PreferencesWindow`, `PreferencesPage`, `PathSetting` | direct | — | páginas: fonte, números de linha, kernel; `Remembered<T>` | `menus.rs:799–829`: keep | P1.7, P1.8 | M |
| C2 | C1, C2, C3, C4, C10, C16 | `MenuItem` (com detail line), `Menu`, `MenuBar`, `FormDialog`, `ParamDialog`, `PropertiesDialog`, `ReportDialog` | direct | — | 22 menus → lista de comandos; larguras; separadores | `menus.rs:53–529`: table; `menus.rs:10–50`: delete | P1.7 | M |
| C3 | C9, C14 | `Prompt`, `StandardPrompt`, `Alert`, `UnsavedChangesDialog`, `RecoveryDialog` | direct | — | textos e consequências (Julia = restart, "não perguntar de novo") | `menus.rs:569–647`: keep; `file_ops.rs:133–181`: keep | P1.7 | M |
| C4 | C11 (About, Keyboard Shortcuts) | `AboutDialog`, `BugReportDialog` | direct | — | créditos, lista de atalhos gerada do keymap | `menus.rs:648–669, 747–798`: delete | C3 | S |
| C5 | C12, C11 (atalhos) | `ListManager`, `Menu` com filtro, editor de keymap | needs props | **G7** | categorias de favoritos, validação de chord, restaurar padrão | `menus.rs:173–198, 531–566`: keep | L5, P1.6 | M |
| C6 | C13, C15 | `craft-dialogs`/plataforma, `Menu`, `PanelMenu` | direct | — | caminho relativo à raiz, operações de arquivo, git | `file_dialog.rs`: delete; `file_ops.rs:654–770`: table | C5 | S |

---

## D — Documentos e editor

| Tarefa | Partes | Framework | Fit | Gaps | Glue do app | Testes | Deps | Tam. |
|---|---|---|---|---|---|---|---|---|
| D1 | D9, D10, D11, D12, D13, D14 | `DocumentTabs`, `TabStrip`, `Tab`, `DocumentWindow`, `ViewportWindow`, `Menu` | direct | — | **um** modelo de abas (hoje há três); ordem, arrastar, menu | `docs.rs:210–487`: delete → table | P0.4 | M |
| D2 | D1, D2, D5, D6, D7, D20 | `craft-code` (editor) | missing component | **G2** | realce por linguagem (4), folding, `%%`, occurrences, find highlight | `editor.rs`: table; `folding.rs`: keep; `docs.rs:740–995`: keep | L2 | L |
| D3 | D18, D19 | `TextField`, `Checkbox`, `Button`, `Bar` | direct | — | regex, case, whole word, escopo na seleção, `${1}` | `editor_find.rs:217–321`: table; motor: keep | D2 | M |
| D4 | D17, D15 | `FileService`, `RecentList`, `StartScreen` | direct | — | recentes, `dirty`, linguagem por extensão, `.fig` vira Figure | `documents.rs`: new | D2, P1.8 | M |
| D5 | D21, D22, D23 | comandos do keymap + `Jobs` | direct | — | três caminhos de execução → **um**; ecos `% executando`; histórico | `script_execution.rs:485–613`: keep (8) + new | P1.6, D2 | M |
| D6 | D3, D4, D16, D24, D25 | comportamentos de edição (`craft_behavior::typing`) | app-only | — | seção `%%`, recuo por linguagem, plano Octave, parser de assinatura | `editor.rs:238–363`: new; `script_execution.rs:6–431`: keep | D5 | S |
| D7 | D8 | `Bar`, `ZoomField`, `Segmented` | direct | — | zoom do editor é setting salvo | `docs.rs:489–528, 718–738`: keep | D6 | S |

---

## E — Command Window, console e terminal

| Tarefa | Partes | Framework | Fit | Gaps | Glue do app | Testes | Deps | Tam. |
|---|---|---|---|---|---|---|---|---|
| E1 | E1, E2, E5, E8, E11 | `craft-code` (console) | missing component | **G2** | continuidade MATLAB-Jupyter, `clc`/`clear`, eco, `input()` | `docs.rs:604–688`: table; `repl.rs`: keep | L2 | L |
| E2 | E3, E4, E7, E12–E15 | grade de terminal | missing component | **G6** | emulador, seleção, teclas xterm, retratos/diffs | `terminal/view.rs`: keep + table | P0.4 | L |
| E3 | E16 | `Jobs`, serviço de processo | rewrite-on-host | — | pasta privada 0700, trava, arquivo de conexão, sweep, Flatpak | `console.rs`: keep | P1.8 | M |
| E4 | E9, E10 | `Select`/`PopupList` + keymap | direct | — | histórico ↑/↓, Tab recuo, completação por sugestão | `repl.rs:247–347`: table | E1 | M |
| E5 | E6, E17 | `DocumentTabs`, `NoticeCenter` | direct | — | REPL remoto, avisos | `consoletest.rs`: keep; `terminal_panel.rs`: keep | E4 | S |

---

## F — Figuras, gráficos e canvas

| Tarefa | Partes | Framework | Fit | Gaps | Glue do app | Testes | Deps | Tam. |
|---|---|---|---|---|---|---|---|---|
| F1 | F1, F2, F15, F19, F32 | `ViewportWindow`, `CanvasPanel`, `Stack`/`Row`, `Picture` | app-only (modelo `Fig`) | — | modelo `Fig` (37 tipos), layout 840×630, `plot_area` | `model.rs`: keep | P0.4 | L |
| F2 | F33, F34 | `Canvas` + content painter | app-only | **G5** (não há componente de gráfico; último degrau do §4.6) | 2D: histograma, bar, pareto, pie, polar; eixos, ticks, legenda, grade; 7 cores em `data.*` | `paint.rs`: keep (37) | F1 | L |
| F3 | F35, F24 | `Canvas` + `GradientEditor`/`ColorRamp` | app-only + needs props | **G5** | 3D: surf, mesh, waterfal, bar3; colormap de 6 mapas | `paint_3d.rs`: keep | F2 | L |
| F4 | F3–F5, F9–F13, F17, F22 | `Bar`, `BarItems`, `Menu`, `Segmented`, `ToggleButton` | missing component (ribbon) | **G1** | FIGURE/FORMAT/TOOLS/LAYOUT e o que cada botão muda | `figures_window.rs`: table (`delete` para a arte) | L1, F3 | L |
| F5 | F26, F27 | `ParamDialog`, `Table`, `ReportDialog` | direct | — | 12 ajustes, 7 estatísticas, formatação de equação/R² | `analysis.rs`: keep; UI: new | F4 | M |
| F6 | F20, F21, F37, F38 | `Select`, `Notice`, `Prompt` | direct | — | 7 renderizadores, código por linguagem, diff para o kernel | `codegen.rs`: keep; `matplotlib.rs`: keep | F1 | M |
| F7 | F30, F31 | webview/iframe do framework | missing component | **G11** | HTML do Plotly, script ao vivo, fallback "abrir no navegador" | `interactive_view.rs`: new | F6 | M |
| F8 | F28, F29, F40 | `ExportAsDialog`, `FileService`, `craft-print`, `craft-pdf`, `FormDialog` | direct | — | FIG em JSON, PNG/SVG/PDF, clipboard, `.mat` | `export.rs`: keep; `svg.rs`: keep | F4 | M |
| F9 | F6–F8, F16, F18, F23, F25, F39, F41 | `Inspector`, campos, `SelectableText` | direct + app-only | — | Inspector Axes/Line, edição inline, Generate Function | `chart.rs`: **delete**; `plotlog.rs`: **delete**; `figures_window.rs`: keep | F8 | M |

---

## G — Serviços

| Tarefa | Partes | Framework | Fit | Gaps | Glue do app | Testes | Deps | Tam. |
|---|---|---|---|---|---|---|---|---|
| G1 | G1, G2, G3, G4, G25 | `Host` + `Jobs`/`JobQueue` | rewrite-on-host | — | `kernel-core` inteiro (ZeroMQ, lifecycle, launcher, spec, sandbox); interpretação de `UiEvent` | `kernel-core`: keep (20); `runtime.rs`: keep (3) | P1.8 | L |
| G2 | G6, G7, G8 | `craft-platform`, `craft-dialogs` | replace-with-framework | — | raiz do projeto, ambiente, links | `native.rs`: table | P1.8 | M |
| G3 | G9–G14, G30, G31 | `craft-web-api` (`PageApi`), `craft-web-host` | needs props / dúvida | **G9** (servidor com credencial, cookie, CSP) | autenticação, rate limit, PTY remoto, paridade wasm | `serve.rs`: table (15); `serve/boot.rs`: delete (10) | G2 | L |
| G4 | G15, G16, G29 | `craft-automation` | direct | — | `-batch` (5 códigos), `-sd`, `-r`, `-logfile`, `--selftest` | `batch.rs`: table; `lib.rs`: table | P0.5, G1 | M |
| G5 | G20 | `craft-window` | replace-with-framework | **G11** (canvas com webview) | webview X11 do Plotly, captura por janela | `interactive.rs`: delete | G2, F7 | M |
| G6 | G18, G19, G21, G23, G24, G26 | `Jobs` para o PTY; resto app-only | rewrite-on-host + app-only | — | motor de terminal como job; `lang.rs`, `wire` (contrato); `host-core` absorvido para introspect/diagnostics | `engine.rs`: keep (9); `wire`: keep (12); `host-core`: table | G5 | M |

---

## Resumo do mapa

| Dimensão | Valor |
|---|---|
| Partes inventariadas | 50 (A/B/C) + 25 (D) + 17 (E) + 41 (F) + 31 (G) = **164** |
| Partes `direct` | ~60 |
| Partes `needs props` | ~12 |
| Partes `missing component` | ~10, das quais **4 são lacunas de biblioteca** (G1 ribbon, G2 craft-code, G3 ícone multicolor, G4 navegador de arquivos) |
| Partes `app-only` | ~35, concentradas em figuras (F), terminal (E) e o domínio MATLAB (D/E/F) |
| Testes `delete` | ~25 arquivos/partes |
| Testes `keep` | ~40 (domínio: figuras, análise, REPL, Octave, kernel) |

O que o mapa diz em uma frase: **o app perde a infraestrutura de UI (chrome, dock, diálogos, menus, keymap, tokens, ícones) e mantém o domínio** (Jupyter, figura MATLAB, Command Window, análise numérica, Octave). As quatro lacunas de biblioteca são o caminho crítico.
