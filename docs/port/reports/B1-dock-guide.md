# B1 — Guia da API de docking (substitui `app/src/dock.rs`)

Levantado de `crates/ui-panels/src/docking/*` e `crates/ui-patterns/src/patterns/dock/*` (rev `bd74360`), do modelo em `crates/behavior/src/dock/*`, do egui do fork (`c455004`) e do exemplo real de app em `crates/ui-gallery` (`src/chrome/shell.rs:138`, `src/mock/panels.rs:98`, `src/viewer/layout.rs:132`). Paths relativos ao checkout do framework, salvo os `app/…`.

## 1. Modelo de dados

**(a) Zonas.** Não há quatro zonas: há uma árvore. `Layout { root: Option<Node<P>>, floating: Vec<Floating<P>> }` (`layout.rs:27–31`); `Node::{Split{axis,size,first,second}, Tabs{panels,active}, Stack{entries}, Dock{side,columns}}` (`node.rs:15–53`). `DockEdge` só tem `Start`/`End` (`groups.rs:14–22`), logo: esquerda/direita = `Node::Dock` (`node.rs:448`), **baixo não é dock** (é `Node::split(Axis::Y, …)` com o console no 2.º filho, `node.rs:113`) e centro = `Node::Tabs` (`node.rs:108`). As zonas de *drop* são 5 por corpo de grupo — `DockSide::{Start,End,Top,Bottom,Center}` (`mod.rs:59–88`) — recortadas por `zones(body, ZoneSize, rtl)` (`zones.rs:27`).

**(b) Ordem.** Abas de um grupo = `Group.panels: Vec<P>` com `active: usize` (`groups.rs:25–31`); grupos de uma coluna = `Column.groups: Vec<Group<P>>` (`groups.rs:65–69`); ordem na árvore = `first`/`second` do split.

**(c) Painel ativo.** `Group::active`/`active_panel()` (`groups.rs:56`); consulta `Layout::panel_state(&P) -> PanelState` (`layout.rs:304`, `PanelState` em `groups.rs:242`), e `Layout::location` (`layout.rs:250`) para o sítio.

**(d) Flutuante.** `Floating { id, column: Column<P>, rect, native: Option<Placement>, edge }` (`node.rs:77–99`); `Floating::new/single` (`node.rs:134/139`); id vem de `Layout::fresh_window_id` (`layout.rs:77`); `native` é a janela de SO (`node.rs:88–91`).

**(e) Coluna icónica.** `Column.iconic` + `iconic_width` (`groups.rs:71–83`), desenhada por `IconicColumn` (`iconic.rs:258`), modo `IconicMode::{Flyouts,Rail}` (`iconic.rs:113`) + `DockConfig::iconic_mode` (`config.rs:204`); flyouts em `IconicColumn::show_flyouts` (`iconic.rs:409`).

**(f) O que o app fornece.** Nenhum trait para o painel: `P` é um **valor simples** `Clone + Eq + Hash + Debug + Send + Sync + 'static` (`area.rs:183`), `Serialize`/`Deserialize` porque `Layout`/`Workspace`/`Group` guardam `P` (`layout.rs:22–23`, `workspace.rs:30–31`, `groups.rs:22–25`). Dois traits: `PanelSpecs<P>: PlainData` (`panels.rs:19`) dentro de um `Tracked<S>` (é o `SpecSource`, `panels.rs:32–41`) e `DockPanels<P>` para os corpos (`panels.rs:74`). `PanelSpec` (`spec.rs:231`) carrega label, icon, `limits`, `heights`, `float_size`, `window_kind`, `canvas`, `grid`, `footer`, `count`, `caption`, `swatch`, `documents`, `host_body`, `command_scope`; builders em `spec.rs:293–438`. Permissões: `Permissions::ALL`/`PROTECTED` (`policy.rs:44/58`).

## 2. Assinaturas

