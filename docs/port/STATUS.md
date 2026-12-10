# Estado da fila

Fonte única do que está em andamento. Atualizar ao fim de cada tarefa. Estados: `todo` · `doing` · `review` · `done` · `blocked` (dependência interna) · `blocked-externo` (depende de acesso ou de trabalho que não é nosso).

## Em andamento

| Tarefa | Agente | Branch | Nota |
|---|---|---|---|
| P1.1 | lead | `port-P1.1b` | dados prontos; ligar os `Tokens` ao `Env` raiz |

## Feitas

| Tarefa | Branch | Commit | O que ficou |
|---|---|---|---|
| P0.1 | `port` | `4ad4ba6` | `docs/port/` com 10 documentos, `xtask` (sem deps), `.cargo/config.toml` com `jobs = 2`, `.github/workflows/port.yml` |
| screens | `port-screens` | (este) | `xtask screens` conduz a captura; sem segundo caminho para abrir o app |
| B1 (fecho) | `port` (direto: sem branch de tarefa) | docs da B1 + D33 + dedupe do DECISIONS; 216 verdes |
| B1b-2/3 | `port-B1b2`/`port-B1b3` | `DockArea` no lugar do desenho próprio; `new-*` capturados |
| I1 | `port` | 5/5 execuções limpas (221 testes); métricas do PLAN §7 atualizadas |
| P0.6b | `port-P0.6b` | `ui.set` no canal + três capturas declarativas do app antigo; 221 verdes |
| P1.6b | `port-P1.6b` | chords resolvidos de `Cmd::shortcut()` (uma declaração); regressão da P1.6 corrigida; 218 verdes |
| P0.6 (parcial) | `port-P0.6` | `app/tests/screens.rs` + `states/baseline.json`; `old-default.png` 1440×900 conferido a olho |
| P0.5 | `port-P0.5c` | canal completo: `ui.resize`, `ui.screenshot` (adiado), entrada sintética (`ui.click`/`ui.key`/…), `ui.find` |
| P0.5c | `port-P0.5c` | entrada sintética + `ui.find`; canal completo (resize, click/key, screenshot); 217 verdes |
| P0.5b | `port-P0.5b` | `ui.screenshot` (fila de pendentes + `png::write_png` único); 217 testes verdes |
| P0.5a | `port` (direto: a branch da tarefa não foi criada) | `--control` + servidor + `ControlChannel`; `ui.resize` responde; teste e2e com cliente real; 216 verdes |
| B1a | `port-B1` | modelo do dock no formato do framework (`dockmodel.rs`, `Panel::Documents`); 3 testes; 214 verdes |
| P1.6 | `port-P1.6` | 15 comandos no keymap do framework; `fired` → `Action`; `shortcuts()` enxuto; 211 testes verdes |
| P0.7 | `port-P0.7` | `xtask hygiene --baseline` + CI; linha de base versionada; flaky sem reprodução em 8 execuções |
| P1.5 | `port-P1.5b` | catálogo no app (498 traduções), `I18n` no `Host`, `crate::tr()` e uma palavra real da UI traduzida por ele |
| P1.2 | `port-P1.2` | paleta lida do tema + 346 usos convertidos; 11 const apagadas; 207 testes verdes |
| P1.1 | `port-P1.1b` | tema e tamanhos embutidos e ligados ao `Env` raiz; 2 testes provam os pins e a ausência de aviso de contraste; 206 testes verdes |
| P0.3b | `port-P0.3b` | `Host` + `embed::{install,before_input,logic,before_ui}`; fontes via `UiFonts`; wasm instala só o `Host` |
| P0.3a | `port-P0.3` | `8a5283f` | `craft` (craft-libs `main`, rev `bd74360`, feature `ui`); 85 crates no grafo; desktop+wasm+testes verdes |
| P0.4 | `port-P0.4` | `f905fa6` | tipos de estado fora de `app.rs` (`app/types.rs`, 374 linhas); `app.rs` 1570 → 1210; visibilidade `pub(crate)` |
| P0.2 | `port-P0.2` | `a7d8cc4`.. | egui 0.37 do fork: lib+bin+wasm+testes compilam; 204 testes passam, 7 ignorados |

## Bloqueadas por acesso externo (D8)

| Tarefa | Por quê |
|---|---|
| L1 | ribbon Office-style: precisa de PR em `storytold/craft-libs` `next` |
| L2 | `craft-code` (editor + console): idem |
| L3 | capacidade de ícone multicolor: idem |
| L4 | navegador de arquivos: idem |
| L5 | editor de teclas de atalho: idem |

## Bloqueadas por dependência

| Tarefa | Espera |
|---|---|
| P0.3b, P1.1–P1.8 | P0.3a (dependência `craft`) e, para Host/embed, P0.4 |
| P0.2 | P0.4 (D1) |
| P0.5, P0.6, P0.7 | P0.3 |
| A1, A2 | L1 |
| A3, A5 | A2 |
| D2, D3, D4 | L2 |
| E1, E2, E4, E5 | L2 |
| B3 | L4 |
| B4–B9 | B1 |
| C2–C6 | P1.7 |
| F4 | L1, F3 |
| G1–G6 | P1.8 |

## Prontas para pegar

Com o runtime instalado (P0.3b), as tarefas que só dependem de componentes existentes podem
começar: **B1** (dock), **C1** (preferências), **P1.2** (tokens), **P1.5** (i18n), **P1.6**
(keymap), **F1** (modelo da figura), **G6** (remoção do `host-core` morto).

P1.1 está em andamento em `port-P1.1b` (dados prontos; falta ligar os `Tokens` ao `Env` raiz).
P1.5 está fechada: o catálogo do app está instalado no `Host`; cada área troca as suas strings por `crate::tr(...)`.

## Registro de ondas

| Onda | Tarefas | Estado | Observação |
|---|---|---|---|
| W0 | P0.1 | done | docs + CI + xtask + limite de memória |
| W1 | P0.4 | done | ordem invertida por D1; `types.rs` extraído |
| W2 | P0.2 | **done** | 61 → 0 erros; 204 testes verdes; lockfile só com o fork |
| W3 | P0.3a | **done** | craft resolvido e compilando nos dois alvos |
| W3 | P0.3b | **done** | runtime do Craft instalado |
| W4 | P1.1 | **done** | tema resolvido pelo framework |
| W5 | P1.2 | **done** | paleta lida do tema; 346 usos convertidos |
| W5 | P1.5 | **done** | catálogo no `Host`; `tr()` no código |
| W0 | P0.7 | **done** | portão de higiene com linha de base no CI; `--workspace` verde (287 testes) |
| W3+ | resto | blocked | ver acima |

## `main` recebeu o port (2026-12-10)

`main` foi avançada em fast-forward para o topo de `port` (**87 commits** sobre `b81ec24`, o commit
anterior em `main`). Sem divergência: `git rev-list --count port..main` = 0.

Portões antes e depois do merge:

| Verificação | Resultado |
|---|---|
| `cargo test -p matcraft --lib` | 219 passam, 7 ignorados |
| `cargo check --target wasm32-unknown-unknown` | exit 0 |
| `cargo xtask check-lockfile` | 10 crates do fork; aviso de `egui_kittest` (dependência **dev** de uma crate do fork, não entra no lock — falso positivo) |
| `cargo xtask hygiene --baseline` | dentro da linha de base |

**Não enviado ao `origin`**: o remoto continua em `b81ec24`. O push é do dono do repositório.
