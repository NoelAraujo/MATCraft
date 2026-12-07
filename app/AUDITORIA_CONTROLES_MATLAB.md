# Auditoria de controles do desktop MATLAB R2026b

Escopo: desktop desta instalação Linux, faixa HOME, navegação lateral, Current Folder, Find Files, histórico, console, Workspace, editor e abas. PLOTS, APPS, figuras e ferramentas contextuais estão listados como cobertura inicial. A disponibilidade depende de versão, configuração, licença, contexto e seleção.

A planilha `INVENTARIO_CONTROLES_MATLAB.tsv` permite pesquisar pelos nomes originais e localizar cada chave no arquivo instalado. Ela inclui mensagens e rótulos de apoio. Cada linha comprova a presença de um texto no recurso, e vários textos podem pertencer ao mesmo controle. Um rótulo de ação de teclado não prova a combinação de teclas padrão.

Legenda de evidência: **Captura** mostra a configuração fotografada. **Código** indica que o componente tem uma implementação ou condição correspondente. **Catálogo** indica a existência de um texto ou ação localizada. **MATCraft** descreve o código do projeto e não implica teste interativo. As entradas abaixo são um roteiro para correções, com P1 para diferenças de comportamento com impacto direto, P2 para cobertura de menus e P3 para recursos que dependem da arquitetura ou de serviços externos.

## HOME e navegação

| Prioridade | Controle de referência e contexto | Evidência | Diferença ou cenário para conferir no MATCraft |
|---|---|---|---|
| P1 | Go to File e Find Files são controles separados. | Captura 13:50:15 | Os dois disparam Find Files. Separar abertura rápida por nome de busca por conteúdo. |
| P1 | Open, Open as Text, Reopen, Recent Files. | Captura 13:38:22 | Open e Open as Text disparam a mesma ação. Reopen usa o último aberto, mesmo se ainda estiver aberto, e anuncia Ctrl+Shift+T sem atalho implementado. O catálogo do editor tem ação específica para reabrir arquivo **fechado**. |
| P2 | New → Script, Live Script, Function, Live Function, Class, Test Class, System Object, Text File, Project, Figure, App, Folder. | Captura 13:55:53 | MATCraft implementa modelos Live Script/Live Function, pasta de projeto e acesso às faixas PLOTS/APPS. System Object continua sem equivalente Jupyter e seus subitens ficam desativados. |
| P2 | Open Variable com workspace vazio e com seleção. | Captura 13:55:59, catálogo workspace | Já exibe estado vazio e lista de variáveis. Cada variável aberta recebe uma aba independente com seu próprio estado de fatia. Conferir multisseleção e onde abre cada tipo de valor. |
| P1 | Clear Workspace → Variables / All Functions and Variables; Clear Commands → Command Window / Command History. | Capturas 13:56:03 e 13:56:18 | As ações simples existem. O escopo amplo fica desativado. Conferir confirmações e garantir que limpar console preserve histórico e dados. |
| P2 | Favorites com busca, categorias e exemplos. | Captura 13:56:16 | Pesquisa só filtra exemplos estáticos. New Favorite e New Category estão desativados. |
| P1 | Layout → presets, Save Current Layout, Toolstrip, Files, Workspace, Command History, Panel Headers, Open More Panels. | Captura 13:56:21 | Save Current Layout grava o estado corrente sem catálogo de layouts nomeados. Opções de cabeçalhos e modo Popup são provisórias. Inspecionar os submenus antes de escolher defaults. |
| P2 | Add-Ons → Explore, Manage, Build Package, Hardware Support Packages. | Capturas 13:56:24 e 13:50:50 | Manage abre inventário de pacotes. Ações de instalação, navegação de catálogo e recomendações ainda faltam. |
| P3 | Settings, Connections, Parallel e Help; Request Support, Feedback, Learn MATLAB, Copilot Chat. | Capturas 13:50:15, 13:56:26 e 13:56:30 | Itens registrados na HOME. Settings tem painel próprio do MATCraft. Serviços sem equivalente ficam desativados. |
| P1 | Faixa estreita de ícones alterna Files/Workspace, Find Files, History e Add-Ons. | Capturas 13:50:40–50 e 14:03:33 | History move o painel para a esquerda no modelo de docking. Conferir o retorno à disposição anterior ao alternar ícones e a abertura simultânea de painéis. |
| P2 | Foco dedicado no console, histórico, pasta, Workspace, editor, figuras, editor de variáveis e preferências. | Catálogo keyboardactions/layout | Falta um mapa de atalhos por área e por foco. Conferir também o comportamento com um campo de texto ativo e uma janela separada. |

