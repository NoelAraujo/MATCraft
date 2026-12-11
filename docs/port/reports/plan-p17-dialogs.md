# Plano P1.7 — janelas `egui` → `DialogHost` (agente G3)

Levantamento feito em 2026-12-11 sobre a árvore de trabalho. **Outros agentes estavam editando
`menus.rs` e `figures_window.rs` ao mesmo tempo**: as linhas abaixo foram conferidas por último
logo antes da escrita, mas podem ter se deslocado. Cite pela função quando a linha não bater.

Framework: checkout fixado `~/.cargo/git/checkouts/craft-libs-d830b991a08c6c3d/bd74360`
(referências `crates/...` abaixo são relativas a ele). O app liga `craft` com
`features = ["ui", "window", "keymap", "automation", "tracked"]` (`app/Cargo.toml:38`). A árvore de
diálogos chega por `craft::ui::dialog` (= `craft_ui_panels::dialog`, reexportado em
`crates/ui-canvas/src/lib.rs:33-43`) e `craft::ui::patterns::form_dialogs`.

Este plano substitui o inventário de `dialogs-audit.md`, que ficou velho: o Property Inspector já
não é janela (D37; hoje é o painel lateral em `figures_window.rs:995`) e os agentes E4 passaram 15
janelas para os auxiliares `dialog_window`/`centered_dialog` (`menus.rs:10-16`).

## 0. Contagem — o número de hoje não mede a P1.7

| O quê | Quantos | Observação |
|---|---|---|
| `egui::Window::new` literal em `app/src` | **13** | é o que `xtask hygiene` conta (`app/xtask/src/main.rs:178`); inclui a definição do auxiliar `menus.rs:11` |
| Chamadas a `dialog_window(` / `centered_dialog(` | **15** | invisíveis ao contador |
| **Janelas reais** (12 literais fora do auxiliar + 15 pelo auxiliar) | **27** | é o inventário da §1 |
| `egui::Modal::new` | **10** | também invisíveis ao contador; são prompts (§1.B) |
| Linha de base `janela egui` | 28 | `docs/port/hygiene.baseline.tsv:5`; está velha |

Consequência: o portão do hygiene só falha acima de 28, e o código real está em 13. Dá para
reintroduzir 15 janelas literais sem ninguém ver, e a migração de qualquer janela que passe pelo
auxiliar **não muda o número**. Ver onda 0.

## 1. Inventário

Tipos: **I** informativa (só lê e fecha), **P** prompt (decisão sem campo), **F** formulário
(campos + validação), **D** painel disfarçado de janela (superfície de trabalho, não diálogo).

### 1.A As 27 janelas

