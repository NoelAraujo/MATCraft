# Estado da fila

Fonte única do que está em andamento. Atualizar ao fim de cada tarefa. Estados: `todo` · `doing` · `review` · `done` · `blocked` (dependência interna) · `blocked-externo` (depende de acesso ou de trabalho que não é nosso).

## Em andamento

| Tarefa | Agente | Branch | Nota |
|---|---|---|---|
| P0.2 | lead | `port-P0.2` | migração do egui; **branch vermelha**: 40 erros de API; camadas 1–2 aplicadas; receita por cluster no relatório |

## Feitas

| Tarefa | Branch | Commit | O que ficou |
|---|---|---|---|
| P0.1 | `port` | `4ad4ba6` | `docs/port/` com 10 documentos, `xtask` (sem deps), `.cargo/config.toml` com `jobs = 2`, `.github/workflows/port.yml` |
| P0.4 | `port-P0.4` | (este) | tipos de estado fora de `app.rs` (`app/types.rs`, 374 linhas); `app.rs` 1570 → 1210; visibilidade `pub(crate)` |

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
| P0.3, P1.1–P1.8 | P0.2 (egui 0.37) e, para Host/embed, P0.4 |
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

## Prontas para pegar (quando a dependência fechar)

B1 (dock, só componentes existentes), C1 (preferências), P1.2 (tokens), P1.5 (i18n), P1.6 (keymap), F1 (modelo da figura), G6 (remoção do `host-core` morto).

## Registro de ondas

| Onda | Tarefas | Estado | Observação |
|---|---|---|---|
| W0 | P0.1 | done | docs + CI + xtask + limite de memória |
| W1 | P0.4 | done | ordem invertida por D1; `types.rs` extraído |
| W2 | P0.2 | doing | 61 → 40 erros; faltam viewport closures, texto e captura |
| W3+ | resto | blocked | ver acima |
