#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-or-later
#
# Teste de ponta a ponta no navegador, num script só:
#   - gera o build web com Trunk;
#   - compila matcraft-serve;
#   - sobe o servidor numa porta livre com uma pasta de projeto temporária;
#   - abre o Chrome (Flatpak) sem janela;
#   - roda app/tests/web/browser-test.mjs;
#   - encerra o servidor com SIGINT e confere que não sobrou Octave.
#
# Uso: bash app/tests/web/run.sh
#
# Variáveis opcionais:
#   MATCRAFT_CHROME_PROFILE  perfil do Chrome (padrão: ~/.var/app/com.google.Chrome/cache/matcraft-teste-PID)
#   MATCRAFT_CHROME_ARGS     argumentos extras, ex.: "--no-sandbox --disable-dev-shm-usage"
#   MATCRAFT_WEB_KEEP=1      guarda a pasta temporária também quando o teste passa

set -Eeuo pipefail

# Sem `MATCRAFT_WEB_TEST`, roda os roteiros, cada um com servidor e pasta próprios.
if [ -z "${MATCRAFT_WEB_TEST:-}" ]; then
    for roteiro in browser-test.mjs reload-test.mjs kernels-test.mjs navegador6-test.mjs figuras-test.mjs; do
        printf '=== roteiro %s\n' "$roteiro"
        MATCRAFT_WEB_TEST="$roteiro" bash "${BASH_SOURCE[0]}" || exit $?
    done
    exit 0
fi

APP="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
HERE="$APP/tests/web"
BIN="$APP/target/debug/matcraft-serve"
DIST="$APP/dist"

fail() {
    printf 'FALHOU: %s\n' "$*" >&2
    exit 1
}

# Mostra onde o script parou quando um comando comum falha.
trap 's=$?; printf "FALHOU na linha %s: %s (código %s)\n" "$LINENO" "$BASH_COMMAND" "$s" >&2; exit "$s"' ERR

PATH="$HOME/.cargo/bin:$PATH"
export PATH

WORK=""
PROFILE=""
PROFILE_OURS=0
RUNTIME=""
SERVER_PID=""
CHROME_PID=""
OCTAVE_FILE=""

process_alive() {
    local pid="$1"
    [ -n "$pid" ] || return 1
    local state
    state="$(ps -o stat= -p "$pid" 2>/dev/null || true)"
    [ -n "$state" ] && [ "${state#Z}" = "$state" ]
}

descendants_of() {
    local root="$1" found="$1" changed=1 pid ppid
    while [ "$changed" = 1 ]; do
        changed=0
        while read -r pid ppid; do
            [ -n "$pid" ] || continue
            case " $found " in *" $pid "*) continue ;; esac
            case " $found " in *" $ppid "*) found="$found $pid"; changed=1 ;; esac
        done < <(ps -eo pid=,ppid=)
    done
    printf '%s\n' "$found"
}

# Só os Octave que descendem do servidor que este teste subiu.
octave_in_tree() {
    local tree=" $1 "
    ps -eo pid=,stat=,args= | awk -v tree="$tree" '
        index(tree, " " $1 " ") && $2 !~ /^Z/ && tolower($0) ~ /octave/ && $0 !~ /awk/ { print $1 }
    '
}

# Consoles do kernel abertos pelo navegador (o lançador do console) na árvore do servidor.
console_in_tree() {
    local tree=" $1 "
    ps -eo pid=,stat=,args= | awk -v tree="$tree" '
        index(tree, " " $1 " ") && $2 !~ /^Z/ && /matcraft_console\.py/ && $0 !~ /awk/ { print $1 }
    '
}

# Anota os Octave da árvore do servidor antes de encerrá-lo. Depois de ele
# morrer os filhos podem ser reparentados; a lista guardada continua valendo.
record_server_octave() {
    process_alive "$SERVER_PID" || return 1
    local tree
    tree="$(descendants_of "$SERVER_PID")"
    octave_in_tree "$tree" >>"$OCTAVE_FILE"
    sort -u "$OCTAVE_FILE" -o "$OCTAVE_FILE"
}

