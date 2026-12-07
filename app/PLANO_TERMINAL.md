# Terminal integrado e correção dos kernels órfãos

Objetivo: um terminal de verdade dentro do MATCraft, no estilo do VS Code, ligado ao editor e ao kernel. O Command Window abre o REPL conectado ao kernel ativo. O painel Terminal abre shells do sistema e pode ser acionado pelo menu ou por atalho.

Marcação: `[x]` feito e verificado. `[ ]` pendente; quando o código já existe, a linha diz o que falta testar.

Última verificação: 03/12, 15:45. Outras ferramentas também editam este projeto: conferir `git status` antes de mexer.

## 0. Preparação

- [x] Cópia dos arquivos anteriores em `~/.cache/matcraft-trabalho/antes`.
- [x] Suíte antes das mudanças: 184 passando.

## 1. Kernels órfãos no Flatpak (`crates/kernel-core/src/launcher.rs`)

Verificado no Flatpak com o código do projeto, nos quatro kernels, com `flatpak kill` e `SIGKILL` no app: 0 órfãos.

- [x] Vigia no sistema de fora, preso a um pipe que só a IDE mantém aberto.
- [x] Vigia fora da árvore do kernel, para o ipykernel não esperar por ele ao sair.
- [x] Encerrar também descendentes com grupo próprio (workers do Julia).
- [x] No reinício, esperar o kernel antigo acabar antes de subir o novo.

## 2. Ligação do console do kernel

- [x] Gravar o arquivo de conexão do kernel ativo para um segundo cliente. (Python)
- [x] Reiniciar mantendo as mesmas portas e chave. No cenário Python, o console já aberto executou outro comando após o reinício, o estado antigo sumiu e Ctrl+C continuou funcionando.
- [x] Lançador do `jupyter console --existing`: `Ctrl+C` interrompe, `exit` fecha só o console, Enter não trava com o kernel ocupado. (Python)
- [x] Remover o arquivo de conexão e o pedido de interrupção ao fechar a aba ou ao terminar o console. O vigia encerra ao detectar a remoção da conexão. O cenário Python confirmou a remoção após `exit` e `quit()`.
- [x] Execuções do console marcam o kernel como ocupado, levam figuras para Figures e atualizam o Workspace. (Python)
- [x] Sem `jupyter_console`, o lançador mostra o comando de instalação e como escolher outro Python. Verificado executando o lançador com um Python sem acesso ao pacote.

## 3. Widget de terminal (`src/terminal.rs`)

- [x] `alacritty_terminal` como dependência: PTY e interpretação das sequências.
- [x] Desenho da grade, cores e cursor. Conferido em captura de tela.
- [x] Teclado: texto com acentos, Enter e sequências das teclas especiais.
- [x] `Ctrl+C` interrompe.
- [x] Copiar a seleção com `Ctrl+C` e colar. Testado no widget com eventos simulados.
- [x] Redimensionar junto com o painel.
- [x] Rolagem e seleção arrastando. Testado no widget com eventos simulados; duplo e triplo clique não.
- [x] Com o terminal em foco, os atalhos da IDE não roubam as teclas; ``Ctrl+` `` continua valendo. Teste automático.

## 4. Integração na IDE (`src/app/terminal_panel.rs`)

- [x] Painel Terminal na faixa de baixo, alternando com o Command Window por menu e ``Ctrl+` ``. Sem aba visível, por decisão do usuário (o MATLAB não tem).
- [x] Várias sessões de shell independentes; fechar uma encerra só ela. O console do kernel é o próprio Command Window.
- [x] O que se executa pelo editor aparece no console do kernel. (Python)
- [x] Enviar a seleção do editor para o terminal (`Shift+F9`).
- [x] Encerrar processos ao fechar a sessão e ao sair do app. No fechamento normal: shell que ignora `SIGHUP`, kernel, processo filho, console e arquivos de conexão, nada sobrou (Linux nativo).

## 5. Flatpak

- [x] Shell e console no sistema de fora, com o ajudante de PTY. Testado no pacote.
- [x] Redimensionamento, controle de jobs e `Ctrl+C` no shell.
- [x] Nenhum processo sobrando ao fechar o shell, nem ao matar o app (`flatpak kill` e `SIGKILL`).

