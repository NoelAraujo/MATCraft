# Análise da tela inicial — MATLAB R2026b e MATCraft

Data: 1º de dezembro de 2026. Esta análise compara recursos instalados do MATLAB com o código do MATCraft. Não houve captura nem operação visual dos menus do MATLAB. Um texto em um catálogo prova que existe uma ação ou mensagem no produto, mas não prova que ela aparece na tela inicial, sua posição, disponibilidade ou que todos os detalhes do comportamento estejam confirmados. O código do MATCraft também não substitui um teste de clique.

## Implementação concluída

- [x] **New Variable** — criar uma variável a partir de uma expressão do kernel.
- [x] **Save Workspace** — salvar as variáveis listadas no formato da linguagem.
- [x] **Clean Data** — remover valores ausentes de dados compatíveis e criar uma variável com o sufixo `_clean`.
- [x] **Run and Time** — executar o script e abrir um relatório de profiling por linha.

## 1. Faixa de ações e navegação

O MATCraft declara as abas HOME, PLOTS, APPS, EDITOR e VIEW (`src/app/ui.rs`, `tabs`). Sua faixa HOME tem os grupos File, Variable, Code, Environment e Resources. Essa é a organização implementada no projeto; a distribuição e a aparência correspondentes no MATLAB ainda precisam de captura e comparação.

| Área / controle no MATCraft | O que o código indica | Próxima verificação ou tarefa |
|---|---|---|
| New Script, New e Open | Ações ou menus ativos. | Comparar os tipos de arquivo oferecidos, diálogos e abertura de arquivos recentes. |
| Browse Folder / Refresh Files | Enviam ações de navegação e atualização. | Comparar localização dos controles e efeito após mudanças externas. |
| Import Data | Escolhe CSV, TSV, TXT ou NPY e gera comando para a linguagem ativa (`src/app.rs`, `Action::ImportData`). | Comparar formatos, prévia e configuração da importação; a implementação atual não comprova equivalência com a ferramenta MATLAB. |
| Save Workspace, Clean Data, New Variable | Implementados para Python, Julia e R. Save Workspace salva as variáveis listadas em formato nativo. New Variable aceita uma expressão do kernel. Clean Data cria uma cópia com sufixo `_clean` para tipos compatíveis com dropna, skipmissing ou na.omit. | Definir e implementar o comportamento aplicável aos kernels; conferir diálogos e formatos no MATLAB. |
| Open Variable | Habilitado com seleção; abre uma aba independente por variável e solicita uma fatia de até 200 linhas por 50 colunas. A cada variável é associado seu próprio estado de carregamento e resultado. | Conferir navegação, paginação, edição e tipos suportados; falta confirmação interativa dos detalhes no MATLAB. |
| Clear Workspace | Abre menu; uma ação solicita limpeza do workspace. | Conferir confirmação, seleção parcial, variáveis protegidas e estado de kernel ocupado. |
| Run, Run Selection, Stop | Enviam ações de execução/interrupção; Stop depende do kernel ocupado. | Testar com script, seleção, erros, ausência de kernel e interrupção; comparar posição e disponibilidade no MATLAB. |
| Run and Time | Executa o script ativo e abre uma janela comum com linhas ordenadas por tempo total, hits/amostras, tempo total e tempo próprio. Python usa `sys.settrace`; Julia usa o `Profile` padrão; R usa `Rprof(line.profiling = TRUE)`. | Comparar a apresentação com o MATLAB e lembrar que Python inclui overhead do tracer, enquanto Julia e R estimam tempos por amostragem. |
| Clear Commands | Limpa o console no MATCraft. O catálogo da Command Window do MATLAB inclui diálogo de confirmação e opção de não perguntar novamente. | Testar quando a confirmação aparece e implementar preferência, caso desejada. |
| Layout, Set Path, Preferences | Layout aplica presets; Set Path consulta o kernel ocioso; Preferences abre janela. | Comparar opções e persistência; caminho de busca do kernel não é necessariamente equivalente ao MATLAB path. |
| Kernel / Restart Kernel | Controles próprios do MATCraft, conectados ao kernel Jupyter. | Manter distinção nas comparações: não foram identificados como controles equivalentes do MATLAB. |
| Favorites | Desativado. | Conferir finalidade e conteúdo no MATLAB. |
| Help | Abre menu no MATCraft. | Comparar destinos e comportamento das opções. |

