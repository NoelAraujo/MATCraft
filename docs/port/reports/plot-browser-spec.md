# Plot Browser (Object Browser): especificação

> Agente **E5** · 2026-12-11 · sem código. Fontes: o repo (working tree desta data), o framework fixado
> (`craft-libs` `bd74360`, em `~/.cargo/git/checkouts/craft-libs-*/bd74360/crates`) e o MATLAB instalado
> (`/usr/local/MATLAB/R2026b`, abreviado como `$ML`).
>
> **Linhas em movimento.** Enquanto este documento era escrito, `figures_window.rs`, `export.rs`,
> `codegen.rs`, `menus.rs` e `lang.rs` estavam sendo editados por outros agentes (E1/E3/E4), e o E2 ainda
> **não** tinha gravado o id de série em `model.rs` (`LineProps`, `app/src/figure/model.rs:472-477`, sem
> `id`). Os números de linha valem para esta data; se não baterem, procure o símbolo citado.

---

## 0. O achado que muda o nome: no R2026b o `plotbrowser` não existe mais

- `$ML/toolbox/matlab/graphics/plottools/plotbrowser.m:1-7` é um stub que só dá erro.
- A mensagem (`$ML/resources/MATLAB/en/plottools.xml`, chave `PlotBrowserDeprecationError`): *"plotbrowser
  is no longer supported. Use inspect to launch the Property Inspector and Object Browser instead."*
  `plottools`, `figurepalette`, `showplottool` e `propertyeditor` também foram removidos (mesmo arquivo).
- O substituto é o **Object Browser**: uma árvore **dentro do Property Inspector**. Menu da figura
  *View ▸ Object Browser* (`$ML/resources/MATLAB/en/uistring/figuremenu.xml:35`, `Label_figMenuObjectBrowser`)
  roda `inspect(gca)` e depois `inspectorManager.showObjectBrowser`
  (`$ML/toolbox/matlab/uitools/uitools/viewmenufcn.m:43-44, 105-109`).
- A lógica do lado MATLAB está em
  `$ML/toolbox/matlab/graphics/plottools/+matlab/+graphics/+internal/+propertyinspector/BreadcrumbsHelper.m`
  (750 linhas; abaixo, **`BH.m`**). O lado cliente (JS) está em
  `$ML/toolbox/matlab/datatools/inspector/js/client/release/bundle.index.js` (abaixo, **`inspector.js`**;
  minificado, então as citações são trechos e não linhas).

**Consequência para o MATCraft:** o que o checklist chama de "Plot Browser" é, no MATLAB atual, o
**Object Browser no topo do Property Inspector**. É isso que esta especificação descreve. O controle
leva o nome **"Object Browser"** na UI (nome do R2026b). "Plot Browser" fica só como nome da tarefa.

---

## 1. Comportamento esperado (o que o MATLAB R2026b faz)

Tudo abaixo tem evidência no código instalado. O que não tem está marcado **"não confirmado"** ou
**"não encontrado"**.

### 1.1 Lista de objetos e agrupamento por eixos

| Aspecto | Comportamento | Evidência |
|---|---|---|
| Forma | **Árvore**, com cada nó apontando para o pai (`id`, `parent`, `label`, `selected`, `visible`, `isParent`, `isReadOnly`, `iconProps`, `axesID`) | `BH.m:76-173` (`getTreeData`) |
| Raiz | A Figure; os containers (Axes, painéis, `tiledlayout`) logo abaixo dela; os filhos de cada Axes **sob a sua Axes** | `BH.m:668-707` (`localGetAllGraphicChildren`), `BH.m:104-108` (pai do nó) |
| Quais filhos | Os filhos das Axes que têm handle visível (`findobj(ax.Children)`), no máximo 1000 por Axes | `BH.m:9`, `BH.m:690-697` |
| Ordem | **Inversa de `Children`**, "para que os filhos das Axes apareçam na mesma ordem da legenda" (a ordem de criação) | comentário e `flip` em `BH.m:701-707` |
| Ao abrir | A árvore abre toda expandida | `inspector.js`: `this._treeWidget.expandAll()` |
| Rótulo | Figure: `Name`, senão `"Figure N"`; Axes: o título, senão `"Axes"`; objeto legendável: `DisplayName`, senão o nome da classe (`"Line"`) | `BH.m:423-457` (`local_getIdSingleObject`) |
| Ícone | Desenhado a partir da cor/forma do objeto (aresta, preenchimento, marcador) | `BH.m:131-145`; `inspector.js` (`GraphicsTreeRenderer`, `Icons`) |
| Título e rótulos dos eixos | Não aparecem como nós: são handles ocultos e `findobj` não os devolve. **Não confirmado em execução** (é uma inferência a partir de `BH.m:693`) | `BH.m:693` |
| Legend e Colorbar | Se aparecem como nós: **não confirmado** (são filhos da Figure; o filtro de `BH.m:671-675` exclui `AxesParentable`, menus e `AnnotationPane`, e não ficou claro se a legenda cai nesse filtro) | `BH.m:671-675` |