cleanup() {
    local code=$?
    trap - EXIT ERR
    set +e
    if process_alive "$SERVER_PID"; then
        record_server_octave
        kill -INT "$SERVER_PID" 2>/dev/null
        for _ in $(seq 1 40); do process_alive "$SERVER_PID" || break; sleep 0.1; done
        process_alive "$SERVER_PID" && kill -TERM "$SERVER_PID" 2>/dev/null
        wait "$SERVER_PID" 2>/dev/null
    fi
    if process_alive "$CHROME_PID"; then
        kill -TERM -- "-$CHROME_PID" 2>/dev/null
        for _ in $(seq 1 40); do process_alive "$CHROME_PID" || break; sleep 0.1; done
        process_alive "$CHROME_PID" && kill -KILL -- "-$CHROME_PID" 2>/dev/null
    fi
    # Só encerra Octave que estava na árvore do servidor deste teste.
    if [ -n "$OCTAVE_FILE" ] && [ -s "$OCTAVE_FILE" ]; then
        local left
        left="$(octave_in_tree "$(cat "$OCTAVE_FILE")" | tr '\n' ' ')"
        left="${left% }"
        if [ -n "$left" ]; then
            printf 'aviso: encerrando Octave que sobrou deste teste: %s\n' "$left" >&2
            kill -TERM $left 2>/dev/null
            sleep 1
            kill -KILL $left 2>/dev/null
        fi
    fi
    if [ "$PROFILE_OURS" = 1 ] && [ -n "$PROFILE" ]; then
        rm -rf "$PROFILE"
    fi
    if [ -n "$RUNTIME" ]; then
        rm -rf "$RUNTIME"
    fi
    if [ -n "$WORK" ] && { [ "$code" -ne 0 ] || [ "${MATCRAFT_WEB_KEEP:-0}" = 1 ]; }; then
        printf 'artefatos e registros em %s\n' "$WORK" >&2
    elif [ -n "$WORK" ]; then
        rm -rf "$WORK"
    fi
    exit "$code"
}
trap cleanup EXIT

for tool in cargo node python3 curl flatpak trunk; do
    command -v "$tool" >/dev/null 2>&1 || fail "falta o programa '$tool' no PATH"
done
NODE_MAJOR="$(node -p 'process.versions.node.split(".")[0]')"
[ "$NODE_MAJOR" -ge 22 ] || fail "precisa de Node 22 ou mais novo (WebSocket global); achei $(node --version)"
flatpak info com.google.Chrome >/dev/null 2>&1 || fail "o Flatpak com.google.Chrome não está instalado"

# O Trunk procura o wasm-bindgen no PATH quando o registro do cache não existe.
# Aproveita o binário que ele mesmo já baixou, sem ir à rede.
WANT_BINDGEN="$(
    awk '/^name = "wasm-bindgen"$/ { getline; if ($1 == "version") { gsub(/"/, "", $3); print $3; exit } }' \
        "$APP/Cargo.lock" 2>/dev/null || true
)"
if [ -n "$WANT_BINDGEN" ] && [ -x "$HOME/.cache/trunk/wasm-bindgen-$WANT_BINDGEN/wasm-bindgen" ]; then
    PATH="$HOME/.cache/trunk/wasm-bindgen-$WANT_BINDGEN:$PATH"
    export PATH
fi

WORK="$(mktemp -d "${TMPDIR:-/tmp}/matcraft-web.XXXXXX")"
PROJECT="$WORK/proj"
ARTIFACTS="$WORK/artifacts"
OCTAVE_FILE="$WORK/octave-do-servidor.txt"
: >"$OCTAVE_FILE"
mkdir -p "$PROJECT" "$ARTIFACTS"
cp "$HERE/proj/teste.m" "$PROJECT/teste.m"
cp "$HERE/proj/zplot.m" "$PROJECT/zplot.m"
# O estado da interface web fica no servidor. Sem `XDG_CONFIG_HOME` gravável (HOME só de
# leitura no isolamento), a página recarregada não teria onde guardar os arquivos abertos.
export XDG_CONFIG_HOME="$WORK/config"
mkdir -p "$XDG_CONFIG_HOME"

