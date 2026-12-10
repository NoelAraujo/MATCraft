# Especificação campo-a-campo do Property Inspector de figuras

**Alvo:** MATLAB R2026b. Este catálogo cobre propriedades gráficas comuns, não todas as subclasses chart-specific. Fontes: /usr/local/MATLAB/R2026b/toolbox/matlab/graphics (figure, axes, line, text, legend, colorbar, annotation, datacursormode, zoom, pan, export) e toolbox/matlab/{uitools,datatools}. O audit comparativo inicial é plot-tools-audit.md.

## Convenções

- MATCraft indica equivalência de modelo/inspector atual, com arquivo e linhas; **ausente** significa que não foi encontrada.
- Figuras criadas pelo MATCraft usam modelo/renderizador Rust e não precisam de kernel. Assim, Julia e Octave suportam a edição desses campos no estado MATCraft (sim*). Isso não significa suporte a mutação de objetos gráficos vivos do kernel: não foi encontrada ponte Julia/Octave para isso. Julia mapeia para CairoMakie/WGLMakie; renderer Octave dedicado não encontrado. Fontes: app/src/figure/model.rs:486-545, 570-625. Captura externa não é editável: model.rs:576-583.
- Renderer: Rust é nativo; Plotly/Matplotlib/Makie/R dependem de mapeamento/capability. Manter o campo no modelo quando um backend não o aplicar e indicar o motivo.

## Figure

Fontes MATLAB: objeto Figure, figure/inspect; exportação em graphics/export/exportsetupdlg.m e print.m. Geometria da janela é diferente das dimensões de página.

| Propriedade MATLAB | Tipo/valores | Efeito visual | MATCraft equivalente | Renderer | Julia / Octave |
|---|---|---|---|---|---|
| Name | texto | caption da janela | ausente como propriedade distinta; var/title não são nome da janela (model.rs:570-587) | host, app-only | sim* / sim* |
| NumberTitle | on/off | prefixo Figure n | ausente (model.rs:570-625) | host, app-only | sim* / sim* |
| Color | RGB/nome/código/none conforme contexto | fundo da Figure | axes_color/dark, sem cor própria da Figure (model.rs:599-609) | todos | sim* / sim* |
| Position | [left bottom width height] | tamanho/posição da janela | ausente (model.rs:570-625) | host | sim* / sim* |
| Units | pixels/normalized/inches/centimeters/points/characters | unidade da geometria | ausente (model.rs:570-625) | host/export | sim* / sim* |
| WindowStyle | normal/docked | janela flutuante ou acoplada | ausente (plot-tools-audit.md §2 item 24) | app/Craft | sim* / sim* |
| Resize, Visible | on/off | resize e exibição | não persistidos como propriedade (model.rs:570-625) | host | sim* / sim* |
| MenuBar, ToolBar | none/figure/auto | barras da janela | ribbon próprio, sem configuração equivalente (figures_window.rs:998-1097) | app-only | sim* / sim* |
| Colormap | matriz N×3 RGB [0,1] | cores de imagens/superfícies | enum de seis mapas, sem mapa customizado (model.rs:418-455) | depende do renderer | sim* / sim* |
| InvertHardcopy | on/off | ajuste de cores ao imprimir | ausente (export.rs:9-37) | export backend | sim* / sim* |
| PaperPosition, PaperSize, PaperType | vetor/dimensão/formato | página de impressão | ausente (export.rs:9-37) | export backend | sim* / sim* |
| Renderer, GraphicsSmoothing | backend; on/off | pipeline e antialiasing | enum interno diferente do MATLAB (model.rs:486-545) | ativo | sim* / sim* |

## Axes

Fontes MATLAB: axes, axis, xlim, ylim, xticks, yticks, grid, box; funções locais em graphics/graphics/graph3d/. Campos Z/câmera são condicionais ao tipo de plot.

