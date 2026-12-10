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
| **Lead** | lead | `app/src/lib.rs`, `app/Cargo.toml`, `Cargo.lock`, `app/src/app.rs` (até P0.4), `app/src/app/actions.rs` (até P0.4), `docs/port/**`, `.github/workflows/**`, `xtask/**` |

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