### 1.2 Visibilidade

- **No Object Browser do R2026b não há caixa de seleção.** A visibilidade se muda pelo **menu de contexto**,
  que oferece **Hide** *ou* **Show** (só o que se aplica) e **Delete**. Não há menu na raiz (Figure).
  Fonte: `inspector.js`, `GraphicsContextMenu`: `const r={HIDE:l.hide,SHOW:l.show,DELETE:l.delete}` e
  `open:function(i,s,e){if(e.id>1&&!e.propName){… e.visible==="on"?delete o.SHOW:delete o.HIDE …}}`.
- O nó oculto continua na árvore, com o rótulo em **cinza** (`h.visible==="off"&&(u.style.color="darkgrey")`,
  `inspector.js`, `GraphicsTreeRenderer`).
- Hide/Show vira `set(obj,'Visible','off'|'on')` sobre todos os nós selecionados, **com undo**
  (`BH.m:191-205` `setProperty`; `BH.m:513-532` `local_registerPropSetUndo`/`localPropSet`) e gera código
  ao vivo (`BH.m:534-541`).
- O **plotbrowser antigo** (com caixa de seleção por objeto) não pode ser verificado: o `.m` é um stub. A
  única pista é `getplotbrowserproptable.m`, que lista `Visible` entre as propriedades que o browser
  acompanhava (`$ML/toolbox/matlab/graphics/plottools/getplotbrowserproptable.m:9-25`). A interface antiga:
  **não encontrado**.
- Efeito de um objeto oculto sobre os limites automáticos e sobre a legenda: **não confirmado**.

### 1.3 Seleção e o inspetor

- A seleção na árvore **seleciona o objeto na figura** (`selectobject(hObj,'replace')`) e o **inspeciona**
  (`BH.m:562-591` `local_changeSelection`, `BH.m:618-636` `inspectObj`).
- O caminho inverso também existe: um nó aparece selecionado quando o objeto está selecionado na figura
  (`getselectobjects(hFig)`, `BH.m:115-121`).
- A seleção é **múltipla**. Os breadcrumbs mostram `"Line (3 selected)"` ou `"graphics (N selected)"`
  (`BH.m:392-421`). Hide/Show/Delete agem sobre todos os nós selecionados (`BH.m:200-204`, `BH.m:211-221`).
- A mudança de seleção **entra no undo** ("Change Selection", `BH.m:544-560`,
  `$ML/resources/MATLAB/en/propertyinspector.xml`). No cliente, a seleção passa por um debounce de 200 ms
  (`inspector.js`, `_treeSelectionChanged`).

### 1.4 Reordenação e z-order

- Arrastar e soltar **só entre irmãos**: o cliente junta os `axesID` dos irmãos do mesmo `sourceParent`,
  inverte e manda `{actionType:"dnd", newOrder}` (`inspector.js`, `_dropCompletedFunc`).
- O servidor faz `ax.Children = ax.Children(evt.newOrder)` (`BH.m:487-492`), com undo **"Child Order
  Change"** (`BH.m:475-485`, `propertyinspector.xml`), e regenera o código ao vivo (`BH.m:490`).
- **O que muda na figura é o empilhamento (z-order).** `uistack(h,'top')` põe o objeto no **início** de
  `Children` (`$ML/toolbox/matlab/uitools/uitools/uistack.m:159-163`), logo `Children(1)` é o objeto de cima.
  Como a árvore mostra `Children` invertido (§1.1), **a primeira linha da árvore é o objeto de baixo** e a
  última é o de cima. Arrastar uma linha para o fim da lista a põe por cima das outras.
- Se a ordem da **legenda** muda junto com a reordenação: **não confirmado**.

### 1.5 Renomear (DisplayName)

- Edição no próprio nó **apenas** quando o rótulo já é um `DisplayName` próprio: `isReadOnly = ~(isprop(…,
  'DisplayName') && strcmp(label, DisplayName))` (`BH.m:112-113`). No cliente, o nó editável ganha
  `data-region` (`inspector.js`, `_getLabelDOMNode`).
- Ao confirmar, o cliente manda `propertyChanged` com `propertyName:"displayName"` (`inspector.js`,
  `_editCompleteCallback`), que cai em `setProperty` e tem undo (`BH.m:191-205`).
- "O nome da série aparece na legenda": é o comportamento documentado do MATLAB, mas no código instalado só
  há evidência **indireta** (o rótulo do nó usa o `DisplayName` de objetos `Legendable`, `BH.m:454-455`).
  O comportamento da legenda em si: **não confirmado no código instalado**.

### 1.6 Objeto apagado

