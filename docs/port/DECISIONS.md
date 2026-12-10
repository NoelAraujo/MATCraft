# Decisões do lead

O usuário não acompanha a execução e não responde perguntas. Então **toda dúvida de desenho vira uma decisão registrada aqui**, com o motivo e a consequência. Um agente que discordar de uma decisão abre um item em `## D12 — `highlight_identifier` passa a trabalhar por palavra

**Decisão.** A função que destaca o identificador sob o cursor e as suas ocorrências foi
reescrita para varrer o texto em palavras e partir as seções do `LayoutJob` ao pintar.

**Motivo.** O epaint 0.37 funde seções vizinhas de formato igual em `LayoutJob::append`
(`epaint/src/text/text_layout_types.rs:238`). O algoritmo antigo exigia uma seção por token e
passou a não encontrar nada — o teste `highlights_complete_identifiers_only_in_code` falhou com
`[]` em vez de `[0..6, 26..32]`. Não é workaround: o algoritmo novo lê o texto, não o formato
das seções.

**Consequência.** O destaque continua o mesmo na tela e passa a funcionar com seções fundidas.
Ganho colateral: a checagem de "está em código" agora usa os literais e os comentários, não o
formato da seção.

---

## D13 — Teste do divisor do dock fica `#[ignore]` até a B1

**Decisão.** `restaurar_altura_da_divisoria_entre_files_e_workspace` ficou `#[ignore]` com
motivo escrito, em vez de ser deletado ou contorcido.

**Motivo.** No 0.37 o `PanelState` de um painel é guardado sob `Panel::id(ui_pai)`, derivado do
Ui que contém o painel, e não sob o `Id` que o app passa como sal. O teste procurava o estado
pelo `Id` da chave e recebia `None`. O divisor do dock é substituído pelo dock do framework em
B1, e o teste é reescrito lá; manter o teste contorcido agora só criaria dívida.

**Consequência.** 7 testes ignorados (6 já eram, por exigirem kernel). O `#[ignore]` carrega o
motivo, e a B1 tem o item "reescrever este teste" no done-when.

---

## D14 — `craft` pina `main`, não `next` (que não existe em público)

**Decisão.** A dependência `craft` fica em `craft-libs` **`main`**, rev
`bd743607618fb75dd502b546b4d5a57db2c40887`.

**Motivo.** O `git ls-remote` do repositório só tem `main`; a branch `next` que o porting
descreve não está publicada. O próprio porting diz que apps pinam `main` até o port terminar.

**Consequência.** O app segue o ramo que os outros apps usam hoje. Quando `next` aparecer
(ou o merge para `main` acontecer), o repin é a tarefa de sempre (PLAN §4.5).

---

## D15 — O `Cargo.lock` foi re-resolvido por inteiro

**Decisão.** `cargo update` completo, uma vez, para aceitar o `craft`.

**Motivo.** Os manifestos do craft pinam versões exatas (`toml = "=1.1.8"`, `icu_locale_core
~2.3`). O lock do app, congelado desde antes, fixava `toml 1.2.3`, e o resolver recusava
("all possible versions conflict with previously selected packages"). Re-resolver deixou o
cargo escolher um conjunto compatível.

**Consequência.** O grafo passou de 591 para **846 pacotes** (85 crates do craft) e algumas
dependências subiram de patch/minor (por exemplo `xcursor`). É a maior mudança de lock do
port; fica registrada aqui e no commit. O pin do egui/winit continua o do fork
(`cargo xtask check-lockfile` confirma as 10 crates).

---

## D16 — P0.3 dividida em P0.3a (dependência) e P0.3b (Host + embed)

**Decisão.** A P0.3 vira duas tarefas: **P0.3a** declara, resolve e compila o `craft`
(sem usar); **P0.3b** instala o `Host` e os hooks `embed`.

**Motivo.** A superfície de integração é grande e cheia de tipos novos: `InstallSpec` tem 17
campos (`ShellInfo`, `WindowSystem`, `StyleReplacements`, `SystemReader`, `WheelModifiers`,
`PenSource`, …), `FrameInput` exige `RootEnv`, `CommandInput`, `Host` e `WindowInput`, e o
`Host` só existe com serviços (`SectionStore`, `Commands`, `Files`, `Jobs`). Fazer isso de uma
vez junto com a mudança de lock mistura dois riscos: "o grafo resolve?" e "o runtime instala?".
Separadas, cada uma tem um sinal binário de sucesso.

**Consequência.** P0.3a termina com `craft` compilando nos dois alvos e a suíte intacta.
P0.3b começa com um `Host` mínimo (`thread jobs`, seções em memória, `NoCommands`,
`NoPickFiles`) e só então os hooks.

