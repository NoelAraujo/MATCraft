# MATCraft no navegador: levar a interface do desktop

## Objetivo

A mesma interface do desktop (faixas de menu, painéis, editor, Command Window, Workspace, Figures) rodando no navegador, com o servidor e os kernels na mesma máquina. Aproveitar ao máximo o que existe: a interface é um só código, compilado para os dois alvos. Não manter uma segunda interface.

Fora do escopo: hospedagem pública, contas e vários usuários (ver fase 9).

## Regras

1. Nenhuma tela é reescrita para a web. O que muda entre os alvos fica atrás de uma camada de plataforma.
2. `#[cfg(target_arch = "wasm32")]` fica concentrado nessa camada. Em `src/app`, só para esconder recurso que não existe no navegador.
3. O desktop não pode regredir: cada fase termina com `cargo test --workspace --offline --locked` passando.
4. Cada fase termina com os dois builds compilando.
5. `[x]` só com verificação. O que depende de navegador é verificado num navegador real, não só com requisições montadas à mão.

## Situação em 03/12 (verificada)

Commit `105f122`. As marcas feitas depois disso valem para a branch `web-fases`, ainda não juntada à pasta principal.

Pronto e aproveitável:

- [X] Biblioteca compartilhada (`src/lib.rs`), entrada desktop (`run_desktop`) e entrada web (`web::WebHandle::start`).
- [X] Crate `crates/wire`: `SessionRequest`, `UiEvent`, `Envelope` versionado, sem Tokio, processos ou egui.
- [X] `Session` (`src/session.rs`): a interface do desktop já envia pedidos e recebe eventos por ela. `WebSession` põe os eventos na mesma fila.
- [X] `Wake` separa o repaint.
- [X] Servidor `matcraft-serve` (`src/serve.rs`): só `127.0.0.1`, credencial por processo, `Host` e `Origin` validados, WebSocket ligado ao `Host`, sessão que sobrevive à troca de socket, aviso de execução sem resultado confirmado, expiração em 30 minutos.
- [X] API de arquivos presa à pasta `--project`: listar, ler, gravar (atômico) e renomear, com bloqueio de `..` e de links que saem da pasta.
- [X] Build com Trunk (`app/dist`).
- [X] Num Chrome sem janela: `disp(6 * 7)` executado no Octave mostrou `42`. `Ctrl+C` no servidor não deixou processo do Octave.

Provisório:

- Na `web-fases` a tela provisória já saiu: o navegador mostra a interface do desktop. Falta o terminal no Command Window (fase 4).

Defeitos conhecidos:

- [X] **Arquivos não funcionam no navegador.** `authorize` (`src/serve.rs`) exige `Origin` em toda chamada, e o navegador não o envia em `GET` para a própria origem. Sem o cabeçalho: 403; com ele: 200. Os testes passam porque o enviam à mão.
- [X] O servidor repassa `WriteConnectionFile { path }` vindo do socket. O navegador não pode escolher onde o servidor grava um arquivo com a chave do kernel.
- [X] No navegador, enviar um arquivo substitui um arquivo existente de mesmo nome sem perguntar.
- [X] Ao recarregar a página, o arquivo aberto se perde.
- [X] No navegador, o Workspace não mostra as variáveis depois de executar.
- [X] No navegador, os avisos aparecem duas vezes no Command Window.
- [X] Ao encerrar o servidor, o Octave pode gravar um arquivo `octave-workspace` na pasta do projeto.
- [X] Com o Octave ativo, New Script cria `untitled.txt` em vez de `.m` (também no desktop).

## Tamanho do problema

Medido numa cópia descartável, ligando `app`, `figure`, `kernel` e `plotlog` no alvo `wasm32-unknown-unknown`:

- 47 erros de compilação em 15 arquivos, todos de nome não encontrado: `rfd` 15, `host_core` 15, `kernel_core` 5, `tokio` 4, `base64` 4, `resvg` 2, `tempfile` 1, `crate::terminal` 1.
- Esse número é o piso. Resolvidos os nomes, o compilador chega às fases seguintes e pode apontar mais.
- Compilar não basta: `std::fs`, `std::process` e `thread::spawn` compilam para wasm e falham em execução, e `Instant::now`/`SystemTime::now` derrubam o app.
- `base64`, `resvg` e `vte` compilam para wasm. `alacritty_terminal` não compila (dependência `polling`).

Chamadas ao sistema por arquivo (linhas, sem contar testes):

