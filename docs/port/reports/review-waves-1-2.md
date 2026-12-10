# C3: revisão das ondas 1 e 2 (A1–A5, B1–B5)

## Resume
- Passo: done
- Feito: revisão estática dos commits `782ffaf` (onda 1) e `c53423c` (onda 2), lidos por `git show`,
  conferidos contra o código em `HEAD`, `DECISIONS.md`, `PLAN.md` e o checklist local.
- Próximo: corrigir os achados **R1–R3** antes de abrir a onda C seguinte (são baratos e dois deles são
  regressão visível para o usuário).
- Bloqueio: nenhum.

## Escopo e método

- **Base revisada: `HEAD` (`c53423c`).** No momento da revisão havia trabalho de outros agentes no
  working tree (`app/src/app.rs`, `app/src/app/figures_window.rs`, `app/src/figure/axes.rs` modificados
  e `app/src/app/inspector.rs` novo — C1/C2 em andamento). Nada disso foi revisado. As linhas de
  `figures_window.rs` abaixo são as de `HEAD` (`git show HEAD:app/src/app/figures_window.rs`); os outros
  arquivos citados não estavam modificados no working tree, então a linha vale para os dois.
- **Não rodei `cargo`.** Com C1/C2 editando o working tree, um `cargo test` compilaria o WIP deles e
  não o `HEAD`; e os achados abaixo são de leitura, nenhum deles apareceria num teste. Os commits
  declaram 219 (onda 1) e 221 (onda 2) testes verdes — **não confirmado por mim**.
- Severidade: **Alta** = regressão ou promessa falsa visível; **Média** = inconsistência que vai
  morder a próxima tarefa; **Baixa** = dívida/limpeza.

## Achados

### R1 — Alta — Python e R perderam funções que funcionavam (regressão, sem decisão)

A onda 1 (A3) e a onda 2 (B2) restringiram ao Julia/Octave ações que já tinham implementação para
Python e R. Não há decisão em `DECISIONS.md` que corte Python/R, e o `README.md:3` anuncia
"Jupyter kernels (Python, Octave, Julia, R)".

| Onde | Antes | Depois |
|---|---|---|
| Menu do Workspace (`New Variable`, `Save`, `Delete`, `Refresh`, `Select…`): `app/src/app/panels.rs:619-621` | `workspace_kernel_ready(kernel)` (aceita Python/R, `app/src/app/workspace.rs:107-112`) | `&& (octave \|\| Julia)`; com Python o menu inteiro fica cinza com "Requer um kernel Julia ou Octave pronto." |
| Menu de linha da variável (Open/Save/Delete/Duplicate/Plot): `app/src/app/panels.rs:815-818` | — (novo) | mesma restrição |
| `duplicate_workspace_variables`: `app/src/app/panels.rs:878-881`, `:895-897` | — (novo) | sem ramo Python/R (`_ => {}`) |
| "Add … to Search Path" no menu da aba: `app/src/app/docs.rs:50-52` | `Lang::Python \| Lang::Julia` | só `Lang::Julia` |
| Submenu "Search Path" do Files: `app/src/app/panels.rs:460` | `Lang::Python \| Lang::Julia` | só `Lang::Julia` |
| APPS ▸ Data Cleaner: `app/src/app/ui.rs:873-874` | (tile sem ação) | só Julia |

As implementações que ficaram inalcançáveis existem e não foram tocadas: `sys.path` em
`app/src/app/file_ops.rs:532-542`; variável nova, apagar, salvar e limpar para Python/R em
`app/src/app/workspace.rs:120`, `:180`, `:229`, `:242-244`.

Inconsistências que mostram que não foi intencional:
- `app/src/app/panels.rs:289` (pedido de `search_paths` do Files) **continua** `Python | Julia`.
- HOME ▸ **Clean Data** (`app/src/app/ui.rs:595`) usa `supported` (`ui.rs:553`: qualquer linguagem
  menos `Other`), enquanto APPS ▸ **Data Cleaner** (`ui.rs:873`) dispara a **mesma** `Action::CleanVariable`
  só com Julia. Dois portões para a mesma ação.