| Propriedade MATLAB | Tipo/valores | Efeito visual | MATCraft equivalente | Renderer | Julia / Octave |
|---|---|---|---|---|---|
| XLim, YLim, ZLim | par crescente | limites visíveis | view mantém X/Y; Z ausente (model.rs:610-611, 971-1039; figures_window.rs:2043-2059) | todos, com capability | sim* / sim* |
| XLimMode, YLimMode, ZLimMode | auto/manual | autoscale ou limites fixos | view opcional, sem modo individual (model.rs:610-611) | todos | sim* / sim* |
| XScale, YScale, ZScale | linear/log | escala por eixo | derivada do FigKind, não independente (model.rs:971-979) | todos, parcial | sim* / sim* |
| XDir, YDir, ZDir | normal/reverse | direção do eixo | ausente (model.rs:570-625) | todos | sim* / sim* |
| XTick, YTick, ZTick | vetor numérico ou [] | posições das marcas | automático apenas (axes.rs:7-67; paint.rs:373-374) | Rust ausente; backend depende | sim* / sim* |
| XTickLabel, YTickLabel, ZTickLabel | rótulos; automático/manual | texto das marcas | formatação automática (axes.rs:51-67) | todos | sim* / sim* |
| XTickLabelRotation, YTickLabelRotation | ângulo em graus | rotação dos rótulos | ausente (model.rs:570-625) | backend | sim* / sim* |
| XAxisLocation, YAxisLocation | bottom/top, left/right | localização dos eixos | layout fixo (paint.rs:111-150) | todos | sim* / sim* |
| XColor, YColor, ZColor, Color | cor | tinta de eixo/fundo do axes | edge_color/axes_color (model.rs:599-600; figures_window.rs:2060-2065) | todos, parcial | sim* / sim* |
| LineWidth, LineStyle | escalar; -, --, :, -. | contorno | axes_width; sem estilo (model.rs:599-602; figures_window.rs:2069-2071) | todos | sim* / sim* |
| FontName, FontSize, FontWeight, FontAngle | nome/pontos/normal-bold/normal-italic | tipografia | nome/tamanho globais; negrito/itálico só título (model.rs:603-606) | todos, parcial | sim* / sim* |
| XGrid, YGrid, ZGrid | on/off | grade por dimensão | xgrid/ygrid/zgrid (model.rs:594-598) | todos | sim* / sim* |
| XMinorGrid, YMinorGrid, ZMinorGrid | on/off | subdivisões da grade | minor_grid compartilhado (model.rs:598; paint.rs:377-389) | parcial | sim* / sim* |
| GridLineStyle, GridColor, GridAlpha | estilo, cor, alpha [0,1] | aparência da grade | aparência fixa (paint.rs:375-402) | todos, parcial | sim* / sim* |
| Box | on/off | moldura | box_on (model.rs:598; figures_window.rs:2072-2074) | todos | sim* / sim* |
| Position, OuterPosition, Units | retângulo e unidade | caixa do axes na Figure | cálculo automático (paint.rs:111-150) | app/backend | sim* / sim* |
| DataAspectRatio, PlotBoxAspectRatio e Mode | vetor positivo; auto/manual | proporções dos dados/caixa | ausente (model.rs:570-625) | backend | sim* / sim* |
| View, Projection, CameraPosition, CameraTarget, CameraViewAngle | vetores/escalar; orthographic/perspective | câmera 3D | az/el somente (model.rs:613-615; paint_3d.rs:7-35) | renderer 3D | sim* / sim* |

## Line / série

Fontes MATLAB: objetos line, plot e scatter. Certas propriedades não se aplicam a histogramas e imagens.