| Arquivo | Disco | Processo | Thread | Relógio | `rfd` | Janelas |
|---|---|---|---|---|---|---|
| `app/file_ops.rs` | 27 | 8 | 2 | | | |
| `app/terminal_panel.rs` | 15 | 5 | | 2 | | |
| `app/tools_panel.rs` | 9 | | 2 | | 4 | 1 |
| `app.rs` | 8 | | | | | |
| `app/figures_window.rs` | 6 | 1 | | 3 | 2 | 4 |
| `app/file_browser.rs` | 5 | | | 2 | | |
| `app/docs.rs` | 3 | | | 2 | | 1 |
| `app/documents.rs` | 3 | | | | 1 | |
| `app/profiling.rs` | 3 | 1 | | | | 2 |
| `app/script_execution.rs` | 3 | | | | | |
| `app/ui.rs` | 2 | 2 | | 1 | | 2 |
| `app/actions.rs` | 1 | | | | 5 | 1 |
| `app/octave_mat.rs` | 2 | | | | 2 | |
| `app/interactive_view.rs` | 1 | 1 | | | | 1 |
| `app/runtime.rs` | | 1 | | 2 | | 1 |
| `app/panels.rs` | | 1 | | 1 | | 1 |
| `app/workspace.rs` | | | | | 1 | |

`editor`, `chart`, `dock`, `repl`, `widgets` e `figure/*` não têm chamadas dessas.

## Arquitetura

```text
             MATCraft (egui): um código só
                     │
          ┌──────────┴───────────┐
       Session                Platform
     (kernels, wire)   (arquivos, diálogos, preferências,
          │             terminal, janelas, relógio)
   ┌──────┴──────┐        ┌──────┴──────┐
 desktop        web     desktop        web
 Host local   WebSocket  std/rfd/PTY  mesmo WebSocket + APIs do navegador
```

Decisão central: **no navegador não existe chamada bloqueante.** As operações de plataforma passam a ser pedido e resposta. A interface envia o pedido e trata o resultado no mesmo ciclo que já trata `UiEvent`. No desktop a resposta pode ficar pronta no mesmo quadro. Isso evita dois caminhos de código.

## Fase 0: consertar a base

- [X] `authorize`: em `GET` e `HEAD`, aceitar `Origin` ausente quando `Host` e credencial estão certos e `Sec-Fetch-Site`, se vier, é `same-origin` ou `none`. `Origin` presente e diferente continua 403. Escrita e WebSocket continuam exigindo `Origin`.
- [X] Recusar no socket os pedidos exclusivos do desktop (`WriteConnectionFile`). Lista explícita do que a web pode pedir.
- [X] Teste com navegador real (Chrome ou Firefox sem janela): carregar, listar, abrir, salvar, executar, recarregar. Guardar em `app/tests/web/`.
- [X] Um script único que gera o build web, compila o servidor e roda esse teste.

Aceite: o teste de navegador passa sem forçar cabeçalhos; origem externa continua recusada.

## Fase 1: compilar a interface do desktop para wasm

Meta: `cargo check --lib --target wasm32-unknown-unknown` com `mod app` ligado. Sem funcionar tudo ainda.

- [X] Levar para `crates/wire` os tipos que `src/app` e `kernel.rs` buscam em `host_core` e `kernel_core`. Trocar os `use`.
- [X] Tirar de `kernel.rs` o que a interface usa nos dois alvos (`strip_ansi`, tipos de evento). `Bridge` e Tokio ficam só no nativo. `config_dir` vai para a camada de plataforma.
- [X] Passar `base64` e `resvg` para as dependências comuns.
- [X] Criar `src/platform/` (`mod.rs`, `native.rs`, `web.rs`). Colocar atrás dela o que usa `rfd`, `tempfile`, `tokio` e `crate::terminal`. Na web, nesta fase, cada operação responde "ainda não disponível no navegador".
- [X] Trocar `std::time::Instant` e `SystemTime` de `src/app` por `web-time` (já está no `Cargo.lock`).
- [X] Ligar `figure`, `plotlog`, `kernel` (parte comum) e `app` no wasm.
- [~] Remover o `#![cfg_attr(target_arch = "wasm32", allow(dead_code))]` quando possível.

Aceite: os dois alvos compilam; suíte do desktop passa.

## Fase 2: camada de plataforma e protocolo

Definir em `wire` os pedidos e eventos de plataforma, no mesmo `Envelope`, e implementá-los no `Host` local (desktop) e em `serve.rs` (web).

