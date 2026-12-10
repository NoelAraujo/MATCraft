# Runtime de figuras: Julia e Octave

Estado observado no MATCraft em 2026-12-10. São dez áreas pedidas para o port da experiência
MATLAB. “Suporta” significa que há caminho comprovado no código do MATCraft, não equivalência com
todas as propriedades e funções do MATLAB R2026b.

## Contrato atual

- A figura MATCraft com modelo/dados é renderizada inicialmente em Rust. Pode ser re-renderizada
  pelo kernel Julia; Octave não é um FigureRenderer (app/src/figure/model.rs:486-533,
  app/src/app/runtime.rs:121-158).
- Plot no Workspace com Octave gera um comando Octave e deixa a saída do kernel criar figura como
  imagem. Tipo sem comando já mostra aviso e edição interativa fica fora desse caminho
  (app/src/app/actions.rs:520-543, app/src/app/workspace.rs:28-75).
- O gerador rápido Octave tem comandos para Plot, Area, Bar, Scatter, Pie, Histogram, Stairs, Stem,
  Semilogx/Semilogy/Loglog, Heatmap/Imagesc, Contour, Surf, Barh/stacked, Pareto, Bubblechart,
  Spy, Polarplot/Polarscatter/Polarhistogram, Contourf, Image, Pcolor, Mesh, Plot3/Scatter3/Stem3,
  Surfc, Contour3, Waterfall e Ribbon; Bar3 e Donut retornam None
  (app/src/app/workspace.rs:30-75). Isso prova que o app emite esses comandos, não que todos os
  kernels Octave tenham toolkit gráfico/MIME configurado.
- Julia tem CairoMakie por padrão (WGLMakie para 3D) e Plots.jl opcional no modo interativo Plotly. Chamadas aqui são só
  as presentes no repo: using Plots, Plots.plotly(), Plots.prepare_output, display, CairoMakie e
  WGLMakie (app/src/figure/model.rs:496-533, app/src/figure/codegen.rs:66-80,232-246,
  app/src/app/figures_window.rs:820-852).
- O app consome image/svg+xml, image/png, text/html e text/plain. HTML abre visual interativo
  quando corresponde ao pedido; o renderer Julia espera imagem ou cena HTML WGL. O MIME realmente
  publicado depende do kernel/renderer instalado (app/src/app/runtime.rs:815-917,
  app/src/kernel_code/matcraft_console.py:91-100).
- O nome de linguagem octave vira Lang::Matlab; diferenciar Octave exige também conferir o nome
  do kernel (app/src/lang.rs:22-31, app/src/app/workspace.rs:102-105).

## Capacidades por área

