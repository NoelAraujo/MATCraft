# Auditoria das janelas de diálogo

Levantamento de `egui::Window::new` em `app/src/**/*.rs`, para orientar a tarefa P1.7 do port para o host de diálogos do Craft. A busca por chamadas literais encontrou **27 ocorrências**, em seis arquivos. A linha de base `docs/port/hygiene.baseline.tsv` registra 28 em `janela egui`; há, portanto, uma diferença de uma ocorrência entre a linha de base e o código-fonte atual auditado. Esta tabela enumera cada chamada encontrada, sem atribuir uma ocorrência não localizada.

“Depende do app” indica estado/dados que o MATCraft precisa continuar fornecendo ou processando. Linhas com títulos dinâmicos mostram a expressão que forma o título. A coluna de tipo distingue prompts, formulários, informativas/ferramentas e painéis; todas as ocorrências atuais são `egui::Window` modeless, mesmo quando a finalidade é pedir uma confirmação. Nenhuma delas bloqueia por si só a interação com o restante da janela principal.

## Inventário

| Arquivo:linha | Título | Função / tipo | Estado do app e comportamento |
|---|---|---|---|
| `app/src/app/tools_panel.rs:439` | Go to File | Busca/navegação; formulário compacto | `quick.query`, lista de arquivos, foco inicial (`quick.focus`) e escolha de arquivo; Enter abre o resultado. |
| `app/src/app/tools_panel.rs:839` | Review Replace in Files | Revisão de operação; ferramenta com seleções e ação | Recebe `replace_preview`; estado local de seleção por correspondência/arquivo e botão para aplicar. As mudanças são abertas no editor para revisão e salvamento. |
| `app/src/app/tools_panel.rs:1073` | `title` (painel flutuante) | Painel de ferramenta em janela incorporada, não diálogo | `current.floating` e estado/ conteúdo do painel; fecha e grava a colocação em `placement.floating`. |
| `app/src/app/figures_window.rs:658` | Figures | Painel de figuras em janela incorporada | `figwin.open`, `figure_ui`, jobs e alvos de renderização; fechar também limpa recursos associados. |
| `app/src/app/figures_window.rs:690` | Figures | Painel de figuras em viewport incorporada | Mesmo `figure_ui` do painel Figures; o fechamento atual atualiza `figwin.open`. |
| `app/src/app/figures_window.rs:732` | `title` (viewport auxiliar) | Painel em viewport lateral/incorporada | Conteúdo é fornecido por callback; função depende do estado da figura e dos dados mostrados pelo callback. |
| `app/src/app/figures_window.rs:1926` | Colormap Editor | Ferramenta de edição/seleção | `figwin.colormap_open`, figura atual e colormap; seleção atualiza a figura. |
| `app/src/app/figures_window.rs:1950` | Property Inspector | Inspetor/propriedades, ferramenta | `figwin.props_open` e propriedades da figura/objeto selecionado; fecha atualiza a flag. |
| `app/src/app/figures_window.rs:1955` | Generate Function | Ferramenta informativa com ações | Código derivado guardado em `figwin.generated`; ações copiam texto ou abrem script novo. |
| `app/src/app/figures_window.rs:2605` | `{nome da figura}: Basic Fitting` | Ferramenta de análise em janela | `figwin.fitting_open`, figura ativa e dados ajustados; painel desenhado por `basic_fitting_ui`. |
| `app/src/app/figures_window.rs:2611` | `{nome da figura}: Data Statistics` | Ferramenta de análise em janela | `figwin.stats_open`, figura ativa e dados; painel desenhado por `data_stats_ui`. |
| `app/src/app/file_ops.rs:145` | Título varia pela operação: Novo arquivo, Renomear, Excluir permanentemente ou Confirmar substituição | Confirmação/decisão (prompt) | Operação e caminhos ficam em `prompt.operation`; botões cancelar/submeter produzem decisão consumida pelo fluxo de arquivo. Excluir/substituir mostram detalhes da operação. |
| `app/src/app/file_ops.rs:762` | Controle de versão | Relatório textual informativo | Lê `file_view.git_output`; fechar limpa esse estado. |
| `app/src/app/menus.rs:534` | Favorites | Editor de favoritos; formulário/gerenciador | `favorite_editor`, `favorite_edit_category`, `favorite_draft` e `favorites`; valida categoria duplicada/vazia e cria/edita favoritos. |
| `app/src/app/menus.rs:649` | Keyboard Shortcuts | Informativa | Flag `shortcut_window`; lista estática de atalhos, sem campos nem validação. |
| `app/src/app/menus.rs:674` | Save Current Layout | Formulário curto | Rascunho local `name`; impede vazio e nome já existente; salvar atualiza layouts e estado persistido. |
| `app/src/app/menus.rs:692` | Go To Line | Prompt de entrada/navegação | Rascunho `line`; botão ou Enter tenta converter para número e altera seleção/cursor do script atual. |
| `app/src/app/menus.rs:719` | Nova variável | Formulário/ação | Rascunhos `name` e `value`; valida identificador, duplicidade e disponibilidade do kernel; cria/atribui executando código no kernel. Cancelar descarta o rascunho. |
| `app/src/app/menus.rs:746` | Sobre o MATCraft | Informativa | Flag `about`; conteúdo de versão, descrição, atalhos e licença; sem estado de edição. |
| `app/src/app/menus.rs:766` | Habilitar o Octave | Assistente informativo com ações | `octave_help` e estado de instalação/diagnóstico; ações de diagnóstico/fechamento e conteúdo rolável. |
| `app/src/app/menus.rs:802` | Preferences | Formulário de preferências | Flag `prefs`; edita fonte, números de linha, tema e seleção de kernel, com valores persistentes no estado do app. |
| `app/src/app/menus.rs:829` | Kernel Manager — diagnóstico | Relatório/estado de operação | `diag` representa carregando/resultado/erro; saída rolável e fechar apaga `diag`. |
| `app/src/app/menus.rs:890` | `Set Path — caminho de busca ({linguagem})` | Ferramenta/formulário de paths | `paths` guarda carregamento, sucesso ou erro; lista/ordem de paths do kernel e ações de edição; dependente da linguagem/kernel ativo. |
| `app/src/app/menus.rs:925` | Executar arquivo Octave | Prompt de decisão com salvamento opcional | `confirm_octave_run` identifica script; texto varia se arquivo novo ou alterado. Escolha executar salvando, executar texto do editor sem salvar, ou cancelar. Exige integrar a ação de salvar/kernel. |
| `app/src/app/menus.rs:967` | Salvar alterações? | Prompt para alterações não salvas | `confirm_close` identifica script e controla sequência salvar/não salvar/cancelar. Guarda necessária para efetivar o fechamento; “Salvar” segue operação de arquivo antes de fechar. |
| `app/src/app/profiling.rs:781` | `title` (título gerado pelo profiler) | Painel/ferramenta de profiling em viewport incorporada | Estado do profiler, relatório, erro, permissões e execução; o conteúdo também aparece como `CentralPanel` em viewport nativa. |
| `app/src/app/docs.rs:451` | Nome do editor desencaixado | Painel de editor em viewport incorporada | Script identificado por `uid`; edição, solicitação de redock e fechamento controlam reencaixe. |

