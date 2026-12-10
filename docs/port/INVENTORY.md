# Inventário das partes visíveis

O §3 do porting exige: toda parte visível do app — painéis, diálogos, barras, menus, overlays de canvas, popups e widgets compartilhados — com os arquivos e faixas de linha que a constroem, os testes que a cobrem com contagem, e os estados que valem comparar.

O ID de cada parte é usado no [`MAP.md`](MAP.md) e nos relatórios de tarefa. O prefixo do ID é a área, e a área tem um dono em [`OWNERSHIP.md`](OWNERSHIP.md):

| Área | Assunto | Tarefas em `TASKS.md` |
|---|---|---|
| **A** | Chrome: barra de título, abas do topo, ribbon, barras de endereço e de status | A1–A5 |
| **B** | Dock e painéis laterais: Files, Workspace, Command History, Tools, Profiler, Kernel Manager | B1–B9 |
| **C** | Diálogos: preferências, formulários, prompts, About, atalhos, Kernel Manager | C1–C6 |
| **D** | Documentos e editor de código | D1–D7 |
| **E** | Command Window, console e terminal | E1–E5 |
| **F** | Figuras, gráficos e canvas | F1–F9 |
| **G** | Serviços, plataforma, servidor web, build e CI | G1–G6 |

Veredito dos testes:

| Veredito | Significado |
|---|---|
| `delete` | O framework passa a ser dono do comportamento, ou o código vai embora |
| `table` | Mapeamento evento→comando; vira alguns testes tabelados por família de evento |
| `keep` | Decisão do app: ids de comando, efeitos no kernel, configurações salvas |
| `new` | Falta teste, e há regressão plausível |

Fonte: três agentes de inventário varreram a árvore em 2025, arquivo por arquivo, sem alterar nada. Contagens incluem `#[tokio::test]` quando existem.

---

## A — Chrome

Contagens: `app.rs` 0 · `ui.rs` 0 · `menus.rs` 0 · `panels.rs` 0 · `dock.rs` 5 · `widgets.rs` 0 · `icons.rs` 1 · `look.rs` 5.

| ID | Parte | Código (arquivo:linhas) | Testes | Estados | Componente provável |
|---|---|---|---|---|---|
| A1 | Frame principal (composição da tela) | `app/ui.rs:62–380` | 0, delete | 2 colunas; 3 colunas; só console; editor maximizado; Figura embutida | app shell / layout de painéis |
| A2 | Estado do app (`MATCraft`, `Action`, `Saved`) | `app/app.rs:412–598, 163–278, 377–410` | 0, keep | arranque web; desktop; reconexão; estado ilegível | store de estado + ids de comando |
| A3 | Título da janela e tamanho guardado | `app/app.rs:1472–1492, 329–375` | 0, keep | com/sem alterações; maximizado; web | chrome do SO (título) |
| A4 | Abas do topo + busca de comandos | `app/ui.rs:529–596` | 0, delete | HOME; PLOTS; APPS; EDITOR; VIEW; sem arquivo | barra de abas + campo de busca |
| A5 | Atalhos globais | `app/ui.rs:397–518` | 0, table | foco editor; foco terminal; web; menu aberto | keymap global |
| A6 | Estado do menu pendente | `app/ui.rs:520–527`; `menus.rs:514–527` | 0, delete | fechado; aberto; acima do gatilho | popup ancorado |
| A7 | Contentor do ribbon | `app/ui.rs:598–616` | 0, delete | visível; oculto; scroll horizontal | ribbon |
| A8 | Ribbon HOME | `app/ui.rs:618–731` | 0, table | kernel pronto; parado; busy; Julia; sem variáveis; web | ribbon com grupos |
| A9 | Ribbon PLOTS | `app/ui.rs:733–925` | 0, table | sem variável; plotável; não plotável; galeria aberta; sem resultado | galeria de miniaturas + popup |
| A10 | Ribbon APPS | `app/ui.rs:927–956`; `menus.rs:358–391` | 0, table | normal; galeria aberta | ribbon + galeria de apps |
| A11 | Ribbon EDITOR | `app/ui.rs:958–1105` | 0, table | com script; sem script; busy; split aberto | ribbon com split buttons |
| A12 | Ribbon VIEW | `app/ui.rs:1107–1152` | 0, table | tile off/1×2/2×1; números de linha on/off | ribbon |
| A13 | Botões do ribbon (4 construtores) | `widgets.rs:20–191` | 0, table | habilitado; desabilitado; hover; ativo; com seta | botão primário + seta de menu |
| A14 | Barra de endereço | `app/panels.rs:8–102` | 0, delete | raiz; pasta funda; back/fwd; web; Drive ausente | breadcrumb + barra de ferramentas |
| A15 | Barra de status | `app/panels.rs:104–180` | 0, delete | sem kernel; parado; iniciando; busy; ready; desconectado; toast | status bar |
| A16 | Ícones desenhados | `icons.rs:26–131, 133–200, 247–330, 330–977, 989–993` | 1, keep | normal; desabilitado (esbatido) | conjunto de ícones vetoriais |
| A17 | Tokens visuais e estilo global | `widgets.rs:7–17`; `app/app.rs:1495–1534` | 0, keep | claro (tema único) | tema / design tokens |
| A18 | Comparação visual com capturas | `look.rs:34–281` | 5, keep | sem referências; 1..N capturas; painel no lado errado | harness de regressão visual (CLI) |

### Duplicações da área A

1. Botão de ribbon em 4 construtores públicos sobre 2 internas, mais 2 estilos de grupo e 2 pilhas (`widgets.rs:20–191`).
2. Botão só-ícone em 4 formas com tamanhos diferentes (`menus.rs:1053–1070`, `icons.rs:989`, `panels.rs:17–19`).
3. Ribbon em **três** implementações: principal (`ui.rs:598–1152`), Figures (`figures_window` via `widgets::ribbon_group`) e Profiler (`profiling_view.rs:302–551`, botões e ícones próprios).
4. Três barras de topo com molduras e alturas fixas distintas (abas 30, ribbon 96, endereço 28) e três de fundo (status 28, dock_bottom, Workspace colapsado 22).

### Lacunas prováveis da área A