## Current Folder e Find Files

| Prioridade | Controle de referência e contexto | Evidência | Diferença ou cenário para conferir no MATCraft |
|---|---|---|---|
| P1 | New → Folder cria e seleciona nome na linha; New oferece modelos contextuais. | Capturas 14:11:37 e 14:11:43 | Criação de pasta inline já existe. Conferir Enter, Escape, pasta vazia e conflito. O menu New do painel tem apenas Folder, Script e File. |
| P1 | Menu da pasta atual vs menu de arquivo, pasta ou seleção múltipla. | Captura 13:38:57 e catálogo currentfolderbrowser/actions | MATCraft usa o menu da pasta atual como base de ambos. Validar menus MATLAB por alvo: fundo, pasta, script, arquivo de dados, pasta expandida, seleção múltipla. |
| P1 | Abrir fora do MATLAB, abrir como Live Script, mostrar no gerenciador, copiar caminho, executar, renomear e editar. | Catálogo currentfolderbrowser/actions | Abrir no editor, executar e copiar caminho existem. Abrir externo e localizar item no gerenciador continuam faltando. |
| P1 | Copiar, recortar, colar, excluir, confirmar substituição; adicionar/remover pasta do path com ou sem subpastas. | Catálogo currentfolderbrowser/actions | MATCraft bloqueia colisões e pede confirmação para excluir permanentemente. Falta substituição confirmada, seleção múltipla, mover entre volumes e variações de path. |
| P2 | Pin/Unpin Folder, Views, Add View, Remove View, colunas, agrupamento, relatórios e ZIP. | Catálogo currentfolderbrowser/actions | Show tem ocultos e tamanho; Sort tem Nome/Tamanho; Group separa arquivos/pastas. Vistas, fixação, relatórios e ZIP seguem como lacunas candidatas. |
| P1 | Find Files: Stop, Look In, Search Type, File Types, Include Subfolders, Match Case e Match Whole Word. | Captura 13:50:43 e catálogo findfiles | MATCraft busca na pasta atual recursivamente e permite nomes, caixa e palavra inteira. Ainda faltam parar, selecionar raiz, desativar recursão e filtrar extensões. |
| P1 | Resultado por arquivo e linha, abrir linha, copiar caminho/texto, expandir/recolher e abrir pasta pai. | Catálogo findfiles | O MATCraft lista caminhos. Falta mostrar trechos e navegar até a linha correspondente. |
| P1 | Replace All, confirmação, aviso para nomes e tratamento de falha. | Catálogo findfiles | O escopo atual é apenas a seleção no editor e a gravação é manual. Antes de ampliar, adicionar prévia por arquivo, seleção de ocorrências e confirmação. |
| P2 | Limpar, recolher e exportar resultados. Salvar e carregar busca. | Captura 14:03:33 e catálogo findfiles | Falta menu específico de resultados e persistência de filtros. Conferir se Save/Load aparecem nesta configuração ou em outro contexto. |

## Workspace, console e editor

