# Plano de port do MATCraft para o Craft framework

Documento mestre. Os documentos de trabalho são:

| Arquivo | Para quê |
|---|---|
| [`TASKS.md`](TASKS.md) | Fila de trabalho: uma tarefa por agente, com dependências, tamanho e *done-when* |
| [`STATUS.md`](STATUS.md) | Estado de cada tarefa: o que está em andamento, feito, bloqueado e por quê |
| [`DECISIONS.md`](DECISIONS.md) | Toda decisão do lead, com motivo e consequência (o usuário não responde perguntas) |
| [`OWNERSHIP.md`](OWNERSHIP.md) | Quem pode tocar em qual arquivo, e como evitar conflito entre agentes |
| [`AGENTS.md`](AGENTS.md) | Briefing, relatório, revisão e checklist de conclusão de uma tarefa |
| [`INVENTORY.md`](INVENTORY.md) | Toda parte visível do app, com arquivos, linhas, testes e estados |
| [`MAP.md`](MAP.md) | Para cada parte: o componente do framework, o encaixe, as lacunas e o veredito dos testes |
| `states/` | Arquivos de estado para a comparação antigo×novo de cada área |

Fontes normativas: [`craft-framework.md`](https://github.com/storytold/craft-libs/blob/main/docs/craft-framework.md) e [`porting.md`](https://github.com/storytold/craft-libs/blob/main/docs/porting.md), no repositório `craft-libs`. Onde este plano divergir delas, elas vencem.

---

## 1. O que o port exige (e não é negociável)

O porting não descreve uma adaptação leve. Cinco regras condicionam tudo o que vem abaixo:

1. **Um pin.** O app depende de `craft` por `rev` de git. O framework vive em `next`; o app fica em `main` até o port terminar, e a branch de port pina `next` por commit. Nunca uma branch móvel. (§2)
2. **Um mecanismo por conceito.** Onde o app desenha o mesmo tipo de coisa de duas maneiras, sobra uma. (§6.7)
3. **Deletar é parte da tarefa.** O código que o framework substitui sai na mesma mudança, junto com os testes marcados `delete`, cada um com uma linha de motivo. Sem código antigo ao lado do novo, sem alias depreciado. (§6.3, §9.8)
4. **Lacuna é trabalho de biblioteca.** O que falta no framework é construído em `craft-libs` `next`, antes da tarefa do app que precisa disso. Nenhum workaround no app. (§2, §9.1)
5. **Comparação com o app antigo.** Toda parte visível é capturada no app antigo e no port, no mesmo tamanho e tema, com decisão registrada para cada diferença. O app antigo é a referência visual, mas cada diferença é julgada (antigo melhor / novo melhor / ambos precisam de trabalho). (§6.4)

O §9.2 fixa o aceite de cada passo: testes verdes, stories completos, comparação de telas com decisões, design lint limpo, conformance limpo, implementação duplicada removida.

---

## 2. Fatos de partida (auditoria de 2025)

O que o app é hoje, medido no repositório, contra o que o framework exige:

| Item | Hoje | Exigido | Consequência |
|---|---|---|---|
| egui / eframe | `0.33`, crates.io, 3 alvos de dependência | fork `storytold/egui` `next`, **0.37** | Migração de API em ~44 k linhas. Tarefa isolada e bloqueante (P0.2) |
| winit | `0.30` (crates.io), feature `x11` | fork `storytold/winit` por rev | Pin casado com o do egui; `check_lockfile` no `xtask` |
| `[patch.crates-io]` | não existe | obrigatório no workspace do app | Sem ele, dois `Tokens` e dois `Ui` incompatíveis |
| Dependência do framework | nenhuma | `craft = { git, rev, features }` | Uma raiz de import, `craft::prelude::*` |
| Licença | AGPL-3.0-or-later | craft-libs é `MIT OR Apache-2.0` | Compatível: MIT/Apache pode entrar em obra AGPL. Manter o NOTICE e o aviso de fonte |
| MSRV / edição | sem `rust-version`, edição 2021 | `rust-version = "1.95"`, edição 2024 | O app pode ficar em 2021, mas o toolchain sobe para 1.95 |
| Lints de workspace | ausentes | `unsafe_code = "forbid"`, `cognitive_complexity = "deny"`, `too_many_arguments = "deny"`, `wildcard_imports = "deny"` | `unsafe` em 3 arquivos do app e `use super::*` em vários módulos precisam sair |
| Cores | 192 `Color32::from_rgb` + paleta em `widgets.rs` | só tokens | Varredura por área (P1.2) |
| Tamanhos | literais no ponto de chamada | papéis (`size.*`, `space.*`) + `sizes.json` | Idem |
| Ícones | `icons.rs`, 1009 linhas desenhando formas | pacote de ícones (`icon_pack`) | P1.3/P1.4 |
| Diálogos | 28 `egui::Window::new` | `DialogHost` + `DialogResult<T>` | P1.7 e área C |
| Atalhos | 108 `Key::`, tabela própria, favoritos editáveis | `craft-keymap`/`craft-menu`, F6/F10/Esc/⌘Q do runtime | P1.6 |
| Dock | `dock.rs`, zonas/presets próprios | `craft-ui-panels` (dock, colunas icônicas, flyouts, workspaces) | Área B |
| Acessibilidade | ausente | AccessKit, foco visível, RTL, movimento reduzido (§7.1) | Fatia em cada área + gate |
| Tradução | strings PT embutidas | catálogo `craft-i18n` | P1.5 + fatia em cada área |
| Undo | só na janela Figures | `EditEvent` begin/update/commit/cancel/set, pilha do app | Áreas D e F |
| Serviços | `host-core` (Host, settings, fs) + tokio próprio | `craft-host` (identidade, i18n, settings, comandos, arquivos, jobs) | P1.8 e área G |
| Automação | `--screenshot`, `--selftest`, `MATCRAFT_*` | `craft-automation` (métodos `ui.*`, fila, capturas) | P0.5 — é pré-requisito da comparação |
| Testes | 245 | suíte compartilhada por crate (`tests/it`), stories, conformance | Área H e gate de integração |

### O que já existe no craft-libs e serve ao MATCraft

Levantado no `Cargo.toml` e no índice de componentes do framework:

- `craft_ui_widgets::table::view::Table` — painel Workspace / Command History / variáveis.
- `craft_ui_widgets::list::view::List` — histórico, arquivos recentes, diagnósticos.
- `craft_ui_panels::docking::*` (`DockRoot`, `DockColumn`, `DockGroup`, `IconicColumn`, `FloatingGroup`, `SplitArea`) — o dock inteiro.
- `craft_ui_panels::dialog::*` (`Dialog`, `DialogFrame`, `Prompt`, `Alert`, `StandardPrompt`, `UnsavedChangesDialog`, `RecoveryDialog`) — diálogos.
- `craft_ui_patterns::patterns::preferences::{window,page}` — janela de preferências.
- `craft_ui_patterns::patterns::form_dialogs::*` (`FormDialog`, `ParamDialog`, `PropertiesDialog`, `ReportDialog`, `AboutDialog`) — diálogos de formulário.
- `craft_ui_widgets::bars::{bar, items, status, status_readout, breadcrumb}` — barras.
- `craft_ui_widgets::tabs::{strip, document}` — abas de documento.
- `craft_ui_shell::shell::{app_shell, document_window, viewport_window, start}` — o esqueleto da janela.
- `craft_ui_canvas::canvas` — canvas com tool host, overlays, réguas.
- `craft_behavior::{typing, editor, edit_history, value, keymap}` — o núcleo de edição e undo.
- `craft-automation`, `craft-web-api`, `craft-platform`, `craft-window`, `craft-settings`, `craft-theme-store`.

### O que não existe (lacunas de biblioteca)

| ID | Lacuna | Está em | Bloqueia |
|---|---|---|---|
| G1 | **Ribbon** Office-style no slot superior, keytips, preset office (passo 8, `planned`; só o backstage existe em `craft-menu`'s `ribbon`) | `craft-libs` `next` | Área A inteira |
| G2 | **`craft-code`**: editor de código e console (passo 8, `planned`) | `craft-libs` `next` | Área D (editor) e área E (console) |
| G3 | **Pacote de ícones multicolor**: o contrato documentado desenha traço (`stroke.icon`, 1.25/1.5 pt) e não descreve pictograma multicolor | `craft-libs` `next` | P1.4 e a fidelidade MATLAB |
| G4 | **Navegador de arquivos** (árvore + lista, renomear no lugar, arrastar, menu de contexto) — só existe `FileListPicker` de importação | `craft-libs` `next` ou app-only | Área B (painel Files) |
| G5 | **Plotador de gráficos** (eixos, séries, legenda, colorbar, 3D) — não há componente de gráfico | app-only sobre `Canvas` (último degrau da escada do §4.6) ou família nova | Área F |
| G6 | **Terminal / grade de console** — não há componente | app-only sobre painter, ou família nova | Área E |
| G7 | **Editor de atalhos / favoritos** — o keymap editor não é componente público | `craft-libs` `next` ou app-only | C5 |
| G8 | Limites do validador de `sizes.json` para a densidade do ribbon MATLAB (botões de 74 pt) | dúvida | P1.1 |
| G9 | Servidor web: `craft-web-api` é a página e o canal; não substitui um servidor axum com autenticação | dúvida | Área G |
| G10 | Undo no editor de texto (o app não tem) e no desenho de figura | app + `craft_behavior::edit_history` | Áreas D e F |
| G11 | Canvas com webview embutido (figura interativa Plotly/WGL): o `Canvas` desenha, não hospeda webview | `craft-libs` `next` (provável) | F7 |

### 2.1 Achados do inventário que mudam o plano

A varredura das 164 partes visíveis (ver [`INVENTORY.md`](INVENTORY.md)) confirmou quatro coisas que ajustam o cronograma:

1. **O ribbon existe três vezes no app**: o principal (`app/ui.rs:598–1152`), o da janela Figures (`widgets::ribbon_group`) e o do Profiler (`profiling_view.rs:302–551`, com ícones próprios). Adotar `G1` uma vez resolve os três — mas só se a tarefa A2 for escrita já pensando nos três consumidores, senão nascem três adaptações.
2. **Existem dois sistemas de arquivos** (`std::fs` em `platform/native.rs` e `serve/platform.rs`, com validação de raiz duplicada) e um terceiro nunca usado (`host_core::ProjectFs`). A tarefa P1.8 precisa apagar os três e deixar o `FileService` do framework: é a maior deleção isolada do port.
3. **`host-core` é um segundo `Host` cujas peças principais nunca são chamadas** (`Host::fs()`, `Host::settings()`, `FigureStore`). O valor real da camada são `kernel-core` (ZeroMQ/lifecycle, 20 testes) e `introspect`/`diagnostics`. Consequência: `host-core` encolhe para dois módulos app-only, e a tarefa G6 vira quase só remoção.
4. **O domínio é sólido e testado**: 58 testes de figuras, 37 de análise, 20 de kernel, 11 de REPL, 10 de Octave. Praticamente todo o `keep` do mapa está aí. É o que faz o port valer a pena: o app perde a infraestrutura de UI e mantém o que é difícil.

Contagem do mapa: ~60 partes `direct`, ~12 `needs props`, ~10 `missing component` (4 delas virando tarefa de biblioteca), ~35 `app-only`, ~25 arquivos de teste `delete` e ~40 `keep`.

---

## 3. Fases e ondas

Cinco fases. O paralelismo é limitado por **arquivo compartilhado**, não por assunto: enquanto `app.rs` e `actions.rs` forem um só arquivo, não há como dois agentes trabalharem sem conflito. Por isso a fase P0 termina dividindo-os.

| Fase | Objetivo | Paralelismo | Portão de saída |
|---|---|---|---|
| **P0** Preparação | Branch, pin, migração do egui, `craft` compilando, `app.rs` dividido, canal de controle, capturas do app antigo | 1 agente por vez, na ordem | `cargo check` nos dois alvos; capturas do app antigo completas; `xtask check-lockfile` verde |
| **P1** Fundação | Tema, tokens, ícones, i18n, keymap, diálogos como valores, settings no `Host` | 3–4 agentes (arquivos disjuntos) + 1 na `craft-libs` | Uma tela qualquer desenhada só com componentes e tokens; design lint limpo no que foi tocado |
| **P2** Áreas | Chrome, dock e painéis, diálogos, documentos/editor, console/terminal, figuras, serviços | 4–6 agentes, uma tarefa por agente | Cada área com seus estados comparados e o código antigo deletado |
| **P3** Integração | Repin, suíte inteira, cada plataforma, auditoria de sobras | 1–2 agentes + revisão humana | §9.2 completo |

### Ondas

Uma "onda" é um lote de tarefas que podem rodar ao mesmo tempo e que são mescladas juntas, seguidas de repin e suíte completa.

| Onda | Em paralelo | Tarefas | Repo | Por que juntas |
|---|---|---|---|---|
| W0 | 1 | P0.1 | app | Nada roda antes de existir branch, docs e CI |
| W1 | 1 | P0.4 | app | Divide `app.rs`/`actions.rs`; não depende do egui nem do `craft` (DECISIONS D1) |
| W2 | 1 | P0.2 | app | Migração do egui toca todos os arquivos; sozinha, e já sobre os arquivos divididos |
| W3 | 2 | P0.3 · L1 (spec do ribbon) | app · craft-libs | P0.3 mexe em Cargo/lib/app.rs; L1 é outro repositório |
| W3 | 3 | P0.4 · L1 (implementação) · L3 (capacidade de ícone) | app · craft-libs | P0.4 mexe em app.rs; as outras duas são de biblioteca |
| W4 | 4 | P0.5 · P1.1 · L2 (spec do `craft-code`) · G-service spike | app · app · craft-libs · app | Arquivos disjuntos; P0.5 é a última peça da preparação |
| W5 | 4 | P0.6 · P1.2 · P1.5 · P1.6 | app | Capturas antigas, tokens, i18n, keymap — arquivos disjuntos |
| W6 | 5 | P1.3 · P1.4 · P1.7 · P1.8 · L2 (implementação) | app · app · app · app · craft-libs | Fecha a fundação; a biblioteca corre junto |
| W7 | 6 | A1 · B1 · C1 · D1 · E1 · F1 | app | Primeiras tarefas de cada área, cada uma no seu arquivo |
| W8 | 6 | A2 · B2 · C2 · D2 · E2 · F2 | app | Segunda leva |
| W9 | 6 | A3 · B3 · C3 · D3 · E3 · F3 | app | Terceira leva |
| W10 | 6 | A4 · B4 · C4 · D4 · E4 · F4 | app | Quarta leva |
| W11 | 6 | B5 · C5 · D5 · E5 · F5 · G1 | app | Quinta leva |
| W12 | 5 | B6 · D6 · F6 · G2 · H1 | app | Sexta leva |
| W13 | 4 | B7 · F7 · G3 · H2 | app | — |
| W14 | 3 | F8 · G4 · H3 | app | — |
| W15 | 2 | F9 · G5 | app | — |
| W16 | 1 | I1 | app | Repin e suíte completa |
| W17 | 2 | I2 · I3 | app | Plataformas e revisão das comparações |
| W18 | 1 | I4 · I5 | app | Auditoria de sobras e documentação |

Regras das ondas:

- Uma onda só fecha com o repin feito e a suíte inteira verde. Falha volta para a tarefa que a causou, não para a onda.
- Tarefa de `craft-libs` que uma tarefa do app espera entra **antes** dela na fila, nunca "depois eu ajusto".
- Onda com mais de 6 agentes só se não houver arquivo compartilhado; na dúvida, quebra em duas.
- Toda onda termina com um registro de custo (tempo, chamadas, rodadas de revisão) em `docs/port/PLAN.md`, §7.

---

## 4. Regras de paralelismo

### 4.1 Regra de ouro

**Um arquivo tem um dono por onda.** A lista está em [`OWNERSHIP.md`](OWNERSHIP.md). Um agente que precisa mudar um arquivo de outro dono **para e pede**, em vez de editar. O lead aplica a mudança ou reprograma a tarefa.

### 4.2 Arquivos quentes e como deixaram de ser

| Arquivo | Problema | Solução | Quando |
|---|---|---|---|
| `app/src/app.rs` (1570 linhas, ~130 campos) | todo mundo precisa | P0.4: dividir em `app/state/*.rs` com sub-estruturas por área | antes de qualquer paralelismo real |
| `app/src/app/actions.rs` (744 linhas) | enum de ações de todas as áreas | P0.4: enum por área + despacho no arquivo da área | idem |
| `app/src/app/ui.rs` (1189 linhas) | composição do frame | dono único: área A; as outras áreas expõem `pub(super) fn body(ui)` no seu arquivo | antes da onda W7 |
| `app/src/lib.rs` | lista de `mod` | só o lead edita | sempre |
| `app/Cargo.toml` | features e deps | só P0.2/P0.3 e o lead | sempre |
| `app/src/widgets.rs`, `app/src/icons.rs` | fundação visual | P1.2/P1.4 os apagam; ninguém mais toca | W5–W6 |

### 4.3 Fluxo de uma tarefa

```
lead abre a tarefa            agente pega (1 por vez)
  TASKS.md: todo → doing        git switch -c port/<id>
                                 lê AGENTS.md + a seção do MAP.md
                                 escreve o plano (AGENTS.md §2) → lead aprova
                                 escreve, deleta, compara, testa
                                 relatório com Resume → push a cada passo
                               PR aberto → 1 revisor no fim
                                 passa → merge na branch port
                                 falha → devolve ao mesmo agente
TASKS.md: done
```

### 4.4 Revisão

- Um revisor por tarefa, no fim (não por rodada).
- O revisor lê o diff **e a última comparação antigo×novo**, e usa a checklist de `AGENTS.md` §5 (que reproduz o §6.7 do porting).
- Correção volta para o mesmo agente. Correção que reestrutura é revisada de novo.
- Mudança de framework é mesclada em `next` **antes** da branch do app que depende dela.

### 4.5 Repin

- Só o lead faz repin, uma vez por onda, para um commit de `next` que contenha as mudanças da onda.
- O repin é um PR próprio: `chore(port): repin craft to <rev>` com `Cargo.lock` e o resultado do `xtask check-lockfile`.
- Ninguém mais sobe o pin "de passagem".

---

## 5. Portões (gates)

| Portão | Comando | Quando | Quem conserta |
|---|---|---|---|
| Compila (app) | `cargo check --bin matcraft` | a cada tarefa | o agente |
| Compila (web) | `trunk build --locked` (ou `cargo check --target wasm32-unknown-unknown`) | por onda | o agente da área |
| Unidade da área | `cargo test <módulo>` | a cada tarefa | o agente |
| Suíte inteira | `cargo test --workspace` | por onda | o dono da falha |
| Design lint | `craft-design-lint check` (+ `check-clippy`, `structure`) | por tarefa no que tocou; por onda no repo | o agente |
| Conformance | suíte do framework sobre os tipos registrados | por onda | o agente |
| Stories | todo componente de biblioteca tem suas stories obrigatórias | por onda | o dono da tarefa na `craft-libs` |
| Comparação de telas | `cargo xtask screens --states docs/port/states/<área>.json` + revisão | por tarefa, revisado no fim | o agente |
| Lockfile | `cargo xtask check-lockfile` | no repin | lead |
| Resíduos do port | `cargo xtask hygiene --baseline docs/port/hygiene.baseline.tsv` | por tarefa e no CI | o agente (regera com `--update` só quando a queda é esperada) |
| Conflito de sobras | busca por `Color32::from_rgb`, `egui::Window::new`, `Key::`, `use super::*` | no fim da área | o agente |

---

## 6. Riscos e perguntas abertas

| ID | Risco | Impacto | Mitigação |
|---|---|---|---|
| R1 | egui 0.33 → 0.37 do fork + winit do fork quebra APIs em massa | Alto: bloqueia tudo | P0.2 sozinha, primeiro; sem mudança de comportamento; testes verdes antes de seguir |
| R2 | Ribbon, `craft-code` e editor de console não existem | Alto: é a cara do app | L1/L2 na `craft-libs` desde a W2; o app não começa a área A/D/E antes do spec aprovado |
| R3 | Pacote de ícones multicolor pode não caber no contrato | Médio: fidelidade MATLAB | L3 como investigação com prazo; se não couber, decidir entre ícone de traço (fiel à forma, não à cor) ou capacidade nova |
| R4 | Figuras e terminal não têm componente | Médio | app-only sobre `Canvas`/painter é o último degrau permitido do §4.6; registrar como decisão |
| R5 | Alvo web: PTY, webview e figuras interativas são nativos | Alto: o build web é diferencial | Tarefa de paridade por área; nada de `cfg` escondido sem registro |
| R6 | Root sem janela (`RootViewportMode::Windowless`) exige Wayland/EGL e quebra X11; o webview do app é X11-only | Alto | **Não adotar root sem janela**: o MATCraft tem uma janela só, então `ShellApp`/`AppShell` normal. Registrar como decisão |
| R7 | Licença | Baixo | MIT/Apache dentro de AGPL é compatível; manter NOTICE e marcar os arquivos de origem |
| R8 | Lints de workspace (`wildcard_imports`, `too_many_arguments`, `cognitive_complexity`) | Médio | Adotar aos poucos por área; `unsafe` sai em P0.3 |
| R9 | 245 testes, muitos serão deletados | Médio: perda de cobertura | Cada `delete` tem motivo escrito; `keep` reescrito no framework; o que some sem substituto vira tarefa de teste novo |
| R10 | `matcraft-serve` (axum + auth + CSP próprio) pode não ter equivalente | Médio | Manter app-only e justificar; só migrar a página/canal para `craft-web-api` |

Perguntas a levar para os donos do framework (mesmo formato das "Questions for the team" deles):

1. O contrato de pacote de ícones aceita glifo multicolor e geometria própria por ícone? Se não, qual o caminho previsto para um conjunto com a cara de um app específico?
2. O ribbon Office-style (passo 8) tem spec e data? O MATCraft é todo ribbon e seria o primeiro consumidor.
3. `craft-code` (editor + console) tem spec? O MATCraft precisa de realce por linguagem, folding, find/replace e continuidade de REPL — entra no escopo da família?
4. Limites do validador de `sizes.json`: cabe um ribbon denso (botões altos, rótulo em duas linhas, ícone 16 pt)?
5. `craft-web-api` substitui um servidor com autenticação por credencial na URL, cookie e CSP por rota? Ou o servidor continua app-only?
6. Navegador de arquivos (árvore + lista + operações) é componente de biblioteca ou app-only? A entrada diz "general data", então provavelmente biblioteca.
7. Um app pode usar `ShellApp` sem root sem janela mesmo tendo mais de uma janela (figuras destacadas, painéis flutuantes)?

---

## 7. Progresso e custo

Métricas que dizem se o port anda (atualizar ao fim de cada onda). **Números de hoje** (P0 fechada):

| Métrica | Início | Agora | Meta |
|---|---|---|---|
| Parte visível inventariada | 0 | **164** | 164 |
| Partes portadas (código sobre o framework) | 0 | runtime, tokens, i18n, comandos e o modelo do dock | todas as do MAP |
| Partes com comparação antigo×novo aprovada | 0 | 0 (o instrumento existe: P0.5/P0.6) | todas |
| `Color32::from_rgb` em `src/` (ocorrências) | 226 | **226** | 0, fora de `app-only` justificado |
| `egui::Window::new` | 28 | 28 | 0 |
| `Key::` | 120 | **106** (a P1.6 migrou 14 comandos) | só em `app-only` |
| `use super::*` | 50 | 50 | 0 |
| Arquivos com `unsafe` | 3 arquivos, 6 sítios | 6 | 0 (adapter) |
| `dock.rs`, `icons.rs`, `widgets.rs`, `look.rs`, `shot.rs` | existem | existem (todos, ainda) | deletados |
| Testes | 245 | **221 na lib** (+ as crates do workspace) | reescritos + suíte compartilhada |
| Execuções limpas da suíte (I1) | — | **5/5** nesta rodada | 0 falhas |
| Commits em `port` sobre `main` | 0 | **45** | — |
| Tarefas P0 | 0/7 | **7/7** | 7/7 |
| Tarefas P1 | 0/8 | **6/8** (P1.3/P1.4 bloqueadas por G3) | 8/8 |
| Design lint | não roda | não roda (sem o binário no grafo) | limpo |

**Nota sobre os números de cor.** A primeira medição do PLAN (192) contou *linhas* com
`Color32::from_rgb`; o `xtask hygiene` conta *ocorrências* (226). São bases diferentes — o que
importa daqui para a frente é a linha de base versionada em `docs/port/hygiene.baseline.tsv`, que
o CI compara a cada push. A queda esperada vem de: figuras (`ORDER` e amostras → `data.*`),
`icons.rs` (tinta → pacote de ícones) e `chart.rs` (deletado na F9).

Custo por onda (preencher):

| Onda | Tarefas | Chamadas de agente | Rodadas de revisão | Tempo | Observação |
|---|---|---|---|---|---|
| W0 | | | | | |