1. Ribbon com grupos, botões grandes de 2 linhas, split buttons e toolstrip ocultável.
2. Galeria de miniaturas de gráficos com busca, categorias recolhíveis, toda em painter.
3. Galeria de apps em tiles.
4. Comparação visual por regiões fixas (`look.rs`) — o framework não compara imagens por regra, então morre.

---

## B — Dock e painéis

| ID | Parte | Código (arquivo:linhas) | Testes | Estados | Componente provável |
|---|---|---|---|---|---|
| B1 | Moldura e cabeçalho de painel | `widgets.rs:194–223` | 0, delete | normal; accent; hover-only; detached | header + frame de painel |
| B2 | Docking (zonas, presets, drop) | `dock.rs:1–184`; `panels.rs:183–244, 356–397` | 5, keep | 2 colunas; 3 colunas; só console; arrastar; zona vazia | dock / layout manager |
| B3 | Cabeçalho de painel + painéis destacados | `panels.rs:269–353` | 0, delete | accent; hover-only; detached; viewport nativo | header arrastável + janela separada |
| B4 | Barra de ícones lateral (34 px) | `tools_panel.rs:312–416` | 1, table | normal; ativo; colapsado; a arrastar; drop entre grupos | barra de ícones com grupos |
| B5 | Painel Files | `panels.rs:399–693` | 0, table | pasta vazia; lista; seleção; expandido; carregando; erro; renomear inline | árvore/tabela de arquivos |
| B6 | Painel Workspace | `panels.rs:695–956` | 0, keep | sem kernel; kernel não pronto; vazio; com variáveis; seleção múltipla; colapsado | tabela de propriedades |
| B7 | Command History | `panels.rs:958–1044` | 0, table | vazia; filtrada; resultado selecionado; com marca | lista + busca + toolbar |
| B8 | Find Files | `tools_panel.rs:488–767` | 1, keep | inicial; buscando; resultados; sem resultados; erro; substituir | painel de busca |
| B9 | Filtros do Find (popup) | `tools_panel.rs:515–620` | 0, table | aberto; filename/content; subpastas; presets | popup com grelha de opções |
| B10 | Review Replace in Files | `tools_panel.rs:825–880` | 0, keep | sem seleção; com seleção; arquivo alterado entretanto | janela com árvore de ocorrências |
| B11 | Add-Ons + confirmação de pacote | `tools_panel.rs:905–996` | 1, keep | sem kernel; linguagem não suportada; carregando; lista; erro; filtro | painel de pacotes + modal |
| B12 | Go to File | `tools_panel.rs:426–461` | 0, table | carregando; lista; filtro sem resultado | seletor rápido |
| B13 | Contentor de tool panel | `tools_panel.rs:1005–1078` | 0, delete | inline; flutuante; viewport; esquerda/direita; largo | painel lateral |
| B14 | Janela do Profiler (viewport) | `profiling.rs:722–847` | 7, keep | fechado; running; erro; relatório; benchmark; sem relatório | janela de ferramenta |
| B15 | Ribbon do Profiler | `profiling_view.rs:302–551` | 3, keep | back/fwd disponível; busca com/sem resultado; highlight on/off | ribbon (implementação paralela) |
| B16 | Resumo/tabelas/flame do Profiler | `profiling_view.rs:15–35, 181–299, 563–987` | 3, keep | com pilhas; só linhas; sem amostras; busca; truncado | tabela ordenável, barras, flame graph |

### Duplicações da área B

1. Cabeçalho de painel em 3 formas: `panel_header_with_icon`, cabeçalho do Workspace à mão e cabeçalho de colunas do Files.
2. Tool panel com 3 modos no mesmo lugar (`SidePanel` / `Viewport+Window` / inline).
3. Profiler tem ribbon, tabela e gráficos próprios, fora de `widgets.rs`.

### Lacunas prováveis da área B

1. Dock com arrastar-para-zona, presets e realce do destino.
2. Árvore de arquivos com renomear inline, ordenação e menu de contexto.
3. Flame graph navegável e barras de tempo.
4. Cabeçalho "hover-only" + realce do painel ativo/foco.

---

## C — Diálogos e menus

| ID | Parte | Código (arquivo:linhas) | Testes | Estados | Componente provável |
|---|---|---|---|---|---|
| C1 | Itens/headers de menu | `widgets.rs:226–267` | 0, table | normal; hover; marcado; com ponto; atalho; desabilitado | menu item / separador |
| C2 | Menus suspensos (22 chaves) | `menus.rs:53–529` | 0, table | fechado; aberto; submenu; item desabilitado; sem resultado | menu contextual ancorado |
| C3 | Linhas de menu detalhadas | `menus.rs:10–50` | 0, delete | com detalhe; sem detalhe; desabilitado; hover | menu item de 2 linhas |
| C4 | Menus New/Open/Save | `menus.rs:87–155, 277–298` | 0, table | linguagem suportada; sem recentes; com recentes; web | menu + lista de recentes |
| C5 | Menu de kernels | `menus.rs:463–490` | 0, table | nenhum; parado; iniciando; idle; busy; indisponível | menu com indicador de estado |
| C6 | Menus Layout/View e Clear | `menus.rs:199–246, 431–458` | 0, table | preset atual; painel mostrado/oculto; zona | menu de vistas |
| C7 | Paleta de comandos (busca) | `menus.rs:491–506, 1010–1051` | 0, table | vazio; 1 resultado; 12+ truncado; nada encontrado | paleta de comandos |
| C8 | Janela Preferences | `menus.rs:799–829` | 0, keep | vários kernels; nenhum; fonte alterada | diálogo de configurações |
| C9 | Modais de confirmação | `menus.rs:569–647` | 0, keep | Julia vs outros; kernel busy; não perguntar de novo | modal de confirmação |
| C10 | Diálogos do editor | `menus.rs:671–746, 922–1006` | 0, keep | 3 escolhas; nome inválido; repetido; sem caminho | modal + campo de texto |
| C11 | Janelas informativas | `menus.rs:648–669, 747–798, 830–920` | 0, delete | carregando; ok; erro; vazio | janela de conteúdo/lista |
| C12 | Favoritos (menu + janela) | `menus.rs:173–198, 531–566` | 0, keep | vazio; com categorias; filtro; edição | menu com filtro + janela |
| C13 | Seletor de arquivos (web) | `file_dialog.rs:13–40, 109–293` | 0, keep | abrir; salvar; pasta; carregando; erro; vazia; nome inválido | diálogo modal de arquivo |
| C14 | Prompts de operação de arquivo | `file_ops.rs:133–181` | 1, keep | criar pasta; criar arquivo; renomear; excluir; substituir | modal de texto/confirmação |
| C15 | Menu de contexto da pasta + janela git | `file_ops.rs:654–770` | 0, table | desktop; web; sem clipboard; git indisponível | menu de contexto + janela de texto |
| C16 | Importar/exportar `.mat` | `octave_mat.rs:282–368` | 3, keep | substituir; escolher variáveis; conflito de nomes; vazio | 3 modais em sequência |