| # | Arquivo:linha | Título | Tipo | Estado no app hoje | O que o Craft oferece |
|---|---|---|---|---|---|
| 1 | `app/src/app/menus.rs:969` | Sobre o MATCraft | I | `about: bool` | `AboutDialog`/`HostedAbout` (`crates/ui-patterns/src/patterns/form_dialogs/about.rs`); alternativa mais enxuta: `StandardPrompt::custom` com um botão (`crates/ui-panels/src/dialog/prompts.rs:327`) |
| 2 | `menus.rs:840` | Keyboard Shortcuts | I | `shortcut_window: bool` (`app.rs:154`) | `ReportDialog`/`HostedReport` com `ReportGroup` (`report.rs:137`, `:260`, `:290`) |
| 3 | `app/src/app/file_ops.rs:762` | Controle de versão | I | `file_view.git_output: Option<String>` | `HostedReport` com `ReportNote::code()` (`report.rs:69`) e o Copy do próprio relatório |
| 4 | `menus.rs:1066` | Kernel Manager — diagnóstico | I (com carregamento) | `diag: Option<Option<DiagnosticReport>>` (`app.rs:214`); `Some(None)` = spinner | `HostedReport` com grupos por kernel e tom (`ReportNote::new(tone, …)`, `report.rs:57`); o "carregando" não existe no relatório (ver risco R5) |
| 5 | `menus.rs:1133` | Set Path — caminho de busca (lang) | I (com carregamento) | `paths: Option<Option<Result<Vec<String>,String>>>` (`app.rs:217`) | `HostedReport` (lista só-leitura; a janela atual **não edita** paths). `PathSetting` é da C1, não serve aqui |
| 6 | `menus.rs:992` | Habilitar o Octave | I + ação | `octave_help: Option<String>` (`app.rs:216`) | `StandardPrompt::custom` + `.details(…)` (`prompts.rs:363`) com `Proceed` = "Diagnóstico de kernels", `Cancel` = "Fechar" |
| 7 | `figures_window.rs:2119` | Generate Function | I + ações | `figwin.generated: Option<String>` (`figures_window.rs:144`) | `HostedReport` com nota `code()` + Copy; "Abrir como script" não cabe no relatório → `FormDialog::footer_extra` (`form.rs:425`) num `StackDialog` do app. Roda no viewport Figures (R6) |
| 8 | `menus.rs:898` | Go To Line | F (1 campo) | `go_to_line: Option<String>` (`app.rs:163`) | `HostedParamDialog::command` (`form_dialogs/dialog.rs:1856`) com `ParamKind::Int` (`param.rs:42`) + `refuse` (`dialog.rs:2090`) para "sem script" |
| 9 | `menus.rs:875` | Save Current Layout | F (1 campo) | `layout_name: Option<String>` (`app.rs:162`) | `HostedParamDialog::command` com `ParamKind::Text` (`param.rs:139`) + `refuse_field` (`dialog.rs:2100`) para vazio/duplicado |
| 10 | `menus.rs:935` | Nova variável | F (2 campos) | `new_variable: Option<(String,String)>` (`app.rs:213`) | `HostedParamDialog::command` com dois `Text` + `refuse`/`refuse_field`; prontidão do kernel revalidada no `take` |
| 11 | `file_ops.rs:145` | Nova pasta / Novo arquivo / Renomear / Excluir permanentemente / Confirmar substituição | F (Create, Rename) + P (Delete, Replace) | `file_prompt: Option<FilePrompt>` com `operation` e `error`; erro de `start_file_prompt` reabre a janela (`file_ops.rs:169-180`) | Delete → `StandardPrompt::confirm_delete(names, count)` (`prompts.rs:305`); Replace → `StandardPrompt::replace_file` (`prompts.rs:315`); Create/Rename → `HostedParamDialog::command` com `Text` + `accept_stays_open` (`dialog.rs:1786`) + `refuse` para o erro devolvido |
| 12 | `menus.rs:1174` | Executar arquivo Octave | P (3 respostas) | `confirm_octave_run: Option<usize>` (índice em `scripts`, `app.rs:220`) | `StandardPrompt::custom` + `.button(Proceed,"Salvar e executar")`, `.button(Alternate,"Executar sem salvar")`, `Cancel` (`prompts.rs:355`); `tag` = uid do script (`PromptAnswer::take_tag`, `prompts.rs:111`) |
| 13 | `menus.rs:1213` | Salvar alterações? | P (guarda de não salvo) | `confirm_close: Option<usize>` (`app.rs:218`) + `close_queue: Vec<usize>` (`app.rs:225`) | `HostedUnsavedChangesDialog` (`unsaved.rs:115`; `UnsavedChangesDialog::new(CloseScope::Close, nome)`, `:150`; `.remaining(n)`, `:220`) + `CloseGuard<D>` (`crates/quit/src/close.rs:95`, `saved` `:166`, `save_failed` `:178`) — exige ligar a feature `quit` do `craft` (`crates/craft/Cargo.toml:862`) |
| 14 | `figures_window.rs:2483` | Export Setup | F | `figwin.export_setup: Option<(usize, ExportSetup)>` (`figures_window.rs:147`) | `HostedParamDialog` com `Int` (largura/altura/DPI), `Radio` (formato, `param.rs:83`), `Color` (`:107`), `Bool` (transparente) e `refuse` para formato indisponível. `ExportAsDialog` existe (`form_dialogs/export.rs`) mas é do mundo raster/documento: encaixe **não confirmado**. Roda no viewport Figures (R6) |
| 15 | `menus.rs:1026` | Preferences | F (aplica ao vivo) | `prefs: bool`; edita `font_size`, `line_numbers` direto e empurra `Action::SelectKernel` | `PreferencesWindow`/`PreferencesPage` (`crates/ui-patterns/src/patterns/preferences/window.rs:123`) — é a tarefa **C1**, não `DialogHost` |
| 16 | `menus.rs:674` | Favorites | F (gerenciador de lista) | `favorite_editor`, `favorite_edit_category`, `favorite_draft`, `favorites`; grava na hora (`save_state`) | `ListManager`/`HostedListManager` (`form_dialogs/list_manager.rs`) cobre nome + criar/remover; categorias e comando multilinha: encaixe **não confirmado** |
| 17 | `app/src/app/tools_panel.rs:468` | Go to File | F (busca/quick-open) | `tool_panels.quick: Option<QuickFile>` com job de busca assíncrono e cancelamento | Nada pronto: `CommandPalette` (`patterns/panels/palette.rs`) é de comandos, não de arquivos. Só como `StackDialog` próprio do app |
| 18 | `tools_panel.rs:972` | Review Replace in Files | F (revisão com seleção) | `tool_panels.replace_preview`, `preview_scan`, `apply_pending`, `preview_close_requested` | Nada pronto; `StackDialog` próprio sobre `FormDialog<Vec<ReplacementFile>>` (`form.rs:242`) |
| 19 | `figures_window.rs:2095` | Colormap Editor | F (aplica ao vivo, com `checkpoint` de undo) | `figwin.colormap_open` | `HostedParamDialog` com `Choice` + `modeless` (`dialog.rs:1794`) seria o mais próximo, mas troca "ao vivo" por OK/Cancel |
| 20 | `figures_window.rs:759` | Figures (embutida, sem viewport nativo) | D | `figwin.open`, `figure_ui`, jobs | — (superfície de trabalho; D32) |
| 21 | `figures_window.rs:791` | Figures (viewport em modo `EmbeddedWindow`) | D | idem | — |
| 22 | `figures_window.rs:833` | `in_side_viewport` (Basic Fitting / Data Statistics em viewport embutido) | D | `figwin.fitting_open`, `stats_open` | — |
| 23 | `figures_window.rs:2861` | {fig}: Basic Fitting (modo embutido) | D | `figwin.fitting_open` | — |
| 24 | `figures_window.rs:2867` | {fig}: Data Statistics (modo embutido) | D | `figwin.stats_open` | — |
| 25 | `app/src/app/profiling.rs:781` | Profiler / Benchmark Selection | D | `profile_view` (Arc<Mutex>), viewport **deferred** | — |
| 26 | `app/src/app/docs.rs:527` | editor desencaixado (nome do script) | D | `undocked`, redock | — |
| 27 | `tools_panel.rs:1375` | painel de ferramenta flutuante (Find Files / Add-Ons) | D | `ToolPlacement.floating`, `close_when_idle` | — |