## Categorias e correspondência com Craft

O checkout de referência do Craft é `/home/noel/.cargo/git/checkouts/craft-libs-d830b991a08c6c3d/bd74360`. As referências abaixo usam caminhos relativos a esse checkout e linhas do código-fonte.

### (a) Prompts simples: confirmar, cancelar ou escolher

Inclui `file_ops.rs:145` (as quatro operações), `menus.rs:925` (execução Octave) e `menus.rs:967` (fechar com alterações não salvas).

- **Correspondência:** `StandardPrompt` para operações e escolha de execução, com respostas nomeadas; `UnsavedChangesDialog` para fechamento com alterações. Ambos devem ser abertos e respondidos pelo `DialogHost`.
- **Base no Craft:** `StandardPrompt` é confirmação no host, usa ordem de botões da plataforma e trata Escape/fechar como cancelamento por padrão (`crates/ui-panels/src/dialog/prompts.rs:151-152`, `162`, `327-355`). `UnsavedChangesDialog` fornece a pergunta padrão Save / Don’t Save / Cancel (`crates/ui-panels/src/dialog/unsaved.rs:102`; documentação de comportamento no arquivo `:1-10`). `DialogHost::open`, `run` e `take` abrem, desenham e recuperam o resultado (`crates/ui-panels/src/dialog/host.rs:545`, `606`, `664`); `DialogResult` representa OK/cancelamento, incluindo Esc (`:23-26`).
- **Falta para migrar:** mapear cada `Operation` para título, mensagem e enum de resposta; preservar a lista de caminhos para exclusão. Para Octave, distinguir salvar e executar sem salvar, e só acionar kernel/arquivo após consumir a resposta. Para fechamento, conectar a resposta Save/Don’t Save/Cancel à mesma sequência de fechamento existente, inclusive resultado assíncrono de salvar. `UnsavedChangesDialog` pode não expressar a escolha específica de Octave sem prompt customizado.

### (b) Formulários com campos

Inclui `tools_panel.rs:439` (Go to File), `menus.rs:534` (Favorites), `:674` (Save Current Layout), `:692` (Go To Line), `:719` (Nova variável), `:802` (Preferences) e `:890` (Set Path).

