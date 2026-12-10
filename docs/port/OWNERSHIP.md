# Propriedade de arquivos (regra de paralelismo)

**Um arquivo tem um dono por onda.** Quem não é dono **não edita**: para e pede ao lead. Conflito de merge custa mais caro que uma fila de espera.

Atualizar esta tabela é tarefa do lead, no início de cada onda.

---

## 1. Donos por área

| Área | Dono | Arquivos (após P0.4) |
|---|---|---|
| **A — Chrome** | agente A | `app/src/app/ui.rs` (frame, abas do topo, ribbon, barras), `app/src/app/chrome/*.rs`, `app/src/app/menus.rs` |
| **B — Dock e painéis** | agente B | `app/src/app/panels.rs`, `app/src/app/tools_panel.rs`, `app/src/app/file_browser.rs`, `app/src/app/file_ops.rs`, `app/src/app/workspace.rs`, `app/src/app/profiling*.rs`, `app/src/dock.rs` (até ser apagado) |
| **C — Diálogos** | agente C | `app/src/app/dialogs/*.rs`, `app/src/app/file_dialog.rs`, `app/src/app/menus.rs` (só as janelas de diálogo, por acordo com A) |
| **D — Documentos e editor** | agente D | `app/src/editor.rs`, `app/src/editor/*`, `app/src/app/documents.rs`, `app/src/app/docs.rs`, `app/src/app/editor_find.rs`, `app/src/app/script_execution.rs` |
| **E — Console e terminal** | agente E | `app/src/repl.rs`, `app/src/app/terminal_panel.rs`, `app/src/app/consoletest.rs`, `app/src/terminal/*`, `app/src/console.rs` |
| **F — Figuras** | agente F | `app/src/app/figures_window.rs`, `app/src/figure*`, `app/src/chart.rs`, `app/src/app/interactive_view.rs`, `app/src/app/octave_mat.rs`, `app/src/plotlog.rs` |
| **G — Serviços** | agente G | `app/src/kernel.rs`, `app/src/session.rs`, `app/src/app/runtime.rs`, `app/src/platform/*`, `app/src/serve*`, `app/src/web.rs`, `app/src/batch.rs`, `app/src/selftest.rs`, `app/src/shot.rs`, `app/src/look.rs`, `app/src/interactive.rs`, `app/crates/**`, `app/tests/**` |
| **H — Fundação visual e a11y/i18n** | agente H | `app/src/widgets.rs` (até ser apagado), `app/src/icons.rs` (idem), `app/src/app_env.rs`, `app/src/lang.rs`, catálogo de i18n, tema `matcraft`, `sizes.json` |
| **L — craft-libs** | agente L | repositório `craft-libs`, branch `next` (só o que estiver na tarefa) |
| **Lead** | lead | `app/src/lib.rs`, `app/Cargo.toml`, `Cargo.lock`, `app/src/app.rs` (struct, `new`, `sync_window_state`), `app/src/app/types.rs`, `docs/port/**`, `.github/workflows/**`, `xtask/**` |

### Regra de seção para `app.rs` (decisão D10)

`app.rs` continua guardando o `struct MATCraft` inteiro, com os campos agrupados por área e um comentário de seção em cada bloco:

```rust
pub struct MATCraft {
    // ── A: chrome ─────────────────────────────
    tab: Tab,
    show_ribbon: bool,
    // ── B: dock e painéis ─────────────────────
    dock: Dock,
    // …
}
```

Regras:

- A área **acrescenta** campos novos no fim da sua seção, com o comentário da seção intacto.
- A área **nunca** reordena, move ou renomeia campo de outra seção.
- Remover campo segue a mesma regra: só o dono da seção, e o comentário fica.
- `app/src/app.rs` editado por dois agentes na mesma onda = conflito garantido; nesse caso o lead aplica a mudança de campo e a área continua no seu arquivo.

### Onde cada área põe o código (depois da P0.4)