Resumo: **19 diálogos** (7 I, 3 P, 9 F contando Create/Rename como F) + **8 painéis disfarçados**.

### 1.B Os 10 `egui::Modal` (fora do contador, mesma migração)

| Arquivo:linha | O quê | Tipo | Craft |
|---|---|---|---|
| `menus.rs:753` | Delete All Variables | P + "não mostrar" | `StandardPrompt::custom` + `.dont_show_again()` (`prompts.rs:384`); `PromptAnswer.skip` (`:99`) |
| `menus.rs:791` | Limpar funções e variáveis? | P | `StandardPrompt::custom` |
| `menus.rs:816` | Limpar Command Window? | P + "não perguntar" | `StandardPrompt::custom` + `.dont_show_again()` |
| `menus.rs:733` | Open more panels (picker do Workspace) | F (aplica ao vivo) | **recém-adicionado** por outro agente durante este levantamento; usa `egui::Id::unique` + `data temp` como flag. Avaliar com quem o criou antes de migrar |
| `tools_panel.rs:1282` | Instalar/Remover pacote? | P | `StandardPrompt::custom` |
| `figures_window.rs:2138` | Instalar {pacote}? (figura) | P | `StandardPrompt::custom` (viewport Figures, R6) |
| `app/src/app/octave_mat.rs:288` | .mat já existe — substituir? | P | `StandardPrompt::replace_file` |
| `octave_mat.rs:307` | Importar variáveis de .mat | F (lista de checkboxes) | `HostedParamDialog` com um `Bool` por variável, ou `StackDialog` próprio |
| `octave_mat.rs:351` | Variáveis já existem — substituir? | P | `StandardPrompt::custom`, aberto como filho (`DialogHost::open_child`, `host.rs:588`) do anterior |
| `app/src/app/file_dialog.rs:133` | seletor de arquivos web | F | não é P1.7: `FileService` / `FileListPicker` (tarefas C6/G2) |

