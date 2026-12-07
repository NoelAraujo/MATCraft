# Teste de navegador

Teste de ponta a ponta da página web com o Chrome sem janela, usando só o
protocolo DevTools (sem dependências npm).

## Rodar

```sh
bash app/tests/web/run.sh
```

O script:

1. gera `app/dist` com `trunk build --release false`;
2. compila `matcraft-serve`;
3. sobe o servidor em `127.0.0.1` numa porta livre, com uma cópia temporária de
   `proj/teste.m` como pasta do projeto;
4. abre o Flatpak `com.google.Chrome` com `--headless=new`;
5. roda `browser-test.mjs`, que confere:
   - a página carrega sem erro no console;
   - a própria interface pede o ambiente, o estado guardado, a lista de kernels e,
     por fim, a pasta do projeto pela sessão WebSocket, nessa ordem, sem
     cabeçalhos forçados; a lista mostra `teste.m`;
   - abrir o arquivo, editar e salvar pela plataforma (`read` e `write`), com o
     texto novo confirmado no disco;
   - executar no Octave e ver a saída chegar à página;
   - recarregar a página e receber a pasta de novo;
   - origem externa continua 403 e chamada sem credencial continua 401;
6. encerra o servidor com SIGINT e falha se algum Octave da árvore do servidor
   continuar vivo.

O teste falha com mensagem clara e código de saída diferente de zero. Em caso de
falha, as capturas de tela e os registros ficam na pasta temporária indicada na
saída (use `MATCRAFT_WEB_KEEP=1` para guardar também quando passar).

## Onde mexer quando a interface mudar

`ui.mjs` é o único lugar com as coordenadas e os gestos da interface. Hoje ele
aponta para a interface do desktop (`app::MATCraft`) desenhada em canvas. Se o
layout mudar, ajuste ali o ponto da linha do painel Files, o ponto do editor e as
teclas.

Se a interface passar a expor acessibilidade/HTML, o teste pode trocar os cliques
por seletores, mas a verificação continua a mesma: pedidos de plataforma e
frames da sessão WebSocket.

## Variáveis opcionais

- `MATCRAFT_CHROME_PROFILE`: perfil do Chrome. O padrão é
  `~/.var/app/com.google.Chrome/cache/matcraft-teste-PID`, que é a pasta que o
  Flatpak pode gravar.
- `MATCRAFT_CHROME_ARGS`: argumentos extras do Chrome. Em ambiente isolado que
  não deixa o Chrome usar o próprio sandbox, use
  `MATCRAFT_CHROME_ARGS="--no-sandbox --disable-dev-shm-usage"`.
- `MATCRAFT_WEB_SHELL=1`: sobe o servidor com `--shell` e confere que o painel
  Terminal abre o shell. Sem a variável, o teste confere a explicação de que o
  shell está desligado.
- `MATCRAFT_WEB_KEEP=1`: guarda os artefatos também quando o teste passa.

## Requisitos

- Node 22 ou mais novo (WebSocket global);
- `flatpak` com `com.google.Chrome` instalado;
- `trunk`, `cargo`, `python3`, `curl`;
- Octave no `PATH` (o kernel do MATCraft o encontra).

`run.sh` roda cinco roteiros, cada um com servidor e pasta próprios: `browser-test.mjs` (arquivos, terminal, Figures, diálogos), `reload-test.mjs` (texto não salvo, recarga e queda do socket), `kernels-test.mjs` (recursos ligados ao kernel), `navegador6-test.mjs` (área de transferência, atalhos, acentos, envio) e `figuras-test.mjs` (SVG, `.fig`, janelas soltas). `MATCRAFT_WEB_TEST=<arquivo>` roda um só.