- [X] Arquivos: listar pasta (com metadados), ler, gravar, criar, criar pasta, copiar, mover, renomear, apagar, consultar. Reaproveitar a validação de caminho de `serve.rs`.
- [X] Busca em arquivos (`tools_panel.rs`): rodar no servidor, com resultados em partes e cancelamento.
- [X] Estado do app (`state.json`): ler e gravar. Na web, guardar no servidor, separado do estado do desktop.
- [X] Informações do ambiente: pasta do projeto, separador, linguagem, o que está disponível (`git`, abrir no sistema, terminal).
- [X] Capacidades: a interface consulta o que a plataforma oferece e desativa o menu correspondente, com explicação.
- [X] Converter, nesta ordem: `file_browser.rs`, `documents.rs`, `app.rs`, `script_execution.rs`, `file_ops.rs`, `tools_panel.rs`, `octave_mat.rs`.
- [X] Erro de disco nunca descarta texto do editor (regra atual do desktop, mantida nos dois).
- [X] Remover o `cd` que o servidor prefixa em cada `execute`: a interface do desktop já controla a pasta (`kernel_cd_command`). Conferir antes que a pasta inicial continua certa.

Aceite: os testes de arquivos do desktop passam pela camada nova; os mesmos casos passam contra o servidor.

## Fase 3: a interface no navegador

- [X] `web::WebHandle::start` monta `app::MATCraft` com `Session::Web` e a plataforma web.
- [X] `MATCraft::new` recebe `Session` e plataforma de fora, em vez de criar o desktop.
- [X] Sequência de abertura assíncrona: ambiente, estado salvo, lista de kernels, e só então a pasta.
- [X] Reconexão: aviso na tela, novas tentativas, estado do kernel recuperado, execução sem resultado informada e nunca repetida.
- [X] Recarregar a página volta com os mesmos arquivos abertos e o texto não salvo.
- [X] Apagar `WebDesk` e a tela provisória.

Aceite: no navegador aparecem as faixas de menu, os painéis, o editor com abas e o layout do desktop; abrir, editar, salvar e executar um `.m` funcionam.

## Fase 4: Command Window e terminal

No desktop o Command Window é um terminal com `jupyter console` (`terminal_panel.rs`, `terminal.rs`, `matcraft_console.py`).

Recomendação: **o terminal roda no servidor e o navegador só desenha.** Reaproveita o lançador, o prompt `>>`, a numeração oculta, o `Ctrl+C`, a espera pela primeira execução e a limpeza de conexões.

- [X] Dividir `terminal.rs` em duas partes: motor (PTY e `alacritty_terminal`, nativo) e visão (desenho, seleção, teclado, rolagem; comum).
- [X] A visão trabalha sobre um retrato da grade, em tipo de `wire`. Desktop: retrato direto da memória. Web: retratos e diferenças pelo socket, com limite de frequência.
- [X] Pedidos: abrir console do kernel, entrada, redimensionar, rolar, fechar. O servidor escolhe o caminho dos arquivos de conexão.
- [X] Mover de `terminal_panel.rs` para o lado nativo: pasta privada, travas, arquivos de conexão e criação do processo.
- [X] Fechar a aba ou expirar a sessão encerra o console no servidor, sem sobras.
- [X] Painel Terminal (shell do sistema) na web: **decisão do usuário.** O kernel já executa qualquer código com a conta dele; o shell não amplia o privilégio, mas facilita o abuso se a credencial vazar. Sugestão: desligado por padrão, ligado por opção do servidor.

Alternativa não recomendada: emulador próprio no navegador sobre `vte`. Duplica o trabalho de `alacritty_terminal`.

Aceite: os cenários de `primeira_execucao` valem no navegador, em Octave e Python.

## Fase 5: Figures e janelas

O navegador não tem várias janelas nativas.

- [X] Usar o modo embutido que já existe (`figwin.embedded`, `figure_dialogs_embedded`) e dar a ele fechar, mover e redimensionar.
- [X] Mesmo tratamento para painel solto, script solto, ajuste e estatística, profiler e busca: virar janela do egui dentro da página.
- [X] Figuras do kernel (PNG e SVG) e o desenho interno (`chart`, `figure/paint*`) funcionando.
- [~] Figuras interativas (Plotly/WGLMakie): no desktop usam `wry`; na web, um `iframe` isolado sobre o canvas.  ⟵ iframe isolado escrito, sem teste com uma figura Plotly/WGLMakie
- [X] Exportar figura (SVG, PNG, PDF, `.fig`): baixar pelo navegador ou gravar na pasta do projeto.

Aceite: um `plot` no Octave aparece em Figures, pode ser editado e exportado.

## Fase 6: o que é próprio do navegador