| Área | Módulos |
|---|---|
| A | `app/ui.rs`, `app/chrome/*` |
| B | `app/panels.rs`, `app/tools_panel.rs`, `app/file_browser.rs`, `app/file_ops.rs`, `app/workspace.rs`, `app/profiling*.rs` |
| C | `app/dialogs/*`, `app/file_dialog.rs`, `app/menus.rs` |
| D | `app/editor_cmds.rs`, `app/documents.rs`, `app/docs.rs`, `app/editor_find.rs`, `app/script_execution.rs`, `editor/*` |
| E | `app/terminal_panel.rs`, `app/consoletest.rs`, `repl.rs`, `terminal/*`, `console.rs` |
| F | `app/figures/*`, `figure/*`, `chart.rs`, `app/interactive_view.rs`, `app/octave_mat.rs` |
| G | `app/connection.rs`, `app/persistence.rs`, `app/runtime.rs`, `kernel.rs`, `session.rs`, `platform/*`, `serve*`, `web.rs` |

Depois de P0.4 a estrutura pretendida é:

```
app/src/app/
  state.rs            # struct MATCraft com sub-estruturas, sem lógica
  state/{chrome,docks,dialogs,docs,editor,console,figures,files,workspace,kernel}.rs
  ui.rs               # só o frame; dono A
  chrome/…            # A
  panels/…            # B
  dialogs/…           # C
  docs/…              # D
  console/…           # E
  figures/…           # F
```

Cada área implementa `pub(super) fn body(&mut self, ui: &mut Ui)` no seu módulo e o `ui.rs` apenas chama. Assim `ui.rs` muda uma vez por área, não por tarefa.

---

## 2. Arquivos proibidos sem pedido explícito ao lead

| Arquivo | Por quê |
|---|---|
| `app/src/lib.rs` | lista de `mod` e features; é o ponto de conflito número 1 |
| `app/Cargo.toml`, `Cargo.lock` | pin e features; só P0.2/P0.3 e repin |
| `app/src/app.rs`, `app/src/app/actions.rs` | até P0.4 não têm dono paralelo; depois, só o lead |
| `app/src/app/ui.rs` | dono A; as outras áreas não editam, expõem função |
| `.github/workflows/**` | portões de CI; dono é o lead |
| `README.md`, `app/COMO_RODAR.md`, `app/MECHANICS.md` | docs que o usuário lê; atualização é tarefa I5 |
| `app/LICENSE`, `app/NOTICE` | licença; tarefa I5 |
| Qualquer arquivo de `craft-libs` fora da tarefa L atribuída | o framework tem seus próprios revisores |

---

## 3. Regras de git

- Uma branch por tarefa: `port/<id>` (ex.: `port/A2`). Nunca duas tarefas na mesma branch.
- Rebase em `port` no início do dia; conflito se resolve **só nos arquivos do dono**.
- Um PR por tarefa, com o relatório de `docs/port/reports/<id>.md` incluído.
- `git status` limpo entre tarefas: nada de "vou levar esses arquivos junto".
- Commit de deleção separado do commit de escrita, quando o diff passa de ~400 linhas: ajuda o revisor a ver o que saiu.
- Nunca `git push --force` na branch `port`.

---

## 4. Checklist do agente antes de editar

1. Minha tarefa está `doing` em `TASKS.md` e eu sou o dono?
2. Todos os arquivos que vou tocar estão na minha linha da tabela §1?
3. Li a seção do `MAP.md` da minha parte e o `AGENTS.md`?
4. Escrevi o plano (§2 do `AGENTS.md`) e ele foi aprovado?
5. Sei quais testes vão ser `delete` / `table` / `keep` / `new`?
6. Sei quais estados vou comparar e onde estão as capturas do app antigo?

Se alguma resposta for "não", **pare e pergunte**. O §6.1 do porting é explícito: brief com dúvida de desenho → o agente para, não adivinha.
