# Ficha técnica: MATCraft (interface estilo MATLAB sobre Jupyter)

O alvo aberto no Craft Anything é o **script de lançamento** `matlab` do MATLAB R2026b (shell script de
1756 linhas, sem código de máquina para decompilar). Os valores abaixo vêm das linhas desse script
(evidência `ev_fbab7f91…`) ou foram estimados a partir das convenções conhecidas do MATLAB.

## Opções de inicialização (do script de lançamento)

| Opção | O que faz no MATLAB | No MATCraft | Fonte |
|---|---|---|---|
| `-sd folder` | define a pasta inicial | define a Current Folder ao abrir | script, linhas 149-152 |
| `-r MATLAB_command` | executa o comando ao iniciar | executa o comando no kernel ativo assim que os kernels são encontrados | script, linhas 144-147 |
| `-batch` | executa sem desktop e sai | `matcraft -batch "código"`: corre no kernel (sem janela), imprime a saída e sai; código de saída 0 ou 1 | script, linhas 136-142 |
| `-nodesktop` | só a janela de comandos | equivalente: Layout ▸ Command Window Only | script, linhas 122-125 |
| `-logfile log` | copia a saída da Command Window | copia as linhas da Command Window para o arquivo, e em `-batch` copia a saída do comando | script, linhas 160-163 |
| `-jdb [port]` | porta padrão do depurador Java 4444 | não se aplica | script, linha 134 |
| `-lang linguagem` | (não existe no MATLAB) | escolhe o kernel para `-batch`: `python`, `julia` ou `r`; sem ela, Python | opção do MATCraft |

Arquiteturas listadas pelo script: `glnxa64 linux-arm-64 maca64 maci64` (linha 242).

## Modo sem janela (`-batch`)

`matcraft -batch "print(6*7)"` não abre janela: inicia o kernel da linguagem pedida, manda lá o
texto do comando, mostra no terminal o que o programa escreve (stdout em stdout, avisos em stderr,
o resultado tal como sairia na Command Window), encerra o kernel e sai. É o mesmo caminho que o
MATLAB usa para correr scripts em lote.

| Código de saída | Significado |
|---|---|
| 0 | o comando correu sem erro |
| 1 | o kernel devolveu erro (aparece o traceback) |
| 2 | não há kernel para a linguagem pedida |
| 3 | o kernel não iniciou |
| 4 | o tempo acabou (10 minutos) |

`-sd pasta` também vale aqui: o comando corre com essa pasta como pasta corrente. `-logfile f`
copia a mesma saída para `f`. O texto não sai duas vezes: quando o kernel manda o resultado pelo
canal de mensagens e outra vez no resultado final, imprime-se só a primeira vez.

## Atalhos e regras do editor (estimados: convenções do MATLAB, não estão no script)

- F5 executa o script inteiro; F9 executa a seleção; Ctrl+Enter executa a seção atual.
- Uma seção começa numa linha `%%` no MATLAB; no MATCraft, o marcador é o comentário da linguagem
  seguido de `#` ou `%` (`##` em Julia, Python e R).
- `clc` limpa a Command Window; `clear` / `clearvars` limpam o Workspace.

## Gráficos

Gráficos criados pela interface usam o kernel associado. Em Julia, CairoMakie.jl gera SVG
para 2D e WGLMakie.jl gera uma cena WebGL para 3D. O navegador embutido da janela Figures
permite girar e ampliar a cena. O HTML inclui os recursos do Bonito e a câmera funciona no navegador. Python usa Matplotlib e R usa o próprio sistema gráfico. Se o backend da figura falhar ou estiver
ausente, parado ou incompatível, a janela Figures mantém Kernel selecionado, apresenta o erro e
permite escolher Rust ou instalar a biblioteca indicada pelo erro no ambiente do kernel associado. A instalação
exige confirmação e, se terminar sem erro, a figura tenta renderizar novamente; o renderizador
interno usa os valores da variável lidos pela mesma fatia paginada do Workspace.
O desenho em Rust opera diretamente sobre o modelo `Fig` e não depende de Julia; quando os dados
vêm do Workspace, podem ser lidos por qualquer kernel compatível.