---

## D17 — `NoWindows` como sistema de janelas (temporário)

**Decisão.** O `InstallSpec` usa `Arc::new(craft::window::system::NoWindows)`.

**Motivo.** O runtime só precisa hospedar janelas que o app abra como viewport próprio; hoje o
MATCraft abre as janelas de ferramenta com `show_viewport_immediate` do egui, que continuam
sendo do egui. Ligar `SystemWindows` agora sem as janelas ainda portadas só criaria um
caminho de janela que ninguém usa.

**Consequência.** A tarefa B (painéis destacados) troca para `SystemWindows`/`ListingWindows` e
liga `before_ui` de verdade (hoje ele roda, mas o runtime não tem janela para rotear).

---

## D18 — A fonte do app passa a ser `app_face` do `UiFonts`

**Decisão.** `setup_style` não chama mais `ctx.set_fonts`; a Liberation Sans entra como
`UiFonts::app_face("Liberation Sans", …, &[FontRef::proportional()])` em
`craft_runtime::Runtime::install`.

**Motivo.** O `embed::install` instala o runtime e depois as fontes; um `set_fonts` posterior
apagaria as famílias que o framework registra. A face do app é justamente o que o `UiFonts`
existe para carregar.

**Consequência.** Uma fonte, um dono. `setup_style` fica só com o look (cores, tamanhos de
texto, espaçamentos), que a P1.1 troca pelo tema.

---

## D19 — wasm instala o `Host`, mas não o runtime `embed`

**Decisão.** No wasm, `Runtime::install` instala só o `Host`; `embed::install`, `before_input`,
`logic` e `before_ui` são nativos por enquanto.

**Motivo.** `InstallSpec` precisa de `ShellInfo`/`WindowSystem`/`SystemReader` nativos, e a
plataforma web do framework (`craft-web-api`) é a tarefa G3. Instalar meio runtime no
navegador não daria paridade nenhuma.

**Consequência.** `craft::host::default_jobs()` já escolhe `InlineJobs` no wasm, então o `Host`
funciona nos dois alvos. A área G3 fecha a paridade.

---

## D20 — `FrameOutput` é descartado até a P1.6

**Decisão.** O closure de `before_input` ignora o `FrameOutput` e devolve só `RootEnv::default()`
+ `Host`.

**Motivo.** O `FrameOutput` traz os comandos que o runtime disparou (⌘Q, F6, Esc como
`Intent`). O app ainda tem a sua tabela de atalhos (P1.6), e executar os dois ao mesmo tempo
duplicaria ações.

**Consequência.** O runtime já toma as teclas (Tab/F6/Esc/F10/⌘Q) mas o app não reage aos
comandos dele; a P1.6 liga a tabela de comandos e apaga a tabela antiga.

---

## D21 — O tema do app é embutido, não lido do suite

**Decisão.** `matcraft.json` e `sizes.json` entram por `include_bytes!` em `craft_runtime`, e o
`RootEnv` é montado com `library_theme`.

**Motivo.** O app ainda não tem settings (P1.8) nem o store do suite; ler de disco no arranque
criaria um segundo caminho de configuração antes de existir o primeiro. O tema também é
identidade do app, não preferência: ele é o default que o usuário pode trocar depois.

**Consequência.** Quando a escolha do usuário existir (`AppChoice`/`selection.json`), ela é
aplicada por cima. O caminho de leitura de disco já está pronto no `craft-theme-store`, então
nada é jogado fora.

---

## D22 — `sizes.json` que não valida cai no default, com teste guardando

**Decisão.** `AppSizes::parse_or_default` no arranque, mais um teste que exige que o arquivo
embutido passe no `parse`.

**Motivo.** Um override de tamanho quebrado não pode impedir o app de abrir. Mas o arquivo é
nosso, e o teste garante que o caminho de fallback nunca é o que roda de verdade.

**Consequência.** O erro aparece no CI (teste vermelho) em vez de na tela do usuário.

---

## D23 — A varredura de cor é por arquivo, com o dono da área

**Decisão.** O sweep de `const` de cor para `theme::*()` é feito arquivo por arquivo, por quem é
dono do arquivo, com `cargo check` entre um e outro. Só `widgets.rs` (fundação) foi convertido
pelo lead de uma vez.

**Motivo.** Um sweep global de 346 sítios atravessa definições homônimas que não são a paleta da
UI: `chart.rs` tem um `const BG: Rgb = [255,255,255]` do seu rasterizador, `editor.rs` tem um
`pub const TEXT` da sintaxe, e uma lista de `use` de várias linhas em `app.rs` foi atingida na
continuação. Nenhuma dessas é cor de interface, e todas quebraram o build.