### Duplicações da área C

1. Dois caminhos de menu: `self.menu` + `Area` e menus nativos `ui.menu_button`/`Popup::menu`/`context_menu`.
2. Mesmo menu em duas versões: `home_new` vs `new`, `home_clear_commands` vs `clear`, `home_layout` vs `layout`.
3. Item de menu em 24 px e em 26/44 px, em menus de 250/280/294/580 px.
4. Kernel Manager existe em 2 lugares (janela informativa e menu de kernels).

### Lacunas prováveis da área C

1. Paleta de comandos sobre a lista de comandos (o framework tem `CommandPalette` — verificar cobertura).
2. Janela de atalhos de teclado (lista fixa) — depende do editor de keymap (L5).
3. Seletor de arquivos desenhado para a web, por não haver diálogo nativo.
4. Modais encadeados de operação de arquivo com retorno de erro.

---

## D — Documentos e editor

| ID | Parte | Código (arquivo:linhas) | Testes | Estados | Componente provável |
|---|---|---|---|---|---|
| D1 | Realce de sintaxe (tokens→cor) | `app/src/editor.rs:18–125` (cores 10–16, palavras 172–183) | 1, table | bloco `%{ %}` aberto; string com `''`; `%%` quebra de seção; Julia transposto `a'` | editor de código (tokenizador) |
| D2 | Realce da ocorrência do identificador sob o cursor | `editor.rs:135–170` | 1, table | cursor em identificador; em string/comentário; palavra-chave MATLAB | editor de código (occurrences) |
| D3 | Comentar/descomentar, indentar, recuo inteligente | `editor.rs:238–363` | 0, new | 1 linha; seleção mista; linhas vazias no meio; Python após `:`; Julia após `end` | editor de código (comandos de edição) |
| D4 | Primitivas de linha/seção | `editor.rs:185–235` | 0, new | 1ª seção; última sem marcador; texto vazio | modelo de texto |
| D5 | Detecção de blocos dobráveis | `editor/folding.rs:9–139` | 1, table | `function`/`for` aninhados; `end` em string; `endfunction`; Python sem dedent | editor (folding) |
| D6 | Projeção de dobras e seleção | `editor/folding.rs:142–228` | 2, keep | bloco recolhido; recolhido aninhado; cursor sobre `…`; sem `\n` final | editor (fold projection) |
| D7 | Widget do editor: gutter, números, botões de dobra, guias, separadores de seção, revelar busca, cópia com dobras, selo de zoom | `app/docs.rs:740–995` | 2, keep | script aberto; bloco recolhido; find com resultado; zoom 110%; sem números de linha | editor de código |
| D8 | Cabeçalho/caminho do editor + atalho de zoom | `app/docs.rs:489–528, 718–738` | 1, keep | mostrar caminho; painel ativo; zoom no mínimo/máximo | cabeçalho de painel + toolbar |
| D9 | Barra de abas horizontal (pintada) | `app/docs.rs:236–295` | 0, new | uma aba; muitas abas (corte); aba suja `*`; arrastar aba | barra de abas de documento |
| D10 | Abas verticais | `app/docs.rs:210–234` | 0, new | abas laterais; menu de contexto na aba; muitas abas (scroll) | barra de abas (vertical) |
| D11 | Abas por bloco (tile tabs) + grade | `app/docs.rs:328–438` | 0, new | grade 2×2; célula vazia (só `+`); aba ativa no tile; tile estreito ignorado | grade de painéis / abas |
| D12 | Editor destacado (janela própria) | `app/docs.rs:440–487` | 0, new | janela embutida; viewport separada; Dock/Save/Run | janela flutuante |
| D13 | Corpo da área de documentos / roteamento | `app/docs.rs:142–190, 297–326` | 0, keep | sem documento; painel no centro; scripts todos destacados; aba Figuras | host de painéis/abas |
| D14 | Menu de contexto da aba de script | `app/docs.rs:8–131` | 0, table | arquivo salvo; sem kernel; abas múltiplas; aba à direita | menu de contexto |
| D15 | Lista de figuras / tabela de variável | `app/docs.rs:531–602` | 0, table | variável lendo; erro de leitura; matriz truncada; sem figuras | tabela de dados / lista |
| D16 | Localizar `arquivo:linha` em texto de erro | `app/docs.rs:692–716` | 1, keep | traceback Python/Julia; Octave com acento; caminho relativo | parser (não visual) |
| D17 | Abrir/criar/salvar documentos | `app/documents.rs:10–160` | 0, new | untitled substituído; leitura pendente; erro de escrita (texto preservado); salvar como no navegador | gerenciador de documentos |
| D18 | Barra Localizar/Substituir (UI) | `app/editor_find.rs:217–321` (opções 32–82) | 0, table | find aberto; expandido (Replace); regex inválida; sem resultado; escopo na seleção | campo de busca / barra |
| D19 | Motor de busca/substituição | `app/editor_find.rs:114–215` | 2, keep | case/whole word/regex; replace all na seleção; captura `${1}` | motor de busca (não visual) |
| D20 | Realce do resultado + revelar + gravar substituição | `app/editor_find.rs:374–435` | 2, keep | match atual destacado; revelar com scroll; sem match | editor (destaque) |
| D21 | Executar script (salvo vs buffer) | `app/script_execution.rs:485–561` | 8, keep | script sujo (grava antes); sem kernel; Octave salvo vs buffer; `run_file` por linguagem | comando de execução |
| D22 | Executar seleção | `app/script_execution.rs:563–589` | 0, new | cursor em linha única; seleção multi-linha; seleção vazia; histórico atualizado | comando de execução |
| D23 | Executar seção / avançar / até o fim | `app/script_execution.rs:591–613` | 0, new | seção com título; sem título; até o fim; cursor avança | comando de execução |
| D24 | Plano Octave + ajuda de instalação | `app/script_execution.rs:6–219` | 5, keep | kernel ausente; executável ausente; script/função/classe; buffer sem arquivo | aviso de ambiente / diálogo |
| D25 | Parser de assinatura/função/classdef Octave | `app/script_execution.rs:221–431` | 3, table | args obrigatórios/opcionais; continuação `...`; `%{ %}` no topo; classe com atributos | parser (não visual) |