| Propriedade MATLAB | Tipo/valores | Efeito visual | MATCraft equivalente | Renderer | Julia / Octave |
|---|---|---|---|---|---|
| XData, YData, ZData | vetores numéricos; NaN separa trechos | coordenadas | FigData é matriz compartilhada; X/Z independentes ausentes (model.rs:288-347) | todos | sim* / sim* |
| Visible | on/off | mostra/oculta série | ausente por série (model.rs:470-476) | todos | sim* / sim* |
| DisplayName | texto | nome na legenda/navegador | dataN derivado e imutável (figures_window.rs:1998-2001) | todos | sim* / sim* |
| Color | cor | cor da linha | LineProps.color e picker (model.rs:470-476; figures_window.rs:2007-2011) | todos | sim* / sim* |
| LineStyle | -, --, :, -., none | traço | quatro estilos, sem none (model.rs:356-376) | todos | sim* / sim* |
| LineWidth | escalar positivo em pontos | espessura | width, UI 0.1–10 (model.rs:470-476; figures_window.rs:2012-2014) | todos | sim* / sim* |
| Marker | símbolo ou none | marcador | enum reduzido (model.rs:380-415; figures_window.rs:2022-2027) | todos | sim* / sim* |
| MarkerSize | escalar positivo em pontos | tamanho do marcador | ausente (model.rs:470-476) | todos | sim* / sim* |
| MarkerEdgeColor, MarkerFaceColor | cor/auto/none | borda e preenchimento do marcador | só uma cor por série (model.rs:470-476) | todos | sim* / sim* |
| MarkerIndices | vetor de índices | marcadores em amostras escolhidas | ausente (model.rs:470-476) | todos | sim* / sim* |
| Clipping | on/off | recorte no axes | recorte fixo (paint.rs:404-405) | todos | sim* / sim* |
| ButtonDownFcn, ContextMenu, UserData | callback/handle/valor | interação e extensão | callbacks/handles gráficos ausentes (model.rs:470-476) | app/kernel | sim* / sim* |

## Text

Fontes MATLAB: text, title, subtitle, xlabel, ylabel, zlabel; graphics/graphics/axis/{title,xlabel,ylabel}.m.

| Propriedade MATLAB | Tipo/valores | Efeito visual | MATCraft equivalente | Renderer | Julia / Octave |
|---|---|---|---|---|---|
| String | texto/string array | conteúdo | title/subtitle/labels (model.rs:586-591) | todos | sim* / sim* |
| Position, Units | coordenadas; data/normalized/points etc. | posição e referência | layout fixo/calculado (paint.rs:131-150, 325-343) | todos | sim* / sim* |
| Color | cor | tinta | só cor global (model.rs:599-604) | todos | sim* / sim* |
| FontName, FontSize | nome e pontos | família/tamanho | globais (model.rs:603-604; figures_window.rs:2066-2068) | todos | sim* / sim* |
| FontWeight, FontAngle | normal/bold; normal/italic | estilo tipográfico | apenas título tem flags (model.rs:604-606) | todos | sim* / sim* |
| HorizontalAlignment, VerticalAlignment | left/center/right; top/cap/middle/baseline/bottom | âncora | só alinhamento horizontal de título (model.rs:606; paint.rs:325-340) | todos | sim* / sim* |
| Rotation | graus | rotação | ausente (model.rs:586-606) | todos | sim* / sim* |
| Interpreter | tex/latex/none | markup | ausente (model.rs:586-606) | backend | sim* / sim* |
| BackgroundColor, EdgeColor, Margin | cor/none e número | caixa/margem | ausente | backend | sim* / sim* |
| Clipping, Visible, HitTest, PickableParts | on/off e enum | render/seleção | ausente por Text (model.rs:586-606) | app/backend | sim* / sim* |

## Legend

Fonte MATLAB: objeto Legend e função legend; graphics/illustration/objects/legend.m.

| Propriedade MATLAB | Tipo/valores | Efeito visual | MATCraft equivalente | Renderer | Julia / Octave |
|---|---|---|---|---|---|
| Visible | on/off | mostra/oculta | Fig.legend (model.rs:592; figures_window.rs:2082-2086) | todos, parcial | sim* / sim* |
| String, DisplayName | texto por série | nomes dos itens | dataN imutável (figures_window.rs:1998-2001) | todos | sim* / sim* |
| Location | posições compass/corners, best, none, *_outside | posição | ausente (model.rs:592) | backend/layout | sim* / sim* |
| Orientation | vertical/horizontal | disposição | ausente (model.rs:592) | todos | sim* / sim* |
| NumColumns, NumColumnsMode | inteiro positivo; auto/manual | colunas | ausente (model.rs:592) | todos | sim* / sim* |
| Box, Color | on/off; cor/none | moldura e fundo | ausente (model.rs:592) | todos | sim* / sim* |
| TextColor, FontName, FontSize, FontWeight, FontAngle | cor/fonte/pontos/estilo | tipografia | só fonte global (model.rs:603-606) | todos | sim* / sim* |
| ItemTokenSize, IconColumnWidth | vetor/escalar em pontos | espaço do símbolo/ícone | ausente (model.rs:592) | backend | sim* / sim* |
| AutoUpdate | on/off | acompanha séries novas/removidas | ausente; falta identidade estável (model.rs:607) | app/backend | sim* / sim* |
| Position, Units | retângulo/unidade | posição manual | ausente (model.rs:592) | app/backend | sim* / sim* |