## 2. Ordem de migração (ondas de 3–4)

Critério: primeiro o que prova o mecanismo sem tocar dado do usuário; depois formulários com
validação; o que mexe em arquivo/kernel/guarda por último; o que vive no viewport Figures numa onda
própria porque precisa de um segundo host.

**Onda 0 — mecanismo (pré-requisito, sem janela migrada).**
- Um `DialogHost` no `MATCraft`, com `run(ui)` uma vez por passo no viewport raiz, logo depois de
  `self.windows(ctx)` (`app/src/app/ui.rs:300`) e **antes** do laço de `actions` (`ui.rs:306`), para
  que o `take` de cada resultado empurre `Action`s no mesmo passo como hoje.
- Um único ponto de despacho `take_dialog_results()` com um `match` por tipo/instância/tag.
- Corrigir o contador: incluir `dialog_window(`, `centered_dialog(` e `egui::Modal::new` no
  `hygiene` (ou contar os sites de chamada) e separar os 8 painéis (D) numa linha própria
  `janela-painel`, para a P1.7 ter um número que chega a zero. Rodar `--update` da base em seguida.

**Onda 1 — informativas + o menor formulário (prova Esc/Enter/foco).**
1. Sobre o MATCraft (`menus.rs:969`)
2. Keyboard Shortcuts (`menus.rs:840`)
3. Controle de versão (`file_ops.rs:762`)
4. Go To Line (`menus.rs:898`) — primeiro `HostedParamDialog`: Enter confirma, Esc cancela, foco no campo, `refuse` quando não há script.

**Onda 2 — formulários curtos com validação.**
1. Save Current Layout (`menus.rs:875`)
2. Nova variável (`menus.rs:935`)
3. Prompt de arquivo (`file_ops.rs:145`) — as quatro operações; Delete/Replace viram `StandardPrompt`, Create/Rename `HostedParamDialog` com `accept_stays_open`.

**Onda 3 — relatórios e prompts de kernel.**
1. Kernel Manager — diagnóstico (`menus.rs:1066`)
2. Set Path (`menus.rs:1133`)
3. Habilitar o Octave (`menus.rs:992`)
4. Executar arquivo Octave (`menus.rs:1174`)
(+ fora do contador: Delete All, Limpar workspace, Limpar Command Window, pacote — `menus.rs:753`, `:791`, `:816`, `tools_panel.rs:1282`.)