### Duplicações da área D

1. Aba de documento desenhada 3× (horizontal pintada, vertical com widgets, por tile) sobre o mesmo `tab_entries()`.
2. Duas convenções de eco: `repl::echo` (E11) vs rótulos `% executando`/`% seção`.
3. Dois mecanismos de destaque que reescrevem `LayoutJob` por baixo (D2 e D20).
4. Zoom no editor (D8) consome `Ctrl+=`/`-`/`0` e apaga `Event::Text`, em paralelo ao keymap do framework.

### Lacunas prováveis da área D

1. Projeção de dobras com cursor/undo em coordenadas da fonte e cópia incluindo texto oculto (D6, D7).
2. Execução por seção `%%` com avanço de cursor e separador pintado (D23, D7).
3. Semântica Octave de execução: script/função/classe, `source(char([bytes]))`, addpath (D24, D25).
4. Realce de sintaxe e occurrences por linguagem: 4 linguagens com regras próprias (D1, D2).

---

## E — Command Window, console e terminal

| ID | Parte | Código (arquivo:linhas) | Testes | Estados | Componente provável |
|---|---|---|---|---|---|
| E1 | Command Window (painel/aba) | `app/docs.rs:604–688` | 11 em `consoletest` (5 executam) | kernel iniciando; desligado; sem kernels; REPL pronto; avisos | painel de console |
| E2 | Prompt de `input()` do kernel | `app/docs.rs:660–688` | 0, table | prompt vazio; com texto; senha; Enter envia | campo de entrada de linha |
| E3 | Painel Terminal (desktop) | `app/terminal_panel.rs:636–686` | 2, keep | um shell; shell encerrado; vários shells; erro ao abrir; nenhum terminal | painel de terminal / abas |
| E4 | Painel Terminal (web) | `app/terminal_panel.rs:233–286` | 0, new | shell remoto falhou; shell encerrado; servidor sem `--shell` | painel de terminal (remoto) |
| E5 | REPL do Command Window (desktop) | `app/terminal_panel.rs:442–508, 527–569, 397–412` | 0, keep | aguardando `>>`; REPL morto (Reabrir); kernel trocado; `clc` limpa; menu de erro | painel de console |
| E6 | REPL do Command Window (web) | `app/terminal_panel.rs:96–213, 513–525` | 0, new | abrindo console; falhou; encerrado (motivo); focado | painel de console (remoto) |
| E7 | Ciclo de vida das sessões, avisos, envio de seleção | `app/terminal_panel.rs:43–92, 415–440, 571–634` | 2, keep | fechar aba do meio; encerrado limpa conexão; avisos dispensados; colar seleção no shell | painel de terminal / avisos |
| E8 | Lógica do Command Window: completude, recuo, prompts, modo | `app/src/repl.rs:8–245` | 6, keep | bloco multi-linha incompleto; string aberta; `pkg>`/`shell>`/`help?>`; bloco Python sem linha em branco | campo de entrada REPL |
| E9 | Teclado do REPL: Enter/Shift+Enter, histórico, Tab | `repl.rs:247–294, 316–320` | 2, table | Enter no meio do texto; `↑` no topo; `↓` além do fim; Tab no início | campo REPL (atalhos) |
| E10 | Sugestões (Tab) | `repl.rs:296–347` | 1, table | 1 sugestão; várias com prefixo comum; sem sugestões | autocomplete |
| E11 | Eco do comando no Command Window | `repl.rs:349–353` | 1, table | 1 linha; bloco com continuação; R com `+` | formatação de eco |
| E12 | Visão do terminal: layout, foco, IME, resize | `terminal/view.rs:44–88` | 1, keep | com foco; sem foco (cursor vazado); tamanho mudou; IME ativo | grade de terminal |
| E13 | Teclado do terminal (xterm) | `terminal/view.rs:90–124, 309–381` | 2, table | Ctrl+C copia/interrompe; Shift+PageUp; Alt+letra; app cursor | grade de terminal (teclado) |
| E14 | Mouse: seleção, duplo/triplo clique, rolagem, mouse report | `terminal/view.rs:134–188` | 1, table | arrasto; duplo/triplo; clique limpa seleção; SGR mouse; alt-screen scroll | grade de terminal (seleção) |
| E15 | Pintura da grade + cores ANSI | `terminal/view.rs:191–307` | 1, table | run de ASCII; wide char/zerowidth; inverso/dim/underline; scrollback; cursor oculto | grade de terminal |
| E16 | Console/PTY do kernel e dos shells (pasta privada, trava, conexão, Flatpak) | `app/src/console.rs:18–177` | 2, keep | shell na pasta atual; kernel com arquivo de conexão; Flatpak (hostpty); processo morreu | processo/terminal (infra) |
| E17 | Harness headless do painel Terminal | `app/consoletest.rs:6–69, 71–374, 414–499` | 11 (5 executam) | shell aberto; Ctrl+C; `clc`; fluxo de `input()`; kernel morto; várias sessões | (teste) |

### Duplicações da área E

1. Command Window em duas colocações com caminhos distintos (rodapé e aba central), mais o caso especial de `ui.rs:330`.
2. Dois tratamentos de prompt no mesmo painel: `input()` do kernel (TextEdit amarelo) vs `>>` do REPL (grade de terminal).
3. Duas representações do texto: log `Vec<Line>` e a grade do REPL; `notices_from` existe só para conciliar.
4. Desktop e web duplicam painel Terminal e REPL inteiros.
5. Três caminhos de execução de texto: script (D21), seleção/seção (D22–D23) e "enviar para o terminal" (E7).