# O perfil precisa ficar dentro da pasta que o Flatpak do Chrome pode gravar.
if [ -n "${MATCRAFT_CHROME_PROFILE:-}" ]; then
    PROFILE="$MATCRAFT_CHROME_PROFILE"
else
    PROFILE="$HOME/.var/app/com.google.Chrome/cache/matcraft-teste-$$"
    PROFILE_OURS=1
fi
mkdir -p "$PROFILE" 2>/dev/null || fail "não consegui criar o perfil do Chrome em $PROFILE; fora do isolamento ou defina MATCRAFT_CHROME_PROFILE"
[ -w "$PROFILE" ] || fail "o perfil do Chrome em $PROFILE não é gravável; fora do isolamento ou defina MATCRAFT_CHROME_PROFILE"

# O Flatpak precisa de um XDG_RUNTIME_DIR gravável para alocar a instância.
# Fica em /tmp porque o processo do Flatpak também precisa enxergar o caminho.
RUNTIME=""
if [ ! -w "${XDG_RUNTIME_DIR:-/nao-existe}" ]; then
    RUNTIME="$(mktemp -d /tmp/matcraft-runtime.XXXXXX)"
    chmod 700 "$RUNTIME"
    export XDG_RUNTIME_DIR="$RUNTIME"
fi

echo "== build web (Trunk)"
(
    cd "$APP"
    CARGO_TARGET_DIR="$APP/target" CARGO_NET_OFFLINE=true \
        trunk build --release false --offline --locked
) || fail "o build web com Trunk falhou"
[ -f "$DIST/index.html" ] || fail "o Trunk não gerou $DIST/index.html"

echo "== compilar matcraft-serve"
(
    cd "$APP"
    CARGO_TARGET_DIR="$APP/target" cargo build --bin matcraft-serve --offline --locked
) || fail "não consegui compilar matcraft-serve"
[ -x "$BIN" ] || fail "o binário $BIN não existe"

echo "== subir o servidor"
# O sinal precisa voltar ao padrão: trabalho em segundo plano de shell não
# interativo ignora SIGINT, e o teste depende de o servidor encerrar com ele.
SHELL_ARGS=()
if [ "${MATCRAFT_WEB_SHELL:-0}" = 1 ]; then
    SHELL_ARGS+=(--shell)
fi
(
    cd "$APP"
    exec python3 -I -c 'import os, signal, sys; signal.signal(signal.SIGINT, signal.SIG_DFL); os.execv(sys.argv[1], sys.argv[1:])' \
        "$BIN" --bind 127.0.0.1:0 --dist "$DIST" --project "$PROJECT" "${SHELL_ARGS[@]}"
) >"$WORK/serve.log" 2>&1 &
SERVER_PID=$!

URL=""
for _ in $(seq 1 80); do
    URL="$(grep -oE 'http://[^ ]+' "$WORK/serve.log" 2>/dev/null | head -n1 || true)"
    [ -n "$URL" ] && break
    process_alive "$SERVER_PID" || fail "o servidor encerrou ao iniciar: $(tail -n 8 "$WORK/serve.log")"
    sleep 0.25
done
[ -n "$URL" ] || fail "o servidor não imprimiu o endereço em 20 s: $(tail -n 8 "$WORK/serve.log")"

echo "== abrir o Chrome sem janela"
CDP_PORT="$(
    python3 -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1]); s.close()'
)"
CHROME_ARGS=(
    --headless=new
    --remote-debugging-port="$CDP_PORT"
    --user-data-dir="$PROFILE"
    --use-angle=swiftshader
    --enable-unsafe-swiftshader
    --no-first-run
    --no-default-browser-check
    --disable-background-networking
    --disable-component-update
    --disable-sync
    --metrics-recording-only
)
if [ -n "${MATCRAFT_CHROME_ARGS:-}" ]; then
    # Permite completar o comando em ambientes que precisam (ex.: --no-sandbox).
    read -r -a EXTRA_ARGS <<<"$MATCRAFT_CHROME_ARGS"
    CHROME_ARGS+=("${EXTRA_ARGS[@]}")