- Menu **Delete**: apaga todos os nós selecionados **menos a Figure** (`id = id(id~=1)`), regenera o código
  e **seleciona as Axes** do objeto apagado, ou a Figure se as Axes também sumiram (`BH.m:206-242`).
- **Sem undo**: `%TODO : to add undo/redo logic` (`BH.m:227-228`).
- O nó sai da árvore (`inspector.js`: `S.actionType==="delete"&&this._treeDataModel.deleteNode(A)`).

---

## 2. O que o MATCraft tem hoje

| Fato | Onde |
|---|---|
| Uma `Fig` tem **um** par de eixos. Séries = colunas da matriz (um vetor é uma série) | `app/src/figure/model.rs:341-347` (`FigData::series`) |
| Estilo por **posição**: `Fig::lines[i]` é a série `i` | `model.rs:700`; criado em `model.rs:806, 857`; cresce em `set_data`, `model.rs:964-969` (nunca encolhe) |
| Nome na legenda por **posição**: `LegendProps::labels[i]`. **Uso duplo**: para pizza, `labels[i]` é a **fatia** `i`, não a série | `model.rs:622-627`; `app/src/figure/paint.rs:688-709` (`legend_entries`) |
| Legenda/colorbar: `Fig.legend`/`Fig.colorbar` (visível) e `InspectorProps.legend`/`colorbar` (estilo); D40 | `model.rs:684-686, 653-659`; `docs/port/DECISIONS.md` D40 |
| Seleção: `Pick { Axes, Title, Line(usize) }`, sem Legend/Colorbar | `paint.rs:268-272` |
| Clique no canvas escolhe `Pick` (modo *plot edit* e botão direito) | `app/src/app/figures_window.rs:1812-1821, 1906-1915` |
| O pintor desenha as séries **na ordem das colunas**; a última fica por cima | `paint.rs:485-548` (linhas), `paint.rs:463-481` (bar), `paint.rs:1012-1100` (`paint_bars`) |
| Hit-test: `FigLayout::lines[i]` = pontos da série `i`, **por posição**; `line_at` devolve o índice | `paint.rs:23, 82-98` |
| `interaction_layout` (renderizador externo) tem de produzir o mesmo `lines`; há teste | `paint.rs:146-258`; `paint.rs:1247` |
| Renderizadores externos recebem a matriz inteira e põem rótulos fixos `"data i"` (ignoram `labels`) | `app/src/figure/cairo_makie.rs:71-72`; `app/src/figure/codegen.rs:~187-191` (em edição pelo E1) |
| O inspetor desabilita *DisplayName* fora do Rust | `app/src/app/inspector.rs:464-469, 472-490` |
| O inspetor escolhe a série por um combo `dataN` com estado próprio; não devolve a escolha ao `figwin.pick` | `inspector.rs:396-414` |
| O inspetor é um **painel** à direita da janela Figures (D37) | `figures_window.rs:975-983` (divisão), `figures_window.rs:2129-2147` (`property_inspector`) |
| Undo: cópia inteira da `Fig` (limite de 60) | `figures_window.rs:319-327` (`checkpoint`) |
| `.fig` = JSON v1; `lines` gravado **por posição** | `app/src/figure/export.rs:139-158` (`to_json`), `export.rs:160+` (`from_json`; estilos por índice em `:195`) |
| `Delete` no canvas só apaga o **título** | `figures_window.rs:1991-1999` |
| Figuras do Octave passam pelo pintor Rust (D41) | `DECISIONS.md` D41 |
| Precedente de `Table` do Craft no app, com id estável, menu de linha e eventos | `app/src/app/panels.rs:694-860` (`workspace_table`) |

**O que o Craft oferece** (todos os itens confirmados no código fixado; caminhos relativos a `crates/`):

- `Table` com **árvore** (`tree: bool`), "rename in place, drag to reorder" e pedido de menu
  (`ui-widgets/src/table/view.rs:51-63, 80-82, 89-104`). `List` tem o mesmo contrato
  (`ui-widgets/src/list/view.rs:54-60`).
- **Coluna de toggle**: `ColumnSpec::toggle(...)` gera `CollectionEvent::Toggle(ToggleEdit { key, on, .. })`
  (`ui-contract/src/contract/collection/columns.rs:176-179`; `ui-widgets/src/list/toggle.rs:1-5`;
  `ui-contract/src/contract/collection/events.rs:98-110`).
- **Reordenar só entre irmãos**: `ReorderRule::new().siblings_only()`, que resulta em
  `CollectionEvent::Reorder(EditEvent<ReorderMove { key, keys, to, parent, .. }>)`. Atalhos de teclado
  Cmd/Ctrl+`]`/`[` (`ReorderKeys::Stacking`) (`ui-contract/.../props.rs:72-120`, `events.rs:26-50`,
  `behavior/src/keys.rs:10-18`).