O Python do sistema desta máquina não traz `matplotlib`. `matcraft --install-plots` instala-o numa
pasta do próprio app (`target/debug/kernel-runtime/pylibs`) com `pip --target` e passa-a ao kernel
por `PYTHONPATH`; nada muda no Python do sistema. Verificado com `--selftest chart`: o kernel
reporta `matplotlib 3.11.2` e devolve 1 PNG.

Números do desenho interno (fonte: `app/src/chart.rs`, verificados em `--selftest chart`):

| Item | Valor | Observação |
|---|---|---|
| tamanho da figura | 840 × 630 px | proporção 4:3 do Figure do MATLAB (estimado) |
| marcas do eixo | 5 por eixo, passos 1/2/5 × 10ⁿ | `nice(min, max, 5)` |
| cor da 1ª série | `#0072bd` | azul `lines` do MATLAB (estimado) |
| paleta | 7 cores `lines` | usadas em setores e barras agrupadas |
| séries num gráfico de linha | até 4 colunas da variável | x = índice, começando em 1 |
| histograma | bins de Sturges, presos entre 8 e 40 | |
| mapa de calor / contorno | escala viridis + barra de cores à direita | 8 níveis no contorno |
| tipos | Line, Area, Bar, Scatter, Histogram, Pie, Heatmap, Contour, Surf | |
| testes | `cargo test -p matcraft` | as 9 figuras têm de sair com tinta |

## Encaixe dos painéis (docking)

Cada painel (Current Folder, Workspace, Command History, Command Window) tem um sítio: coluna da
esquerda, coluna da direita, faixa de baixo ou área central (aí fica como aba, ao lado do Editor e
das Figures). Estar em nenhum sítio é estar oculto.

- **Arrastar**: pegue no cabeçalho do painel (tem seis pontos de pega à direita) e largue-o sobre
  outra zona; enquanto arrasta, a zona de destino acende-se a azul e uma etiqueta diz
  «Painel → sítio».
- **Menu do botão direito** no cabeçalho: «Mover … para» (Esquerda / Direita / Em baixo / Centro) e
  «Ocultar».
- **View ▸ Show** mostra/oculta cada painel; **View ▸ Mover painel** dá as quatro opções em botões.
- **View ▸ Layout** e o grupo *Layout* do ribbon: `Two Column (Default)`, `Three Column`,
  `Command Window Only` — os três layouts mostrados no menu View do MATLAB.
- O ribbon View tem também o grupo *Panel* com um botão por painel.
- O sítio de cada painel fica guardado em `state.json` (campo `dock`), por isso o arranjo sobrevive
  ao fechar e abrir.

Conferir sem rato (útil em testes): `MATCRAFT_LAYOUT=two|three|command`
`MATCRAFT_DEBUG_LAYOUT=1 ./matcraft --screenshot x.png` imprime cada zona e o retângulo que ocupa.

## Comparar com as capturas do MATLAB (`--selftest look`)

A única coisa que o script de lançamento não dá é o **aspeto**: o desktop do R2026b é uma página web
(ver `PENDENCIAS.md`), por isso as cores e proporções só se tiram de capturas de tela. Para isso há
`reference/` e este comando:

```
./target/debug/matcraft --screenshot shots/now.png     # 1. o nosso aspeto de agora
./target/debug/matcraft --selftest look shots/now.png  # 2. comparar com reference/*.png
```

- Sem capturas em `reference/` sai com **2** e diz o que fotografar (janela inteira, o ribbon, a área
  de documentos) — não inventa diferenças.
- Com capturas, reduz as duas imagens a uma grelha de 48x30 cores médias e diz a **parecença**
  (0–100), o **tom geral** (luma) de cada uma, as três faixas horizontais que mais diferem (barra de
  menus, ribbon, abas, colunas, faixa de baixo, status) e o **padrão de tinta** por coluna, que apanha
  painéis que mudaram de lado.