fi
setsid flatpak run com.google.Chrome "${CHROME_ARGS[@]}" about:blank >"$WORK/chrome.log" 2>&1 &
CHROME_PID=$!

CDP_OK=0
for _ in $(seq 1 120); do
    process_alive "$CHROME_PID" || fail "o Chrome encerrou antes de abrir o DevTools: $(tail -n 12 "$WORK/chrome.log")"
    if curl -sf -m 1 "http://127.0.0.1:$CDP_PORT/json/version" >/dev/null 2>&1; then
        CDP_OK=1
        break
    fi
    sleep 0.25
done
[ "$CDP_OK" = 1 ] || fail "o Chrome não abriu o DevTools em 127.0.0.1:$CDP_PORT: $(tail -n 12 "$WORK/chrome.log")"

echo "== teste no navegador"
if ! timeout 240 node "$HERE/$MATCRAFT_WEB_TEST" "$URL" "$CDP_PORT" "$PROJECT" "$ARTIFACTS"; then
    tail -n 30 "$WORK/chrome.log" >&2 || true
    fail "o teste no navegador falhou"
fi

# O Browser.close do teste deve encerrar o Chrome; se não, encerra só o grupo que subimos.
for _ in $(seq 1 50); do process_alive "$CHROME_PID" || break; sleep 0.1; done
if process_alive "$CHROME_PID"; then
    kill -TERM -- "-$CHROME_PID" 2>/dev/null || true
    for _ in $(seq 1 50); do process_alive "$CHROME_PID" || break; sleep 0.1; done
    process_alive "$CHROME_PID" && kill -KILL -- "-$CHROME_PID" 2>/dev/null || true
fi
CHROME_PID=""

echo "== conferir que fechar a aba encerrou os consoles"
LEFT_CONSOLE=""
for _ in $(seq 1 40); do
    LEFT_CONSOLE="$(console_in_tree "$(descendants_of "$SERVER_PID")" | tr '\n' ' ')"
    LEFT_CONSOLE="${LEFT_CONSOLE% }"
    [ -z "$LEFT_CONSOLE" ] && break
    sleep 0.25
done
if [ -n "$LEFT_CONSOLE" ]; then
    ps -o pid=,args= -p $LEFT_CONSOLE >&2 || true
    fail "fechar a aba deixou o console do navegador a correr"
fi
echo "[ok] fechar a aba encerrou os consoles do navegador, sem processos"

echo "== SIGINT no servidor"
process_alive "$SERVER_PID" || fail "o servidor já tinha encerrado antes do SIGINT"
record_server_octave
[ -s "$OCTAVE_FILE" ] || fail "não achei o Octave do servidor para conferir o SIGINT"
kill -INT "$SERVER_PID"
for _ in $(seq 1 60); do process_alive "$SERVER_PID" || break; sleep 0.25; done
if process_alive "$SERVER_PID"; then
    fail "o servidor continuou vivo depois do SIGINT"
fi
wait "$SERVER_PID" 2>/dev/null || true
SERVER_PID=""

if grep -q 'panicked' "$WORK/serve.log"; then
    grep -A3 'panicked' "$WORK/serve.log" >&2
    fail "o servidor entrou em pânico"
fi
echo "[ok] servidor encerrou sem pânico"

sleep 1
LEFT="$(octave_in_tree "$(cat "$OCTAVE_FILE")" | tr '\n' ' ')"
LEFT="${LEFT% }"
if [ -n "$LEFT" ]; then
    printf 'Octave que sobrou depois do SIGINT:\n' >&2
    ps -o pid=,args= -p $LEFT >&2 || true
    fail "sobraram processos do Octave depois do SIGINT"
fi
echo "[ok] servidor encerrou com SIGINT sem processo do Octave sobrando"
echo "TESTE DE NAVEGADOR: PASSOU"