```rust
// O caminho normal: o padrão monta tudo (SplitArea + DockColumn/IconicColumn + DockGroup + FloatingGroup).
DockArea::new(label: impl Into<Label>, workspace: Bind<'a, Arc<Workspace<P>>>, specs: &'a Tracked<S>,
              panels: &'a mut dyn DockPanels<P>, config: DockConfig) -> Self            // area.rs:254
DockArea::read_only(label, &Arc<Workspace<P>>, &Tracked<S>, &mut dyn DockPanels<P>, DockConfig) -> Self  // area.rs:284
DockArea::top_inset(self, f32) -> Self                                               // area.rs:299
DockArea::show(self, ui: &mut Ui) -> DockAreaOutput<P>                               // area.rs:952
// props (setters derivados): .hide(HidePanels) .maximized(Option<P>) .auto_collapse(bool) .locked(bool)
//   .flyout(Bind<Option<P>>) .focus(P) .raise(P) .current_panel(P) .rail_footer(P)     // area.rs:184–246
// DockAreaOutput: actions, requested, events, focused, pressed, picked, error, edit, float_space,
//   columns, windows, window_files, window_events, forwarded_events, sources        // area.rs:86–150

// Peças que o padrão usa por dentro; só se o app escrever um dock próprio.
DockRoot::new(take_drop: impl FnMut(&mut Cx<DockRoot<T>>) -> Option<T>) -> Self      // root.rs:79
DockRootStyle::sizes() -> &DockSizes                                                 // root.rs:32
SplitArea::new(label, Bind<Layout<P>>, FrameRules<'a, P>, revision: u128) -> Self     // mod.rs:335
SplitArea::pair(label, Axis, (P, P), SplitSize, FrameRules, revision) -> Self         // mod.rs:359
SplitArea::first_alone_when_tight(self) -> Self                                      // mod.rs:375
DockColumn::new(label, dock: Id, &Column<P>, spec: &dyn Fn(&P) -> PanelSpec) -> Self // dock_column.rs:237
DockColumn::show_groups(self, &mut Ui, view: impl FnMut(&Group<P>, Rect, &mut Ui, &mut BodyCx)) -> DockColumnOutput<P>  // dock_column.rs:262
IconicColumn::new(label, dock: Id, &Column<P>, open: Bind<Option<P>>, spec) -> Self   // iconic.rs:358
FloatingGroup::new(title, rect: Rect) -> Self; .show_group(&mut Ui, body)            // floating.rs:376/476
DockGroup::new(anchor: P, panels: Titles, active: PanelKey) -> Self                  // group.rs:499
DockGroup::titled() / .footer(closure) / .take_focus() / .tab_look(PanelTabLook)      // group.rs:552/563/573/581
Splitter::new(axis: Axis) -> Self                                                    // splitter.rs:52
GroupGrip::new(unit: DragUnit<P>, active: PanelKey) -> Self                          // group.rs:176
WindowMenuRows::new(&Layout<P>, &dyn SpecSource<P>, order: &[P]) -> Self; .show(&mut Ui)  // window_menu.rs:42/54
StackSections                                                                        // stack.rs:133
```

`DockPanels`: `body(&mut self, &P, &mut Ui, &mut BodyCx)` (`panels.rs:81`), `group_view` (109), `group_header` (130), `footer` (90), `panel_rows` (165), `content(&P) -> Option<u64>` (100). `PanelSpecs`: `spec(&P) -> PanelSpec` + `permissions(&P) -> Permissions` (`panels.rs:19–30`).

## 3. Estado e persistência

- O estado do dock **é** `Arc<Workspace<P>>` no app (`workspace.rs:33`); guardar **um** `Arc` entre passes e clonar o `Arc`, nunca o `Workspace` (`area.rs:250–253`). `Workspace` = `layout` + `hidden: Vec<(P, Location<P>)>` + `floated` (`workspace.rs:36–53`).
- Toda escrita no `Arc` passa pelo `Bind`: `Bind::bound(&mut *dock)` escreve, `Bind::given` só reporta (`values.rs:185–193`); `Workspace::revision()` (`workspace.rs:115`) é o que faz o `DockArea` reler specs e layout (`area.rs:983`).
- Persistência: `serde` em `Workspace` (com `version`, `workspace.rs:36–39`) e em `Layout` (`layout.rs:22–23`); o gallery guarda o texto JSON num campo de settings e no load chama `Workspace::reconcile` (registados, permissões, default) — `viewer/layout.rs:170–190`, `workspace.rs:501`. Workspaces nomeados = `WorkspaceSet`/`NamedWorkspace` (`workspaces.rs:123/33`), também serde.
- **`SectionLayout` não é isto**: é a ordem/oculto/dobrado/fixado das *secções de uma sidebar* (`sections/layout.rs:1–10`, `121`), consumida só por `ReorderableSections` (`sections/reorderable.rs:166`). O dock não a usa em sítio nenhum; a menção a ela na B2 do `MAP.md` não se aplica ao dock (não confirmado o que a B2 queria dizer — ver `## Aberto` no fim).