**Consequência.** O diff de cada área mostra só as cores dela, e o `cargo check` localiza o erro
no arquivo que o autor está tocando. O `widgets.rs` já não tem literal de cor.

---

## D24 — A tradução procura pela fonte em inglês

**Decisão.** O catálogo do app tem contexto vazio e o **inglês** como fonte (`\tClose\tFechar`), e o
código chama `crate::tr("Close")`. A chave semântica da extração (`chrome.about.tooltip`) fica só
no registro em `docs/port/i18n/`.

**Motivo.** O `craft-i18n` resolve por `I18n::t(lang, fonte)`, e o fixture do crate usa contexto
vazio. Uma busca por chave exigiria `get(lang, contexto, fonte)` e obrigaria o app a carregar as
duas colunas em cada chamada — o oposto de "a interface pede significado".

**Consequência.** Duas fontes iguais com traduções diferentes colidem; aconteceu 2 vezes em 1120.
Se uma área precisar das duas, a linha ganha contexto e a chamada passa a `I18n::get`.

---

## D25 — `tr()` é um atalho para código sem `Ui`

**Decisão.** `crate::tr(fonte)` lê um `I18n` em thread-local, instalado no arranque com o **mesmo**
`Arc` que vai no `Host`.

**Motivo.** Muito do desenho do app (rótulos de ação, nomes de painel, textos de menu) acontece em
funções sem `ui` à mão; exigir `ui` só para traduzir forçaria plumbing em centenas de sítios.
Não há segundo catálogo: é o mesmo objeto que o `Host` carrega.

**Consequência.** Sem tradutor instalado (testes que não montam o runtime) `tr()` devolve a fonte,
então nenhum teste existente muda. A área que quiser o caminho canônico usa `Host::of(ui).i18n()`.

---

## D26 — Chords contextuais ficam na tabela antiga até a área migrar

**Decisão.** `commands.rs` declara os 15 comandos globais; `shortcuts()` mantém os chords
contextuais (busca do editor, marcadores), os alternativos do navegador e o Esc do menu.

**Motivo.** Esses chords dependem de foco e de widgets que ainda não são componentes do
framework (o editor de código é a área D, a busca é D3). Mover o chord sem mover o widget
mudaria o roteamento de foco. O que é global e incondicional já está no keymap.

**Consequência.** `shortcuts()` encolheu de ~120 para ~40 linhas e some quando as áreas D e A
migrarem. Nenhum chord é tratado nos dois lugares: o que está em `commands.rs` saiu de
`shortcuts()` na mesma mudança.

---

## D27 — O console em baixo é um split, não um dock

**Decisão.** A `Zone::Bottom` do app (Command Window / Terminal) vira `Node::split(Axis::Y, …)` no
nó central, e não uma coluna de dock. Só `Zone::Left`/`Zone::Right` viram docks (`DockEdge` tem
apenas `Start`/`End`).

**Motivo.** O dock do framework organiza colunas nas duas bordas; o "embaixo" não é um dock de
coluna. Tentar forçá-lo criaria um modelo que o framework não tem.

**Consequência.** A B1 desenha o divisor do split com `SplitArea`, e o painel de baixo continua
podendo ser arrastado para uma coluna depois (é `replace` do nó). A comparação da B1 precisa
julgar a diferença de comportamento do divisor.

---

## D28 — `workspace_collapsed` (faixa de 22 px) vira `Group::minimized`

**Decisão.** O estado colapsado do Workspace usa `Group::minimized` (o grupo mostra só o strip).
A aparência de "corpo a 22 px" do app não é reproduzida.

**Motivo.** O framework não tem um grupo com corpo de 22 px; `DockHeights::compact` muda a altura
dos grupos, não a forma. Reproduzir os 22 px exigiria um componente próprio para o painel.

**Consequência.** Diferença visual registrada para a comparação da B1 (o colapsado fica igual em
comportamento, diferente em altura). Se a diferença incomodar na revisão, a saída é a área B
declarar um grupo com altura própria.

---

## D29 — Em `embed`, o app resolve os chords da declaração

**Decisão.** Os chords globais são resolvidos por `Cmd::shortcut()`, que lê o chord padrão dos
`defs()` do `#[derive(CommandSet)]`, e não de uma tabela própria. Quando o runtime entregar um
comando em `FrameOutput::fired`, a resolução local é pulada (`runtime_fired`).

**Motivo.** O key stage do keymap só roda na pipeline de pass do Craft (`frame.rs::begin_pass` →
`keys::begin` → `commands::begin`); um app em `embed` desenha a própria UI e não executa esse
estágio, então `fired` fica sempre vazio. Sem a resolução local, a P1.6 teria deixado o app sem
atalho global nenhum.

