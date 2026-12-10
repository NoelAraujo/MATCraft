# Auditoria de cores literais

Escopo: chamadas `Color32::from_rgb` e `Color32::from_rgba*` em arquivos Rust sob `app/src`. A contagem abaixo é de ocorrências do padrão textual, não de cores distintas: valores repetidos contam novamente e conversões com argumentos calculados também entram.

## Contagem por arquivo

| Arquivo | Ocorrências | O que as cores representam |
|---|---:|---|
| `app/src/app/figures_window.rs` | 42 | Cores da ribbon, controles e estados da janela de figuras, com algumas cores de seleção e amostras da figura/imagem. |
| `app/src/icons.rs` | 38 | Paleta dos pictogramas, badges de arquivos/linguagens e miniaturas de gráficos. |
| `app/src/figure/gallery.rs` | 18 | Miniaturas de tipos de gráfico, séries e colormaps de demonstração, além de molduras e pictogramas de anotação. |
| `app/src/app/profiling_view.rs` | 15 | Superfícies e controles do profiler, mais cores de barras, níveis e realces de dados. |
| `app/src/figure/model.rs` | 12 | Paleta e mapas de cores para séries/colormaps, além de cores padrão da área de figura e do modo escuro. |
| `app/src/theme.rs` | 11 | Dez valores de fallback da paleta do app e uma conversão RGBA dos tokens no teste de equivalência. |
| `app/src/app/ui.rs` | 9 | Cores de controles e superfícies, aviso de plotabilidade e uma cor atribuída a série. |
| `app/src/figure/paint.rs` | 9 | Grade, seleção e desenho de séries, preenchimentos com alfa e realces na figura. |
| `app/src/editor.rs` | 7 | Sintaxe do editor, sublinhado de comentário e fundo de realce de trecho. |
| `app/src/terminal/view.rs` | 6 | Conversão da paleta ANSI/256 e cores da superfície, seleção e indicação de rolagem do terminal. |
| `app/src/app/menus.rs` | 6 | Estado de kernel, mensagem de diagnóstico e cabeçalho/bordas de tabela dos menus. |
| `app/src/lang.rs` | 4 | Cores dos badges que identificam Julia, Python, R e MATLAB. |
| `app/src/app/panels.rs` | 2 | Cores de estado do kernel (iniciando e desligado). |
| `app/src/app/interactive_view.rs` | 2 | Aviso de tipo sem escala de cores e fundo da barra de edição interativa. |
| `app/src/app/docs.rs` | 2 | Realce de texto/documentação e cor de borda de um componente. |
| `app/src/figure/paint_3d.rs` | 2 | Sombreamento derivado da cor da figura e contorno preto semitransparente do desenho 3D. |
| `app/src/figure/tests.rs` | 2 | Valores de cor de entrada usados como fixtures nos testes de figura. |
| `app/src/app/editor_find.rs` | 1 | Fundo de ocorrência encontrada no editor. |
| `app/src/figure/export.rs` | 1 | Conversão de RGB hexadecimal recebido na exportação para `Color32`. |
| `app/src/craft_runtime.rs` | 1 | Cor uniforme de uma imagem fixture no teste de gravação PNG. |
| **Total** | **190** | **20 arquivos.** |

## Destino das ocorrências

### Devem sair do RGB literal e passar a tokens/tema

- **Chrome e estados da interface:** `app/figures_window.rs` (ribbon, botões, bordas, estados hover/ativo e texto de erro), `app/ui.rs` (painéis/controles e aviso), `app/menus.rs`, `app/panels.rs`, `app/interactive_view.rs`, `app/docs.rs` e `app/editor_find.rs`. São cores de superfície, borda, texto ou estado que devem acompanhar o tema. Em `figures_window.rs` e `ui.rs`, a recomendação vale para o chrome; as amostras e os dados de figura listados abaixo ficam separados.
- **Ícones:** `app/icons.rs` tem uma paleta extensa e repetida para preenchimentos, contornos, badges e detalhes. Dar papéis/tokens aos acentos semânticos dos ícones evita que ícones comuns fiquem presos a RGBs isolados. As cores de gráfico usadas como exemplo nas miniaturas podem compartilhar os tokens de dados/série.
- **Profiler:** em `app/profiling_view.rs`, superfícies da tabela/ribbon, linhas, estados de seleção e cores de ícones devem usar os tokens de interface; cores que codificam barras/níveis e realces de amostras são visualização de dados e podem permanecer específicas.
- **Terminal:** em `app/terminal/view.rs`, `FOREGROUND`, `SELECTION` e a cor fixa do indicador de rolagem representam interface e devem usar tokens. As conversões de cores ANSI/256 e RGB recebidas do terminal são conteúdo e permanecem.
- **Badges de linguagem:** `app/lang.rs` codifica a identidade visual por linguagem, não cores de sintaxe. Migrar para papéis de acento/badge do tema, ou documentar tokens semânticos próprios se a distinção de marca for necessária.
- **Cores de sintaxe e de realce:** `app/editor.rs` deve usar tokens de sintaxe (palavras-chave, strings, comentários, números e decoração de comentário) em vez de RGBs locais. O fundo de trecho realçado e a ocorrência de busca (`app/editor.rs` e `app/editor_find.rs`) devem usar o token de seleção/realce de texto apropriado, não um token genérico de superfície.
- **Fallback do tema:** os dez RGBs de `Palette::DEFAULT` em `app/theme.rs` duplicam os pins do tema `matcraft`, conforme comentário e teste do próprio arquivo. Planejar a remoção/substituição dessa duplicação por uma fonte única de fallback do tema. A chamada `from_rgba_unmultiplied` do teste só converte tokens resolvidos, não codifica um RGB literal.