- É uma comparação grosseira de propósito: janelas de tamanhos diferentes e texto que nunca coincide
  dariam uma nota falsa se fosse pixel a pixel. Serve para apontar onde olhar, não para decidir que
  está igual.
- `MATCRAFT_REFERENCE=pasta` aponta para outra pasta; só lê PNG.

## Ícones

São desenhados com formas (nenhum ficheiro de imagem) numa grelha de 16×16, no estilo dos
pictogramas do ribbon: bloco com faixa clara em cima e contorno mais escuro (`icons::block`),
triângulos de execução com a metade de cima iluminada (`icons::triangle`), pasta amarela com aba
atrás, disquete com etiqueta branca e gaveta, página com canto dobrado e uma estrela/「+」 para
«novo», Command Window como janela escura com `>` e cursor, Current Folder com pasta, Workspace com
tabela. As cores de acento são as do próprio produto (azul `#0072bd` para ações, verde para
executar, vermelho para parar).

## PLOTS e janela Figures (das capturas de 1/12/2026, 16:22–16:24)

Fonte: as 12 capturas em `reference/`. O alvo `matlab` é só o script de lançamento; o desktop
R2026b é uma interface web (achado fnd_2), então não há função nativa para descompilar — as regras
abaixo vêm das capturas, e o que não aparece nelas está marcado como **estimado**.

**Galeria do PLOTS** (`src/app/ui.rs::ribbon_plots`, regra em `src/figure.rs::plottable`)
- Sem variável: "No Variable Selected" no grupo SELECTION e a galeria cinzenta com a pílula
  "Select variable to plot" por cima (16-22-11). Com variável: ícone + nome, e o grupo passa a
  chamar-se "PLOTS: x" (16-22-54).
- Plotável = tipo `vector`, `matrix` ou `table` do Workspace, tipo que não seja texto/dicionário, e
  pelo menos 2 valores. Escalares, textos e dicionários deixam a galeria desligada ("não é plotável").
- Os tipos dependem da forma (**estimado** além dos seis vistos): vetor → plot, area, bar, scatter,
  piechart, histogram, stairs, stem, semilogx, semilogy, loglog; matriz → plot, area, bar, histogram,
  stairs, stem, semilogy, heatmap, contour, surf. A seta ▾ abre a lista completa.
- OPTIONS: Reuse Figure ou New Figure. A galeria lê até 1000 × 200 valores para criar o modelo
  editável na janela Figures e envia o código correspondente ao kernel ativo; a imagem retornada
  substitui o desenho no canvas da mesma figura.
- Para Python, cada tipo usa o comando Matplotlib correspondente; vetores linha/coluna são
  normalizados como uma única série. Em matrizes, Area é empilhado, Bar é agrupado e Stem é gerado
  por coluna; Heatmap, Contour e Surf usam a matriz como grade.
- A galeria "todos os tipos" (seta do PLOTS) agrupa por categoria (Line, Stem and Stair, Bar, Scatter, Pie,
  Histograms, Polar, Contour, Image, 3-D Surfaces), com busca, setas para recolher cada categoria e o
  seletor Plots for Selection / All Plots. Tipos sem sentido para a variável aparecem apagados.
- Tipos além dos básicos: barh, bar/barh (stacked) e pareto (matriz: séries empilhadas; pareto: barras
  ordenadas + acumulado em % no eixo direito), bubblechart, spy, donutchart, polarplot/polarscatter
  (θ = linspace(0, 2π, n), valores = raio), polarhistogram (valores = ângulos em radianos, 20 faixas),
  contourf (10 faixas), image/imagesc/pcolor (eixos 1..n; imagesc e pcolor têm colorbar) e mesh.
- Gráficos 3D: plot3, scatter3 e stem3 pedem uma variável n × 3 (colunas x, y, z); bar3, surfc, contour3,
  waterfall e ribbon pedem uma matriz (a mesma regra de surf e mesh). Todos usam a câmera (azimute e
  elevação) da figura e são desenhados do fundo para a frente. Em Julia, bar3/ribbon/surfc saem como
  `surface` e stem3 como `scatter`; em R, plot3/scatter3/stem3 saem em 2-D (x, y) e os de matriz usam `persp`.