**Consequência.** Uma declaração, uma resolução. O dia em que o framework expuser o key stage em
`embed`, basta o `accept_fired` entregar: a resolução local se desliga sozinha. O custo é que a
tabela de chords é lida a cada quadro por `Cmd::ALL` (15 comandos, desprezível).

---

## D30–D32 — o que a B1b decide antes de renderizar

Ver `docs/port/reports/B1.md` §«O desenho que falta decidir». Em resumo:

- **D30**: a faixa de ícones vira `IconicColumn` e o painel de ferramentas vira `Panel::Tools` no
  dock; `tool_panels.docked_in`/`floating_open` saem.
- **D31**: `Saved.dock` vira `Saved.workspace` (JSON do `Workspace`), com migração de uma versão a
  partir das zonas antigas; `dock_sizes` é descartado.
- **D32**: painel destacado vira `Floating`/`FloatingGroup`; o `show_viewport_immediate` por painel
  sai.

**Motivo.** Sem estas três, a `DockArea` não pode substituir o desenho: o app tem duas laterais
paralelas, um formato de persistência que não é o do layout e um mecanismo próprio de janelas
destacadas.

---

## Revisitar` em vez de contornar.

Formato: data, decisão, motivo, consequência.

---

## D1 — P0.4 antes de P0.2 (ordem das ondas invertida)

**Decisão.** A divisão de `app.rs`/`actions.rs` (P0.4) roda **antes** da migração do egui (P0.2).

**Motivo.** P0.4 não depende do egui nem do `craft`: é refatoração pura, verificável com o build atual. Ela é o que destrava qualquer paralelismo (o arquivo de 1570 linhas com ~130 campos é o ponto de conflito número um). P0.2 toca todos os arquivos e se beneficia de já os encontrar divididos.

**Consequência.** O `PLAN.md` §3 teve a ordem das ondas W1/W2 trocada. Sem risco de conflito: as duas continuam sequenciais.

---

## D2 — Sem root sem janela

**Decisão.** O MATCraft **não** adota `RootViewportMode::Windowless`.

**Motivo.** O modo exige Wayland/Present-EGL e trava em X11 sem `EGL_KHR_surfaceless_context`; o webview do Plotly (`wry`/WebKitGTK) é X11-only. O app tem uma janela de documento e algumas janelas de ferramenta, não "uma janela por documento".

**Consequência.** Fica `ShellApp`/`AppShell` normal. `DocumentWindow`/`ViewportWindow` são usados só para painéis destacados e para a janela Figures.

---

## D3 — Figuras e terminal ficam `app-only`

**Decisão.** O desenho de figuras (37 tipos), o canvas 3D, o gráfico de análise e a grade de terminal continuam código do app, sobre `Canvas`, painter e componentes.

**Motivo.** Não há componente de gráfico nem de terminal na biblioteca; o §4.6 permite componente próprio de app como último degrau, e o MAP já classifica esses itens como `app-only`. Criar uma família de gráfico seria trabalho de biblioteca sem consumidor provado.

**Consequência.** F2/F3/E2 não viram tarefa `L`. O que sai do app é só o que o framework já tem.

---

## D4 — A cara MATLAB vira tema

**Decisão.** `matcraft` é um tema do suite: seeds da paleta MATLAB, `shape` com radius 0 e bevel 1 pt, `icon_pack: "matcraft.matlab"`. A densidade vai em `sizes.json` dentro dos limites do validador.

**Motivo.** §4.5 dá ao app o layout, a densidade default e as cores próprias; §5.3 e suite-themes dão o pacote de ícones. Nada disso é código de UI.

**Consequência.** `widgets.rs` perde as `const` de cor; `icons.rs` perde o desenho. Os glifos sobrevivem como dado do pacote.

---

## D5 — Limite de memória no build

**Decisão.** `app/.cargo/config.toml` fixa `build.jobs = 2`. Cada tarefa usa `cargo check`; `cargo test --workspace` e `cargo build` são da integração.

**Motivo.** A máquina tem ~7 GB livres e o grafo compila gtk, webkit2gtk, egui, resvg, axum e alacritty_terminal. Com 12 núcleos o pico estoura.

**Consequência.** Builds mais lentos; um cargo por vez. `cargo check -j4` na linha de comando ainda vence o arquivo, mas o agente precisa de motivo.

---

## D6 — `xtask` sem dependências

**Decisão.** O `xtask` é std puro: lê `Cargo.lock` como texto e faz as contagens do §7 com `fs`/`matches`.

**Motivo.** Um portão que precisa baixar crates para rodar não roda numa árvore fria, e competiria por memória com o build que ele audita.