## 2. Current Folder

O catálogo MATLAB `resources/currentfolderbrowser/en/actions.xml` enumera abrir, executar, renomear, recortar, copiar, colar, excluir, copiar caminho, mostrar no gerenciador de arquivos, criar pasta/arquivo, localizar arquivos, adicionar/remover pasta do path, fixar pasta, views, ordenar e agrupar. Há também mensagens de conflito de nomes e confirmação de exclusão. Algumas ações podem depender de tipo de arquivo, ambiente ou seleção.

No MATCraft, `src/app/panels.rs` mostra navegação voltar/avançar/subir/procurar pasta, seleção e duplo clique. O menu de contexto de arquivo oferece abrir no editor, executar quando a linguagem é reconhecida e atualizar; o de pasta oferece abrir e atualizar.

A captura `Screenshot From 2026-12-01 13-38-57.png` mostra o menu contextual da pasta atual. O texto “Open Current Folder in File Manager” indica que o alvo do menu é a pasta atual. A captura mostra também New, Source Control, Add Current Folder to Path, Indicate Files Not on Path (marcado), Show, Sort By e Group By. O ponto exato do clique e o conteúdo dos submenus não aparecem na imagem.

Pendências priorizadas:

- [x] Criar arquivos e pastas, renomear, copiar, recortar, colar e excluir pelo painel. Nomes em conflito bloqueiam a operação e a exclusão permanente pede confirmação. Excluir, renomear e mover itens com scripts abertos exige fechar esses scripts primeiro.
- [ ] Conferir no MATLAB a apresentação dos menus e dos conflitos por clique. Os catálogos locais já registram as operações e mensagens de confirmação.
- [x] Adicionar **Copiar caminho** ao menu de arquivos e pastas.
- [x] Adicionar ao menu do fundo do painel **Abrir pasta no gerenciador de arquivos**, **Novo** e **Colar** quando houver algo para colar.
- [ ] Conferir o conteúdo dos submenus da captura e obter exemplos do menu específico de um arquivo e de uma pasta selecionada.
- [x] Implementar árvore no **Current Folder**. A seta ao lado da pasta expande ou recolhe os filhos dentro do painel, com recuo por nível. O duplo clique continua entrando na pasta.
- [ ] Conferir busca, outras opções de ordenação, colunas e agrupamento, e atualização após alterações externas.
- [x] Adicionar **Controle de versão** ao menu da pasta atual, com status e os últimos 20 commits do Git.
- [x] Adicionar a pasta atual ao caminho do kernel Python ou Julia e destacar os arquivos quando a pasta estiver fora do caminho consultado.
- [x] Adicionar **Mostrar**, **Ordenar por** e **Agrupar por**, com arquivos ocultos, coluna de tamanho, ordem por nome ou tamanho e grupos de pastas e arquivos.
- [ ] Conferir ações de fixação e múltiplas visualizações. No kernel R, o caminho consultado é o de bibliotecas de pacotes.
- [ ] Conferir menus e estados com pasta, arquivo executável, outro tipo de arquivo, seleção múltipla e espaço vazio.

## 3. Workspace

No MATCraft, a tabela apresenta Name, Value, Size e Class; selecionar atualiza a variável escolhida, duplo clique abre variáveis não escalares e o menu oferece abrir variável e plot. As informações vêm do kernel ativo (`src/app/panels.rs`). A faixa oferece Open Variable, Clear Workspace e Import Data, com as limitações acima.

- [ ] Observar no MATLAB seleção única/múltipla, ordenação, filtros, menus e atualização após executar comandos.
- [ ] Comparar criação, edição, exclusão e persistência das variáveis; testar tipos grandes, estruturas, tabelas e escalares.
- [ ] Verificar o ciclo de vida da seleção ao mudar de kernel ou limpar variáveis.
- [x] Desabilitar os botões da aba **PLOTS** enquanto nenhuma variável estiver selecionada.
- [ ] Comparar o estado dos controles da aba PLOTS no MATLAB.

## 4. Command Window e histórico

O catálogo `resources/commandwindow/en/commandwindow.xml` inclui Clear Command Window, Find, Select All, um aviso de confirmação de limpeza, navegação entre prompt e área de saída e mensagens para leitores de tela. O catálogo de ações também inclui Evaluate Selection (F9); a disponibilidade exata precisa de teste.