- `Rename { key, name }`, `Delete(Vec<K>)` (com `deletable`), `ContextMenu`, `Selection`
  (`events.rs:8-16, 214-330`; `props.rs:305, 733`).
- `OpenSet` para os grupos abertos (`ui-widgets/src/list/tree.rs`).

> Correção a `plan-next.md` §5 ("não existe componente de árvore no Craft"): **existe**, tanto em `Table`
> (`tree`) como em `List`. A árvore não é lacuna de biblioteca.

---

## 3. Modelo necessário

### 3.1 O que o E2 entrega e como é usado

O E2 entrega **`id: u64` estável em cada `LineProps`** (checklist local, §E2), com serde/default e um `.fig`
antigo carregando com ids novos. Para o browser, esse id é:

- a **chave da linha** na `Table` (nem o nome nem a posição, como o Workspace faz com `var_id`,
  `panels.rs:727-733`);
- a unidade da **ordem** persistida (§3.2);
- o que mantém a seleção e o undo apontando para a mesma série depois de reordenar ou ocultar.

Requisitos para o E2 (para confirmar no código dele):

1. Ids **únicos dentro da figura** e nunca reaproveitados nela. Um contador por `Fig` ou global, como
   `next_revision_base` (`model.rs:1155`).
2. `set_data` (`model.rs:964-969`) dá id às linhas novas.
3. `from_json` sem `id` gera ids novos **antes** de ler a ordem (§3.4).

### 3.2 O que falta em `model.rs`

**Decisão de desenho: `Fig::lines` continua indexado pela coluna de dados.** A ordem fica num campo à parte.
Assim, todo o código que hoje faz `fig.lines[si]` com `si` = coluna (pintor, `codegen`, `cairo_makie`,
inspetor, Basic Fitting) continua certo. O z-order deixa de ser "a ordem do vetor" e passa a ser um dado
explícito.

| Falta | Proposta | Por quê |
|---|---|---|
| Visibilidade por série | `LineProps.visible: bool` (padrão `true`) | MATLAB `Visible` (§1.2) |
| Nome editável | `LineProps.name: Option<String>` (`None` = automático `dataN`) | MATLAB `DisplayName` (§1.5). Substitui `legend.labels[i]` **para séries**. `labels` fica só para fatias de pizza (uso duplo, §2) |
| Ordem / z-order | `Fig.series_order: Vec<u64>` (ids, do **fundo para o topo**); vazio = ordem natural das colunas | Mesma ordem da árvore e da legenda no MATLAB (§1.1, §1.4) |
| Apagar | `LineProps.removed: bool` (lápide), fora da lista, do desenho e do código | Com *Data Linking*, `set_data` traz a coluna de volta (`model.rs:964-981`). Apagar a coluna dos dados não sobreviveria. O undo vem de graça (`checkpoint`) |
| Projeção | `Fig::projected(&self) -> (Fig, Vec<usize>)`: uma cópia com as colunas **permutadas** pela ordem, sem as ocultas/apagadas, `lines` e nomes acompanhando, e o mapa índice projetado → coluna | **Um** lugar que aplica ordem e visibilidade para **todos** os renderizadores (§5) |
| Entradas de render | `FigureRenderInputs` passa a incluir `series_order` (`visible`/`name`/`removed` vêm junto com `lines`) | Sem isso, reordenar não dispara um render novo nos renderizadores externos (`model.rs:721-760, 982-1022`). Fora de `without_live` (`model.rs:766-788`): ordem e visibilidade **regeneram** a figura Plotly |
| Seleção de legenda/colorbar | `Pick::Legend`, `Pick::Colorbar` | Hoje o inspetor não tem como "selecionar" esses grupos (`paint.rs:268-272`; `inspector.rs:72-84`) |

**`Pick::Line(usize)` continua sendo a coluna.** Com `lines` por coluna, a coluna não muda ao reordenar nem
ao ocultar, então o `Pick` atual sobrevive. O browser converte id ↔ coluna por busca. Trocar o `Pick` para id
só quando houver mais de um par de eixos (aí a coluna deixa de ser única).

### 3.3 Ids de Text / Legend / Colorbar

- **Title, Subtitle, X/Y/ZLabel, Legend, Colorbar são singulares** por eixo no modelo (campos de `Fig`,
  `model.rs:678-686`). Não precisam de id **guardado**: a chave da linha na `Table` é uma variante fixa:

  ```text
  enum BrowserKey { Figure, Axes, Series(u64), Legend, Colorbar }   // Clone+Eq+Hash+Send+Sync
  ```

- **Texto livre** (o `text(x,y,'…')` do MATLAB, que é filho das Axes e aparece na árvore, §1.1) **não existe
  no modelo**: não há `Vec` de anotações em `Fig` (`model.rs:662-718`). Quando existir, cada uma precisa de
  `id` vindo **do mesmo contador** das séries (para entrar na mesma `series_order`/z-order) e de
  `BrowserKey::Text(u64)`. O mesmo vale para Data Tips persistentes (checklist §4, P2).