**Consequência.** Se um dia precisar de JSON, entra `serde_json` e só.

---

## D7 — Sem perguntas: decisão registrada e tarefa `blocked`

**Decisão.** Nenhum agente para por dúvida. Ou decide e registra aqui, ou marca a tarefa `blocked` em `STATUS.md` com o motivo e segue para outra.

**Motivo.** O usuário não responde.

**Consequência.** O risco de decisão errada é aceito e auditável: todas estão nesta página e cada uma tem motivo.

---

## D8 — Tarefas `L` estão bloqueadas por acesso externo

**Decisão.** L1–L5 (ribbon, `craft-code`, ícone multicolor, navegador de arquivos, editor de keymap) ficam `blocked-externo` até existir acesso de escrita a `storytold/craft-libs`.

**Motivo.** O porting §2 diz que mudança de framework vai para `next` como PR normal, e o app não pode corrigir o framework por dentro. Não temos permissão de escrita nesse repositório.

**Consequência.** As áreas A (chrome), D (editor) e E (console) ficam bloqueadas nas partes que dependem de G1/G2. O que **não** depende delas segue: P0.1, P0.4, P0.2, P1.1/P1.2/P1.5/P1.6/P1.7/P1.8, B1–B16 (dock e painéis usam componentes que já existem), C1–C6 (diálogos idem), F1–F3 e F5–F9 (figuras app-only) e G1–G6.

---

## D10 — P0.4 divide arquivos, não campos

**Decisão.** A P0.4 move os **tipos e as funções** de `app.rs` para módulos por área (`app/types.rs`, `app/persistence.rs`, `app/connection.rs`, `app/editor_cmds.rs`) e mantém **um** `struct MATCraft`, com os campos agrupados por área e comentados.

**Motivo.** Quebrar os ~130 campos em 10 sub-estruturas obriga a reescrever todo acesso `self.x` → `self.area.x` em ~44 mil linhas, em todos os arquivos, com conflito garantido e risco alto para benefício pequeno. O conflito que paralisa o port é **por arquivo**, não por campo: `app.rs` é um arquivo só, e depois da P0.4 ele fica com a struct, o `new` e o `sync_window_state` — nada que uma área precise reescrever.

**Consequência.** `app.rs` continua sendo um arquivo compartilhado, com regra de **seção**: cada área só acrescenta campos no fim da sua seção marcada, nunca reordena nem move. Conflito de campo vira conflito de uma linha, resolvido pelo lead. Registrado em `OWNERSHIP.md`.

---

## D11 — Dispatch de `actions.rs` cresce por área, não por big bang

**Decisão.** O `enum Action` e o `match` de `apply` continuam existindo; cada área, ao mexer num conjunto de ações, extrai os braços para `apply_<área>` no **seu** arquivo. Não há tarefa de "dividir actions.rs" de uma vez.

**Motivo.** 90 braços de `match` movidos de uma vez, sem build rápido para verificar, é a receita de um diff ilegível e de uma regressão silenciosa. Extrair por área mantém cada diff revisável e alinhado com a tarefa que já mexe naquele comportamento.

**Consequência.** `actions.rs` encolhe ao longo das ondas em vez de encolher na P0.4. A regra "um mecanismo por conceito" continua valendo: quando a área extrai os braços, o `match` fica só com o roteamento.

---

## D12 — `highlight_identifier` passa a trabalhar por palavra

**Decisão.** A função que destaca o identificador sob o cursor e as suas ocorrências foi
reescrita para varrer o texto em palavras e partir as seções do `LayoutJob` ao pintar.

**Motivo.** O epaint 0.37 funde seções vizinhas de formato igual em `LayoutJob::append`
(`epaint/src/text/text_layout_types.rs:238`). O algoritmo antigo exigia uma seção por token e
passou a não encontrar nada — o teste `highlights_complete_identifiers_only_in_code` falhou com
`[]` em vez de `[0..6, 26..32]`. Não é workaround: o algoritmo novo lê o texto, não o formato
das seções.

**Consequência.** O destaque continua o mesmo na tela e passa a funcionar com seções fundidas.
Ganho colateral: a checagem de "está em código" agora usa os literais e os comentários, não o
formato da seção.

---

## D13 — Teste do divisor do dock fica `#[ignore]` até a B1

**Decisão.** `restaurar_altura_da_divisoria_entre_files_e_workspace` ficou `#[ignore]` com
motivo escrito, em vez de ser deletado ou contorcido.