- **Correspondência:** `FormDialog` para formulários com valores agrupados/validação; `ParamDialog` para parâmetros e edição com linhas tipadas; `PropertiesDialog` para propriedades em seções/tabs. `DialogHost` mantém os diálogos ativos e entrega resultados. Go to File e Go To Line são pequenos formulários de comando e podem precisar de `ParamDialog` ou de um `StandardPrompt` customizado, conforme o suporte de campos desejado.
- **Base no Craft:** `FormDialog` tem binding de valores, foco inicial, estado de aberto, validação de OK e configuração dos botões (`crates/ui-patterns/src/patterns/form_dialogs/form.rs:185-194`, `199`, `242`, `300-352`, `369-371`). `ParamDialog` é padrão de formulário parametrizado (`crates/ui-patterns/src/patterns/form_dialogs/dialog.rs:338`; resultado com valores em `:268`). `PropertiesDialog` aceita tabs/valores e também pode virar `ParamDialog` (`crates/ui-patterns/src/patterns/form_dialogs/properties.rs:208`, `265`, `298`). Para hospedagem, usar `DialogHost` (`crates/ui-panels/src/dialog/host.rs:545-606`).
- **Falta para migrar:** extrair valores iniciais e rascunhos para estruturas tipadas e definir quando confirmar grava no app. Preservar a validação atual de vazio/duplicidade/nome de variável, a edição direta de preferências, o foco inicial e Enter para navegação. Set Path e Go to File também dependem de respostas assíncronas do kernel/listagem. A janela atual de Favorites mistura persistência e edição, então precisa definir a semântica de cancelar antes de escolher o host.

### (c) Janelas informativas e ferramentas

Inclui `menus.rs:649` (Keyboard Shortcuts), `:746` (Sobre), `:766` (Habilitar o Octave), `:829` (diagnóstico), `file_ops.rs:762` (Controle de versão), `tools_panel.rs:839` (Review Replace in Files) e `figures_window.rs:1926`, `:1950`, `:1955` (Colormap Editor, Property Inspector, Generate Function).

- **Correspondência:** `Alert` para mensagens breves sem conteúdo operacional; `ReportDialog` para diagnóstico, saída e texto estruturado/copiável; `PropertiesDialog` para Property Inspector. `StandardPrompt` cabe onde Review Replace pede decisão simples; se a revisão de seleções e a ação Aplicar forem mantidas, precisa de formulário/ferramenta customizada no host, não apenas alerta. About e atalhos podem ser `Alert` se a composição visual requerida couber, ou `ReportDialog` para conteúdo longo. Colormap Editor e Generate Function são ferramentas interativas, potencialmente `ParamDialog`/`FormDialog` e host, respectivamente.
- **Base no Craft:** `Alert` é uma mensagem com tom, título/corpo e saída de fechamento (`crates/ui-panels/src/dialog/alert.rs:18`, `40`). `ReportDialog` é relatório com resumo/anotações, botão de copiar e fechamento por Enter/Escape (`crates/ui-patterns/src/patterns/form_dialogs/report.rs:112`, `115`, `137`, `172`). `PropertiesDialog` oferece linhas de valor/campo e modo somente leitura (`crates/ui-patterns/src/patterns/form_dialogs/properties.rs:71-86`, `137`). `DialogHost` fornece o ciclo de vida e resultado (`crates/ui-panels/src/dialog/host.rs:545-606`, `664`).
- **Falta para migrar:** converter dados de diagnóstico/saída em conteúdo de relatório e decidir quais ações (copy, abrir script, instalar, alterar colormap) devem continuar como ações no corpo ou mover para respostas tipadas. O status carregando/resultado/erro do diagnóstico e o resultado de operação de arquivos precisam continuar sincronizados com o app. As três janelas de Figures são ferramentas relacionadas ao estado da figura, não alertas descartáveis.

### (d) Painéis disfarçados de janela

Inclui `tools_panel.rs:1073` (painel flutuante), `figures_window.rs:658`, `:690`, `:732`, `:2605`, `:2611` (Figures, viewport auxiliar, Basic Fitting e Data Statistics), `profiling.rs:781` e `docs.rs:451` (profiler e editor desencaixado).

- **Correspondência:** estes não são diálogos de formulário ou confirmação. `DialogHost` não é substituto para janelas de trabalho; use-o apenas se o Craft oferecer explicitamente uma superfície/padrão de painel adequado. `PropertiesDialog` pode cobrir apenas um inspetor estritamente de propriedades, não os painéis completos. `ReportDialog` só se aplica a uma saída estática que não seja uma ferramenta interativa.
- **Base no Craft:** o host é uma pilha de diálogos (`DialogHost::run`, `crates/ui-panels/src/dialog/host.rs:606`; descrição da pilha em `:417-431`), enquanto o Craft separa padrões de formulário e relatório em `crates/ui-patterns/src/patterns/form_dialogs/properties.rs:193-208` e `crates/ui-patterns/src/patterns/form_dialogs/report.rs:112-137`. Esses componentes não afirmam substituir um painel persistente/editor desencaixado.
- **Falta para migrar:** uma API de painel/viewport do host do app que mantenha redock, posicionamento, redimensionamento, viewport nativa versus incorporada e ciclo de vida de jobs/renderização. Se P1.7 for restrita a diálogos, marcar essas ocorrências como painéis excluídos do contador de diálogo ou planejar migração de superfície separada; não as forçar em um prompt modal.

