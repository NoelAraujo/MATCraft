# C3: plano dos itens grandes que faltam

## Resume
- Passo: done
- Feito: ordem, dependências, risco e tamanho de: Property Inspector (UI), Plot Browser, Export
  Setup, P1.7 (diálogos → `DialogHost`), P1.8 (serviços no `Host`), B4 (editor de variável) e B7
  (Profiler); o que é `app-only` e o que depende do Craft.
- Próximo: passo 0 (correções da `review-waves-1-2.md`) e passo 1 (uma fonte por conceito no modelo
  da figura) antes de C1/C2 fecharem.
- Bloqueio: nenhum dos sete itens está bloqueado por inteiro; só partes de B7 e de B4 (ver tabela).

Tamanhos como em `TASKS.md`: **S** < 40 chamadas, **M** ≤ 100, **L** ≤ 150. Maior que L se divide.

## O que o Craft fixado já tem (e o que não tem)

O app pina `craft-libs` `bd74360` (`app/Cargo.toml:38`) com as features `ui, window, keymap,
automation, tracked`. Conferi no checkout `~/.cargo/git/checkouts/craft-libs-d830b991a08c6c3d/bd74360`:

| Precisa | No Craft `bd74360` | Feature do `craft` | Situação |
|---|---|---|---|
| Pilha de diálogos com resultado | `DialogHost`, `DialogStack`, `DialogResult<T>` (`crates/ui-panels/src/dialog/host.rs`, `stack.rs`) | `ui` (já ligada) | **disponível** |
| Prompts | `StandardPrompt`, `Alert`, `UnsavedChangesDialog` (`crates/ui-panels/src/dialog/`) | `ui` | disponível |
| Formulários | `FormDialog` (`ui-patterns/.../form_dialogs/form.rs`), `ParamDialog` (`dialog.rs:338`), `PropertiesDialog` (`properties.rs:208`), `ReportDialog` | `ui` | disponível |
| Settings persistidos | `Remembered<T>` (`crates/settings/src/remember.rs`), `SettingsStore` (`crates/settings`) | `settings` (**não ligada**) | disponível; ligar a feature |
| Arquivos | `FileService` (`crates/host/src/lib.rs`, `crates/dialogs/src/service.rs`) | `ui`/`dialogs` (`dialogs` é só nativo) | disponível; conferir wasm |
| PDF/SVG/impressão | `craft-pdf` (`pdf-write`, `pdf-write-svg`…), `craft-svg`, `craft-print` (CUPS/Windows) | `pdf-*`, `svg-*`, `print` (**não ligadas**) | disponível; custo de build e lock |
| Controles de inspetor | `NumberField` (`ui-widgets/src/text/number.rs:214`), `Select`, `ComboBox`, `Checkbox`, `TextField`, color picker (`crates/color-ui`) | `ui` (color-ui: **não confirmado** se entra por `ui`) | disponível |
| Lista com reordenar por arrasto | `Table`/`List`: "rename in place, drag to reorder" (`ui-widgets/src/table/view.rs:52`) | `ui` | disponível |
| **Painel de propriedades não modal** (aplica na hora, sem OK/Cancel) | **não encontrado**. `PropertiesDialog` é modal com OK/Cancel/Reset (`properties.rs:190-205`) | — | lacuna → `app-only` (D3) |
| **Árvore** (Figure ▸ Axes ▸ série) | **não encontrada** nos crates de UI | — | não necessária hoje (uma axes por `Fig`) |
| **Edição de célula arbitrária** na `Table` | só "rename in place"; células hospedadas (`Hosted`, `view.rs:9`) — se servem para editar valor: **não confirmado** | — | risco para B4 |
| **Ribbon** | não existe (L1, bloqueado por acesso, D8) | — | **bloqueado** |

Consequência: P1.7, P1.8 e Export Setup **não** estão bloqueados pelo framework — o que falta é
ligar features e fazer o trabalho do app. O Property Inspector e o Plot Browser são `app-only` pela
D3 (figuras ficam no app). O único bloqueio real é o ribbon (L1), que pega uma parte do B7.

## Ordem proposta

```
0 correções da revisão (S)
1 modelo: uma fonte por conceito + capacidade por renderer (S/M)
        │
        ├──► 2 Property Inspector UI  (C1 + C2, L — dividir em 2a/2b)
        │         │
        │         └──► 5 Plot Browser (M/L)  ◄── ids estáveis de série (vem do passo 1)
        │
3 P1.7 mecanismo + diálogos (c)(a)(b)  (M, depois M)
        │
        └──► 4 Export Setup (L)  ◄── P1.7 (nasce no DialogHost) + features pdf/svg
6 P1.8 serviços no Host (M) ──► 7 B4 editor de variável (M)
8 B7 Profiler (M; ribbon do profiler bloqueado por L1)
```