- Figura interativa (Plotly): na janela Figures, com kernel Julia, o botão "Interativo (Plotly)" pede ao kernel
  o HTML do Plots.jl com o backend `plotly` (trocado só durante a chamada). O canvas da figura passa a mostrar um
  webview (WebKitGTK via `wry`) filho da própria janela Figures, achada pelo título no X11: girar, ampliar e hover
  funcionam. "Voltar à imagem" retorna ao desenho normal. O webview exige X11/XWayland (o app já usa XWayland no
  GNOME/Wayland); sem isso, ou em outros sistemas, o HTML abre no navegador. O plotly.js vem de CDN: sem internet
  o gráfico não aparece (o canvas avisa). Popups do egui não desenham por cima do webview, então ele some
  enquanto houver um menu aberto.
  Os botões da faixa Figure (Title, Subtitle, X-Label, Y-Label, Legend, Colorbar, Grid, X-Grid) e o colormap
  valem para a figura interativa: o que muda é aplicado ao vivo com `Plotly.relayout/restyle` (a rotação e o zoom
  do usuário ficam); trocar tipo, variável, dados ou estilo das linhas gera o HTML de novo. Título e rótulos são
  digitados numa barra sobre o webview. Nos gráficos 3D a galeria ganha Z-Label (e a legenda passa para "mais",
  junto com Z-Grid); Grid liga/desliga x, y e z juntos. Mesh, bar3, waterfall e ribbon também respondem ao
  Colorbar; em tipos sem escala de cores (linha, barra…) a barra de ações avisa. No Plotly, mesh e waterfall
  viram superfície translúcida (o `wireframe` do Plots.jl não gera malha nesse backend).
  O fundo da figura interativa é branco e as grades cinza (no tema escuro, o inverso). O Minor Grid usa o `minor` dos
  eixos 2D, que só existe a partir do plotly.js 2.17: por isso a página troca o 2.6.3 que o Plots.jl fixa pelo 2.35.2
  (também de CDN). Em 3D o Plotly não tem grade secundária, então o Minor Grid aumenta o número de divisões dos eixos.
  No Plotly o contour3 vira uma superfície (não existe `contour3d`).
  `--selftest plotly [arquivo.html]` confere o HTML e que o kernel não emite avisos.
  Ainda não existem: errorbar, comet, stackedplot, bubblechart3, swarmchart, graph/digraph, pie3, histogram2,
  compassplot, os gráficos geográficos, imshow e demais de superfície (surfl, surf com iluminação…).
- Com Kernel selecionado, o canvas mostra somente a imagem retornada pelo backend (e os overlays de
  edição/seleção); o desenho Rust não é pintado por baixo. O layout Rust calcula apenas geometrias
  de interação. Sem uma imagem disponível, o canvas mostra o estado da renderização.
- Se a biblioteca do kernel estiver ausente ou a renderização falhar, a figura continua editável,
  mantém Kernel selecionado e mostra o erro no console e na janela Figures, com a ação **Usar Rust**.
  Com Julia ativo, o menu de contexto do Workspace também usa CairoMakie.jl.
- No kernel Julia, CairoMakie recebe as propriedades do modelo `Fig`. O aplicativo solicita
  outro SVG quando o usuário edita a figura 2D. Edições em figuras 3D exportam uma nova cena
  WGLMakie e reiniciam a câmera. Para exportar uma imagem estática do 3D, selecione **Usar Rust**.
  Parula é aproximada por Viridis.
- Para vetores e matrizes Julia numéricos, a renderização reutiliza a variável original quando a
  fatia recebida contém toda a forma; o nome é passado como `Symbol` codificado, não como código.
  Tabelas, dados truncados ou fatias com valores não finitos são renderizados pelo snapshot. O
  `FigData` desse snapshot fica no modelo em qualquer caso, servindo ao desenho Rust, Undo e Redo.