### Lacunas prováveis da área E

1. Continuidade do Command Window: REPL PTY persistente, 1ª execução presa até o prompt aparecer.
2. `clc`/`clear`/`clear all`/`clearvars` interceptados, limpando log e grade juntos.
3. Convenção de eco MATLAB-Jupyter: sem `Out[]`, prompt reimpresso `>> x = 4`, alinhamento de continuação.
4. Completude por linguagem com modos `pkg>`/`shell>`/`help?>`.
5. Grade de terminal (não há componente) e terminal espelhado do servidor com `--shell` opcional.

---

## F — Figuras, gráficos e canvas

58 testes na área (`figures_window` 13, `figure/tests.rs` 37, `chart` 3, `octave_mat` 3, `svg` 2; `plotlog`/`cairo_makie`/`export`/`paint`/`model` = 0).

| ID | Parte | Código (arquivo:linhas) | Testes | Estados | Componente provável |
|---|---|---|---|---|---|
| F1 | Janela Figures (viewport nativo / janela embutida, fechar→`clear_all`) | `app/figures_window.rs:652–730, 2593–2609` | 0, new | janela nativa aberta; embutida (web/screenshot); fechada | janela de documento multi-viewport |
| F2 | Composição da janela: ribbon→abas→canvas/código | `figures_window.rs:786–911` | 0, new | ribbon visível; recolhido; painel de código aberto | layout de documento (toolbar+docks) |
| F3 | Abas do ribbon FIGURE/FORMAT/TOOLS/LAYOUT + ícones save/undo/redo/help | `figures_window.rs:913–998`; ícones 473–650 | 0, delete | FORMAT ativo; undo vazio; save desabilitado | barra de abas + toolbar |
| F4 | FIGURE › File: Save As, Copy Figure, Print, Show Code + menu | `figures_window.rs:1000–1059` | 0, table | menu Save As aberto; figura só imagem (FIG off); Show Code ligado | menu suspenso + botões |
| F5 | Galeria Labels and Annotations (8+3 itens, variante 3D) e menu "mais" | `figures_window.rs:1061–1174`; `gallery.rs:341–454` | 37, keep | 2D com legenda; 3D com Z-Label; grade menor; renderizador sem suporte | galeria de botões-toggle |
| F6 | FORMAT › Enable: Select & plot edit | `figures_window.rs:1176–1189` | 0, table | plot edit ligado; linha selecionada; figura não editável | toggle de modo de interação |
| F7 | FORMAT › Text: fonte, tamanho, B/I, alinhamento | `figures_window.rs:1190–1248` | 0, table | título negrito centrado; Courier 18 | painel de tipografia |
| F8 | FORMAT › Color: Fill/Edge + popup 28 cores + recentes | `figures_window.rs:1250–1281, 1371–1439, 460–466` | 0, delete | popup de cor aberto; cor recente; linha vs eixos | seletor de cor |
| F9 | FORMAT › Line: espessura, estilo (4), marcador (6) | `figures_window.rs:1283–1327` | 0, table | linha tracejada com marcador | barra de opções |
| F10 | FORMAT › Themes (Light/Dark) + More Properties | `figures_window.rs:1328–1368` | 0, table | tema escuro; inspector aberto | menu de tema + botão |
| F11 | Aba TOOLS: Basic Fitting, Data Statistics, Data Linking, Camera Tools, Colormap Editor, Generate Function | `figures_window.rs:1441–1480` | 0, table | TOOLS com surf; Data Linking ligado | toolbar de comandos |
| F12 | Aba LAYOUT: Tab All / Tile All | `figures_window.rs:1482–1492` | 0, table | tile all com 3 figuras | toggle segmentado |
| F13 | Abas "Figure N" + fechar + menu ⋮ (Close/Close All/Tab/Tile) | `figures_window.rs:1494–1586` | 13, keep | duas figuras, aba ativa; figura fechada; close all | barra de abas de documento |
| F14 | Visão tiled (grade `ceil(sqrt(n))`) | `figures_window.rs:1588–1608` | 0, new | tile all 4 figuras | grid/canvas multi-documento |
| F15 | Canvas: estado vazio | `figures_window.rs:1626–1631` | 0, new | janela sem figuras | empty state |
| F16 | Canvas Rust: paint + pan/zoom/rotação, datatip, duplo clique, pick, Delete | `figures_window.rs:1636–1864`; `paint.rs:102–626` | 13+37, keep | figura 2D com legenda; surf 3D com colorbar; pan/zoom; datatip; título em edição | canvas com tool host |
| F17 | Toolbar "..." dos eixos: Zoom In/Out, Restore View, Export PNG, Copy as Image | `figures_window.rs:1687–1708, 1866–1900` | 0, table | menu dos eixos aberto | menu de contexto / toolbar flutuante |
| F18 | Edição inline de título/subtítulo/rótulos no canvas | `figures_window.rs:1710–1751` | 0, new | edição de título com foco; rascunho cancelado (Esc) | campo de texto sobreposto |
| F19 | Canvas de imagem do código (PNG/SVG do kernel, rodapé com dimensões) | `figures_window.rs:1611–1624` | 13, keep | imagem PNG do kernel; SVG do kernel | canvas de imagem |
| F20 | Seletor de renderizador + banner de falha + instalar pacote | `figures_window.rs:813–893, 1974–1993`; `model.rs:486–556` | 13, keep | Kernel (Matplotlib); falha de biblioteca; instalando pacote | combo + banner + modal |
| F21 | Imagem renderizada pelo kernel sobreposta ao layout (+cache e `plot_area`) | `figures_window.rs:215–239, 437–458, 1640–1666`; `svg.rs:1–65` | 13+2, keep | aguardando renderização; falhou; SVG reescalado | imagem/overlay em canvas |
| F22 | Painel de código (Show Code: copiar, novo script) | `figures_window.rs:1902–1922` | 0, new | painel de código aberto | painel lateral de código |
| F23 | Property Inspector (Axes vs Line) | `figures_window.rs:1950–1954, 1996–2098` | 0, new | Axes selecionado; Line (data1) selecionado | painel de propriedades |
| F24 | Colormap Editor (6 mapas, rampa de 60 amostras) | `figures_window.rs:1926–1949`; `model.rs:419–457` | 0, delete | parula vs jet; colorbar 3D | seletor de rampa de cor |
| F25 | Generate Function (código que refaz a figura) | `figures_window.rs:1955–1973`; `codegen.rs:426–435` | 37, keep | função gerada em Julia; em Python | visualizador/copiar código |
| F26 | Janela Basic Fitting (fonte de dados, 12 tipos, resultados, resíduos, interpolar) | `figures_window.rs:2100–2247`; `analysis.rs:8–297` | 37, keep | Basic Fitting aberto; linear com R²; spline/pchip; tabela de interpolação; resíduos | painel de análise + tabela + mini-gráfico |
| F27 | Janela Data Statistics (X/Y/Plot Y, 7 estatísticas, copiar) | `figures_window.rs:2249–2311`; `analysis.rs:306–334` | 37, keep | tabela de estatísticas; linhas de estatística no gráfico | tabela de estatísticas |
| F28 | Salvar/Exportar: FIG (JSON), PNG, PDF, SVG (desktop e web/download) | `figures_window.rs:2315–2418`; `export.rs:1–139` | 37, keep | Save As FIG; exportar PNG no navegador; figura só imagem sem FIG | diálogo de salvar/exportar |
| F29 | Captura da janela para PNG/PDF/clipboard/print | `figures_window.rs:2421–2591` | 13, keep | copiar para a área de transferência; impressão via PDF; captura expirada | pipeline de screenshot |
| F30 | Figura interativa Plotly/WGL: barra de ações, editor de rótulos, webview/iframe, aviso offline | `app/interactive_view.rs:18–316` | 0, new | figura interativa Plotly; webview indisponível; Plotly sem internet | canvas com webview embutido |
| F31 | Script Plotly ao vivo + detecção live/regen | `interactive_view.rs:187–222`; `codegen.rs:11–63`; `model.rs:669–694` | 37, keep | propriedade aplicada ao vivo; dados mudam → regenerar | sincronização estado→render |
| F32 | Modelo editável `Fig`/`FigKind`/`FigData`/`LineProps`/`Dash`/`Marker`/`Colormap`/`ORDER` | `model.rs:11–625, 697–1064` | 37, keep | figura 2D padrão; matriz 25×25→heatmap; N×3→plot3 | modelo de documento |
| F33 | Desenho 2D por tipo (histograma, bar, empilhado, pareto, area, scatter, bubble, stairs, stem, pie/donut, polar) | `paint.rs:406–553, 704–888, 892–998` | 37, keep | histograma; bar empilhado; pareto 100%; piechart com legenda; polarplot | renderizador 2D |
| F34 | Eixos/marcas/grade/legenda/colorbar | `paint.rs:555–702`; `axes.rs:1–67` | 37, keep | grade menor; eixos log (10^k); colorbar com escala | eixos/camadas de gráfico |
| F35 | Desenho 3D (surf, mesh, surfc, contour3, bar3, waterfall, ribbon, plot3/scatter3/stem3) | `paint_3d.rs:1–260` | 37, keep | surf 3D com colorbar; mesh arame; waterfall; bar3 sombreado | canvas 3D (projeção ortográfica) |
| F36 | Motor de ajuste de curvas e estatísticas | `analysis.rs:104–362` | 37, keep | linear de 40 pontos; spline; moda com empate | serviços de análise (puro) |
| F37 | Geração de código por renderizador (Python/Julia/MATLAB/R) + CairoMakie | `codegen.rs:66–726`; `cairo_makie.rs:1–246` | 37, keep | código Python matplotlib; Julia Plots.jl; CairoMakie com anotações | gerador de código |
| F38 | Sincronização da figura matplotlib viva no kernel (snapshot/diff) | `matplotlib.rs:1–138` | 37, keep | figura do matplotlib editada; só o diff vai ao kernel | cliente de modelo remoto |
| F39 | Renderizador interno de gráficos → PNG 840×630 | `chart.rs:1–775` | 3, delete | line 840×630; surf interno; dados vazios | (nenhum; candidato a remoção) |
| F40 | Importar/Exportar variáveis `.mat` via Octave | `app/octave_mat.rs:1–474` | 3, keep | escolher variáveis do `.mat`; substituir `.mat` existente; sem kernel Octave | diálogo modal de lista/checkbox |
| F41 | Log de diagnóstico dos gráficos (`plog!`, hash FNV) | `app/plotlog.rs:1–67` | 0, delete | log desligado; linha repetida suprimida | logging/serviço de diagnóstico |