**Motivo.** No 0.37 o `PanelState` de um painel é guardado sob `Panel::id(ui_pai)`, derivado do
Ui que contém o painel, e não sob o `Id` que o app passa como sal. O teste procurava o estado
pelo `Id` da chave e recebia `None`. O divisor do dock é substituído pelo dock do framework em
B1, e o teste é reescrito lá; manter o teste contorcido agora só criaria dívida.

**Consequência.** 7 testes ignorados (6 já eram, por exigirem kernel). O `#[ignore]` carrega o
motivo, e a B1 tem o item "reescrever este teste" no done-when.

---

## D14 — `craft` pina `main`, não `next` (que não existe em público)

**Decisão.** A dependência `craft` fica em `craft-libs` **`main`**, rev
`bd743607618fb75dd502b546b4d5a57db2c40887`.

**Motivo.** O `git ls-remote` do repositório só tem `main`; a branch `next` que o porting
descreve não está publicada. O próprio porting diz que apps pinam `main` até o port terminar.

**Consequência.** O app segue o ramo que os outros apps usam hoje. Quando `next` aparecer
(ou o merge para `main` acontecer), o repin é a tarefa de sempre (PLAN §4.5).

---

## D15 — O `Cargo.lock` foi re-resolvido por inteiro

**Decisão.** `cargo update` completo, uma vez, para aceitar o `craft`.

**Motivo.** Os manifestos do craft pinam versões exatas (`toml = "=1.1.8"`, `icu_locale_core
~2.3`). O lock do app, congelado desde antes, fixava `toml 1.2.3`, e o resolver recusava
("all possible versions conflict with previously selected packages"). Re-resolver deixou o
cargo escolher um conjunto compatível.

**Consequência.** O grafo passou de 591 para **846 pacotes** (85 crates do craft) e algumas
dependências subiram de patch/minor (por exemplo `xcursor`). É a maior mudança de lock do
port; fica registrada aqui e no commit. O pin do egui/winit continua o do fork
(`cargo xtask check-lockfile` confirma as 10 crates).

---

## D16 — P0.3 dividida em P0.3a (dependência) e P0.3b (Host + embed)

**Decisão.** A P0.3 vira duas tarefas: **P0.3a** declara, resolve e compila o `craft`
(sem usar); **P0.3b** instala o `Host` e os hooks `embed`.

**Motivo.** A superfície de integração é grande e cheia de tipos novos: `InstallSpec` tem 17
campos (`ShellInfo`, `WindowSystem`, `StyleReplacements`, `SystemReader`, `WheelModifiers`,
`PenSource`, …), `FrameInput` exige `RootEnv`, `CommandInput`, `Host` e `WindowInput`, e o
`Host` só existe com serviços (`SectionStore`, `Commands`, `Files`, `Jobs`). Fazer isso de uma
vez junto com a mudança de lock mistura dois riscos: "o grafo resolve?" e "o runtime instala?".
Separadas, cada uma tem um sinal binário de sucesso.

**Consequência.** P0.3a termina com `craft` compilando nos dois alvos e a suíte intacta.
P0.3b começa com um `Host` mínimo (`thread jobs`, seções em memória, `NoCommands`,
`NoPickFiles`) e só então os hooks.

---

## D17 — `NoWindows` como sistema de janelas (temporário)

**Decisão.** O `InstallSpec` usa `Arc::new(craft::window::system::NoWindows)`.

**Motivo.** O runtime só precisa hospedar janelas que o app abra como viewport próprio; hoje o
MATCraft abre as janelas de ferramenta com `show_viewport_immediate` do egui, que continuam
sendo do egui. Ligar `SystemWindows` agora sem as janelas ainda portadas só criaria um
caminho de janela que ninguém usa.

**Consequência.** A tarefa B (painéis destacados) troca para `SystemWindows`/`ListingWindows` e
liga `before_ui` de verdade (hoje ele roda, mas o runtime não tem janela para rotear).

---

## D18 — A fonte do app passa a ser `app_face` do `UiFonts`

**Decisão.** `setup_style` não chama mais `ctx.set_fonts`; a Liberation Sans entra como
`UiFonts::app_face("Liberation Sans", …, &[FontRef::proportional()])` em
`craft_runtime::Runtime::install`.

**Motivo.** O `embed::install` instala o runtime e depois as fontes; um `set_fonts` posterior
apagaria as famílias que o framework registra. A face do app é justamente o que o `UiFonts`
existe para carregar.

**Consequência.** Uma fonte, um dono. `setup_style` fica só com o look (cores, tamanhos de
texto, espaçamentos), que a P1.1 troca pelo tema.

---

## D19 — wasm instala o `Host`, mas não o runtime `embed`

**Decisão.** No wasm, `Runtime::install` instala só o `Host`; `embed::install`, `before_input`,
`logic` e `before_ui` são nativos por enquanto.