- [X] Diálogos: substituir os 15 usos de `rfd` por um seletor de arquivos dentro do egui, sobre a API de arquivos. O desktop continua com os nativos.
- [X] Arquivos de fora da pasta: enviar (upload) e baixar.
- [~] Área de transferência: texto e imagem; avisar quando o navegador negar.  ⟵ texto e recusa conferidos no Chrome; imagem sem teste
- [X] Atalhos reservados (`Ctrl+N`, `Ctrl+T`, `Ctrl+W`, `F5`, ``Ctrl+` ``): inventariar e dar alternativa.
- [X] Aviso ao fechar a página com alterações não salvas.
- [X] Título da aba, ícone, escala em telas de alta densidade, fontes e acentos (inclusive teclas mortas).
- [X] "Abrir no sistema", `git` e `xdg-open`: executar no servidor quando fizer sentido ou esconder.

## Fase 7: conferir os recursos ligados ao kernel

Boa parte deve funcionar sozinha, porque já passa por `Session`. Cada item precisa ser conferido no navegador.

- [X] Workspace, prévia e editor de variáveis.
- [~] Autocompletar no editor.  ⟵ o editor não tem autocompletar nem no desktop; hoje só o Tab do Command Window
- [X] Interromper, reiniciar, desligar, trocar de kernel.
- [X] `input()` e senha.
- [X] Executar seção, até o cursor, funções auxiliares da pasta.
- [X] Importar dados e `.mat` do Octave.
- [X] Pacotes, caminhos (Set Path) e diagnóstico.
- [X] Profiler. O perfil externo (`profiling.rs`) roda processo no servidor ou fica indisponível.
- [X] Octave primeiro; depois Python, Julia e R.

## Fase 8: entrega

- [X] Build web de produção (`trunk build --release`) e medida do tamanho do `.wasm`.
- [X] Embutir ou instalar a pasta web junto do servidor, para não depender de `--dist`.
- [X] Documentar como iniciar as duas versões; mensagens para porta ocupada, kernelspec ausente e falha de inicialização.
- [~] Integração contínua: compilar desktop, servidor e wasm, e rodar o teste de navegador.  ⟵ fluxo escrito, nunca rodado no GitHub
- [~] Testar em Chrome e Firefox.  ⟵ Chrome passa; o teste não roda no Firefox (usa o protocolo do Chrome)

## Fase 9: fora de localhost (não fazer agora)

Antes de expor o servidor: autenticação e autorização, TLS, isolamento dos processos, limites de recursos e armazenamento por usuário.

## Ordem e dependências

`0 → 1 → 2 → 3` em sequência. Depois de 3, as fases 4, 5 e 6 são independentes. A fase 7 precisa de 3 e 4. A fase 8 fecha.

Primeiro marco visível: fim da fase 3. Primeiro marco utilizável no dia a dia: fim da fase 4.

Maiores riscos:

1. Converter chamadas síncronas de disco em pedido e resposta (fase 2). Mexe em muita lógica do desktop.
2. Desempenho do terminal por retratos pelo socket (fase 4).
3. Erros que só aparecem em execução no wasm.

## Plano de testes

| Camada | Verificação | Resultado esperado |
|---|---|---|
| Build | Desktop, servidor e wasm | Os três compilam |
| Desktop | Suíte completa a cada fase | Sem regressão |
| Navegador | Abrir, editar, salvar, executar, recarregar | Igual ao desktop, sem erro no console do navegador |
| Protocolo | Pedidos inválidos, simultâneos e exclusivos do desktop | Recusados com mensagem legível |
| Transporte | Derrubar o socket durante uma execução | Estado recuperado, nada executado duas vezes |
| Segurança | Origem externa, credencial errada, `..`, link para fora, caminho absoluto | Recusados |
| Processos | Fechar a aba, expirar a sessão, `Ctrl+C` e matar o servidor | Nenhum kernel ou console sobrando |
| Kernels | Octave, Python, Julia, R | Saída, erro, figura e entrada na aba certa |

## Contexto para quem continuar

- Pasta: `app/`. Desktop: `cargo build --bin matcraft`. Servidor: `cargo build --bin matcraft-serve`. Web: `trunk build --release false`, com o `cargo` do rustup (`~/.cargo/bin`).
- Rodar: `matcraft-serve --bind 127.0.0.1:8731 --dist dist --project <pasta>` e abrir o endereço impresso, que leva a credencial.
- Checagem wasm: `cargo check --lib --target wasm32-unknown-unknown --offline --locked`.
- Para o teste de navegador: Chrome com `--headless=new --remote-debugging-port` e um script Node usando o protocolo DevTools funciona nesta máquina (Chrome em Flatpak, perfil dentro de `~/.var/app/com.google.Chrome/cache`).
- O terminal do desktop e o Command Window estão descritos em `PLANO_TERMINAL.md`.
- Outras ferramentas também editam este projeto: conferir `git status` antes de mexer.