- Com mais de um eixo (subplot/tiledlayout, que não existe hoje), `Axes` também passa a ter id:
  `BrowserKey::Axes(u64)`.

### 3.4 `.fig` (D39)

Para continuar compatível nos dois sentidos, sem versão nova:

- `lines` continua **por coluna**, com `id`, `visible`, `name` e `removed` acrescentados a cada entrada. Um
  app antigo ignora os campos e continua casando estilo com coluna corretamente.
- Novo campo no topo: `series_order: [id, …]`. Um app antigo ignora o campo e desenha na ordem natural.
- Leitura de `.fig` antigo: ids novos (E2); `name` vem de `inspector.legend.labels[i]` quando o tipo **não**
  é pizza e `name` está ausente; `series_order` ausente = natural; ids desconhecidos em `series_order` são
  ignorados e ids que faltam vão para o fim.
- **Não** usar `?` ao ler os campos novos. Hoje um `inspector` inválido derruba a figura inteira
  (`export.rs:178`); o mesmo não pode acontecer com `series_order`.
- `legend.labels` continua a ser gravado **como espelho** dos nomes enquanto houver leitores v1 (até a
  migração com `version` 2 de `plan-next.md` §1).

---

## 4. UI no MATCraft

### 4.1 Onde fica

**No topo do painel do Property Inspector, numa seção recolhível "Object Browser", acima dos grupos
Figure/Axes/…** Entre a árvore e as propriedades fica um divisor arrastável.

- É onde o MATLAB R2026b o põe (§0: *View ▸ Object Browser* abre o inspetor e mostra a árvore; o
  `ObjectBrowser` do cliente tem expansor e altura própria, `inspector.js`, `_isCollapsed`/`_emitLayout`).
- O inspetor já é um painel da janela Figures (D37, `figures_window.rs:975-983`). Basta dividir
  `inspector_rect` verticalmente.
- **Não** num painel do dock (`app/src/dock.rs:15-26`). Os painéis do dock são globais e o browser é sempre
  da figura **atual** da janela Figures (`figwin.cur`). Um painel global teria de seguir a figura atual de
  outra janela e duplicaria o estado de seleção que já vive em `figwin.pick`.
- **Como abrir:** um ícone/menu **"Object Browser"** na barra da janela Figures, ao lado de "Property
  Inspector" (`figures_window.rs`, `figure_tabs_bar`, ícone `"inspector"`). Ele liga `props_open` e expande a
  seção. O botão direito no canvas ganha o item "Object Browser" ao lado de "Property Inspector"
  (`figures_window.rs:1722-1731`, `inspector_menu`).

### 4.2 Componente

**`craft::ui::table::Table<BrowserKey>` com `tree(true)`**, no mesmo molde do `workspace_table`
(`panels.rs:694-860`).

| Coluna | Tipo | Conteúdo |
|---|---|---|
| Visible | `ColumnSpec::toggle` | Liga/desliga a série. Na linha Legend/Colorbar, liga `fig.legend`/`fig.colorbar`. Sem célula na Figure e nas Axes |
| Name | coluna de rótulo | `name` ou `dataN` (automático em itálico/cinza). Para Figure: `"Figure N"`; para Axes: o título, senão `"Axes"` (§1.1). Oculto = rótulo esmaecido (§1.2) |

Linhas, em ordem:

```text
Figure 3
└─ Axes  (ou o título)
   ├─ data1          ← fundo da pilha (desenhada primeiro)
   ├─ Medição        ← name
   ├─ data3          ← topo da pilha (desenhada por último)
   ├─ Legend         (só se o tipo tem legenda)
   └─ Colorbar       (só se o tipo usa escala de cor)
```

- Séries na ordem de `series_order` (fundo → topo), como a árvore do MATLAB (§1.1/§1.4).
- **Tipos sem séries independentes** (`cell_grid`, superfícies, `is_xyz`, pizza; `model.rs:139-170`): uma
  linha só, com o nome do tipo (`"Surface"`, `"Image"`, `"Pie"`…). Ela tem visibilidade, mas não arrasta
  (§4.4).
- Title/Subtitle/rótulos dos eixos **não** são linhas, como no MATLAB (§1.1). Ficam no grupo *Text* do
  inspetor, e o clique no canvas continua a selecioná-los.
- Cor da série na linha (chip): o `Table` tem `label_chip_column`/`LabelChips` (`table/view.rs:29-39,
  113-118`). Se ele aceita uma cor arbitrária: **não confirmado**. Se não aceitar, fica sem chip na primeira
  entrega.

### 4.3 Seleção e inspetor