### Duplicações da área F

1. Dois renderizadores 2D completos: `figure/paint.rs` (vetorial, 37 tipos, interativo) e `chart.rs` (raster próprio 840×630, usado só no `--selftest`), com ticks, paleta, colormap e eixos reimplementados.
2. A geometria dos eixos é calculada duas vezes com as mesmas constantes: `paint()` e `interaction_layout()`.
3. Segundo modelo de dados da mesma figura: `FigureRenderInputs` repete ~30 campos de `Fig` só para detectar mudanças.
4. Legenda com 5 tratamentos (2D, nenhum no 3D, Plotly, CairoMakie, matplotlib).
5. Colorbar em dois ramos de `paint` + `showscale` no Plotly + tabela de capacidade.
6. Edição de título/rótulos em 3 lugares (inline, barra do interativo, Inspector).
7. Menu da aba de documento desenhado duas vezes (`context_menu` e popup `⋮`).
8. Suporte a anotação checado em dois pontos; falha de renderização exibida em dois lugares.

### Lacunas prováveis da área F

1. 37 tipos MATLAB pintados à mão, com marching squares, empilhamento e eixo %: não há componente genérico de gráfico.
2. Geometria MATLAB fixa: 840×630, eixos `[0.13 0.11 0.775 0.815]`, 5 marcas 1/2/5×10^k, rótulos `10^k`.
3. Paletas de domínio: `ORDER` de 7 cores, 28 amostras 7×4, 6 colormaps.
4. Modelo de anotação MATLAB (14 tipos) + matriz de capacidade por renderizador.
5. Basic Fitting: 12 ajustes, polyfit com centrar/escala, spline/pchip, formatação de equação/R², resíduos de 110 px, parser `41:2:49`.
6. Data Statistics: 7 estatísticas (moda com desempate) e linhas sobrepostas no gráfico.
7. Cadeia multi-motor: 7 renderizadores, revisões, debounce, instalação de pacote, undo/redo por clone de `Fig`.
8. Integração de plataforma: webview X11/iframe Plotly, captura para exportar, PDF escrito à mão, clipboard de imagem, `.fig` JSON e `.mat` via Octave.