**Onda 4 — guarda de "não salvo" (sozinha).**
1. Salvar alterações? (`menus.rs:1213`) com `HostedUnsavedChangesDialog` + `CloseGuard`, trocando
   `confirm_close`/`close_queue` por índices → uids. Exige a feature `quit`. Testar fechar um,
   fechar os da direita (`actions.rs:403-408`), salvar com falha e salvar no navegador (Pending).

**Onda 5 — viewport Figures (segundo host).**
1. Export Setup (`figures_window.rs:2483`)
2. Generate Function (`figures_window.rs:2119`)
(+ fora do contador: `figure_package_install`, `figures_window.rs:2138`.)

**Depois, só com decisão (não entram nas ondas):** Favorites (`menus.rs:674`), Go to File
(`tools_panel.rs:468`), Review Replace in Files (`tools_panel.rs:972`). Os três acabaram de ser
padronizados pelos E4, não têm padrão pronto no Craft e virariam `StackDialog` sob medida: valor
baixo, risco médio-alto. Ver §4.

Saldo: ondas 1–5 tiram **14** das 19 janelas-diálogo; 2 não migram (§4) e 3 ficam condicionais.

## 3. Riscos concretos

**R1 — Foco e Esc.**
- Hoje o Esc é do app: `dialog_escape` (`menus.rs:18-31`) só consome a tecla se a janela é a camada
  `Middle` visível mais alta **e não há popup aberto**. No host, Esc/fechar = `DialogResult::Cancel`
  (`crates/ui-panels/src/dialog/host.rs:23-28`) e só a camada modal do topo recebe entrada
  (`host.rs:400-435`). Conferir que um menu de contexto aberto num campo (`dialog_field`,
  `menus.rs:~105`) fecha antes do diálogo.
- Esc em dois tempos: Go to File cancela a busca antes de fechar (`tools_panel.rs:509`); Review
  Replace guarda o Esc enquanto aplica (`tools_panel.rs:977`). O host fecha no primeiro Esc — motivo
  para esses dois ficarem fora das ondas.
- Foco inicial: os prompts destrutivos focam **Cancelar** (`menus.rs:776`, `:800`, `:825`), e
  `save_choice_buttons` foca **Salvar** (`menus.rs:92`). No `StandardPrompt` o padrão (Enter) é
  `Proceed` (`prompts.rs:72`, `:173`); para "Delete All" é preciso `default_choice(Cancel)` — que
  aceite Cancel como default: **não confirmado** (a doc só diz que cai em Proceed quando a escolha
  não tem botão, `prompts.rs:293`).
- O editor não pode continuar recebendo teclas: o seletor web já faz `surrender_focus`
  (`file_dialog.rs:112-117`); conferir o mesmo para os diálogos do host abertos com o editor focado.
- Modal vs modeless: todas as 19 janelas são `egui::Window` modeless hoje (dá para clicar no editor
  com Go To Line aberto). O host abre modal por padrão; `StackDialog::modeless` (`host.rs:54`) e
  `HostedParamDialog::modeless` (`dialog.rs:1794`) existem. Decidir por janela; Keyboard Shortcuts e
  Controle de versão são de consulta e talvez devam continuar modeless.

**R2 — Guarda de "não salvo".**
- O estado é por **índice**: `confirm_close: Option<usize>` e `close_queue: Vec<usize>`
  (`app.rs:218`, `:225`), e o "fechar à direita" ordena e consome do fim (`actions.rs:406-408`,
  `app.rs:924-931`). Com o host, a resposta chega num passo posterior; qualquer mudança em `scripts`
  no meio (abrir arquivo remove o "untitled" vazio, `documents.rs:69-72`) desloca os índices. Trocar
  para uid antes de migrar.
- Três guardas leem `confirm_close.is_none()` (`documents.rs:69`, `actions.rs:403`, `:473`, `:480`):
  passam a perguntar ao host se há `HostedUnsavedChangesDialog` aberto (`host.get::<…>()`, `host.rs:886`).