- **Browser → figura:** `CollectionEvent::Selection` → `figwin.pick` = o *lead* (`Series(id)` →
  `Pick::Line(coluna)`, `Axes` → `Pick::Axes`, `Legend` → `Pick::Legend`…). A figura mostra a seleção como
  hoje (`paint.rs:542-546`, `figures_window.rs:1793-1803`).
- **Figura → browser:** a seleção da `Table` é `Bind::given` montada a partir de `figwin.pick` a cada quadro,
  com `reveal` na linha (como o Workspace, `panels.rs:733-751`).
- **Inspetor:** `inspector::show` passa a **devolver** o `Pick` novo quando o combo `dataN` muda
  (`inspector.rs:396-414`). Hoje o combo guarda a escolha num estado temporário próprio, e o browser e o
  inspetor divergiriam. O grupo aberto segue o `Pick` (já é assim, `inspector.rs:72-84`).
- **Seleção múltipla:** permitida no browser para Hide/Show/Delete (como o MATLAB, §1.3). O inspetor mostra só
  o *lead*. O "N selected" do MATLAB fica como divergência conhecida.
- **Undo:** só as **edições** entram no undo (`checkpoint`), não a seleção. É uma divergência consciente: o
  MATLAB põe a mudança de seleção no undo (§1.3), e o undo do MATCraft é por cópia da figura
  (`figures_window.rs:319-327`).

### 4.4 Eventos → modelo

| Evento (`CollectionEvent`) | Efeito | Undo |
|---|---|---|
| `Toggle { key: Series(id), on }` | `lines[col].visible = on` | `checkpoint` |
| `Toggle { key: Legend/Colorbar, on }` | `fig.legend`/`fig.colorbar = on`, respeitando o "suportado" do inspetor (`inspector.rs:89-94, 143-151`) | `checkpoint` |
| `Rename { key: Series(id), name }` | `name = (!vazio).then(name)`; vazio volta ao automático | `checkpoint` |
| `Reorder(ReorderMove { keys, to, .. })` com `ReorderRule::new().siblings_only()` | Reescreve `series_order`. Recusado (`accepts`/`can_drag`) para linhas que não são `Series` e para tipos em barras/pizza/grade | `checkpoint` |
| `Delete(keys)` (com `deletable`) | `removed = true` nas séries; Figure/Axes/Legend/Colorbar não se apagam. Seleção → `Pick::Axes` (como `BH.m:229-235`) | `checkpoint` (o MATCraft **tem** undo aqui; o MATLAB não) |
| `Selection` | §4.3 | não |
| `Activate(key)` (duplo clique/Enter) | Abre o inspetor no grupo da linha | não |

**Por que a reordenação é recusada em barras:** em `Bar`/`Barh` agrupados, mudar a ordem muda a **posição
da barra no grupo**, não a sobreposição, porque as barras não se sobrepõem (`paint.rs:463-481`). Em
`BarStacked`/`BarhStacked`, muda **a ordem do empilhamento** (`paint.rs:1050-1066`). Nos dois casos o
resultado não é z-order, e o equivalente no MATLAB **não está confirmado**. A linha fica sem arrasto, com o
motivo na dica. Pizza e grade têm um objeto só.

### 4.5 Botão direito na lista

Via `ListRow::row_menu()` + `output.menu` + `craft::ui::menu::Menu::context`, como o Workspace
(`panels.rs:753, 808-862`). Os itens se aplicam à seleção quando a linha clicada está nela; senão, a linha
clicada vira a seleção (`panels.rs:766-775`).

| Item | Linhas | Origem |
|---|---|---|
| **Hide** / **Show** (só o que se aplica; com seleção mista, os dois) | séries, Legend, Colorbar, objeto único | MATLAB (§1.2) |
| **Delete** | séries | MATLAB (§1.6) |
| **Rename** | séries | MATCraft. No MATLAB é edição no nó (§1.5) |
| **Bring to Front** / **Send to Back** | séries de tipos que reordenam | MATCraft. Equivale a `uistack top/bottom` (`uistack.m:159-169`); **não** está no menu do Object Browser |
| **Property Inspector** | todas | MATCraft (foca o grupo) |

- **Nenhum menu na raiz (Figure)**, como no MATLAB (`e.id>1`, §1.2).
- O que não se aplica fica **desabilitado com o motivo** (D38), por exemplo: "Este renderizador não aplica
  nomes à legenda."

### 4.6 Degradação (D38/D41)

| Figura | Comportamento |
|---|---|
| Rust (inclui todo Octave, D41) | Tudo |
| CairoMakie / Plots.jl / WGLMakie (Julia) | Visível/ordem/apagar valem pela **projeção** (§5). **Rename** desabilitado com motivo enquanto `codegen`/`cairo_makie` fixarem `"data i"` (`cairo_makie.rs:71-72`). É a mesma regra do inspetor (`inspector.rs:464-469`) |
| Interativa (Plotly) | Visível/ordem pedem **regeneração**, não o script ao vivo (`without_live`, `model.rs:766-788`) |
| Imagem externa / `external` sem modelo / kernel Python (`kernel_ref`) | Só a linha raiz, com "Figura gerada pelo código" (como `inspector.rs:24-27`). Fora de escopo (D38) |