---

## G — Serviços, plataforma, servidor web e build

| ID | Componente | Código (arquivo:linhas) | Testes | Veredito de port | Por quê |
|---|---|---|---|---|---|
| G1 | Ponte egui↔tokio: `Bridge`, `EguiWake`, `Sink`, `strip_ansi` | `app/kernel.rs:22–297` | 0, new | rewrite-on-host | Cria runtime tokio próprio, canal mpsc e um `Wake`; 17 métodos duplicam a API do `Host` e fazem `rt.block_on` de dentro do quadro |
| G2 | `Session`, `WebSession`, `FrameOut`, filas de eventos/plataforma/console | `app/session.rs:17–243` | 1, keep | rewrite-on-host | Abstrai "Host no processo" vs WebSocket com filas próprias; teste do envelope sobrevive como teste de `wire` |
| G3 | Eventos de execução: `handle_event`, `foreign_event`, `bundle`, completions | `app/runtime.rs:6–202, 326–765, 776–991` | 3, keep | app-only | Só interpreta `UiEvent`; passa a consumir eventos dos Jobs do host |
| G4 | Fila/agenda de execução própria: `pending`, `runs`, `foreign_runs`, `busy`, `flush_pending` | `app/runtime.rs:30–77, 244–301` | 0, new | rewrite-on-host | Serialização de execuções reimplementada no app; o framework exige execução como serviço/job |
| G5 | Despacho de ações (`apply`, ~90 braços de `Action`) | `app/actions.rs:6–744` | 0, new | app-only | Cola entre keymap/menus e serviços; os braços passam a chamar comandos do host |
| G6 | Contrato de plataforma: `Entry`, `Reply`, `PlatformResult`, `DialogRequest`, `Connection` | `app/platform/mod.rs:19–199` | 0, new | app-only | Vocabulário da UI; `DialogKind/DialogRequest` e `Connection` colidem com plataforma/estado do framework |
| G7 | Plataforma desktop: `std::fs` direto, `rfd`, `state.json`, busca em thread | `app/platform/native.rs:25–543` | 3, table | rewrite-on-host | Disco síncrono no quadro, `rfd::FileDialog`, `config_dir`/state.json e busca com thread+AtomicBool |
| G8 | Plataforma web: download/clipboard/fetch/prompt em `web_sys`, pedidos no socket | `app/platform/web.rs:29–847` | 0, new | replace-with-framework | JS direto; só o mapeamento de caminho relativo à raiz é regra do app |
| G9 | Servidor axum: credencial, Host/Origin/Sec-Fetch-Site, `/ws`, `/api/*`, asset, idle 30 min, correlação pedido↔evento | `app/serve.rs:39–1035` | 15, table | rewrite-on-host | HTTP+WS e autenticação são o "web/api" do framework; `request_key`/`correlation` duplicam os Jobs |
| G10 | Arranque do servidor: resolução de `dist`, erro de bind, aviso de kernelspec | `app/serve/boot.rs:15–118` | 10, delete | delete | O framework empacota e serve assets; `MATCRAFT_DIST` e a procura de `dist/` desaparecem |
| G11 | Pedidos de plataforma no servidor: list/read/write/copy/move/rename/delete/stat/git/search/state/environment | `app/serve/platform.rs:40–740` | 23, table | rewrite-on-host | Segundo sistema de arquivos com validação de raiz duplicada de `native.rs` |
| G12 | Consoles/PTY no servidor: `Terminals`, spawn, retratos/diffs, rate limit | `app/serve/terminal.rs:34–297` | 5, table | rewrite-on-host | Processos e PTY criados por tarefa do servidor; precisam ser jobs do host |
| G13 | Binário `matcraft-serve` | `app/bin/matcraft-serve.rs:1–9` | 0, delete | delete | Só encaminha para `serve::main_from_args` |
| G14 | Entrada no navegador: `WebHandle`, `mount`, guardas de teclado/unload, DPR, `SocketOut` | `app/web.rs:15–430` | 0, delete | replace-with-framework | `wasm_bindgen(start)`, `beforeunload`, teclas reservadas, WebSocket com backoff |
| G15 | `-batch`: execução sem janela via Bridge + espera bloqueante | `app/batch.rs:16–242` | 4, table | rewrite-on-host | Repete bridge→startup→execute→shutdown com `recv_timeout`; regras MATLAB (`-lang`, `-logfile`, códigos 0–4) |
| G16 | `--selftest`: kernel, chart, figure, plotly, kfigure | `app/selftest.rs:7–661` | 0, new | rewrite-on-host | Inicia kernel real e lê Workspace por `Bridge`+`recv_timeout` |
| G17 | `--selftest shot` e `--selftest look`: captura e comparação com `reference/` | `app/shot.rs:1–93`; `app/look.rs:34–288` | 5, delete | delete | Analisam PNG por regiões fixas; captura/verificação visual são do framework |
| G18 | Motor de terminal: PTY, `alacritty_terminal`, retrato/grid, seleção, cores | `app/terminal/engine.rs:26–501` | 9, keep | app-only | Domínio do app, mas `thread::spawn`, `egui::Context` guardado e `Drop` que mata o grupo viram job do host |
| G19 | Console remoto (modelo do navegador sobre retratos) | `app/terminal/remote.rs:1–187` | 0, new | app-only | Portável; os pedidos saem pelos Jobs do host |
| G20 | Webview WebKitGTK para Plotly (`wry`/X11) e `capture_window` | `app/interactive.rs:13–183` | 0, delete | replace-with-framework | Webview nativo e busca de janela X11 são plataforma do framework |
| G21 | Conhecimento de linguagem: prompt, extensão, keywords, código gerado | `app/lang.rs:5–303` | 1, keep | app-only | Sem I/O nem threads |
| G22 | `app_env` (alias `MATCRAFT_`/`MATHCRAFT_`) e `Wake` | `app/app_env.rs:1–18`; `app/wake.rs:1–6` | 0, delete | replace-with-framework | Automação por ambiente e repaint são do framework; `Wake` tem 3 implementações paralelas |
| G23 | `widgets.rs`: estilo e peças visuais | `app/widgets.rs:1–281` | 0, new | app-only | Fica no app só se o tema não cobrir; cores e métricas fixas viram tema |
| G24 | `wire`: envelope v1, tipos de kernel/execução/plataforma/terminal | `crates/wire/src/lib.rs:1–280`, `platform.rs:1–251`, `terminal.rs:1–528` | 12, keep | app-only | Fronteira de dados pura; `Envelope`/`PROTOCOL_VERSION` só valem enquanto o app tiver transporte próprio |
| G25 | `kernel-core`: cliente ZeroMQ, protocolo, lifecycle, launcher, spec, sandbox, connection | `crates/kernel-core/src/*.rs` (794+326+313+218+210+169+73) | 20, keep | app-only | O valor real a manter: fala Jupyter sem egui. `kernel-spawner` e `reap_orphans` viram jobs/serviço |
| G26 | `host-core`: `Host`/`EventSink`, `ProjectFs`/`LocalFs`, `SettingsStore`/`FileSettings`, `FigureStore`, introspect, diagnostics | `crates/host-core/src/*.rs` (384+536+152+177+214+248) | 22, table | rewrite-on-host | É um segundo `Host`; `fs()`/`settings()`/`FigureStore` nunca são usados pelo app — código a absorver ou apagar |
| G27 | Persistência do estado da UI (`state.json`, janela, dock, histórico) | `platform/native.rs:149–164, 320–355`; `app.rs:362–410, 1364–1433`; `serve.rs:259–262` | 0, delete | replace-with-framework | `state.json` concorrente com o `settings.json` do `SettingsStore`, que existe e nunca é chamado; migração `mathcraft`→`matcraft` é dívida |
| G28 | Keymap: atalhos inline, teclas reservadas no browser, rótulos nos menus | `app/ui.rs:397–518`; `web.rs:83–128`; `menus.rs:23–44` | 0, delete | replace-with-framework | Não há tabela de comandos: cada atalho é `consume_key` no meio do desenho |
| G29 | Lançador desktop: `-sd/-r/-batch/-lang/-logfile`, `--selftest*`, `--screenshot`, `--install-plots`, viewport | `lib.rs:45–126, 168–241` | 6, table | replace-with-framework | Automação por argumentos e restauração de janela duplicam automação/plataforma |
| G30 | Testes de integração: SIGTERM/PTY no servidor e 5 roteiros CDP no Chrome | `app/tests/serve_terminal.rs:180–330`; `app/tests/web/*.mjs`, `run.sh`, `ui.mjs` | 1+5, table | rewrite-on-host | Dependem de `matcraft-serve`, do PTY do servidor e de coordenadas de canvas |
| G31 | Build/CI: features native-wasm, bins, axum/rfd/wry/gtk/alacritty, Trunk, workflow | `app/Cargo.toml:1–70`; `Trunk.toml`; `.github/workflows/web.yml:26–105` | 0, delete | replace-with-framework | O grafo separa kernel-core/host-core/axum/rfd/wry do wasm; build e CI passam a ser do framework |