Os passos 3, 6 e 8 não dependem das figuras e podem correr em paralelo com 2 se os arquivos não
colidirem (ver "Arquivos quentes" no fim).

---

### 0 — Correções da revisão das ondas 1–2 · S · app-only

O que: R1 (Python/R de volta aos portões), R2 (apagar o menu morto e os motivos falsos de
"Maximize"), R5 (`on_disabled_hover_text` em `menus.rs:113-114`), R4 (botões sem ação do APPS/VIEW
viram desabilitados com motivo; Code Folding liga às ações de dobramento que já existem).
Por que primeiro: são regressões visíveis e baratas, e o R2 apaga código que a P1.7 contaria.
Risco: baixo.

### 1 — Modelo da figura: uma fonte por conceito · S/M · app-only

**Pré-requisito do Inspector, do Plot Browser e do Export Setup.**

- Resolver a duplicação apontada em R3: `Fig::view` × `inspector.{x,y}_axis.limits`;
  `FigKind::Semilog*/Loglog` × `inspector.*.scale`; `Fig::legend`/`colorbar` × `inspector.legend`/
  `colorbar` (`app/src/figure/model.rs:579-704`). Migração no `from_json` (`export.rs:75+`), com
  `version` 2 e leitura tolerante (`export.rs:92-93` hoje derruba a figura inteira).
- **Ids estáveis de série**: hoje série, estilo e rótulo são indexados por posição
  (`Fig::lines`, `model.rs:700`; `LegendProps::labels`, `model.rs` dentro de `:579-659`). Reordenar
  ou esconder uma série (Plot Browser) quebra o índice. Um `SeriesId` no modelo, com `Visible` e
  `DisplayName`, resolve os dois.
- **Tabela de capacidade por renderer**: para cada propriedade do modelo, se Rust / Plotly /
  Matplotlib / CairoMakie / Plots.jl / R a honram (`codegen.rs`, `matplotlib.rs`, `cairo_makie.rs`).
  É o que permite ao Inspector desabilitar com motivo em vez de mentir (pedido do checklist §4 e de
  `runtime-julia-octave.md` §Degradar com aviso).

Risco: **médio**. Mexe no formato `.fig` (decidir junto o achado do checklist §4: `.fig` é JSON
próprio com extensão do MATLAB). Tem de ir antes de C1/C2 fecharem, senão C1 escreve num campo e o
renderer lê outro.

### 2 — Property Inspector (UI) · L (dividir) · app-only

- **Estado atual**: já existe um inspector mínimo em `egui::Window` (`figures_window.rs:1950`,
  corpo em `:1994-2090`, em `HEAD`): Line (cor, largura, estilo, marcador) e Axes (título, rótulos,
  XLim/YLim via `view`). C1/C2 estão em andamento (`app/src/app/inspector.rs` novo no working tree).
- **2a (M)**: Figure + Axes (escala, limites, ticks, grade, caixa, fonte) + Line, com o modelo do
  passo 1. Aplicar na hora + `checkpoint()` para undo (já é o padrão em `figures_window.rs`).
- **2b (M)**: Text, Legend, Colorbar (+ Annotation se o modelo tiver). Spec campo a campo em
  `plot-inspector-spec.md` (174 propriedades; não é para fazer todas — priorizar as que algum
  renderer honra, pela tabela do passo 1).
- **Superfície**: **decidir antes** (sugiro D37): o MATLAB mostra o inspector como painel ao lado da
  figura, não modal. `PropertiesDialog` do Craft é modal com OK/Cancel — semântica errada. Então é um
  **painel dentro da janela Figures**, app-only (D3), montado com `NumberField`/`Select`/`Checkbox`/
  `TextField`/color picker do Craft. Isso também **tira o inspector da contagem da P1.7** (hoje é uma
  das 27 janelas, `figures_window.rs:1950`); se nascer de novo como `egui::Window`, será migrado duas
  vezes.
- Depende de: 1. C2 (desenho Rust do modelo) tem de fechar junto, senão o inspector edita coisas que
  não aparecem.
- Risco: **alto** — renderizadores diferentes (o Plotly/Makie podem não honrar ticks manuais ou
  posição de legenda), figuras de kernel (PNG do Matplotlib/R) que só mudam re-renderizando no
  kernel, e undo por campo (arrastar um `NumberField` não pode criar 60 checkpoints).

### 3 — P1.7: diálogos → `DialogHost` · M (mecanismo + 1ª leva) + M (2ª leva) · app-only, Craft disponível