## Colorbar

Fonte MATLAB: objeto ColorBar, função colorbar; graphics/illustration/objects/colorbar.m.

| Propriedade MATLAB | Tipo/valores | Efeito visual | MATCraft equivalente | Renderer | Julia / Octave |
|---|---|---|---|---|---|
| Visible | on/off | mostra/oculta | Fig.colorbar (model.rs:592-593) | depende do tipo | sim* / sim* |
| Location | north/south/east/west, dentro/fora | lado e encaixe | ausente, reserva fixa (model.rs:592-593; paint.rs:111-117) | backend/layout | sim* / sim* |
| Orientation | vertical/horizontal | direção | ausente | backend | sim* / sim* |
| Limits, LimitsMode | par numérico; auto/manual | faixa da colormap | ausente (model.rs:592-609) | backend | sim* / sim* |
| Ticks, TickLabels, TickLabelInterpreter | vetor/rótulos; tex/latex/none | marcas e texto | ausente (model.rs:592-609) | backend | sim* / sim* |
| Label | objeto Text | descrição da escala | ausente | backend | sim* / sim* |
| Color, FontName, FontSize, FontWeight | cor/fonte/pontos/estilo | aparência | ausente por barra (model.rs:592-609) | backend | sim* / sim* |
| AxisLocation, Direction | in/out; normal/reverse | lado/sentido dos ticks | ausente | backend | sim* / sim* |
| Position, Units, InnerPosition | retângulo/unidade | tamanho/posição | ausente (model.rs:592-609) | backend/layout | sim* / sim* |

## Annotation

Fonte MATLAB: graphics/graphics/scribe/annotation.m. Campos variam conforme tipo e parent Figure/Axes; enums completos de subclasses não estão legíveis localmente.

| Propriedade MATLAB | Tipo/valores | Efeito visual | MATCraft equivalente | Renderer | Julia / Octave |
|---|---|---|---|---|---|
| Type | line/arrow/doublearrow/textarrow/textbox/rectangle/ellipse etc. | tipo de forma | Annot é só alvo de seleção, não objeto persistente (figures_window.rs:1708-1714; audit §2 item 22) | paridade desigual | sim* / sim* |
| Position | [x y w h], geralmente normalizado | geometria | ausente; layout fixo (paint.rs:131-150) | app/backend | sim* / sim* |
| X, Y | vetores de dois pontos em dados/normalizados conforme parent | endpoints de linha/seta | ausente | backend | sim* / sim* |
| String | texto | conteúdo | apenas labels/título separados (model.rs:586-591) | backend | sim* / sim* |
| Color, FaceColor, EdgeColor, LineWidth, LineStyle | cores/none, número, estilo de linha | preenchimento/contorno | LineProps parcial, sem estilo por annotation (model.rs:470-476) | depende de capability | sim* / sim* |
| HeadStyle, HeadLength, HeadWidth | enum/dimensões | ponta da seta | ausente | backend | sim* / sim* |
| FontName, FontSize, FontWeight, FontAngle, Interpreter | fonte/estilo/tex-latex-none | texto | estilo global e flags do título (model.rs:603-606) | backend | sim* / sim* |
| HorizontalAlignment, VerticalAlignment, FitBoxToText | enums; on/off | alinhamento/encaixe | ausente | backend | sim* / sim* |
| Units, PositionConstraint | unidade/regra de resize | comportamento ao redimensionar | ausente | app/backend | sim* / sim* |
| Visible, Clipping, HitTest, PickableParts | on/off/política | exibição/interação | ausente | app/backend | sim* / sim* |
| ContextMenu, callbacks, Tag, UserData | handle/callback/texto/valor | interação/extensão | ausente | app/kernel | sim* / sim* |

## Property Inspector