## Ordem sugerida por tarefa, da menor para a maior exposição

1. **Informativas estáticas:** Sobre (`menus.rs:746`) e Keyboard Shortcuts (`:649`). Migrar para `Alert` ou relatório simples; sem rascunhos nem operações externas.
2. **Relatórios de saída:** Controle de versão (`file_ops.rs:762`) e Kernel Manager — diagnóstico (`menus.rs:829`). Preservar fechamento, estados de carregamento/erro e texto completo; usar `ReportDialog`.
3. **Prompt simples de operação:** file ops (`file_ops.rs:145`). Mapear respostas/cancelamento primeiro; manter os caminhos e evitar executar operação no desenho do diálogo.
4. **Pequenos formulários de navegação:** Go To Line (`menus.rs:692`) e Go to File (`tools_panel.rs:439`). Conferir foco inicial, Enter, vazio e resultados de busca antes de mover mais estado.
5. **Formulários locais com validação:** Save Current Layout (`menus.rs:674`) e Nova variável (`:719`). Preservar nomes duplicados, identificador MATLAB/Octave e estado de kernel pronto.
6. **Preferências e caminhos:** Preferences (`menus.rs:802`) e Set Path (`:890`). Maior integração com estado persistido, linguagem/kernel ativo e operações assíncronas.
7. **Prompt de execução Octave:** `menus.rs:925`. Exige fluxo de salvar versus executar texto em memória, caminhos, kernel e cancelamento.
8. **Fechar script não salvo:** `menus.rs:967`. Migrar com `UnsavedChangesDialog` só após a guarda e a sequência assíncrona de salvar estarem explícitas e preservadas.
9. **Ferramentas/diálogos de Figures e revisão de substituição:** Review Replace, Favorites, Colormap Editor, Property Inspector e Generate Function. Revisar transações, seleção, efeitos imediatos e cancelar sem perder ou aplicar mudanças.
10. **Painéis/viewport (fora do host de diálogos até existir superfície equivalente):** Figures e suas ferramentas Basic Fitting/Data Statistics, profiler, editor desencaixado e painéis flutuantes. Tratar como trabalho de arquitetura de janelas, não como troca mecânica.

## Riscos de migração

- **Foco e Esc:** Go to File pede foco explicitamente e transforma Enter em escolha. O Craft usa foco inicial configurável em formulários (`form.rs:369-371`) e Esc cancela formulários; no host, Esc fecha com `DialogResult::Cancel` (`host.rs:23-26`, `755-757`). Verificar campo focado, consumo de Enter e se Esc primeiro limpa uma interação ativa ou fecha o diálogo.
- **Guarda de “não salvo”:** hoje `confirm_close` controla a escolha e a continuação do fechamento. Não fechar script ao cancelar; não descartar alterações se salvar falhar ou ainda estiver pendente. O diálogo não deve possuir sozinho a autoridade de fechar sem a confirmação do app.
- **Validação:** o app valida nomes de layout, categoria/favorito, identificador e colisão da variável, além da prontidão do kernel. Ligar a regra ao estado de habilitação/motivo de OK ou validar novamente ao consumir o resultado; uma validação apenas visual pode permitir valores inválidos por automação ou mudança de estado.
- **Ordem dos botões por plataforma:** `StandardPrompt` promete a ordem nativa da plataforma (`prompts.rs:151-152`); a UI atual cria botões em ordens explícitas nos `horizontal` locais. Registrar escolhas sem inferir resposta pela posição e conferir que Salvar/Não salvar/Cancelar continuam inequívocos após reordenação.
- **Estado que hoje vive no app:** drafts de formulários, flags de aberto, `confirm_close`, operações pendentes, progresso/erro de kernel, `figwin` e estado de ferramentas são mantidos no MATCraft. O host guarda instâncias e resultados; a integração precisa escolher IDs estáveis, definir propriedade dos valores e consumir `DialogResult` exatamente uma vez (`host.rs:545`, `664`, `679`). Não duplicar estado host/app sem sincronização.
- **Limite de escopo/contagem:** 8 das 27 ocorrências são painéis/viewport incorporados ou conteúdo de ferramenta. A linha de base indica 28, não as 27 chamadas literais localizadas. Resolver a diferença de inventário e o critério do contador antes de usar “28” como conclusão de migração; sem alterar a baseline neste levantamento.
