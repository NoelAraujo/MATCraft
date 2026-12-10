# Painel ativo em azul

## Comportamento original

Antes do commit `931ac7a`, cada painel acoplado desenhava o próprio cabeçalho em
`app/src/app/panels.rs::dock_header`. O histórico compara o painel com o estado ativo e passa esse
resultado ao widget de cabeçalho:

```rust
let accent = self.active_pane == ActivePane::Docked(panel);
let (rect, resp) = widgets::panel_header_with_icon(
    ui, panel.icon(), panel.label(), controls_width,
    self.panel_headers_on_hover && !detached, accent,
);
```

`panel_header_with_icon` pintava o cabeçalho com `theme::header_blue()` e texto branco quando
`accent` era verdadeiro. O Editor também tinha seu cabeçalho azul próprio quando
`active_pane == ActivePane::Editor`. A implementação desapareceu quando o grupo do dock passou a
desenhar o cabeçalho.

## Caminho escolhido

Escolhi a opção **(a)**: `DockConfig::current_outline(true)` com `DockArea::current_panel` e
`line.focus` explícito. O framework desenha a regra de foco no grupo atual, sob as abas e acima do
corpo. O host sincroniza o painel ativo com `DockAreaOutput::picked` (aba selecionada) e
`DockAreaOutput::pressed` (clique no corpo). `Panel::Documents` é traduzido para `ActivePane::Editor`,
e os demais painéis para `ActivePane::Docked(panel)`; a mudança pede um novo quadro para a marca
acompanhar a interação.

A opção **(b)** restauraria o cabeçalho próprio dentro do corpo. Ela reproduziria mais literalmente
o bloco azul histórico, mas duplicaria no layout atual o cabeçalho/linha de abas que o framework já
desenha e repetiria esse chrome dentro de cada painel. A regra nativa usa o mecanismo previsto para
o painel atual e segue o clique na aba e no corpo.

## Cor e contraste

`line.focus` foi fixada em **`#004073`**, a mesma cor do cabeçalho ativo histórico (`accent.strong`),
em vez do azul de borda `#268CDD`, que falhava o mínimo de contraste reportado pelo validador.
Medição WCAG da cor fixada: **8,49:1** sobre `#E6E6E6` e **10,60:1** sobre `#FFFFFF`. O teste
`craft_runtime::tests::the_theme_file_is_valid_and_pins_the_matlab_surface` passou com o tema
atualizado e sem avisos de contraste.

## Captura e medição de pixels

Os estados `focus-editor` e `focus-workspace` foram adicionados a `docs/port/states/baseline.json`,
com cliques em `(800, 350)` e `(150, 560)`, seguidos de espera de 300 ms.

A captura pós-alteração ainda **não foi obtida**. `cargo xtask screens --states
../docs/port/states/baseline.json --prefix new`, executado de `app/`, compilou, mas o harness parou
antes de abrir a janela: `TcpListener::bind("127.0.0.1:0")` retornou `Operation not permitted`.
Uma tentativa de repetir fora do sandbox teve a solicitação de aprovação rejeitada pelo executor.
Por isso, não há medição pós-alteração nem prova visual de que a marca ficou no painel clicado.

Pixels medidos na captura pré-existente `docs/port/shots/baseline/new-default.png` (1440×900), nos
centros dos pontos usados pelos novos cliques:

| Estado | Coordenada | Antes | Depois |
|---|---:|---:|---:|
| Editor | `(800, 350)` | `#FFFFFF` | não medido — captura bloqueada |
| Workspace | `(150, 560)` | `#FFFFFF` | não medido — captura bloqueada |

Esses pontos são o fundo do corpo, não a regra de foco. Uma captura real após cada clique ainda é
necessária para medir a cor desenhada e comprovar a localização da marca; não trato a cor configurada
como medida de pixel.

## Verificação

Após o ajuste de repaint, a execução offline do workspace ficou verde; a biblioteca `matcraft`
reportou **219 passaram, 0 falharam e 7 foram ignorados**, incluindo a validação do tema. O comando
foi conduzido com o ambiente autorizado para este repo (`PATH` de testes e `JULIA_DEPOT_PATH`
temporário), pois os testes de socket e kernel não rodam no sandbox padrão.

## Fora do escopo desta entrega

- A captura pós-alteração e a medição da linha azul nos estados Editor/Workspace, bloqueadas pela
  criação do socket local no sandbox.
- A confirmação visual de que os cliques mudam a marca no painel correto.

## Prova visual (medida por mim; o Codex não conseguiu capturar)

O sandbox do Codex bloqueou o socket do canal de controle (`Operation not permitted`), então a
captura ficou para a instância sem sandbox. Estados `focus-editor` e `focus-workspace` em
`docs/port/states/baseline.json`, capturados com `MATCRAFT_SHOT_PREFIX=new`.

A coordenada do `focus-workspace` foi corrigida: (150, 560) cai na lista de **Arquivos**; o corpo do
Workspace começa depois do cabeçalho do grupo, então o clique é em **(150, 640)**.

| Captura | Região | Pixels azuis | Onde |
|---|---|---|---|
| `new-focus-workspace.png` | coluna da esquerda, y 500..900 | **152 px `#004073`** | **linha de 1 px em y=620**, x 36..340 (topo do corpo do Workspace) |
| `new-default.png` (sem clique) | mesma região | **0** | — |
| `new-focus-editor.png` | centro | 8280 px | faixa `#004073` y 178..227 (o cabeçalho "Editor" próprio, que já era azul quando ativo) |

Ou seja: a regra `line.focus` do framework aparece no **painel em que se clicou** e não aparece sem o
clique. É uma **linha de 1 px** — o mecanismo do framework; o cabeçalho azul inteiro do app antigo é o
outro caminho (opção b), e continua disponível se a linha fina não bastar.