MATLAB seleciona objeto e exibe propriedades compatíveis, condicionadas ao tipo. Entrada local: toolbox/matlab/uitools/uitools/inspect.m; arquitetura/registro: toolbox/matlab/datatools/inspector/matlab/+internal/+matlab/+inspector/InspectorViewModel.m e InspectorWidgetRegistryDefaults.JSON. Uma taxonomia textual exata e estável das abas/grupos do desktop R2026b **não foi encontrada**. No MATCraft atual a janela usa grid fixo e só inspeciona Line, Text (Title) ou Axes (figures_window.rs:1948-2095).

| Objeto selecionado | Conteúdo | Grupos sugeridos |
|---|---|---|
| Figure | aparência, janela, colormap, impressão | Aparência · Janela · Cores · Export |
| Axes | limites/escala/ticks, grade, fontes, proporção/câmera | Limites · Ticks e labels · Grade · Layout · Câmera |
| Line/série | dados, visibilidade/nome, cor/traço/marcador | Dados · Aparência · Marcador · Interação |
| Text | String, tipografia, posição/unidades, markup | Conteúdo · Fonte · Posição · Caixa |
| Legend | itens, posição/orientação, colunas, caixa/fonte | Itens · Layout · Aparência |
| Colorbar | mapa/limites/ticks, label, orientação/posição | Escala · Ticks · Layout · Aparência |
| Annotation | tipo/geometria, texto, forma/seta, interação | Geometria · Conteúdo · Aparência · Interação |
| múltipla seleção | campos comuns e valores diferentes | Propriedades comuns · Valores mistos |

Proposta: busca de propriedade, editor tipado, indicador de capability por renderer, undo e persistência. O formato atual é JSON próprio MATCraft v1 (export.rs:53-71).

## Plot Browser

MATLAB plotbrowser lista objetos/séries, permite seleção, mostrar/ocultar, organizar conteúdo e chegar às propriedades (plot-tools-audit.md §2 item 5; graphics/plottools/plotbrowser.m). Lista interna completa de itens de menu: **não encontrada**. MATCraft não tem árvore; séries são colunas e estilos indexados (model.rs:340-347, 607). Proposta: árvore Figure > Axes > série/objeto, checkbox Visible, edição de DisplayName, selecionar para inspector e arrastar para ordenar. IDs estáveis são pré-requisito. Isso é app-only para modelo interno; Julia/Octave não são necessários. Sincronização com figura externa viva não encontrada; cada backend pode não implementar visibilidade/ordem.

## Data Tips

MATLAB datacursormode/dataTipInteraction cria dicas persistentes. Evidência: graphics/graphics/datacursormode.m:239-334 (clique/tecla/criação) e graphics/specgraph/+matlab/+graphics/+chart/+interaction/+dataannotatable/+internal/createDataAnnotatable.m:16-21 (DataTipTemplate). A ajuda via matlab -batch help não retornou texto útil nesta sessão; propriedades adicionais não comprovadas ficam não encontradas. MATCraft exibe hover transitório X/Y, hit test até 7 px (figures_window.rs:1822-1848). Especificação: fixar/remover, campos X/Y/Z e índice de amostra, template de linhas, mover, navegar por pontos e copiar dados. Modelo/interação app-only; kernel não necessário para plot interno; sync externo não encontrado.

## Botão direito: Figure e Axes

MATLAB associa menus contextuais aos objetos gráficos via ContextMenu/UIContextMenu; datacursormode.m:239 diz que o botão direito é reservado ao menu contextual. O audit local e ícones confirmam ações abaixo, mas uma lista declarativa legível da ordem/rótulos exatos do menu desktop por alvo não foi encontrada. Onde indicado, são capacidades e não transcrição literal.