- Edições do modelo, Undo/Redo, Data Linking e mudanças de vista invalidam a revisão atual e
  enfileiram nova renderização para o kernel associado à figura. Mudanças são agrupadas por 180 ms;
  o app processa uma renderização por vez e descarta resultados de revisões que já ficaram obsoletas.
- CairoMakie informa a caixa normalizada da área dos eixos cartesianos 2D junto à imagem. A janela a transforma pela
  mesma escala e centralização usadas para encaixar o PNG, mantendo o eixo interativo alinhado mesmo
  quando a proporção ou as margens da saída diferem do canvas Rust.
- O hit-testing e os datatips usam a área dos eixos e os limites do `Fig`. Os realces de seleção são
  redesenhados acima da imagem do kernel.
- Ajustes de curva, equações/R²/norma e linhas estatísticas são gerados no backend a partir do
  modelo Rust, preservando as opções, valores calculados e cores usados pelo editor.
- Em superfícies, Camera Tools habilita o arraste para alterar azimute/elevação; esses ângulos fazem
  parte das entradas de renderização, e o gesto inteiro é uma única edição de Undo/Redo.
- Exportação, cópia e impressão aguardam uma imagem pronta para a revisão/renderer atuais e reportam
  falhas em vez de usar uma imagem anterior. Show Code e Generate Function escolhem a linguagem do
  renderer da figura; Save As FIG mantém limites de vista, câmera e estado de ajustes/estatísticas.
- O seletor Renderizador é por figura: Rust desenha localmente; Kernel agenda o backend compatível
  com o kernel ativo ou disponível. Alternar invalida jobs antigos; Undo/Redo restaura o modo.
  Falhas por kernel ausente, parado ou incompatível mantêm Kernel selecionado até o usuário escolher
  Rust ou tentar novamente.

**Janela Figures** (`src/app/figures_window.rs`, desenho em `src/figure.rs::paint`)
- Janela do sistema separada (viewport do egui, 780 × 660), abas FIGURE / FORMAT / TOOLS / LAYOUT,
  ícones salvar/desfazer/refazer/ajuda à direita, abas "Figure N ×" e o menu ⋮ (16-23-06).
- FIGURE: Save As ▾ (Save As FIG, Export to PNG, Export to PDF, Export to…; 16-23-46), Copy Figure,
  Print (gera PDF e abre no visualizador), Show Code (caixa: mostra o código ao lado). Galeria LABELS
  AND ANNOTATIONS: Title, Subtitle, X-Label, Y-Label abrem uma caixa de texto sobre a figura (Enter
  grava, Esc cancela; duplo clique no texto também edita — 16-23-22); Legend, Colorbar, Grid, X-Grid
  ligam/desligam; ▾ tem Y-Grid, Minor Grid e Box (**estimado**).
- FORMAT (16-23-54, 16-24-46): "Select & plot edit" liga a escolha por clique (eixos com 8 alças,
  título com moldura, linha com marcas). TEXT: fonte (Helvetica padrão), tamanho 10, A+/A−, negrito,
  itálico, alinhamento do título. COLOR: Fill Color (fundo dos eixos) e Edge Color (eixos ou linha),
  com grade 7 × 4, Recent Colors (7), Custom e Preview; a dica mostra `[r g b]` de 0 a 1. LINE:
  espessura (0.5 padrão), Style (- -- : -.), Marker (o + * x s). THEMES: claro/escuro. INSPECT:
  More Properties (título, rótulos, XLim/YLim, cores, fonte, caixa, grades, legenda).
- TOOLS (16-23-58): Basic Fitting, Data Statistics, Data Linking (a figura relê a variável a cada
  atualização do Workspace), Camera Tools (só surf: arrastar gira), Colormap Editor (parula, viridis,
  jet, hot, gray, cool), Generate Function (código Python/Julia/R que refaz a figura).