No MATCraft, Clear Commands limpa a lista de saída e o painel de histórico executa novamente um comando com duplo clique (`src/app.rs` e `src/app/panels.rs`).

- [ ] Comparar entrada multilinha, histórico por teclado, seleção, copiar/colar, busca, rolagem e foco.
- [ ] Conferir limpeza da saída separadamente de histórico e variáveis, inclusive confirmação e persistência.
- [ ] Testar saída normal, erro, execução longa, interrupção e conteúdo rico. O próprio projeto registra que saídas HTML e SVG ainda não são exibidas.
- [ ] Conferir histórico após reiniciar, filtragem, menu de contexto e agrupamento por data.

## 5. Plots, Apps, layout e estados gerais

O MATCraft implementa 14 tipos de gráfico na faixa PLOTS, a partir de variável selecionada. A galeria usa o kernel ativo (Matplotlib, Plots.jl ou R) e recebe a figura como PNG; se a biblioteca não estiver disponível, abre uma figura editável no renderizador interno Rust. A opção "Plot (janela Figures)" no menu de contexto do Workspace segue disponível para renderização interna direta. A aba APPS oferece controles de kernel e exibe Package Manager, Environment Manager, Profiler, Data Cleaner e Test Runner desativados (`src/app/ui.rs`). Os nomes e a disponibilidade de aplicativos MATLAB não foram confirmados visualmente.

- [ ] Comparar a galeria PLOTS, pré-requisitos por tipo de variável, seleção de múltiplas variáveis e janelas de figura.
- [ ] Inventariar apps MATLAB disponíveis na instalação e distinguir equivalentes possíveis de ferramentas próprias do MATCraft.
- [ ] Testar arraste, redimensionamento, fechamento, restauração e persistência dos painéis; o modelo de docking do MATCraft existe, mas os gestos seguem sem verificação manual.
- [ ] Comparar dimensões, cores, ícones, fonte, dicas, menus, navegação por teclado, estados desabilitados e ajustes de escala após obter capturas da interface real.
- [ ] Testar cenários iniciais: sem arquivo, arquivo novo e salvo, workspace vazio e preenchido, kernel ausente/ocioso/ocupado e janela estreita.

## Fontes locais

- MATLAB: `resources/currentfolderbrowser/en/actions.xml`, `resources/commandwindow/en/commandwindow.xml`, `resources/commandwindow/en/actions.xml` e os recursos do editor citados em `PENDENCIAS.md`.
- MATCraft: `src/app/ui.rs`, `src/app/panels.rs`, `src/app/menus.rs`, `src/app.rs` e `MECHANICS.md`.
- A interface do MATLAB não foi inspecionada visualmente nesta análise. As alterações implementadas estão registradas acima. O menu de arquivos do MATCraft também passou a oferecer Copiar caminho.

## Capturas adicionais

| Captura | Observação e acompanhamento |
|---|---|
| 13:50:15 | A faixa Home mostra New Live Script, Go to File, Find Files, Settings, Connections, Add-Ons e Parallel. Comparar os destinos e decidir os equivalentes para kernels Jupyter. |
| 13:50:40 | Files e Workspace ficam na mesma coluna. As pastas têm setas de expansão. A árvore e seus indicadores desenhados já foram implementados no MATCraft. |
| 13:50:43 | Find Files ocupa a coluna lateral e mostra campos de busca e substituição, com opções de correspondência. O MATCraft já oferece busca lateral por nome e conteúdo e substituição no arquivo selecionado, com revisão e salvamento pelo editor. |
| 13:50:46 | Command History tem busca no topo. O MATCraft já filtra comandos por texto. Navegação entre resultados, agrupamento por sessão e realce de sintaxe seguem pendentes. |
| 13:50:50 | Add-Ons tem busca, filtro e agrupamento entre instalados e recomendados. O MATCraft lista e filtra os pacotes instalados no kernel ativo de Python, Julia ou R. O catálogo de recomendações continua pendente. |

## Implementação após a auditoria ampliada

A [auditoria de controles](AUDITORIA_CONTROLES_MATLAB.md) registra as fontes e os cenários para conferência. Os itens marcados correspondem ao código implementado. A comparação visual e os fluxos interativos de cada kernel ainda exigem revisão.

### HOME e navegação