| Prioridade | Controle de referência e contexto | Evidência | Diferença ou cenário para conferir no MATCraft |
|---|---|---|---|
| P1 | Workspace com Open, Save Workspace, Clear Workspace, Refresh, Select All e Print. | Bundle desktop_workspacebrowser, catálogo keyboardactions/workspace | Menu local oferece abrir e plotar. Falta inventariar os estados de seleção e ligar atualização, seleção múltipla e salvamento contextual. |
| P2 | Editor de variáveis abre a seleção e tem preferências de estatística e tamanho. | Catálogos keyboardactions/variableeditor e workspaceprefpanel | MATCraft exibe fatias. Comparar edição de célula, recorte/copiar/colar, tipos e limites antes de expandir a experiência. |
| P1 | Console com Find, Select All, mover foco entre prompt e saída, limpar com confirmação, limpar texto do prompt e abrir arquivo que causou erro. | Catálogos commandwindow e keyboardactions/commandwindow | Histórico por teclado e limpeza existem. Falta busca na saída, confirmação configurável e navegação da mensagem de erro para arquivo/linha. |
| P2 | History tem busca com navegação, grupos de sessão, realce, Insert Time Stamp e Clear Command History. | Captura 13:50:46 e catálogo keyboardactions/commandhistory | MATCraft filtra texto e executa com duplo clique. Falta navegar pelos resultados, agrupar sessões e inserir marcas de tempo. |
| P1 | Menu da aba: fechar documento, outros, todos ou à direita. Fechar à direita depende da posição das abas, da existência de documentos fecháveis e do agrupamento. | Captura 13:11:03 e bundle editor/_populateMenu | Fechar individual e em lote existem. Falta fechar à direita e reproduzir as condições relevantes. Conferir aba ativa/inativa, texto alterado e cancelamento no meio da fila. |
| P1 | Tab Position → Top, Bottom, Left, Right; Tile Tabs com grade e controles condicionais. | Captura 13:11:03 e bundle editor/_createTabPositionSubMenu | MATCraft oferece topo e base. Laterais são uma lacuna identificada no código instalado. Conferir grade, foco e retorno do Undock ao mesmo grupo. |
| P1 | Run Section, Run and Advance, Run to Cursor, Run to End, Pause, execução de testes e depuração. | Captura 14:03:33 e catálogo keyboardactions/editor | Execução básica e de seções existe. Ainda faltam Run to Cursor, depuração com breakpoints e controles de testes. Confirmar quais podem ser implementados por kernel. |
| P2 | Editor: Go To Line, marcações, expansão/recolhimento, formatação, duplicação de linha, correção e renomeação de símbolos, Save All, Page Setup e Print Selection. | Catálogo keyboardactions/editor | Sem equivalência integral. Atacar primeiro ações locais (navegação, dobra, duplicação e Save All), depois as dependentes de linguagem. |
| P2 | PLOTS e figuras: seleção, tipos compatíveis, ferramentas de figura. APPS: catálogo e ações contextuais. | Capturas, catálogo de toolsets e código PlotsTabUtils | MATCraft tem nove gráficos e botões ligados à seleção. Falta mapear a galeria e seus filtros por tipo e quantidade de variáveis, além dos controles de figura e aplicativos por produto. |

## Galerias e ferramentas registradas

O arquivo `INVENTARIO_TOOLSETS_MATLAB.tsv` lista as ferramentas declaradas nos `DesktopToolset.xml` encontrados em `toolbox/`. A planilha identifica o arquivo, o identificador do controle, a função declarada e as categorias. Esses registros são candidatos à galeria. O produto, as licenças e os dados selecionados podem limitar quais aparecem ou estão habilitados.

O catálogo `toolbox/matlab/graphics/plottools/resources/DesktopToolset.xml` distingue, por exemplo, plot comum, múltiplas séries, escalas logarítmicas, barras de erro e plot 3D. Em `toolbox/matlab/datatools/plotstab/matlab/+internal/+matlab/+plotstab/PlotsTabUtils.m`, a disponibilidade de um gráfico depende da seleção e de regras para cada tipo de plot. Isso sustenta uma tarefa além de adicionar botões: testar vetor, matriz, tabela e múltiplas variáveis e filtrar a galeria conforme a seleção. A ordem real da faixa e o catálogo completo de APPS ainda precisam de conferência.

## Evidência técnica e limites

- Os catálogos estão em `/usr/local/MATLAB/R2026b/resources`. A primeira coluna do TSV contém os caminhos relativos ao diretório instalado. Os rótulos foram extraídos sem inferir teclas, disponibilidade, ordem ou presença simultânea.
- `toolbox/matlab/editor/application/release/bundle.index.js`: `_populateMenu`, `_createTabPositionSubMenu`, `_createTileAllSubMenu` e `_createCloseDocumentsToRightMenuItem` sustentam as condições e opções das abas. `toolbox/matlab/datatools/desktop_workspacebrowser/release/bundle.index.js` contém os rótulos do menu do Workspace.
- O **Ghidra 12.1.4**, com `analyzeHeadless`, importou e analisou `bin/glnxa64/libmwcommandhistory_settings.so` com sucesso. Os símbolos exportados vistos com `nm -D -C` incluem `PersistentState::readSettings`, `writeSettings` e um listener de transações. Isso aponta para persistência nativa do histórico. A análise não resolveu a posição ou o comportamento dos botões do histórico; essas afirmações vêm dos recursos web e da captura.
- A confirmação visual usa as capturas fornecidas, incluindo `menu home/`. Nenhum menu do MATLAB foi acionado nesta rodada. As fontes do MATCraft foram `src/app/ui.rs`, `src/app/menus.rs`, `src/app/panels.rs`, `src/app/docs.rs`, `src/app/tools_panel.rs` e `src/app/file_ops.rs`.
