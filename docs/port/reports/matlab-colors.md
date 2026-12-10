# Cores reais do MATLAB instalado

Referência inspecionada: MATLAB R2026b instalado em `/usr/local/MATLAB/R2026b`.

## Fontes e limites

1. Preferências pessoais: `/home/noel/.matlab/R2026b/matlab.prf` não existe. Não foram encontrados `matlab.prf` nem chaves pessoais de cor nos arquivos de preferências do usuário examinados.
2. Tema instalado: `/usr/local/MATLAB/R2026b/toolbox/matlab/ui_themes/resources/themes.json`, linha 1. O arquivo define as variantes `light` e `dark` em uma única linha. A preferência do usuário não permite determinar qual delas está ativa. Os nomes na coluna “Preferência” são as propriedades do tema (tokens CSS `--mw-*`) exatamente como aparecem no arquivo.
3. Tentativa de consulta dinâmica: `/usr/local/bin/matlab -batch "disp('hello MATLAB'); s=settings; ..."` encerrou com código 1 sem imprimir valores. Não há resultado dinâmico para atribuir. Todas as cores concretas abaixo vêm do arquivo do tema, salvo quando indicado “não encontrado”.

Em todas as linhas abaixo com hexadecimal, fonte e linha são `themes.json:1`; “não encontrado” significa que não existe propriedade correspondente para aquele papel no arquivo consultado, sem valor inferido. Como a variante ativa não foi identificada, as colunas preservam os valores claro e escuro.

## Superfícies, texto e seleção

| Parte | Tema claro | Tema escuro | Fonte e preferência |
|---|---:|---:|---|
| Fundo geral do desktop | `#F5F5F5` | `#212121` | `themes.json:1` — `--mw-backgroundColor-primary` |
| Fundo de superfície terciária (área de conteúdo/workspace) | `#FFFFFF` | `#000000` | `themes.json:1` — `--mw-backgroundColor-tertiary` |
| Fundo específico do editor de scripts | não encontrado | não encontrado | `themes.json:1` — propriedade específica do editor não encontrada; `matlab.prf` ausente |
| Fundo específico do Command Window | não encontrado | não encontrado | `themes.json:1` — propriedade específica do Command Window não encontrada; `matlab.prf` ausente |
| Texto normal / texto de código | `#212121` | `#D9D9D9` | `themes.json:1` — `--mw-color-code` (texto geral: `--mw-color-primary`) |
| Fundo de texto selecionado, sem foco | `#BFBFBF` | `#616161` | `themes.json:1` — `--mw-backgroundColor-selected` |
| Fundo da seleção com foco | `#B4DEFF` | `#0B2F5C` | `themes.json:1` — `--mw-backgroundColor-selectedFocus` |
| Cor do texto sobre a seleção | `#FFFFFF` | `#000000` | `themes.json:1` — `--mw-backgroundColor-text-selected` |
| Fundo do cabeçalho | `#004073` | `#004073` | `themes.json:1` — `--mw-backgroundColor-header` |
| Fundo de cabeçalho de painel | `#004073` | `#1171BE` | `themes.json:1` — `--mw-backgroundColor-panelHeader` |
| Fundo de aba não selecionada | `#E6E6E6` | `#212121` | `themes.json:1` — `--mw-backgroundColor-tab` |
| Fundo de aba selecionada | `#FFFFFF` | `#121212` | `themes.json:1` — `--mw-backgroundColor-tab-selected` |
| Azul de destaque/foco (borda) | `#268CDD` | `#268CDD` | `themes.json:1` — `--mw-borderColor-focus` |
| Azul de texto de seleção focada | `#1656A7` | `#54B6FF` | `themes.json:1` — `--mw-color-selectedFocus` |
| Azul de marca MATLAB | `#004B87` | `#FFFFFF` | `themes.json:1` — `--mw-color-brandName-primary` |

O arquivo fornece papéis de cor para superfícies, mas não identifica o papel específico do fundo da área de edição ou do Command Window. Por isso, os fundos desses dois componentes permanecem “não encontrado”, ainda que existam tokens genéricos de superfície.

## Sintaxe do editor

| Token | Tema claro | Tema escuro | Fonte e preferência |
|---|---:|---:|---|
| Comentário | `#008013` | `#94EF84` | `themes.json:1` — `--mw-color-matlabComment` |
| String | `#A709F5` | `#D694FF` | `themes.json:1` — `--mw-color-matlabString` |
| Palavra-chave | `#0E00FF` | `#7DA9FF` | `themes.json:1` — `--mw-color-matlabKeyword` |
| Número | não encontrado | não encontrado | `themes.json:1` — token de número MATLAB não encontrado |
| Comando de sistema MATLAB | `#8B6606` | `#FFD60A` | `themes.json:1` — `--mw-color-matlabSystemCommands` |
| Instrução MATLAB | `#104280` | `#268CDD` | `themes.json:1` — `--mw-color-matlabInstruction` |

“Comando de sistema” e “instrução” são categorias distintas no tema; ambas foram listadas para não confundir comandos reconhecidos com a categoria de instruções.

## Oito primeiras cores da ordem de gráficos

O tema contém uma ordem de cores própria para gráficos. A sequência abaixo copia as oito primeiras propriedades dessa ordem, sem converter ou reordenar valores.

| Traço | Tema claro | Tema escuro | Fonte e preferência |
|---:|---:|---:|---|
| 1 | `#1171BE` | `#268CDD` | `themes.json:1` — `--mw-graphics-colorOrder-1-primary` |
| 2 | `#DD5400` | `#F57729` | `themes.json:1` — `--mw-graphics-colorOrder-2-primary` |
| 3 | `#EDB120` | `#FFE864` | `themes.json:1` — `--mw-graphics-colorOrder-3-primary` |
| 4 | `#8516D1` | `#C05CFB` | `themes.json:1` — `--mw-graphics-colorOrder-4-primary` |
| 5 | `#3BAA32` | `#49DB40` | `themes.json:1` — `--mw-graphics-colorOrder-5-primary` |
| 6 | `#2FBEEF` | `#6CF4FF` | `themes.json:1` — `--mw-graphics-colorOrder-6-primary` |
| 7 | `#D1048B` | `#F267C5` | `themes.json:1` — `--mw-graphics-colorOrder-7-primary` |
| 8 | `#FFD60A` | `#FEC04C` | `themes.json:1` — `--mw-graphics-colorOrder-8-primary` |