### Mecanismos paralelos ao framework (área G)

- **Settings/layout**: `state.json` via `Platform` e `web/state.json` no servidor + `save_state`, enquanto `SettingsStore`/`FileSettings` existe e nunca é chamado.
- **Runtime próprio**: `Bridge` cria tokio multi-thread; `matcraft-serve` cria outro; o quadro chama `rt.block_on`.
- **Jobs do app**: `pending`/`runs`/`foreign_runs`, `fig_jobs`/`plot_job`, `platform_wait`/`platform_actions`.
- **Threads fora do host**: busca, `kernel-spawner`, console/PTY.
- **Repaint**: trait `Wake` com 3 implementações + `egui::Context` dentro do motor do terminal.
- **Diálogos**: `rfd` no desktop e seletor próprio no wasm, em vez da plataforma do framework.
- **Keymap**: atalhos inline, teclas reservadas no browser, rótulos duplicados nos menus.
- **Automação por ambiente/flags**: `MATCRAFT_LAYOUT/_SCREENSHOT_SECS/_DEMO/_TEST_*/_REFERENCE/_DIST/_PLOT_LOG`, `--selftest`, `--screenshot`, `-batch`.
- **Captura/verificação visual**: `ViewportCommand::Screenshot` + `shot.rs`/`look.rs`.
- **Dois sistemas de arquivos**: `std::fs` no desktop e `serve/platform.rs` no servidor, com validação de raiz duplicada; `host_core::ProjectFs` sem uso.

### Riscos do alvo web (wasm)

1. `kernel-core`/`host-core`, tokio, axum, rfd, wry/gtk/x11, alacritty, tempfile e libc são só desktop: hoje o wasm não tem `Host` nenhum — a UI fala WebSocket e delega tudo ao `matcraft-serve`.
2. O `Host` exigido pelo framework tem de existir também no wasm (identidade, idioma, settings, comandos, arquivos, jobs), ou o app não arranca sem servidor.
3. PTY, processos e Jupyter ZeroMQ não existem em wasm: execução e terminal seguem remotos; os Jobs do host têm de aceitar trabalho remoto com o mesmo contrato.
4. `std::fs`, `std::thread`, `std::process`, `egui::Context` no motor do terminal e `SystemTime` estão fora do wasm.
5. Estado: no wasm tudo passa por `ReadState/WriteState` no servidor; os settings do framework teriam de cobrir isso.
6. Captura/verificação: `--screenshot`, `shot`, `look`, `xshot` dependem de viewport e X11; no wasm só existe CDP/canvas.
7. Webview Plotly (wry) e shell/PTY com `--shell` não têm equivalente web.
8. Teclas reservadas do navegador (Ctrl+N/T/W) exigem keymap por plataforma.