- [x] Separar **Go to File** por nome de **Find Files** por nome e conteúdo.
- [x] Abrir sem filtro por **Open as Text** e reabrir o último arquivo fechado por **Reopen** ou **Ctrl+Shift+T**.
- [x] Oferecer modelos locais de **Function**, **Class**, **Test Class** e criação de **Text File**.
- [x] Definir equivalentes para **Live Script**, **Live Function**, **Project**, **Figure**, **App** e **System Object**.
  - **Live Script**: script com seções executáveis por linguagem (`# %%` em Python/R/Julia), em vez de Live Editor `.mlx`. Implementado como modelo "Live Script".
  - **Live Function**: função acompanhada de seção de exemplo executável. Implementado como modelo para Python, Julia e R.
  - **Project**: pasta de trabalho com navegador de arquivos e estado da sessão. "Project" cria uma pasta na Current Folder e permite renomeá-la inline.
  - **Figure**: painel/aba **Figures**, já conectado aos gráficos gerados pelos kernels. "Figure" abre a faixa PLOTS.
  - **App**: faixa **APPS** e ferramentas próprias do MATCraft; não cria um pacote MATLAB `.mlapp`.
  - **System Object**: não possui equivalente direto na arquitetura Jupyter. Os subitens permanecem explicitamente desativados.
- [x] Separar os dois escopos de limpeza do workspace e pedir confirmação. Em Julia, a opção completa reinicia o kernel.
- [x] Abrir várias variáveis em abas independentes por **Open Variable**.
- [x] Criar categorias, armazenar e executar comandos em **Favorites**.
- [x] Salvar e aplicar layouts nomeados, configurar cabeçalhos e abrir histórico em popup.
- [x] Restaurar a posição anterior do histórico ao alternar os ícones da lateral.
- [x] Adicionar atalhos para ativar console, histórico, arquivos e workspace e listar os atalhos no **Help**.
- [ ] Completar as ações dependentes de serviços em **Connections**, **Parallel**, **Help** e **Resources**.

### Current Folder e Find Files

- [ ] Conferir todos os menus por alvo no MATLAB, incluindo seleção múltipla.
- [x] Abrir externamente e revelar o item no gerenciador de arquivos padrão.
- [x] Copiar, recortar e excluir seleção múltipla, confirmar substituição de arquivos comuns e mover entre volumes.
- [x] Adicionar ou remover pastas do caminho de Python e Julia, com opção de incluir subpastas. Fixar pastas e acessá-las em **Views**.
- [ ] Completar colunas, ZIP e relatórios.
- [x] Parar a busca, escolher pasta inicial, filtrar por extensão e controlar a busca em subpastas.
- [x] Mostrar trechos por arquivo e número de linha, abrir na ocorrência, copiar caminho e abrir pasta pai.
- [x] Revisar e selecionar ocorrências antes de substituir em vários arquivos. As alterações são feitas em abas do editor e gravadas ao salvar.
- [x] Limpar, expandir, recolher e exportar resultados. Salvar e carregar parâmetros de busca.

### Workspace, console, editor e Add-Ons

- [x] Adicionar atualização, seleção múltipla e salvamento contextual ao **Workspace**.
- [ ] Mapear e implementar edição, cópia e colagem de células no editor de variáveis.
- [x] Buscar na saída do console e confirmar a limpeza com preferência para lembrar a escolha. Abrir arquivos e linhas reconhecidos em erros de Python e Julia.
- [x] Navegar entre resultados do histórico, marcar sessões e inserir marcas de tempo.
- [x] Posicionar abas à esquerda e à direita. Fechar abas à direita conforme a ordem exibida nas posições horizontais.
- [ ] Conferir as condições dos menus e o retorno de **Undock** ao grupo original.
- [x] Implementar **Go To Line**, marcadores, duplicação de linha, **Save All** e **Run to Cursor**.
- [ ] Completar dobragem, depuração e integração de testes do editor.
- [ ] Inventariar e completar os controles próprios de **APPS**.
- [x] Listar e filtrar pacotes instalados, sugerir pacotes por linguagem e oferecer instalação e remoção com confirmação em **Add-Ons**.
- [ ] Integrar um catálogo remoto de pacotes em **Add-Ons**.
- [ ] Filtrar e habilitar gráficos em **PLOTS** por tipo, dimensão e quantidade de variáveis e mapear ferramentas de figura. Fora do escopo desta rodada.