- Salvar no navegador é assíncrono: `save()` devolve `false` em `Pending` (`documents.rs:113-115`)
  e o fluxo atual limpa a fila (`menus.rs:~1226-1231`) — ou seja, hoje "Salvar" ao fechar no
  navegador não fecha nada. `CloseGuard::saved`/`save_failed` modelam isso; é mudança de
  comportamento, não troca mecânica.
- `CloseGuard` exige `features = [..., "quit"]` em `app/Cargo.toml:38`; `CloseAnswer`/`CloseScope`
  já vêm por `craft::ui::dialog` sem ela.
- Fechar o app com scripts sujos: não achei guarda no viewport raiz (`on_exit` em `ui.rs:329`, nenhum
  `close_requested` no raiz) — **não confirmado** se há autosave que cubra; fora da P1.7, mas a
  `CloseScope::Quit` estaria pronta.

**R3 — Validação.**
- Hoje a razão é recalculada **a cada quadro** com estado vivo (kernel ocioso, `vars`,
  `named_layouts`) e vira botão desabilitado com hover (`dialog_button`, `menus.rs:57-64`). No host o
  diálogo é dono dos valores; o app precisa chamar `refuse`/`refuse_field` (`dialog.rs:2090`, `:2100`)
  a cada passo via `get_mut` (`host.rs:891`) **e** revalidar no `take` (o kernel pode ficar ocupado
  entre o clique e o despacho).
- `StandardPrompt` não tem "Proceed desabilitado com motivo" fora de `TrashMask.can_apply`
  (`prompts.rs:213-216`, `:489`). Delete All, Limpar workspace e pacote (`menus.rs:778`, `:803`,
  `tools_panel.rs:1288`) perdem o "Aguarde o kernel ficar disponível." — revalidar no `take` e
  avisar por toast, ou manter esses três como estão até o Craft ganhar isso.
- Erro depois do OK: o prompt de arquivo reabre com a mensagem do `start_file_prompt`
  (`file_ops.rs:169-180`); exige `accept_stays_open` + `refuse` com o texto de erro.
- Identificador de variável é ASCII simples (`menus.rs:~943-944`); não tem regra equivalente no
  Craft — continua no app.

**R4 — Ordem de botões.**
- O app já é inconsistente: `dialog_buttons` = [Confirmar, Cancelar] (`menus.rs:66-74`);
  `save_choice_buttons` = [Salvar, Não salvar, Cancelar] (`menus.rs:89-101`); prompt de arquivo =
  [Cancelar, Confirmar] (`file_ops.rs:~170-176`); Delete All = da direita para a esquerda (`menus.rs:774`).
  O `StandardPrompt` impõe a ordem da plataforma (`prompts.rs:151`) e `FormDialog` tem
  `button_places` (`form.rs:321`). Vai mudar a posição em quase todos — aceitar e atualizar capturas.
- Nada pode inferir a resposta pela posição: automação deve usar `choice`/`answer_key`
  (`prompts.rs:276`). Os textos estão em `app/i18n/pt-br.tsv`; conferir que os rótulos novos passem
  pelo catálogo.
- Quais capturas de `docs/port/shots` / `app/tests/screens.rs` mostram diálogos: **não confirmado**.

**R5 — Estado que hoje vive no app.**
- Cada janela é um `Option`/`bool` no `MATCraft` (`app.rs:153-225`) com rascunho dentro
  (`layout_name`, `go_to_line`, `new_variable`, `file_prompt`, `favorite_draft`…). No host o rascunho
  passa a ser do diálogo; o app guarda só o "o que fazer com a resposta" (tag/uid). Não manter as
  duas cópias.
- Estados de carregamento (`diag = Some(None)`, `paths = Some(None)`) não têm forma no
  `ReportDialog`. Opções: abrir o relatório só quando o resultado chega (e mostrar `JobProgress`,
  `crates/ui-panels/src/dialog/job_progress.rs`, enquanto isso), ou substituir o diálogo aberto
  com `open` do mesmo tipo (que cancela o anterior, `host.rs:415-428`).