---

## 5. Plano por passos

Tamanhos: S ≈ meio dia, M ≈ 1–2 dias, L > 2 dias. "Hoje" = sem o E2.

| # | Passo | Tam. | Depende de | Hoje? |
|---|---|---|---|---|
| B0 | **Árvore só de leitura + seleção.** Seção "Object Browser" no inspetor; `Table` em árvore Figure ▸ Axes ▸ `dataN` ▸ Legend/Colorbar; seleção ↔ `figwin.pick`; `inspector::show` devolve o `Pick`; menu com "Property Inspector". Chave provisória: `Series(coluna)` | S/M | — | **Sim** |
| B1 | **Visibilidade de Legend/Colorbar** pelo toggle e por Hide/Show. Os booleanos já existem (`model.rs:684-685`) | S | B0 | **Sim** |
| B2 | **Rename com o modelo atual:** escreve em `inspector.legend.labels[col]` (só Rust, só não pizza). Mesma regra do inspetor (`inspector.rs:472-490`) | S | B0 | **Sim** (migra para `name` em B4) |
| B3 | **Chave = id do E2** (`BrowserKey::Series(u64)`) | S | **E2**, B0 | não |
| B4 | **Modelo:** `visible`, `name`, `removed`, `series_order`, `Pick::Legend/Colorbar`, `Fig::projected()`, `FigureRenderInputs` + `.fig` (§3.4) + testes: ida e volta, `.fig` v1 sem os campos, `paint`≡`interaction_layout` com série oculta/reordenada | M | **E2** | não |
| B5 | **Pintor e hit-test pela projeção** (§5.1): `paint`/`interaction_layout` recebem a figura projetada; `FigLayout::lines` volta a ser indexado **por coluna** (oculta = vazio); `line_at` testa do topo para o fundo | M | B4 | não |
| B6 | **Hide/Show de séries** (toggle + menu + rótulo esmaecido) | S | B4, B5 | não |
| B7 | **Reordenar** (`siblings_only`, Cmd/Ctrl+`]`/`[`, Bring to Front/Send to Back); recusado em barras/pizza/grade | S/M | B4, B5 | não |
| B8 | **Delete** (lápide, seleção → Axes, tecla Delete na lista) | S | B4, B5 | não |
| B9 | **Renderizadores externos pela projeção** (`codegen`, `cairo_makie`, Plotly) e **nomes** nos rótulos (`label=` com `name`), Octave incluído (E1) | M | B4, E1 | não |
| B10 | Vários eixos (`Axes(u64)`), `text()` livre com id, Data Tips. Fora desta fase | L | modelo de subplots | não |

**Ordem:** B0 → B1 → B2 (entregáveis agora) ∥ **E2** → B3 → B4 → B5 → {B6, B7, B8} → B9.

### 5.1 Por que tudo pela projeção (decisão central)

Existem dois jeitos de honrar ordem e visibilidade:

- **(A) Projeção:** antes de desenhar, montar uma `Fig` com as colunas permutadas e as ocultas removidas. O
  mesmo resultado vai para o pintor Rust, o `interaction_layout` e o código Julia/Plotly.
- **(B) Cada renderizador:** cada renderizador aprende `series_order`/`visible`.

Recomendo **(A)**:

- é **um** lugar;
- o pintor, `paint_bars`, `paint_polar`, `legend_entries`, `auto_limits` e `codegen` não mudam por dentro;
- a paridade Rust × externo (o risco "médio" de `plan-next.md` §5) fica garantida por construção.

**Consequências assumidas da (A)**, as mesmas em todos os renderizadores:

- Uma série oculta **sai da legenda** e **dos limites automáticos**. Os limites mudam ao ocultar, a menos que
  haja `view`/limites manuais. O MATLAB: **não confirmado** (§1.2).
- `fit_series`/`stat_lines` (`model.rs:710, 717`; `paint.rs:551-575`) apontam para **colunas**. A projeção
  remapeia `fit_series` para o índice projetado. Se a série ajustada estiver oculta ou apagada, os ajustes e
  as linhas de estatística **não são desenhados**, e o Basic Fitting avisa.
- As cores ficam com a série, porque `lines` é permutado junto. O índice `ORDER[i]` só vale na **criação**
  (`model.rs:857, 968`).

---

## 6. Riscos

1. **Z-order do pintor.** Hoje "a última coluna fica por cima" é implícito nos laços `for (si, s) in
   series.iter().enumerate()` (`paint.rs:468, 485`; `paint_bars`, `paint_polar` em `paint.rs:1152`). Com a
   projeção, a ordem vem de `series_order`, e `series_order` vazio **tem** de dar exatamente a figura de
   hoje. *Mitigação:* teste de imagem/`FigLayout` com `series_order` vazio = antes.