**Motivo.** `InstallSpec` precisa de `ShellInfo`/`WindowSystem`/`SystemReader` nativos, e a
plataforma web do framework (`craft-web-api`) é a tarefa G3. Instalar meio runtime no
navegador não daria paridade nenhuma.

**Consequência.** `craft::host::default_jobs()` já escolhe `InlineJobs` no wasm, então o `Host`
funciona nos dois alvos. A área G3 fecha a paridade.

---

## D20 — `FrameOutput` é descartado até a P1.6

**Decisão.** O closure de `before_input` ignora o `FrameOutput` e devolve só `RootEnv::default()`
+ `Host`.

**Motivo.** O `FrameOutput` traz os comandos que o runtime disparou (⌘Q, F6, Esc como
`Intent`). O app ainda tem a sua tabela de atalhos (P1.6), e executar os dois ao mesmo tempo
duplicaria ações.

**Consequência.** O runtime já toma as teclas (Tab/F6/Esc/F10/⌘Q) mas o app não reage aos
comandos dele; a P1.6 liga a tabela de comandos e apaga a tabela antiga.

---

## D21 — O tema do app é embutido, não lido do suite

**Decisão.** `matcraft.json` e `sizes.json` entram por `include_bytes!` em `craft_runtime`, e o
`RootEnv` é montado com `library_theme`.

**Motivo.** O app ainda não tem settings (P1.8) nem o store do suite; ler de disco no arranque
criaria um segundo caminho de configuração antes de existir o primeiro. O tema também é
identidade do app, não preferência: ele é o default que o usuário pode trocar depois.

**Consequência.** Quando a escolha do usuário existir (`AppChoice`/`selection.json`), ela é
aplicada por cima. O caminho de leitura de disco já está pronto no `craft-theme-store`, então
nada é jogado fora.

---

## D22 — `sizes.json` que não valida cai no default, com teste guardando

**Decisão.** `AppSizes::parse_or_default` no arranque, mais um teste que exige que o arquivo
embutido passe no `parse`.

**Motivo.** Um override de tamanho quebrado não pode impedir o app de abrir. Mas o arquivo é
nosso, e o teste garante que o caminho de fallback nunca é o que roda de verdade.

**Consequência.** O erro aparece no CI (teste vermelho) em vez de na tela do usuário.

---

## D23 — A varredura de cor é por arquivo, com o dono da área

**Decisão.** O sweep de `const` de cor para `theme::*()` é feito arquivo por arquivo, por quem é
dono do arquivo, com `cargo check` entre um e outro. Só `widgets.rs` (fundação) foi convertido
pelo lead de uma vez.

**Motivo.** Um sweep global de 346 sítios atravessa definições homônimas que não são a paleta da
UI: `chart.rs` tem um `const BG: Rgb = [255,255,255]` do seu rasterizador, `editor.rs` tem um
`pub const TEXT` da sintaxe, e uma lista de `use` de várias linhas em `app.rs` foi atingida na
continuação. Nenhuma dessas é cor de interface, e todas quebraram o build.

**Consequência.** O diff de cada área mostra só as cores dela, e o `cargo check` localiza o erro
no arquivo que o autor está tocando. O `widgets.rs` já não tem literal de cor.

---

## D24 — A tradução procura pela fonte em inglês

**Decisão.** O catálogo do app tem contexto vazio e o **inglês** como fonte (`\tClose\tFechar`), e o
código chama `crate::tr("Close")`. A chave semântica da extração (`chrome.about.tooltip`) fica só
no registro em `docs/port/i18n/`.

**Motivo.** O `craft-i18n` resolve por `I18n::t(lang, fonte)`, e o fixture do crate usa contexto
vazio. Uma busca por chave exigiria `get(lang, contexto, fonte)` e obrigaria o app a carregar as
duas colunas em cada chamada — o oposto de "a interface pede significado".

**Consequência.** Duas fontes iguais com traduções diferentes colidem; aconteceu 2 vezes em 1120.
Se uma área precisar das duas, a linha ganha contexto e a chamada passa a `I18n::get`.

---

## D25 — `tr()` é um atalho para código sem `Ui`

**Decisão.** `crate::tr(fonte)` lê um `I18n` em thread-local, instalado no arranque com o **mesmo**
`Arc` que vai no `Host`.

**Motivo.** Muito do desenho do app (rótulos de ação, nomes de painel, textos de menu) acontece em
funções sem `ui` à mão; exigir `ui` só para traduzir forçaria plumbing em centenas de sítios.
Não há segundo catálogo: é o mesmo objeto que o `Host` carrega.