## 6. Verificação

- [x] `cargo test --workspace --offline --locked`: 209 passaram, 6 ignorados, 0 falhas. `cargo check --target wasm32-unknown-unknown` passa.
- [x] Testes do widget com PTY real (shell, `Ctrl+C`, tamanho, fim do processo).
- [x] Console nos quatro kernels (`console_poc` e `console_ocupado`). Julia, R e Octave rodaram antes das correções das 15:20; Python rodou depois. `console_morte` e `console_extra` não rodaram.
- [x] Captura de tela do app com o terminal e com o REPL (`~/.cache/matcraft-trabalho/shots/`).
- [x] Pacote Flatpak de teste, removido depois.

## Contexto para quem continuar

### Pedidos e preferências do usuário

- Responder em português do Brasil.
- Pedido: escrever este checklist, aplicar as correções e fazer o widget de terminal. Manter o checklist marcado.
- Testes que falhem rápido: timeouts curtos, passos pequenos, logs de debug quando for preciso instrumentar.
- Não fazer commit sem pedido. Nada deste trabalho foi commitado.
- Não matar processos que não sejam dos próprios testes. Já houve um kernel Octave alheio morto por um `pgrep` amplo demais.

### Estado do repositório (03/12, 14:15)

- HEAD `94d5713`. Os commits `4b27b36` e `94d5713` (Octave) são de outra ferramenta e não incluem este trabalho.
- Em paralelo há um porte para web (`PLANO_WEB_LOCAL.md`): `src/lib.rs`, `src/web.rs`, `src/main.rs`, `Cargo.toml`. Conferir `git status` e datas dos arquivos antes de editar.
- Deste trabalho: `Cargo.toml` (linha `alacritty_terminal`), `Cargo.lock`, `crates/kernel-core/src/{launcher,client,lib}.rs`, `crates/host-core/src/host.rs`, `src/{terminal,dock,kernel,batch}.rs`, `mod terminal;` (hoje em `src/lib.rs`), `src/app.rs`, `src/app/{terminal_panel,consoletest,actions,docs,menus,panels,runtime,ui}.rs`, `src/kernel_code/matcraft_{console,hostpty}.py`. Vários desses arquivos também têm mudanças alheias: não reverter arquivos inteiros.

### Como as peças se ligam

- `src/terminal.rs`: PTY, grade, teclado, mouse e desenho. Não conhece a IDE.
- `src/app/terminal_panel.rs`: sessões, abas, console do kernel, envio da seleção, comando no Flatpak.
- Console: `Bridge::write_connection_file` grava a conexão em `kernel_core::sandbox_runtime_dir()`. O console pede interrupção criando `<conexão>.interrupt`, e o `Host` vigia esse arquivo enquanto a conexão existir.
- Execuções de outro cliente chegam como `UiEvent::Iopub { foreign: true }` e são tratadas em `runtime.rs::foreign_event`.
- O console liga `include_other_output`; o lançador só mostra as execuções com id `matcraft-run-`.
- Órfãos: `HOST_WATCHDOG` em `launcher.rs`. O vigia precisa ficar fora da árvore do kernel (fork duplo), senão o ipykernel espera por ele e o reinício quebra. `kill()` fecha o pipe e espera até 8 s.

### Compilar e testar

```sh
export CARGO_TARGET_DIR=$HOME/.cache/matcraft-trabalho/target   # em /tmp o disco enche
cargo test --workspace --offline --no-fail-fast
cargo test --offline --lib --no-run     # imprime o caminho do binário de teste (os testes agora são da lib)

python3 -m venv <pasta> && <pasta>/bin/pip install jupyter_console==6.6.3   # não está instalado no sistema
POC_KERNEL=python3 MATCRAFT_CONSOLE_PYTHON=<pasta>/bin/python \
  timeout 170 <binario> app::consoletest::console_poc --exact --ignored --nocapture
```

