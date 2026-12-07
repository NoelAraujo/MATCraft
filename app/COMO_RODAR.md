# Como iniciar o MATCraft: desktop e navegador

Os dois alvos usam a mesma interface (`src/app`). O que muda é a camada de
plataforma: o desktop fala direto com os kernels; o navegador fala com o
`matcraft-serve`, que roda na mesma máquina.

Todos os comandos abaixo são dentro de `app/`.

Os executáveis são `matcraft` e `matcraft-serve`. As variáveis de
configuração do aplicativo usam o prefixo `MATCRAFT_`. Quando uma variável
nova está ausente, o aplicativo ainda aceita o valor equivalente com o
prefixo antigo `MATHCRAFT_`.

Na primeira abertura, o aplicativo copia o estado e as preferências
existentes de `mathcraft/` para `matcraft/` na pasta de configuração do
sistema. Os arquivos originais e os arquivos já existentes no novo diretório
são preservados.

## Desktop

```sh
cargo build --release --bin matcraft
./target/release/matcraft
```

Durante o desenvolvimento: `cargo run --release --bin matcraft` (ou sem
`--release`). O app precisa de um kernelspec do Jupyter instalado (Octave,
Python, Julia ou R). `Apps ▸ Kernel Manager` mostra o que falta e o comando que
resolve.

O desktop não depende do build web. `cargo build` e `cargo test` funcionam com
`app/dist` ausente.

## Navegador

### 1. Gerar a página (build web de produção)

```sh
PATH="$HOME/.cargo/bin:$PATH" \
CARGO_TARGET_DIR="$PWD/target" \
trunk build --release --offline --locked
```

O resultado fica em `app/dist/`. O `index.html` usa `data-wasm-opt="0"`, então
o Trunk não precisa do `wasm-opt`; sem ele o `.wasm` não recebe a última
otimização opcional.

Se o Trunk não achar o `wasm-bindgen` no modo `--offline`, aponte o cache dele
no `PATH` (a versão é a do `Cargo.lock`):

```sh
PATH="$HOME/.cache/trunk/wasm-bindgen-0.2.130:$HOME/.cargo/bin:$PATH"
```

### 2. Subir o servidor

```sh
cargo build --release --bin matcraft-serve
./target/release/matcraft-serve --bind 127.0.0.1:8731 --project /caminho/da/pasta
```

Abra o endereço impresso (`http://127.0.0.1:8731/?session=...`). A credencial
vai no endereço, vira cookie e é exigida pela API e pelo WebSocket; sem ela a
página não conversa com o servidor.

`--dist` continua valendo:

```sh
./target/release/matcraft-serve --dist dist --project .
```

Sem `--dist`, o servidor procura a pasta web, nesta ordem:

1. `MATCRAFT_DIST`, se a variável existir;
2. `dist/` ao lado do executável;
3. `../share/matcraft/dist` e `../lib/matcraft/dist` (pasta de instalação);
4. `dist/` na pasta atual (o caso de rodar dentro de `app/`).

Assim dá para instalar o servidor e a página juntos, sem passar caminho:

```sh
install -Dm755 target/release/matcraft-serve ~/.local/bin/matcraft-serve
mkdir -p ~/.local/share/matcraft
cp -r dist ~/.local/share/matcraft/dist
matcraft-serve --project .
```

O layout é o mesmo de antes: binário em `~/.local/bin` e página em
`~/.local/share/matcraft/dist`. `--dist` tem precedência sobre a busca.

### 3. Teste de navegador

```sh
bash app/tests/web/run.sh
```

O script gera o build, compila o servidor, sobe numa porta livre, abre o Chrome
sem janela pelo protocolo DevTools e confere carregar, listar, abrir, editar,
salvar, executar e recarregar. Precisa de Chrome (Flatpak `com.google.Chrome`),
Node 22 ou mais novo, `trunk`, `flatpak`, `python3`, `curl` e Octave no `PATH`.

## Mensagens de erro

O servidor imprime o motivo antes de sair:

- **porta ocupada**: diz a porta e sugere outro endereço, por exemplo
  `--bind 127.0.0.1:8732`;
- **kernelspec ausente**: avisa no arranque quais comandos instalam Octave,
  Python ou Julia; o servidor continua no ar e a página abre, mas não executa;
  kernelspec cujo executável sumiu também aparece pelo nome;
- **falha de inicialização**: qualquer erro ao subir o servidor sai prefixado
  com `falha de inicialização do servidor:`; pasta web ou de projeto inexistente
  e `--dist` inválido mostram o caminho procurado e como corrigir.

## Build web de produção: tamanho medido

Medido em 03/12 com `trunk build --release --offline --locked` (Rust 1.100,
perfil `release`). Gzip no nível 9:

| Arquivo | Bruto | Gzip |
|---|---:|---:|
| `matcraft-*_bg.wasm` | 3.670.048 B (3,50 MiB) | 1.480.525 B (1,41 MiB) |
| `matcraft-*.js` | 80.010 B | 12.194 B |
| `index.html` | 986 B | 626 B |
| **total** | **3.751.044 B (3,58 MiB)** | **1.493.345 B (1,42 MiB)** |

O `wasm-opt` não está instalado nesta máquina; como `index.html` pede
`data-wasm-opt="0"`, o build não depende dele e não foi baixado nada. Ligar o
`wasm-opt` reduziria o `.wasm`, mas exigiria instalar a ferramenta.

## Integração contínua

O fluxo `.github/workflows/web.yml` compila, num só job: desktop, servidor e
wasm em `--release`, e depois roda `app/tests/web/run.sh`. Como o script procura
o Chrome pelo comando `flatpak`, no runner um adaptador pequeno entrega o Chrome
instalado pelo `setup-chrome`, sem baixar a distribuição Flatpak. O fluxo não foi
executado neste ambiente; só pode ser verificado no GitHub Actions.

## Navegadores

- **Chrome**: é o navegador do teste de `app/tests/web`; precisa do Flatpak
  `com.google.Chrome`.
- **Firefox**: está instalado nesta máquina (`/usr/bin/firefox`), mas o teste
  usa o protocolo DevTools do Chrome (`--remote-debugging-port` + CDP). O
  Firefox não expõe esse protocolo (o dele é WebDriver BiDi), então o mesmo
  `browser-test.mjs` não roda nele sem reescrever o cliente de depuração. O item
  "Testar em Chrome e Firefox" do plano fica pendente por isso.

## Atalhos no navegador

O navegador reserva algumas combinações antes da página: `Ctrl+N` (janela nova),
`Ctrl+T` (aba nova) e `Ctrl+W` (fechar a aba) não podem ser impedidos pelo
`preventDefault` de uma página. `F5` recarrega, mas a página o impede enquanto a
interface tem o foco e o trata como **executar**. O Ctrl+` (acento grave) abre
o Terminal ↔ Command Window, como no desktop.

A interface oferece alternativas próprias, sem `Ctrl+N/T/W`:

| Atalho | Ação |
|---|---|
| `Ctrl+Alt+N` | Novo script |
| `Ctrl+Alt+T` | Terminal ↔ Command Window |
| `Ctrl+Alt+W` | Fechar o arquivo atual |
| `Ctrl+Alt+R` | Executar |

Quando há alterações não salvas, fechar ou recarregar a aba (`Ctrl+W`, `F5` fora
do foco da interface) mostra o aviso do próprio navegador, que pede confirmação;
o mesmo aviso aparece no título da aba, com `*` depois do nome do arquivo.

## Shell do sistema no navegador

Fica desligado por padrão. `matcraft-serve --shell` libera.