- LAYOUT (16-24-01): Tab All / Tile All, desligados com uma figura só.
- Na figura: roda do rato faz zoom, arrastar faz pan, "⋯" sobre os eixos dá Zoom In/Out, Restore
  View, Export e Copy; passar sobre um ponto mostra a dica "X … / Y …"; Ctrl+Z / Ctrl+Y.

**Basic Fitting** (16-24-20): Data (série), Center and scale, 12 tipos (Linear, Quadratic, Cubic,
4º–10º grau, Spline interpolant, Shape-preserving interpolant), Significant digits (4 padrão), abas
por ajuste com Equation / R² / Norm of residuals (cada um pode ir para a figura), resíduos, interpolar
("45, 50" ou "41:2:49") e Export to Workspace. Polinómios por mínimos quadrados (QR de Householder),
spline natural e pchip (Fritsch–Carlson). Com `x = linspace(5,10,40)` o linear dá
`y = 0.1282*x + 4.872`, igual à captura.

**Números de desenho (estimados, convenções da ferramenta):** eixos em `[0.13 0.11 0.775 0.815]` da
figura; marcas de passo 1/2/5 × 10^k com até 10 intervalos (o que reproduz 0:5:40 e 5:0.5:10 das
capturas); x de `plot(y)` é 1..n; cores das linhas `#0072bd #d95319 #edb120 #7e2f8e #77ac30 #4dbeee
#a2142f`; surf com azimute −37.5° e elevação 30°; histograma pela regra de Scott.

**Conferir sem kernel:** `MATCRAFT_DEMO=plots` põe `x`, `M` e `nome` no Workspace;
`MATCRAFT_DEMO=figure[:title,format,fill,tools,layout,fit,stats,surf,heatmap,save,code]` com
`--screenshot` desenha a janela Figures dentro da janela principal para a fotografia.

## Conferências automáticas

| Comando | O que prova |
|---|---|
| `cargo test -p matcraft` | 34 testes: 3 dos gráficos, 9 das figuras (marcas, ajustes, estatísticas, galeria, plotável, ficheiro FIG, PDF, `%g`), 2 da janela Figures (Reuse/New, desfazer, intervalos), 5 do encaixe dos painéis, 4 da escolha de kernel em `-batch`, 5 da comparação com as capturas e 6 das opções de lançamento |
| `matcraft --selftest figure` | com um kernel Python real: só `x`, `M` e `lista` são plotáveis (não `n` nem `nome`), `x` tem 40 valores com eixos [0 40] × [5 10] e o ajuste linear dá `y = 0.1282*x + 4.872` |
| `matcraft -batch "print(6*7)"` | o modo sem janela imprime `42` e sai com 0; com `1/0` sai com 1 |
| `matcraft --screenshot x.png` | o app desenha ~120 frames e grava o PNG, e sai com 0 |
| `matcraft --selftest shot x.png` | tamanho da captura, cor média de cada zona (ribbon, colunas, faixa de baixo, status) e perfil de tinta; falha se uma zona ficar toda branca |
| `matcraft --selftest look x.png` | compara a nossa captura com as do MATLAB em `reference/` (ou `MATCRAFT_REFERENCE=pasta`): parecença por cor média de 10 faixas, tom geral e padrão de tinta por coluna; sai com 2 e diz o que falta se `reference/` estiver vazio |
| `matcraft --selftest chart` | um kernel Python real desenha, e os 9 tipos de figura são gerados a partir de dados lidos do kernel |

Os documentos `AUDITORIA_CONTROLES_MATLAB.md`, `INVENTARIO_CONTROLES_MATLAB.tsv`,
`INVENTARIO_TOOLSETS_MATLAB.tsv` e `ANALISE_TELA_INICIAL.md` listam os controles do desktop original,
um por um, com o estado de cada um no MATCraft.

## Sandbox do Craft Anything

Dentro do sandbox Flatpak os kernels rodam no sistema via `flatpak-spawn --host --watch-bus`. Os kernelspecs
são procurados também em `~/.local/share/jupyter`, mesmo quando `XDG_DATA_HOME` aponta para outra pasta. O arquivo
de conexão vai para uma pasta gravável que os dois lados enxergam.