| Área | Octave no MATCraft | Julia no MATCraft | Genérico / limite conhecido |
|---|---|---|---|
| Property Inspector | **Não para figura nativa Octave.** Quick plot vira imagem e não tem modelo editável (app/src/app/actions.rs:536-543; app/src/figure/model.rs:704-710; app/src/app/figures_window.rs:1634-1636). | **Parcial.** Inspector edita modelo MATCraft e re-renderiza. Plots.jl serializa títulos/rótulos, fontes, legenda, fundos, paleta e atributos de linha (app/src/app/figures_window.rs:1994-2095; app/src/figure/codegen.rs:156-232). | Não inspeciona objetos arbitrários do kernel. Seleção atual é Axes, Title ou Line (app/src/figure/paint.rs:224-230; app/src/app/figures_window.rs:1994-2029). Não há capability map por propriedade. |
| Eixos, ticks e escala | **Parcial inicial.** Quick plot gera semilogx/semilogy/loglog e usa limites automáticos do Octave; MATCraft não edita a figura depois (app/src/app/workspace.rs:35-50; app/src/app/actions.rs:536-543). | **Parcial.** Plots.jl recebe xlims/ylims; tipos semi/log selecionam escala (app/src/figure/codegen.rs:101-103,217-229). CairoMakie usa adaptador próprio. | Rust calcula ticks/limites e zoom. Inspector tem XLim/YLim, sem controle de ticks manuais. Pan não atua em log (app/src/figure/axes.rs:5-66; app/src/figure/paint.rs:361-374; app/src/app/figures_window.rs:2043-2059,1781-1806). Escala arbitrária por eixo: **não encontrado** na UI. |
| Legenda e colorbar | Quick plots incluem colorbar para imagens/contornos; sem controle posterior do app (app/src/app/workspace.rs:35-74). | **Parcial.** Plots.jl mapeia legend/colorbar por tipo; CairoMakie tem caminhos específicos por tipo (app/src/figure/codegen.rs:173-175,211-216; app/src/figure/cairo_makie.rs:118-129,157-158). | Modelo alterna visibilidade. Não expõe posição/texto/ticks/orientação avançados (app/src/app/figures_window.rs:1100-1167,2082-2086). |
| Plot Browser | **Não encontrado.** | **Não encontrado.** | Não há lista/painel para ordem e visibilidade de séries. Modelo tem propriedades de linha por índice; não há browser (app/src/figure/model.rs:607-608; app/src/app/figures_window.rs:2007-2028). |
| Export / Export Setup | **Parcial como imagem externa**, se o kernel publicar imagem reconhecida; sem export das propriedades Octave (app/src/app/runtime.rs:847-895; app/src/figure/model.rs:704-710). | **Parcial.** Caminho de imagem PNG; WGLMakie não exporta pela rotina e avisa para trocar para Rust. SVG depende do MIME retornado (app/src/app/runtime.rs:149-158; app/src/app/figures_window.rs:2423-2427,2351-2416). | PNG/PDF usam imagem do kernel ou captura. Export Setup para dimensão, resolução/DPI, fundo e vetor consistente: **não encontrado** (app/src/app/figures_window.rs:2418-2559). |
| Data Tips | Imagem externa Octave não oferece coordenadas ao app (app/src/figure/model.rs:704-710; app/src/app/figures_window.rs:1634-1636). | **Parcial transitório:** dica X/Y no canvas do modelo, sem persistência e sem datatip do kernel (app/src/app/figures_window.rs:1822-1848). | Data Tips persistentes não encontrados. Sem geometria/dados, avisar em vez de inventar ponto. |
| Editor de variável | Slice paginado somente leitura; script kernel específico existe. Import/export MAT de Octave é separado (app/crates/host-core/src/host.rs:202-214; app/crates/host-core/src/introspect.rs:63-74; app/src/app/docs.rs:570-617; app/src/app/octave_mat.rs:142-269). | Slice paginado somente leitura; script kernel específico e grade formatada existem (app/crates/host-core/src/host.rs:202-214; app/crates/host-core/src/introspect.rs:63-74; app/src/app/docs.rs:584-614). | Não há edição/commit de célula, rename ou colagem de faixa. Rotular como “somente leitura”. |
| Basic Fitting / Data Statistics | **Não em quick plot**, que é imagem externa. Figura modelada pelo app usa análise local Rust (app/src/app/actions.rs:536-543; app/src/app/figures_window.rs:2098-2245,2247-2308). | **Sim no modelo local.** Fitting/estatísticas calculados em Rust; Plots.jl recebe overlays gerados pelo app, não chamadas a pacotes de análise Julia (app/src/figure/analysis.rs:103-145; app/src/app/figures_window.rs:2098-2308; app/src/figure/codegen.rs:250-309). | Fitting só habilita tipos xy; desabilitar em imagem sem dados. |
| Colormap Editor | Não altera figura externa Octave (app/src/app/actions.rs:536-543; app/src/figure/model.rs:704-710). | **Parcial.** Editor atua no catálogo local; Plots.jl recebe colormap/colorbar para tipos mapeados (app/src/app/figures_window.rs:1922-1946; app/src/figure/codegen.rs:211-216,383-391). | Só figura modelada; avisar em imagem externa ou combinação sem escala suportada. |
| Menu de contexto da figura | Não encontrado para imagem externa Octave. | Há menu/toolbar do app, mas não foi encontrado menu contextual do canvas compatível com MATLAB (app/src/app/figures_window.rs:1530-1545,1685-1705). | context_menu nessa área é no botão de três pontos da aba Figures; não equivale ao menu da figura/eixos. |

## Mapa de capacidades por kernel

Legenda: Sim = caminho funcional descrito; Parcial = restrições acima; Não = ausente no caminho.