- Cenários: `console_poc`, `console_ocupado`, `console_morte`, `console_extra`. Kernels: `python3`, `julia-1.13`, `ir`, `octave`.
- `console_extra` tem uma falha esperada: um `exit()` indireto, dentro de um bloco, mata o kernel Python ou Julia. O `assert_eq!(f, 0)` final vai acusar. Em Julia ele também usa Plots e CairoMakie.
- `has_var` ainda consulta o Octave por `printf`; o Workspace do Octave entrou nos commits novos e talvez isso possa ser simplificado.
- Último resultado em Python: `console_poc` passou com a ação de reinício do app e a verificação de remoção dos arquivos de conexão após a saída do console.
- Captura de tela: `MATCRAFT_SCREENSHOT_PANEL=terminal <app> --screenshot saida.png` (abre uma janela por instantes).

### Teste no Flatpak

- Material em `~/.cache/matcraft-trabalho/flatpak-teste/`. Os scripts apontam para uma pasta antiga em `/tmp`: ajustar `S=`.
- Pacote: ID `io.local.MATCraftFix`, runtime e SDK `org.fedoraproject.Platform//f45`, permissões no arquivo `metadata`. Montar com `flatpak build-init`, copiar o binário para `files/bin`, `build-finish`, `build-export repo`, e instalar com `FLATPAK_USER_DIR` próprio, para não tocar na instalação do usuário. O pacote anterior foi desinstalado.
- `cen.sh fix <python|julia|r|octave> <saida_abrupta|flatpak_kill|sigkill_app|sem_rede|normal>` conta órfãos. `r.sh` precisa do teste `so_reinicio`, que só existe em `~/.cache/matcraft-trabalho/consoletest-prototipo.rs`.
- Na saída do Octave as linhas terminam em `\r`.
- Os arquivos de conexão no Flatpak ficam em `~/.local/share/jupyter/runtime`; os nativos, em `/tmp`. Filtrar processos por isso.
- Resultado antes de aplicar no projeto: 0 órfãos nos quatro kernels; sem a correção, 1 a 3.

### Pontos a resolver (vistos no código, não testados)

- [x] Scripts e conexões do console em pasta privada (0700): `$XDG_RUNTIME_DIR/matcraft`; no Flatpak, `jupyter/runtime/matcraft`.
- [x] Terminal fora da compilação `wasm32`.
- [x] Sobras de um app morto são apagadas na abertura seguinte (conexões do console por trava; conexões de kernel pelo registro). Testado no Flatpak.
- [ ] O terminal no Flatpak depende de `python3` no sistema.
- [x] Avisos e erros do app aparecem acima do REPL no Command Window.
- [x] Comandos digitados no REPL entram no Command History e no `-logfile`; `clc` e "Clear Command Window" limpam o REPL. Testado em Python.
- [x] A primeira execução aparece no Command Window: a fila espera o REPL ligar. Verificado nos quatro kernels (`primeira_execucao`, com e sem `POC_LOGO_APOS`).
- [x] Conexões antigas em `/tmp`, de antes da pasta privada, apagadas à mão.
- [x] No REPL, as execuções vindas do editor saem limpas (sem `Remote` nem `Out[n]:`), em linha própria, com o prompt redesenhado abaixo. Verificado nos quatro kernels (valor, texto e erro).
- [x] Command Window com a aparência do MATLAB: prompt `>>`, sem numeração, `Out[n]:` nem banner; nos tracebacks, `In[n]` vira `input`. Verificado nos quatro kernels.

### Limitações conhecidas

- Se o kernel morrer sozinho antes, filhos com grupo próprio podem escapar do vigia.
- Durante um reinício bem-sucedido ainda pode aparecer "O kernel ... não está respondendo".
- Referência do problema no Flatpak: <https://github.com/flatpak/flatpak/issues/5501>.

## Fora deste ciclo

- Windows e macOS: sem ambiente para testar.
- Web: o terminal precisa ficar fora da compilação `wasm32`; combinar com o porte em andamento.
- Interrupção do console no Flatpak sem passar pelo app, e interrupção no Windows.
- Aplicações de tela cheia com uso do mouse (o clique não é enviado ao programa).