## 4. Equivalência com `app/src/dock.rs`

| `app/src/dock.rs` | framework |
|---|---|
| `Zone::Left`/`Right` | `Node::Dock { side: DockEdge::Start/End, .. }` (`node.rs:37–53`) |
| `Zone::Bottom` | `Node::split(Axis::Y, ..)` com a faixa no 2.º filho — não há dock de baixo (`groups.rs:14–22`) |
| `Zone::Center` (abas ao lado do Editor/Figures) | `Node::Tabs` (`node.rs:27–33`) |
| `Dock.slots: Vec<(Zone, Panel)>` + `in_zone` | `Layout.root` + `Column.groups` + `Group.panels` (`groups.rs:25–69`) |
| `Preset::{TwoColumn,ThreeColumn,CommandOnly}` | não existe: layout construído à mão (`viewer/layout.rs:132–155`) e guardado como `Workspace`; ver §6 |
| `place(panel, zone)` / arrastar para zona | `Action::Move{panel, anchor, placement}` (`action.rs:106–118`) ou drop do `DockArea` (zona de 5 lados, `zones.rs:27`) |
| realce do drop (pintado à mão, `app/app/panels.rs:356–372`) | pintado pelo `DockArea`/`drop.rs`; o app não desenha nada |
| `toggle/hide` + `last: Option<Zone>` | `Workspace::set_visible` (`workspace.rs:320`) e `hidden` com `Location` — volta ao sítio exacto, não à zona |
| `workspace_collapsed` (faixa de 22 px com o corpo, `app/app/panels.rs:186–190`) | `Group::minimized` (só strip, `groups.rs:32`) ou `DockHeights` (`spec.rs:18–30`); a faixa *com corpo* não tem equivalente |
| `dock_sizes` (fracções por chave de string) | dentro do modelo: `SplitSize` (`split.rs:6`), `Group.height`/`Column.width`/`iconic_width` (`groups.rs:36/71/77`) |
| `detached_panels` + botão "Dock" | `Action::Float` / `Action::Restore` (`action.rs:119/365`) + `FloatingGroup` + `DockConfig::native_windows` |
| `dock_header` (ícone, drag, ×, hover-only, `app/widgets.rs:194–223`) | `DockGroup` faz o strip/banda/×; `group_header` só para extras (`panels.rs:130`) |
| `panel_dock_menu` (Undock/Mover/Ocultar, `app/app/panels.rs:309–325`) | `DockCommands` (`commands/dock.rs:16–59`) + `DockPanels::panel_rows`; menu da aba é do framework |
| menu View ▸ Panels | `WindowMenuRows` (`window_menu.rs:42`) |
| `active_pane` (acento no cabeçalho) | `DockConfig::current_outline` (`config.rs:218`) + prop `current_panel`; foco em `DockAreaOutput::focused/pressed` |

## 5. Ordem de implementação para a B1

1. `Panel` do app: enum `Clone+Eq+Hash+Debug+Send+Sync+'static` + `Serialize/Deserialize` (pode ser o actual `app/src/dock.rs:14–21`, sem `Zone`); `label`, `icon` → `IconSpec`, `home` → sítio no layout default.
2. `PanelSpecs` num `Tracked<Specs>` (`PlainData`): label, icon, `limits` (obrigatório — é o que `FrameRules` lê, `tree.rs:27–47`), `heights`, `window_kind`, `permissions`, `host_body(true)` enquanto o corpo for egui do app (`spec.rs:279–285`).
3. `DockPanels::body` por painel — é o actual `panel_body` (`app/app/panels.rs:246–257`); `panel_rows` = linhas do menu do painel; `content()` só quando houver versão.
4. Layouts default em `Layout`/`Node`/`Column`/`Group` (modelo do `viewer/layout.rs:132`) e `Workspace::new` (`workspace.rs:84`); `reconcile` no load (`workspace.rs:501`).
5. Comandos: Undock→`Action::Float`, Dock→`DockCommands::DockPanel` (volta ao sítio guardado via `Action::Restore`, `commands/dock.rs:24–25`), Ocultar→`set_visible(false)`, Mostrar→`WindowMenuRows`/`Action::Open`.
6. Ligar em `AppShell` (o `DockArea` não usa `egui::Panel`: desenha-se num `&mut Ui`, `area.rs:952`), aplicar/observar `DockAreaOutput`, e só depois apagar `dock.rs` e os sizes de `dock_sizes`.