**Consequência.** Sem tradutor instalado (testes que não montam o runtime) `tr()` devolve a fonte,
então nenhum teste existente muda. A área que quiser o caminho canônico usa `Host::of(ui).i18n()`.

---

## D26 — Chords contextuais ficam na tabela antiga até a área migrar

**Decisão.** `commands.rs` declara os 15 comandos globais; `shortcuts()` mantém os chords
contextuais (busca do editor, marcadores), os alternativos do navegador e o Esc do menu.

**Motivo.** Esses chords dependem de foco e de widgets que ainda não são componentes do
framework (o editor de código é a área D, a busca é D3). Mover o chord sem mover o widget
mudaria o roteamento de foco. O que é global e incondicional já está no keymap.

**Consequência.** `shortcuts()` encolheu de ~120 para ~40 linhas e some quando as áreas D e A
migrarem. Nenhum chord é tratado nos dois lugares: o que está em `commands.rs` saiu de
`shortcuts()` na mesma mudança.

---

## D27 — O console em baixo é um split, não um dock

**Decisão.** A `Zone::Bottom` do app (Command Window / Terminal) vira `Node::split(Axis::Y, …)` no
nó central, e não uma coluna de dock. Só `Zone::Left`/`Zone::Right` viram docks (`DockEdge` tem
apenas `Start`/`End`).

**Motivo.** O dock do framework organiza colunas nas duas bordas; o "embaixo" não é um dock de
coluna. Tentar forçá-lo criaria um modelo que o framework não tem.

**Consequência.** A B1 desenha o divisor do split com `SplitArea`, e o painel de baixo continua
podendo ser arrastado para uma coluna depois (é `replace` do nó). A comparação da B1 precisa
julgar a diferença de comportamento do divisor.

---

## D28 — `workspace_collapsed` (faixa de 22 px) vira `Group::minimized`

**Decisão.** O estado colapsado do Workspace usa `Group::minimized` (o grupo mostra só o strip).
A aparência de "corpo a 22 px" do app não é reproduzida.

**Motivo.** O framework não tem um grupo com corpo de 22 px; `DockHeights::compact` muda a altura
dos grupos, não a forma. Reproduzir os 22 px exigiria um componente próprio para o painel.

**Consequência.** Diferença visual registrada para a comparação da B1 (o colapsado fica igual em
comportamento, diferente em altura). Se a diferença incomodar na revisão, a saída é a área B
declarar um grupo com altura própria.

---

## D29 — Em `embed`, o app resolve os chords da declaração

**Decisão.** Os chords globais são resolvidos por `Cmd::shortcut()`, que lê o chord padrão dos
`defs()` do `#[derive(CommandSet)]`, e não de uma tabela própria. Quando o runtime entregar um
comando em `FrameOutput::fired`, a resolução local é pulada (`runtime_fired`).

**Motivo.** O key stage do keymap só roda na pipeline de pass do Craft (`frame.rs::begin_pass` →
`keys::begin` → `commands::begin`); um app em `embed` desenha a própria UI e não executa esse
estágio, então `fired` fica sempre vazio. Sem a resolução local, a P1.6 teria deixado o app sem
atalho global nenhum.

**Consequência.** Uma declaração, uma resolução. O dia em que o framework expuser o key stage em
`embed`, basta o `accept_fired` entregar: a resolução local se desliga sozinha. O custo é que a
tabela de chords é lida a cada quadro por `Cmd::ALL` (15 comandos, desprezível).

---

## D30–D32 — o que a B1b decide antes de renderizar

Ver `docs/port/reports/B1.md` §«O desenho que falta decidir». Em resumo:

- **D30**: a faixa de ícones vira `IconicColumn` e o painel de ferramentas vira `Panel::Tools` no
  dock; `tool_panels.docked_in`/`floating_open` saem.
- **D31**: `Saved.dock` vira `Saved.workspace` (JSON do `Workspace`), com migração de uma versão a
  partir das zonas antigas; `dock_sizes` é descartado.
- **D32**: painel destacado vira `Floating`/`FloatingGroup`; o `show_viewport_immediate` por painel
  sai.

**Motivo.** Sem estas três, a `DockArea` não pode substituir o desenho: o app tem duas laterais
paralelas, um formato de persistência que não é o do layout e um mecanismo próprio de janelas
destacadas.

---

## Revisitar

- D1: se a migração do egui provar que metade dos arquivos divididos precisa ser reescrita, avaliar juntar as duas tarefas.
- D2: se o webview do Plotly for substituído por iframe em todos os alvos, reavaliar o root sem janela.
- D8: se o acesso a `craft-libs` aparecer, L1–L5 destravam e as ondas W7+ voltam ao plano original.