Causa provável: o recorte "Julia/Octave" do relatório A5 (`runtime-julia-octave.md:101-104`, "Sem
proposta de suporte a Python/R neste escopo") virou condição no código.
**Correção (S, app):** voltar a usar `workspace_kernel_ready` como portão e, onde o comando é
específico de linguagem, perguntar à linguagem (ex.: `clean_variable` já devolve `return` para
`Matlab | Other`). Se o dono quiser cortar Python/R, isso é uma decisão nova (D37), não um efeito
colateral.

### R2 — Alta — Itens do menu de painel foram para um menu que nunca aparece; motivos ficaram falsos

1. A onda 1 (A3) pôs **"Close Other Panels"** e **"Maximize Frame"** em `panel_dock_menu`
   (`app/src/app/panels.rs:256-280`). Esse menu só é aberto por `dock_header` (`panels.rs:215`, menu em
   `:244-252`), e `dock_header` só é chamado por `command_window_in(ui, head = true)`
   (`app/src/app/docs.rs:660-662`). **Todos** os chamadores passam `false` (`docs.rs:344`, `docs.rs:656`).
   Ou seja, é código morto desde a B1b-3 e os itens novos não são alcançáveis.
   O checklist (A3) diz "o menu do cabeçalho já oferece flutuar/fechar outros" — **não oferece**.
2. Depois que a B1 ligou `maximize_item(true)` no `DockConfig` (`app/src/app/dock_ui.rs:67`), três
   motivos de "desabilitado" passaram a ser **falsos**:
   - `panels.rs:266-267` — "A maximização de grupo precisa ser ativada na configuração do dock." (morto, ver 1);
   - `panels.rs:676` — menu do Workspace: "O dock ainda não habilita maximização de grupo neste layout." (**alcançável**);
   - `docs.rs:161-162` — menu de aba de documento de painel: "não está disponível neste dock."
3. O próprio item da B1 está `[~]` no checklist: **não há captura** provando que o menu da aba do dock
   mostra Fechar / Fechar outras / Maximizar e que cada um funciona. O canal ainda não clica em menu
   (D34, P1.6b), então a prova depende de instrumento que não existe.

**Correção (S, app):** apagar `dock_header`/`panel_dock_menu`/`command_window_in(head)` (regra 3 do
PLAN §1: "deletar é parte da tarefa"); no menu do Workspace e no de documento, trocar o "Maximize"
desabilitado por um item que emita o mesmo pedido do dock, ou removê-lo (o dock já oferece). Registrar
que a prova do menu do dock espera `ui.click` em menu.

### R3 — Média/Alta — O modelo do inspetor (B3) cria uma segunda fonte para limite, escala e legenda

`InspectorProps` (`app/src/figure/model.rs:579-659`, campo `Fig::inspector` em `:686`) é bem
desenhado isoladamente (serde, `default`, ida-e-volta testada em `app/src/figure/export.rs:146-231`),
mas duplica estado que o `Fig` já tem e que os renderizadores **já leem**:

| Conceito | Já existia (lido pelos renderers) | Novo (lido por ninguém) |
|---|---|---|
| Limites X/Y | `Fig::view: Option<[f64;4]>` (`model.rs:704`), escrito pelo Property Inspector atual (`figures_window.rs:2044-2052` em `HEAD`) e lido pelo codegen (`app/src/figure/codegen.rs:227`) | `inspector.x_axis.limits` / `y_axis.limits` |
| Escala log | `FigKind::Semilogx/Semilogy/Loglog` (`model.rs:22-24`), lido por `codegen.rs:101-103`, `:472-474`, `:612-614` e `cairo_makie.rs:66` | `inspector.*.scale` |
| Legenda | `Fig::legend: bool` (`model.rs:684`), lido por `codegen.rs:21`, `:175`, `:555`, `:647` e `matplotlib.rs:32`, `:80` | `inspector.legend.{location,orientation,labels}` |
| Colorbar | `Fig::colorbar: bool` (`model.rs:685`) | `inspector.colorbar` |

`rg inspector app/src` em `HEAD` só encontra `model.rs` e `export.rs`: **nenhum** renderizador (Rust
`paint.rs`, Plotly/`codegen.rs`, Matplotlib, CairoMakie, Plots.jl/R) lê os campos novos. Hoje isso é
inofensivo (nada quebra — o commit diz a verdade em "não quebrar os renderizadores"). O risco é o
próximo passo: quando C1/C2 aplicarem `inspector.*` só no desenho Rust, a mesma figura vai sair
**diferente** no Plotly/Matplotlib/Makie/R e no "Generate Function"/painel de código, e haverá dois
lugares para "XLim". Isso fere a regra 2 do `PLAN.md` §1 ("um mecanismo por conceito").

Mais dois pontos do mesmo commit:
- `export.rs:92-93`: `serde_json::from_value(inspector).ok()?` faz **a figura inteira** falhar ao
  carregar se o bloco `inspector` tiver um valor desconhecido (ex.: uma variante nova de
  `LegendLocation` gravada por uma versão futura) ou `null`. O resto do `from_json` é tolerante
  (`b(...)`/`s(...)` com default); este campo deveria ser também (`.unwrap_or_default()` + aviso).
- `export.rs:57`: o `"version": 1` não mudou com o campo novo. Uma versão antiga do app abre o
  arquivo, descarta `inspector` e, se salvar, apaga as escolhas do usuário — sem aviso.

**Correção (S/M, app, antes de C1/C2 fecharem):** escolher **uma** fonte por conceito (sugestão:
`inspector` vira a fonte; `view` passa a ser derivado ou é migrado no `from_json`; `FigKind::Semilog*`
vira só "tipo de criação" que inicializa `scale`), e uma tabela de capacidade por renderer para a UI
habilitar só o que o renderer atual honra (o checklist §4 já pede isso; `runtime-julia-octave.md`
tem o levantamento).

### R4 — Média — APPS/VIEW/EDITOR ainda têm botões habilitados sem ação ou desabilitados sem motivo

A B2 está `[x]`, mas no mesmo arquivo ficaram:

| Linha (`app/src/app/ui.rs`) | Controle | Estado |
|---|---|---|
| `865-867` | APPS ▸ Design App / Get More Apps / Install App | **habilitados, sem ação** (`let _ =`) |
| `1127` | VIEW ▸ Spelling | **habilitado e desenhado como ativo**, sem ação |
| `1130` | VIEW ▸ Outline | **habilitado, sem ação** |
| `1121-1124` | VIEW ▸ Code Folding (Expand/Collapse/All) | desabilitado **sem motivo** — e o editor tem dobramento (`editor::folding`, usado em `docs.rs`) |
| `1041-1042` | EDITOR ▸ Code Issues / Debugger | desabilitados **sem motivo** |

Pré-existente, mas da mesma família: `app/src/app/menus.rs:313-315` ("Insert fi/numerictype/fimath
constructor…") são itens **habilitados com ação `None`**.

O menu `New ▸ App` (`menus.rs:118`) leva à aba APPS, onde "Design App" é o no-op acima: uma
promessa falsa encadeada.

### R5 — Média — Tooltip de motivo que nunca aparece (`System Object`)

`app/src/app/menus.rs:113-114`: `ui.add_enabled(false, Button::new("System Object")).on_hover_text(…)`.
No egui do fork (`c455004`), `on_hover_text` usa `Tooltip::for_enabled`, que só abre com
`response.enabled()` (`~/.cargo/git/checkouts/egui-…/c455004/crates/egui/src/containers/tooltip.rs:54-58`).
Num widget desabilitado o motivo **nunca** é mostrado; tem de ser `on_disabled_hover_text`.
(Os templates logo acima, `menus.rs:102-110`, funcionam porque `widgets::menu_item` não desabilita o
widget, só troca o `Sense` para `hover` — `app/src/widgets.rs:218`.)
Conferido: `ui.rs:1015` e `ui.rs:1031-1032` usam o mesmo `on_hover_text`, mas lá funciona, porque
`small_ribbon_button` também só troca o `Sense` (`app/src/widgets.rs:93`). O bug é só onde o widget
é desabilitado de verdade (`add_enabled(false, …)`/`add_enabled_ui(false, …)`).

### R6 — Média — Colunas estatísticas do Workspace oferecidas, mas sempre vazias

`app/src/app/panels.rs:712-716` cria as colunas Min/Max/Range/Mean/Median/Mode/Var/Std e o menu do
cabeçalho as oferece (`.plain_header_menu(true)`, `:743`); `panels.rs:759` preenche **todas** com
"—". O protocolo (`wire::Variable`, `app/crates/wire/src/lib.rs:121`) não traz valores, então o
commit está certo em não inventar; mas o usuário liga a coluna e não recebe nada nem um motivo. O
checklist B4 marca `[x]` "Colunas opcionais … Min, Max …" — só a **coluna** existe, o dado não.
**Decidir:** (a) esconder as 8 do menu até o `wire` trazer estatísticas (tarefa de protocolo nos 4
kernels), ou (b) mostrar o motivo no cabeçalho. `Bytes` (`:758`) é real.

### R7 — Baixa — `ui.set {focus:true}` responde "applied" mesmo quando não faz nada

`app/src/craft_runtime.rs:361` conta `set.focus.len()` como aplicado; `select_panel`
(`app/src/app/dock_ui.rs:31-34`) sai em silêncio se o painel não está no layout. Um script de
captura que pede foco num painel oculto recebe `{"applied":1}` e tira a foto errada. Ou o canal
devolve erro, ou o `focus` também abre o painel.

### R8 — Baixa — Estado de "maximizado" vive na memória temporária do egui

`app/src/app/dock_ui.rs:54-56` guarda o painel maximizado em `ui.data` temporário, chaveado por
`ui.scope_id()`: não persiste entre sessões e não está no `Workspace` (o resto do layout está). Pedir
"Maximizar" em outro painel enquanto um está maximizado **restaura** em vez de trocar
(`dock_ui.rs:84`). Se isso é o comportamento do MATLAB: **não confirmado**. Ok como está; registrar.

### R9 — Baixa — Código morto deixado pelas ondas

- `app/src/app/menus.rs:305-309` (`"compare"`): o botão Compare virou desabilitado e nada mais abre
  esse menu.
- `app/src/app/menus.rs:364+` (`"apps_gallery"`): o "+" do APPS virou `egui::Popup::menu`
  (`ui.rs:903-929`) e este ramo ficou órfão, com a lista antiga dos tiles.
- `dock_header`/`panel_dock_menu`/`command_window_in(head)` (ver R2).

### R10 — Baixa — Registro e documentação

- Checklist §1 (New dividido, Project/Folder) e §3 (APPS/EDITOR/VIEW) continuam `[ ]`, embora A1/B2
  estejam `[x]` na seção de progresso. Quem ler só o topo acha que nada foi feito.
- O inventário de botão direito do A3 (de `WSBActionGroupings.xml`) só existe na mensagem do commit
  `782ffaf`; não há relatório. O B5 (`matlab-plots-and-menus.md`) cobre parte.
- `docs/port/hygiene.baseline.tsv` diz `janela egui 28`; em `HEAD` há **27** chamadas
  `egui::Window::new` em `app/src` (docs 1, figures_window 8, file_ops 2, menus 12, profiling 1,
  tools_panel 3). O `dialogs-audit.md` §Riscos já notou a diferença. A catraca não foi apertada.
- Editor (A3): "Paste" desabilitado com motivo "leitura da área de transferência não disponível"
  (`app/src/app/docs.rs:910-911`), mas Ctrl+V funciona no mesmo `TextEdit`. Se dá para disparar a colagem
  pelo menu (`ViewportCommand::RequestPaste`): **não confirmado**. Falta "Run Section" no menu, que o
  B5 recomenda (`matlab-plots-and-menus.md` §Implementar primeiro).

## O que está bom

- **A1** (New dividido): o corpo cria script, a seta abre o menu, "Project" (que duplicava "Folder")
  saiu, templates sem suporte têm motivo (`menus.rs:100-111`).
- **A2** (`ui.set focus`): sem `focus` o comportamento antigo fica, com teste
  (`app/src/commands.rs` testes `ui_set_nomes_o_layout_e_o_painel`); a correção do lead
  (`dockmodel::PANELS` em vez de `Panel::ALL`) é a certa.
- **B1** liga recursos do próprio `DockConfig` em vez de desenhar menu próprio — alinhado ao PLAN §1.
- **B2** tem motivo na maioria dos desabilitados e `Full Screen` usa a ação que já existia
  (`Action::ToggleFullscreen`, `actions.rs:468`).
- **B3** é aditivo e retrocompatível (o teste `inspector_defaults_for_legacy_figures` prova que
  `.fig` antigo carrega).
- **Renderizadores e runtime Julia/Octave:** nenhuma das ondas tocou `figure/paint*.rs`,
  `codegen.rs`, `matplotlib.rs`, `cairo_makie.rs`, `runtime.rs` ou o caminho do kernel. Risco de
  quebra **imediata**: nenhum encontrado. O risco é futuro e está em R3.
- Relatórios A4/A5/B5 marcam bem o que é evidência e o que é inferência ("não encontrado").

## Itens marcados como feitos que não estão (resumo)

| Item do checklist | Situação real | Achado |
|---|---|---|
| A3 "menu do cabeçalho já oferece flutuar/fechar outros" | menu inalcançável | R2 |
| B2 "Tiles do APPS: … ou desabilitado com motivo" | 3 botões do grupo File do APPS sem ação; Spelling/Outline/Code Folding na VIEW | R4 |
| B4 "Colunas … Min, Max, …" | colunas existem, sempre "—" | R6 |
| B3 "Não quebrar os renderizadores" | verdadeiro hoje; nenhum renderer lê o modelo | R3 |
| B1 "Provar … (captura)" | `[~]`, sem prova | R2 |