## Command Window como REPL

- A entrada é um campo de várias linhas com o destaque de sintaxe do editor. **Enter** envia quando o comando está
  completo e senão continua o bloco, com o recuo da linha (mais um nível depois de `:` em Python, de um bloco aberto
  em Julia ou de `{` em R); **Shift+Enter** sempre continua a linha. Um bloco Python termina com uma linha em branco;
  em Julia, com o `end` que fecha o último bloco; em todas, parênteses, colchetes e strings abertos pedem mais linhas.
  A decisão é local (`repl.rs`: um analisador que ignora strings e comentários), sem ir ao kernel.
- **Cima/Baixo** percorrem o histórico quando o cursor está na primeira/última linha (blocos recuperados voltam
  inteiros); nas linhas do meio movem o cursor. Ctrl+C interrompe quando o kernel está ocupado e a linha vazia.
- O eco do comando enviado mostra as linhas seguintes com o prompt de continuação (`...` em Python, recuo em Julia,
  `+` em R). Os modos do kernel funcionam como no REPL de cada linguagem: `]` (pacotes), `;` (shell) e `?` (ajuda)
  em Julia; `!` (shell), `%` (magics) e `?` em Python; o prompt muda para `pkg>`, `shell>` ou `help?>`.
- `MATCRAFT_TEST_REPL=python|julia` envia um bloco de várias linhas e uma chamada pelo caminho do Command Window e sai
  (use com `-logfile`); `MATCRAFT_TEST_CMD` deixa um texto no campo e `MATCRAFT_WINDOW_TITLE` renomeia a janela,
  para `--selftest xshot` não capturar outra instância.
- **Tab** pede as sugestões ao kernel (`complete_request`, só com o kernel livre): uma sugestão só é inserida; com várias,
  entra o prefixo comum (se ele estende o que foi digitado) e uma lista abre acima do campo. Com a lista aberta,
  Cima/Baixo escolhem, Tab ou Enter aceitam, Esc fecha, e o clique escolhe; digitar fecha a lista. No começo de uma
  linha (só espaços antes do cursor) o Tab insere um recuo de 4 espaços. O texto a substituir vem de
  `cursor_start`/`cursor_end` da resposta. `MATCRAFT_TEST_TAB` simula o Tab com um texto (use com `MATCRAFT_TEST_REPL`).

### Ligação com o editor, o Workspace e as figuras

- Uma imagem PNG que o código produz (REPL ou editor: `plt.show()`, `display(plot(...))`…) vira uma **figura da janela
  Figures** (`Fig::from_image`, marcada `external`), com número, aba, Save As/exportar PNG e PDF e Copy Figure. Como não
  há dados por trás, os botões de edição (títulos, rótulos, legenda…) ficam desativados e o canvas avisa "imagem gerada
  pelo código"; essas figuras nunca são redesenhadas no kernel. A linha `Figure N criada` no Command Window é um link
  que seleciona a figura e abre a janela (se ela já foi fechada, avisa).
- O painel/aba "Figures" da janela principal agora lista as figuras da janela Figures e abre a janela.
- O que se roda no editor por seleção/linha entra no histórico do Command Window (seta para cima); o Workspace é
  atualizado depois de cada execução, venha ela do REPL ou do editor.
- `MATCRAFT_TEST_REPL=python-keep` (com `MATCRAFT_TEST_CODE`) roda um código e deixa o app aberto;
  `MATCRAFT_FIGURES_TITLE` renomeia a janela Figures para `--selftest xshot`.

### Figuras produzidas pelo código do usuário

Cada SVG ou PNG publicado pelo editor ou pela Command Window abre como uma imagem na janela Figures.
O visualizador recalcula os pixels do SVG para o tamanho e a escala da janela. A opção **Export to SVG**
salva o documento original.
O pacote escolhido pelo código do usuário determina a imagem. As ferramentas de edição do modelo
estão disponíveis nas figuras criadas pela interface.