### Justificadamente app-only: manter como cores de conteúdo/dados

- **Renderização de figuras estilo Matplotlib:** `app/figure/model.rs`, `app/figure/paint.rs` e `app/figure/paint_3d.rs` usam cores para séries, colormaps, grade/eixos do canvas e sombreamento da própria figura. Isso pertence à representação visual configurável do gráfico, não ao chrome global do app. Onde houver cores fixas de seleção/controle desenhadas dentro da figura, verificar se são cores de interação do canvas antes de trocá-las por tokens gerais.
- **Miniaturas de gráficos:** em `app/figure/gallery.rs`, manter as cores que ilustram séries, fatias, mapas e tipos de gráfico. As molduras, tintas de pictogramas e demais superfícies da galeria continuam candidatas a tokens de interface.
- **Cores de dados escolhidas/transportadas:** manter a conversão dinâmica de RGB em `app/figure/export.rs`, a conversão de pixel em `app/figures_window.rs` e a atribuição de cor a série em `app/ui.rs`; esses valores vêm de dado, imagem ou configuração da figura. Em `figures_window.rs`, também manter as cores da paleta de amostras selecionável e o marcador/tooltip sobre o canvas quando representam a figura.
- **Conteúdo do terminal:** manter as conversões dinâmicas ANSI, índice 256 e RGB em `app/terminal/view.rs`: são cores emitidas pelo programa executado e fazem parte do conteúdo do terminal.
- **Realce de sintaxe:** os valores que codificam classes lexicais em `app/editor.rs` podem ser app-only como tokens semânticos de sintaxe (por exemplo, `syntax.keyword` e `syntax.comment`), pois são uma convenção de leitura de código independente do chrome. O que deve sair são os RGBs locais, não os papéis de sintaxe.
- **Fixtures:** `app/figure/tests.rs` e `app/craft_runtime.rs` contêm cores de entrada de testes, não uma decisão visual de runtime. Podem permanecer como dados determinísticos de fixture; não devem ser promovidas a tokens de interface.

## Ordem sugerida de remoção

1. **Estados e mensagens isolados** (`panels.rs`, `menus.rs`, `interactive_view.rs`, `docs.rs`, `editor_find.rs`): substituir aviso, status, fundo de realce e bordas por tokens existentes ou por tokens de estado específicos. **Risco baixo a médio:** conferir contraste e se alerta/seleção continuam distinguíveis em temas claros e escuros.
2. **Superfícies comuns e controles** (`ui.rs` e parte de `figures_window.rs`): trocar fundos, linhas, bordas, texto desabilitado e estados de hover/ativo por papéis de superfície/linha/estado. Separar explicitamente os RGBs de dados da figura antes da troca. **Risco médio:** essas telas misturam chrome e conteúdo gráfico; uma substituição em bloco alteraria amostras ou aparência do canvas.
3. **Profiler, terminal e ícones** (`profiling_view.rs`, `terminal/view.rs`, `icons.rs`, `lang.rs`): primeiro tokens de interface; depois definir tokens semânticos de série, status, ícone e badge onde necessários. Manter conversões dinâmicas de ANSI e cores de dados. **Risco médio a alto:** cores podem carregar significado (estado, linguagem ou magnitude) e não devem ser achatadas em uma cor de texto/superfície.
4. **Sintaxe do editor** (`editor.rs`): introduzir ou adotar tokens por categoria lexical e por realce; só então retirar os RGBs. **Risco alto:** contraste inadequado prejudica leitura de código e pode misturar sintaxe com busca/seleção.
5. **Fallback duplicado** (`theme.rs`): remover a cópia RGB de `Palette::DEFAULT` apenas quando houver uma origem confiável para o estado antes do primeiro quadro e a inicialização continuar coerente com `themes/matcraft.json`. **Risco alto:** divergência aqui pode produzir um primeiro quadro com cores diferentes do tema.

Os módulos de figura e fixtures na seção app-only não entram na fila de remoção de cores de conteúdo. Se a implementação de tokens/tema exigir alterar a forma de representar essas cores, fazê-lo como migração de dados sem mudar a semântica visual configurável.

## Método

As contagens foram obtidas por leitura, sem build ou teste, com:

```sh
rg -c 'Color32::from_(rgb|rgba)' app/src -g '*.rs'
rg -n 'Color32::from_(rgb|rgba)' app/src -g '*.rs'
```

O padrão de `rg` conta também nomes que começam com `from_rgba`, como `from_rgba_unmultiplied`. Por isso a conversão de tokens em `theme.rs` entra na contagem, apesar de não conter uma cor literal. A contagem inclui testes, conversões dinâmicas e argumentos calculados; não representa apenas RGBs constantes de produção.