| Alvo/ação contextual | Fonte MATLAB | MATCraft atual e lacuna |
|---|---|---|
| Figure: Copy Figure | copygraphics.p; audit §2 item 26 | copiar imagem existe (figures_window.rs:1009-1014); incluir no menu |
| Figure: exportar/imprimir | exportgraphics.p, print.m, printdlg.m, printpreview.m; audit §2 itens 9/26 | export simples (figures_window.rs:2313-2416), falta Export Setup; rótulo contextual exato não encontrado |
| Figure Properties/Inspector | objeto Figure e inspect.m; rótulo exato não encontrado | abrir inspector na aba Figure; hoje sem propriedades Figure (figures_window.rs:1994-2095) |
| Axes: zoom in/out/região, pan, zoom X/Y, reset | graphics/graphics/graph2d/zoom.m e pan.m; icons/zoom*.mat e pan.mat | Zoom In/Out, Fit to Data, Restore View no menu app (figures_window.rs:1864-1887); faltam região e modos X/Y |
| Axes: Rotate 3-D | rotate3d.m e icons/rotate.mat | arrasto de câmera/restore (figures_window.rs:1781-1794, 1880-1887); falta item/toggle contextual |
| Axes: grid/minor grid/box | propriedades Axes; audit §2 item 21 | toggles em toolbar menu (figures_window.rs:1864+; model.rs:594-598); duplicar no contexto |
| Axes: título/labels | title.m, xlabel.m, ylabel.m | duplo clique e toolbar de annotations (figures_window.rs:1708-1748, 1059-1171) |
| Axes: legend/colorbar | legend.m/colorbar.m; audit §2 itens 16/17 | toggles na toolbar (figures_window.rs:1100-1167); abrir propriedades específicas |
| Axes: Property Inspector | inspect.m; rótulo exato não encontrado | janela limitada existe (figures_window.rs:1948-1951) |
| Série sob cursor: Data Tip/Properties/Hide/Rename | datacursormode e ContextMenu; rótulos padrão não encontrados | sem menu por série; exige hit-test e ID estável |

Regra proposta: right-click em objeto seleciona esse objeto; em vazio dos axes abre menu de Axes; fora dos axes abre menu de Figure. Itens indisponíveis pelo tipo/backend desabilitam com motivo. Menu é app-only; ação sobre figura viva requer ponte específica.

## Ordem de implementação (app-only vs Craft)

1. **P1 Inspector tipado (M/L):** app-only: seleção Figure/Axes/Line/Text/Legend/Colorbar, estado, diff, undo; Craft: grupos, busca, campos tipados, valores mistos, painel redimensionável. Confirmar componentes no PLAN §6; audit §4 aponta dependência provável de widgets inspector/dialog.
2. **P1 Axes e zoom/pan (M/L):** app-only: escalas independentes, autoscale/manual, ticks manuais, zoom de região/X/Y, pan log em axes.rs/paint.rs; Craft não bloqueia interação.
3. **P1 Plot Browser (M/L):** app-only: ID estável, nome/visibilidade/ordem/seleção; Craft: árvore acoplável se componente houver (não encontrado no audit §4).
4. **P1 Legend/Colorbar (M):** app-only: layout e capability por backend; Craft: dropdowns/color picker/editor reaproveitado.
5. **P1 Export Setup (M/L):** app-only: dimensão/resolução/fundo e vetor real; Craft: diálogo/file picker. PDF atual embute raster (export.rs:9-37).
6. **P2 Data Tips/Annotation (M/L):** app-only: hit test, geometria, serialização/undo; Craft: campos e menus; cobertura varia por renderer.
7. **P2 Figure window (M):** app/host: tamanho, unidades, docking, papel; Craft: docking/placement depende do framework.

## Cinco lacunas de maior impacto

1. XScale/YScale independentes e ticks/rótulos customizados: escala hoje vem de FigKind e ticks são automáticos (model.rs:971-979; axes.rs:51-67).
2. Visible/DisplayName e Plot Browser: séries não têm ID/nome editável (model.rs:340-347, 607).
3. Legend.Location/Orientation/texto/estilo: hoje só existe toggle (model.rs:592; figures_window.rs:2082-2086).
4. Propriedades de Text por objeto, inclusive posição/rotação/cor/alinhamento: estado global e layout calculado (model.rs:586-606; paint.rs:131-150).
5. Data Tips persistentes/template: apenas hover X/Y transitório (figures_window.rs:1822-1848).

## Contagem

Propriedades nomeadas nas tabelas (cada nome separado contado; inclui aliases/campos análogos): Figure 17; Axes 53; Line/série 17; Text 19; Legend 19; Colorbar 18; Annotation 31. Propriedades de subclasses de barras, histogramas, scatter, polar, superfície e imagens ficam fora deste catálogo comum.