| Funcionalidade | Octave | Julia | Genérico MATCraft |
|---|---:|---:|---|
| Property Inspector | Não (imagem) | Parcial (modelo/adapter) | Parcial (Axes/Line/Title) |
| Eixos/ticks/escala | Parcial (comando inicial) | Parcial (adapter/tipo) | Parcial (limits, ticks auto, zoom) |
| Legenda/colorbar | Parcial (comando inicial) | Parcial (adapter/tipo) | Sim: visibilidade |
| Plot Browser | Não | Não | Não encontrado |
| Export Setup | Não | Parcial (imagem; WGL sem export) | Parcial (PNG/PDF/captura/SVG condicional) |
| Data Tips persistentes | Não | Não | Não; hover efêmero |
| Editor de variável com edição | Não | Não | Não; slice somente leitura |
| Basic Fitting/Data Statistics | Não em imagem Octave | Sim no modelo local | Sim no modelo Rust |
| Colormap Editor | Não em imagem Octave | Parcial (por tipo) | Sim no modelo/catálogo local |
| Menu de contexto da figura | Não | Não encontrado | Parcial: aba/toolbar, não canvas MATLAB |

## Degradar com aviso

1. **Figura Octave externa:** identificar como “imagem do kernel (somente visualização)”. Desativar
   inspector, edição de eixos/legenda/colorbar, Plot Browser, Data Tips persistentes,
   fitting/statistics de kernel e colormap editor. Exportar a imagem continua possível. Tipo sem
   comando deve continuar desabilitado com motivo (aviso atual: app/src/app/actions.rs:536-543).
2. **Julia:** habilitar apenas propriedades mapeadas pelo renderer. Se ausentes, explicar a
   limitação e oferecer Rust; execute sem erro não garante imagem entregue
   (app/src/app/figures_window.rs:820-860; app/src/app/runtime.rs:130-158,564-570,815-917).
3. **Export:** esconder SVG sem SVG pronto; recusar WGL para captura; explicar falta de DPI/dimensões.
   No desktop, a plataforma entrega diálogo de arquivo; na web, download é feito pelo navegador
   (app/src/platform/mod.rs:106-136; app/src/platform/native.rs:362-364;
   app/src/platform/web.rs:27-49; app/src/app/figures_window.rs:1028-1044,2351-2416,2423-2427).
4. **Lacunas comuns:** Plot Browser, Data Tips persistentes, edição de célula e menu contextual do
   canvas devem ficar desabilitados com motivo explícito.
5. **Sem dados/modelo:** não mostrar edição/análise com valores inventados. Figura externa é marcada
   não editável e desenhada como imagem (app/src/figure/model.rs:576-579,704-710; app/src/app/figures_window.rs:1634-1636).

## Referência MATLAB local e limite da consulta

Componentes localizados na instalação R2026b:

- Axes/escala/ticks/legenda/cor: /usr/local/MATLAB/R2026b/toolbox/matlab/graphics/graphics.
- Plot Browser/Property Editor: /usr/local/MATLAB/R2026b/toolbox/matlab/graphics/plottools/plotbrowser.m,
  propertyeditor.m e plottools.m.
- Export: /usr/local/MATLAB/R2026b/toolbox/matlab/graphics/export/exportgraphics.p.
- Data Tips: graphics/graphics/dataTipInteraction.m, datacursormode.m.
- Inspector: uitools/uitools/inspect.m.
- Variable Editor: datatools/variableeditor/.
- Fitting/estatística gráfica: graphics/figuredatatools/, graphics/statistics/.

Foi tentado matlab -batch "help <funcao>" para inspect, axes, xticks, xscale, legend, colorbar,
plotbrowser, exportgraphics, datatip, datacursormode, uitable, basicfit, plottools e colormapeditor.
O processo terminou com código 1 e sem stdout/stderr; conteúdo específico do help: **não encontrado**.
O caminho top-level toolbox/matlab/plottools também não existe nesta instalação; o diretório
localizado é graphics/plottools. As conclusões sobre MATCraft vêm do código citado.

## Outros kernels no futuro

Sem proposta de suporte a Python/R neste escopo. Para reaproveitar a base depois, registrar por
renderer quais propriedades/tipos aceita, MIME de saída, se mantém referência mutável à figura no
kernel e quais operações de slice/edição de variáveis implementa. Hoje isso está disperso entre
FigureRenderer, geradores de código e resposta MIME.