- **Contagem real**: 27 `egui::Window::new` em `HEAD`, não 28 (baseline em
  `hygiene.baseline.tsv`). Destes, **8 não são diálogos** (categoria (d) do `dialogs-audit.md`:
  Figures ×3, Basic Fitting, Data Statistics, Profiler, editor destacado, painel flutuante) — ficam
  fora da P1.7 e vão para o trabalho de janelas/viewport (D32). O Property Inspector sai pelo passo 2.
  Sobram ~18 diálogos de verdade.
- **3a (M)**: instalar `DialogHost` no app (quantos — um por janela raiz ou um só: **não confirmado**, decidir na 3a), roteamento de Esc/foco, e migrar a
  ordem do `dialogs-audit.md` §Ordem 1-4: Sobre, Keyboard Shortcuts (`Alert`/`ReportDialog`),
  Controle de versão e diagnóstico do Kernel Manager (`ReportDialog`), prompt de operações de
  arquivo (`StandardPrompt`, `file_ops.rs:145`), Go To Line e Go to File.
- **3b (M)**: Save Current Layout, Nova variável (`FormDialog` com validação), Preferences e Set Path
  (dependem de P1.8 para persistir direito), prompt de executar Octave, e por último
  `UnsavedChangesDialog` para fechar script não salvo (`menus.rs:967`) — o de maior risco.
- Done-when: `janela egui` na catraca cai para 8 (só painéis) e a baseline é apertada.
- Risco: **médio**. Os listados em `dialogs-audit.md` §Riscos: Enter/Esc, guarda de "não salvo" com
  salvar assíncrono, validação revalidada ao consumir o resultado, ordem de botões por plataforma.
  Instrumento: o canal precisa de um jeito de responder diálogo (`craft-automation` tem
  `tests/it/dialogs.rs` — se serve ao app: **não confirmado**).

### 4 — Export Setup · L · app-only + features do Craft

- **Estado atual**: exportar PNG/PDF/SVG/`.fig` existe (`figures_window.rs:2351-2416` em `HEAD`);
  PNG pode vir de captura do canvas e o PDF embute raster (`plot-inspector-spec.md:192`); SVG só se o
  renderer devolver (`figures_window.rs:2418-2555`).
- Entrega: diálogo **no `DialogHost`** (por isso depois do passo 3) com tamanho (unidade), DPI, fundo
  (transparente/branco/da figura), fonte, formato; a saída renderiza **na resolução pedida**, não
  captura da tela.
- Vetorial: o caminho Rust já tem `figure/svg.rs` (65 linhas); PDF vetorial por `craft-pdf`
  (`pdf-write`/`pdf-write-svg`) — se o `pdf-write-svg` aceita o SVG do app sem perder texto:
  **não confirmado**. Para renderers de kernel, pedir ao kernel o formato (`savefig`/`save`) em vez
  de converter.
- Depende de: 3 (mecanismo de diálogo), 1 (modelo único, senão o exportado difere do visto).
- Risco: **alto** — paridade entre o que se vê e o que sai em 6 renderers; custo de build/lock ao
  ligar `pdf-*`/`svg-*` (a máquina tem memória limitada, D5; `check-lockfile` tem de continuar verde).

### 5 — Plot Browser · M/L · app-only

- Lista das séries da figura atual com visível (checkbox), `DisplayName` editável, seleção ligada ao
  inspector (selecionar aqui = `figwin.pick` lá) e ordem por arrasto (`Table`/`List` do Craft
  reordenam, `ui-widgets/src/table/view.rs:52`).
- Sem árvore: o modelo tem **uma** axes por `Fig`, então uma lista plana basta; árvore
  Figure ▸ Axes ▸ série só quando houver subplots (não existe componente de árvore no Craft —
  seria lacuna de biblioteca, bloqueada pela D8).
- Depende de: 1 (ids estáveis + `Visible`), 2 (inspector para onde a seleção leva).
- Risco: **médio** — visibilidade e ordem precisam ser honradas por todos os renderers (a tabela do
  passo 1 diz quais não honram; esses desabilitam com motivo).

### 6 — P1.8: serviços no `Host` · M · app-only, Craft disponível

- Ligar a feature `settings` do `craft`; trocar o `Saved`/`state_dirty` do app
  (`app/src/app.rs:86`, `:270-325`, `:536`; `state_dirty` também em `dock_ui.rs`, `documents.rs`,
  `runtime.rs`, `actions.rs`, `ui.rs`) por `SettingsStore` + `Remembered<T>` por seção; apagar
  `host-core::settings` (`app/crates/host-core/src/settings.rs`, usado em `app/src/kernel.rs:6`).