2. **Paridade `paint` × `interaction_layout`.** Elas já divergem para `Barh`/empilhadas, que no
   `interaction_layout` caem no ramo genérico (`paint.rs:243-253` × `paint.rs:1034-1066`). Ocultar/reordenar
   não pode aumentar essa divergência. *Mitigação:* estender o teste de `paint.rs:1247` com série
   oculta/reordenada. Reordenar já é recusado nesses tipos (§4.4).
3. **Índice de `FigLayout::lines`.** Hoje é posicional, com algumas exceções: o histograma empurra 1 entrada,
   as empilhadas fazem `extend(tops)` (`paint.rs:1065`). Depois da projeção, ele tem de voltar **por coluna**,
   senão `Pick::Line(i)` aponta para a série errada (`figures_window.rs:1797, 1815, 1909`). *Mitigação:*
   remapear num lugar só, no invólucro que chama `paint` (B5).
4. **`.fig`.** Os campos novos **sem** `?` (o `export.rs:178` mostra o perigo); `lines` continua por coluna;
   `legend.labels` espelhado; o teste de `.fig` v1 é obrigatório. O E3 está mexendo em `export.rs` agora:
   coordenar a ordem dos merges.
5. **Renderizadores externos.** Se B9 não sair junto com B6/B7, uma série oculta continua aparecendo no
   CairoMakie/Plots.jl. *Mitigação:* até B9, o toggle e o arrasto ficam **desabilitados com motivo** quando
   `fig.renderer != Rust`.
6. **Plotly interativo.** Ordem e visibilidade fora de `without_live`, ou o script ao vivo vai aplicar uma
   figura velha. Nomes: hoje os rótulos não são ao vivo em lugar nenhum.
7. **Duplo uso de `legend.labels`** (séries × fatias de pizza, `paint.rs:688-709`). Migrar só para tipos não
   pizza.
8. **Data Linking / Reuse Figure** (`set_data`, `model.rs:964-981`). Uma coluna nova ganha id novo e vai
   para o **topo** de `series_order`. Ids de colunas que sumiram ficam inertes (ignorados pela projeção).
9. **Python/matplotlib** (`matplotlib.rs:50` sobrescreve `lines` com o *snapshot* do kernel). Fora de escopo
   (D38). O browser fica só de leitura nessas figuras.
10. **Custo do undo.** `checkpoint` clona a `Fig` inteira com os dados. Um arrasto tem de gerar **um**
    checkpoint no `Reorder` final, não um por quadro.

---

## 7. Decisões de desenho propostas (para a DECISIONS.md)

1. **Nome e lugar:** "Object Browser" no topo do painel do Property Inspector, recolhível. Não é dock nem
   janela. É o desenho do R2026b, onde o `plotbrowser` foi removido.
2. **Ordem explícita, estilo por coluna:** `Fig::lines` continua indexado pela coluna de dados.
   `Fig.series_order: Vec<id>` (fundo → topo) guarda o z-order. O `.fig` v1 continua legível nos dois
   sentidos.
3. **Projeção única:** ordem, visibilidade e apagar se aplicam montando uma figura projetada que alimenta
   **todos** os renderizadores (Rust, `interaction_layout`, Julia, Plotly). Uma série oculta sai da legenda e
   dos limites automáticos em todos.
4. **Componente:** `Table<BrowserKey>` do Craft em árvore, com coluna de toggle, `ReorderRule::siblings_only`,
   rename, `deletable` e menu de linha. Legend/Colorbar são linhas com toggle ligado aos booleanos de D40.
5. **Visibilidade com caixa e com menu:** toggle por linha (pedido do dono) **e** Hide/Show no botão direito
   com rótulo esmaecido (R2026b). Apagar é lápide com undo, e a seleção vai para as Axes.

### Perguntas em aberto

- Uma série oculta deve **sair dos limites automáticos**? A (A) diz que sim. O MATLAB: não confirmado.
- Reordenar barras empilhadas (= mudar o empilhamento) deve ser permitido? A proposta recusa.
- O chip de cor da série na linha: o Craft aceita uma cor arbitrária no `label_chip`? Não confirmado.

---

## 8. O que depende do E2

- **B3 em diante** (chave estável da linha, `series_order`, `.fig` com ordem, undo/seleção que sobrevivem a
  reordenar).
- Três requisitos para o E2 (§3.1): id único na figura e não reaproveitado; `set_data` dá id às linhas novas;
  o `.fig` sem `id` recebe ids **antes** de ler `series_order`.
- **Não** dependem do E2: B0 (árvore + seleção), B1 (Legend/Colorbar) e B2 (rename via `legend.labels`).