## 6. Lacunas

- **Presets nomeados** (MATLAB `Two Column`/`Three Column`/`Command Window Only`): não há tipo "preset" no dock. A biblioteca oferece `WorkspaceSet`/`NamedWorkspace` + diálogos da B2 (`workspaces.rs:123`, `ui-patterns/.../dock/workspace_dialogs.rs:73/186/520`); o **conteúdo** de cada preset e os nomes são `app-only`. Não é lacuna de biblioteca.
- **`Zone` de 4 sítios fixos** e `Panel::home()`: `app-only` (mapa painel→sítio no layout default). O framework é mais geral (2 docks + splits + qualquer profundidade) — novo melhor.
- **Faixa colapsada com corpo** (`workspace_collapsed`): `app-only`; aproximar por `Group::minimized` (só strip) ou `DockHeights::compact`. Não confirmado que a faixa *com corpo* exista no framework — é decisão de desenho da B1.
- **`dock_sizes` por chave de string**: desaparece (vive no modelo). Nada a implementar.

## 8. Aberto

- B2 do `MAP.md` cita `SectionLayout` para workspaces, mas ela é das secções de sidebar (§3). Pergunta ao lead: a B2 queria `WorkspaceSet`, ou há uma sidebar de secções no app a portar por `ReorderableSections`?
- A faixa colapsada com corpo (§6) precisa de decisão antes da comparação: `Group::minimized` muda a forma, `DockHeights::compact` mantém o corpo mas não a altura de 22 px.

## 7. Armadilhas

- **Id do dock e viewport**: `ui.scope_id().with(("dock area", label, window))` (`area.rs:978`). Estado do `DockArea` (flyout aberto, grupo focado, arrasto) vive no contentor dessa id; duas janelas com a mesma `label` no mesmo `Ui` partilham-no. Passar a janela certa (dentro de `AppShell` ela entra na conta, `area.rs:250–253`).
- **`AsIdSalt`**: no fork `Id::new` está deprecado e os contentores tomam `impl AsIdSalt` — `egui::Panel::left(impl AsIdSalt)` (`egui/containers/panel.rs:252`), `trait AsIdSalt` (`egui/id_salt.rs:7`), `ui.id()`→`ui.scope_id()`. Afecta o código do app, não o do dock.
- **`Ui` pai**: o corpo do grupo é um `Ui` com o espaçamento do grupo; código egui do app só se porta igual com `PanelSpec::host_body` (`spec.rs:279–285`, `panels.rs:70–79`). Sem isso, margens/espaçamentos mudam e o layout "salta" na comparação.
- **Perder o layout**: (1) `Workspace` novo por frame = revisão nova = todas as specs relidas por frame (`area.rs:250–253`); (2) escrever `Arc::make_mut` à mão em vez de deixar o `Bind` escrever; (3) `groups.rs:14–22` — pedir dock de baixo; (4) `Workspace::validate` recusa e o `DockArea` desenha **nada** (`area.rs:53–58`, `DockAreaOutput::error`); (5) `replace` em vez de `apply` mata um arrasto a meio (`workspace.rs:26–29`, `workspace.rs:155`).
- **Ids de painel**: `PanelKey::of(panel)` é o hash do valor (`mod.rs:96–107`); painéis com `Hash` instável por frame perdem a identidade das abas.
- **`Titles`/`PanelTitle`** são construídos pelo `DockArea` a partir das specs; o app não os preenche (`mod.rs:126–166`).