- Uma instância por tipo: o segundo `open` de um `StandardPrompt` **cancela o primeiro** e descarta
  o resultado não lido (`host.rs:415-428`). Prompts diferentes (Delete All, Limpar, pacote, Octave)
  precisam de `instance(...)` (`prompts.rs:286`) ou `tag`, senão um derruba o outro. A cadeia
  `.mat` Choose → Replace deve usar `open_child`.
- Ganho a registrar: com o host, `open_dialogs`/`set_json_field`/`confirm_by_id` (`host.rs:803`,
  `:811`, `:732`) entram no canal de automação que o app já liga (`craft_runtime.rs:18-22`).

**R6 — Viewports.**
- `DialogHost::run` recebe um `Ui` (`host.rs:606`) e desenha no viewport dele. Os diálogos de
  figura são desenhados **dentro** do viewport Figures (`figures_window.rs:801`) e, no modo
  embutido, no raiz (`figure_dialogs_embedded`, `figures_window.rs:~2855`). Um host só no raiz
  levaria o Export Setup para a janela principal. Onda 5 precisa de um segundo `DialogHost` rodado no
  viewport Figures (e o mesmo no modo embutido), ou aceitar a mudança.
- O profiler usa viewport **deferred** com estado em `Arc<Mutex>` (`profiling.rs:771`): qualquer
  diálogo futuro lá dentro não acessa `&mut self`.

## 4. O que NÃO deve migrar

| Janela | Por quê |
|---|---|
| Os 8 painéis (§1.A #20–27): Figures ×2, `in_side_viewport`, Basic Fitting, Data Statistics, Profiler, editor desencaixado, ferramenta flutuante | São superfícies de trabalho com redock, viewport nativo vs embutido, jobs de render e fechamento que limpa recursos (`figures_window.rs:~778-786`). O `DialogHost` é uma pilha de diálogos com resultado; não tem redock nem viewport. Vão para o trabalho de janelas (D32) e devem sair do contador da P1.7 (onda 0). |
| Colormap Editor (`figures_window.rs:2095`) | Mesma razão do D37: aplica ao vivo com `figwin.checkpoint()` de undo e deixa ver a figura; virar OK/Cancel muda o comportamento. Candidato a ir para o painel do inspetor, não para o host. |
| Preferences (`menus.rs:1026`) | Aplica ao vivo e é a tarefa C1 (`PreferencesWindow`, que abre em janela própria do SO). Migrar para `DialogHost` agora seria trabalho jogado fora. |
| Property Inspector | Já saiu (D37); não é mais `egui::Window`. |
| Seletor de arquivos web (`file_dialog.rs:133`) | É C6/G2 (`FileService`/`FileListPicker`), não diálogo de app. |
| Go to File, Review Replace, Favorites (condicional) | Sem padrão no Craft (quick-open de arquivos, revisão com seleção e aplicação assíncrona, gerenciador com categorias); Esc em dois tempos e estado assíncrono; acabaram de ser padronizados pelos E4. Migrar só se a P1.7 exigir zero no contador — e então como `StackDialog` do app, com teste de Esc/Enter próprio. |
| Picker "Open more panels" (`menus.rs:733`) | Recém-criado por outro agente, aplica ao vivo; confirmar intenção com o dono antes. |

## Não confirmado (resumo)

- `default_choice(Cancel)` como botão padrão do `StandardPrompt`.
- Encaixe de `ExportAsDialog` para o Export Setup e de `ListManager` para Favorites.
- Quais capturas de tela cobrem diálogos.
- Existência de guarda/autosave ao fechar o app com scripts sujos.
- Se `tests/it/dialogs.rs` do Craft serve de modelo de teste para o app (citado em `plan-next.md:129`).