- Arquivos: `FileService` no lugar dos dois `std::fs` (PLAN §2.1 item 2 — "maior deleção isolada do
  port"). Jobs: só se o `Host` já tiver o serviço; se não, fica para G1.
- Depende de: nada novo. Destrava: Preferences na P1.7 (3b), B4, C1 (Preferences).
- Risco: **médio/alto** — migração do arquivo de estado do usuário (layout, recentes, kernels):
  precisa ler o formato antigo uma vez e não perder nada; `web`/wasm (`app.rs:270`) tem outro
  armazenamento.

### 7 — B4: editor de variável + `.mat` · M · app-only (parte com risco de lacuna)

- Estado atual: `OpenVariable` já abre uma aba de documento com uma fatia de 200×50 do kernel
  (`actions.rs:194-203`, `docs.rs:605`), só leitura. Import `.mat` existe para Octave
  (`octave_mat.rs`, `Action::ImportMat`).
- Entrega: edição de célula → código de atribuição por linguagem (Julia, Octave, Python, R — não
  repetir o R1), paginação além de 200×50, export `.mat` (Octave `save -v7`; Julia precisa de
  `MAT.jl`: degradar com oferta de instalar, como já se faz com pacote de figura).
- Depende de: P1.8 (`FileService` para importar/exportar), B1 (feito).
- Risco: **médio**. A `Table` do Craft edita célula? Só "rename in place" está documentado; células
  hospedadas (`Hosted`) podem servir — **não confirmado**. Se não servir, é lacuna de biblioteca
  (tarefa `L-` nova, bloqueada pela D8) e o B4 entrega só import/export + edição por fórmula na
  Command Window.

### 8 — B7: Run and Time / Profiler · M · app-only, parte bloqueada

- Estado atual: o Profiler existe e é grande (`profiling.rs` 1130 linhas, `profiling_view.rs` 1089),
  com janela própria (`profiling.rs:781`, categoria (d)) e **um ribbon próprio**
  (`profiling_view.rs:302-551`, PLAN §2.1 item 1).
- Entrega possível agora: tabelas de resultado → `Table` do Craft, progresso → `Progress`, barra →
  `Bar`; a janela fica como painel do dock (`Panel`) em vez de `egui::Window`.
- **Bloqueado**: o ribbon do profiler espera o ribbon do Craft (L1, D8). Não reescrever o ribbon à
  mão de novo.
- Depende de: nada além de B1. Risco: **baixo/médio** (é migração de apresentação; o núcleo de
  medição fica).

---

## Resumo

| # | Item | Tam. | Craft | Depende de | Risco |
|---|---|---|---|---|---|
| 0 | Correções da revisão | S | app-only | — | baixo |
| 1 | Modelo: uma fonte por conceito, ids de série, capacidade por renderer | S/M | app-only | — | médio |
| 2 | Property Inspector (2a + 2b) | L (2×M) | app-only (D3); controles do Craft; **sem** painel de propriedades no Craft | 1, C2 | alto |
| 3 | P1.7 (3a + 3b) | 2×M | Craft disponível (`DialogHost` etc.) | 3b: P1.8 para Preferences/Set Path | médio |
| 4 | Export Setup | L | app-only + features `pdf-*`/`svg-*` | 1, 3 | alto |
| 5 | Plot Browser | M/L | app-only; `Table`/`List` reordenáveis | 1, 2 | médio |
| 6 | P1.8 | M | Craft disponível (feature `settings`) | — | médio/alto |
| 7 | B4 | M | app-only; edição de célula na `Table`: não confirmado | 6 | médio |
| 8 | B7 | M | app-only; **ribbon bloqueado por L1** | — | baixo/médio |

## Arquivos quentes (para paralelizar sem colisão)

- `app/src/app/figures_window.rs` (2997 linhas): passos 2, 4 e 5 tocam. Não rodar dois deles ao mesmo
  tempo; ou extrair antes o export para `figure_export.rs` e o browser para arquivo próprio.
- `app/src/app/menus.rs`: P1.7 (12 janelas) e o passo 0 (R4/R5). Fazer o passo 0 antes.
- `app/src/figure/model.rs` + `export.rs`: passo 1 sozinho; C2 lê.
- `app/src/app.rs`: P1.8 (estado salvo) e C1 (registra o inspector) — sequenciais.

## Decisões a registrar antes de começar

- **D37 (sugestão)**: superfície do Property Inspector = painel na janela Figures, app-only, fora da
  contagem da P1.7.
- **D38 (sugestão)**: suporte de kernels. Ou Python/R continuam (e o R1 é corrigido), ou saem com
  decisão escrita e aviso na UI. Não pode ficar implícito.
- **D39 (sugestão)**: formato `.fig` — versão 2 com migração, ou renomear (`.mcraftfig`), junto do
  passo 1.
