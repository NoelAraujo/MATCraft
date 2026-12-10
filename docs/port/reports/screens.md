# `xtask screens`: captura pela linha de comando

## O que é

`cargo xtask screens --states <arquivo.json> [--prefix old|new]` conduz a captura do app pelo canal
de controle. O trabalho é do teste de integração `screens` (que abre uma janela de verdade); o
`xtask` só o conduz — **um caminho só**, não um segundo que abriria o app por conta própria.

```sh
cargo xtask screens --states ../docs/port/states/baseline.json --prefix new
```

| Flag | Efeito |
|---|---|
| `--states <arquivo>` | obrigatória; precisa existir |
| `--prefix old\|new` | `old` (referência, por padrão) ou `new` (app portado) |

O prefixo vira `MATCRAFT_SHOT_PREFIX` para o teste, que grava
`docs/port/shots/<área>/<prefixo>-<estado>.png`.

## Evidência

Rodei com `--prefix new`: o teste abriu o app, aplicou os três estados (`default`, `three-column`,
`terminal`) e gravou os PNGs; terminou com `1 passed`.

```
ui.screenshot em 5.006889085s
capturado …/new-terminal.png (188676 bytes)
test captures_the_baseline_states ... ok
```

## Por que o xtask delega

Duas coisas não podem existir em duplicado: o código que abre o app (com porta livre, token `0600`,
leitura do endereço no stderr e `ControlClient`) e o que aplica os estados. Se o `xtask`
implementasse a abertura, haveria dois caminhos para a mesma captura — e um deles apodreceria.
