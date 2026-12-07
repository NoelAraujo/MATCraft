// SPDX-License-Identifier: AGPL-3.0-or-later
// Teste de ponta a ponta no Chrome sem janela, só com o protocolo DevTools.
// Recebe do run.sh: URL com ?session=, porta do DevTools, pasta do projeto e
// pasta de artefatos. Sai com código 0 só se todos os passos passarem.

import { readFile } from 'node:fs/promises';
import path from 'node:path';

import { connect, screenshot, sleep, waitFor } from './cdp.mjs';
import {
    FILE,
    SCREEN,
    clickFileRow,
    focusEditor,
    clearEditor,
    run,
    save,
    selectAll,
    typeIntoEditor,
} from './ui.mjs';

const [url, portText, project, artifacts] = process.argv.slice(2);
if (!url || !portText || !project || !artifacts) {
    console.error('uso: node browser-test.mjs <url> <porta-devtools> <pasta-do-projeto> <artefatos>');
    process.exit(2);
}

const port = Number(portText);
const parsedUrl = new URL(url);
const token = parsedUrl.searchParams.get('session');
if (!token) throw new Error('a URL do servidor não tem ?session=');
const origin = parsedUrl.origin;

const errors = [];
const requests = new Map();
const responses = [];
const finished = new Set();
const wsFrames = [];
const wsSent = [];
const wsSockets = [];
const wsHandshakes = [];
const logs = [];
let sequence = 0;

const note = (text) => console.log(`[ok] ${text}`);

function lowerHeaders(headers = {}) {
    const out = {};
    for (const [name, value] of Object.entries(headers)) out[name.toLowerCase()] = String(value);
    return out;
}

function responseBody(cdp, id, timeoutMs = 10000) {
    return (async () => {
        await waitFor(`o corpo da resposta ${id}`, () => finished.has(id), timeoutMs);
        let last;
        for (let attempt = 0; attempt < 10; attempt++) {
            try {
                const body = await cdp.send('Network.getResponseBody', { requestId: id });
                return body.base64Encoded
                    ? Buffer.from(body.body, 'base64').toString('utf8')
                    : body.body;
            } catch (error) {
                last = error;
                await sleep(100);
            }
        }
        throw last;
    })();
}

function responseAfter(mark, predicate) {
    return responses.slice(mark).find(predicate);
}

function parseFrame(raw) {
    try {
        return JSON.parse(raw);
    } catch {
        return null;
    }
}

function collectStrings(value, out = []) {
    if (typeof value === 'string') out.push(value);
    else if (Array.isArray(value)) for (const item of value) collectStrings(item, out);
    else if (value && typeof value === 'object') for (const item of Object.values(value)) collectStrings(item, out);
    return out;
}

function frameText(start) {
    return wsFrames
        .slice(start)
        .map(parseFrame)
        .filter(Boolean)
        .flatMap((frame) => collectStrings(frame))
        .join('\n');
}

const sentAfter = (mark) => wsSent.slice(mark).map(parseFrame).filter(Boolean);
const receivedAfter = (mark) => wsFrames.slice(mark).map(parseFrame).filter(Boolean);
const findSent = (frames, op) => frames.find((frame) => frame.body?.op === op);
const findEvent = (frames, event) => frames.find((frame) => frame.body?.event === event);
const hasCode = (frame, needle) => typeof frame?.body?.code === 'string' && frame.body.code.includes(needle);

/// Escreve no editor sem salvar. Usa o primeiro ponto que dá foco; o texto só é confirmado
/// pelo estado guardado ou pela gravação seguinte, para o teste não passar por engano.
async function typeInEditor(cdp, text) {
    for (const point of SCREEN.editorPoints) {
        await focusEditor(cdp, point);
        await sleep(120);
        await clearEditor(cdp);
        await sleep(80);
        await typeIntoEditor(cdp, text);
        await sleep(SCREEN.stepMs);
        return point;
    }
    throw new Error('não achei um ponto do editor para escrever');
}

/// Derruba o socket que a página está a usar (a ligação é refeita sozinha).
async function dropSockets(cdp) {
    const result = await cdp.send('Runtime.evaluate', {
        expression: `(() => {
            const sockets = (window.__mcSockets || []).filter((ws) => ws.readyState === 0 || ws.readyState === 1);
            sockets.forEach((ws) => ws.close());
            return sockets.length;
        })()`,
        returnByValue: true,
    });
    return result.result.value ?? 0;
}

async function main() {
    let cdp;
    try {
        cdp = await connect(port);

        cdp.on('Runtime.exceptionThrown', (params) => {
            const details = params.exceptionDetails;
            const text = details.exception?.description || details.exception?.value || details.text;
            errors.push(`exceção: ${String(text).slice(0, 400)}`);
        });
        cdp.on('Runtime.consoleAPICalled', (params) => {
            const text = params.args
                .map((arg) => arg.value ?? arg.description ?? arg.type ?? '')
                .join(' ');
            logs.push(`console.${params.type}: ${text.slice(0, 400)}`);
            if (params.type !== 'error' && params.type !== 'assert') return;
            errors.push(`console.${params.type}: ${text.slice(0, 400)}`);
        });
        cdp.on('Log.entryAdded', (params) => {
            const entry = params.entry;
            if (entry.level !== 'error') return;
            if ((entry.url || '').includes('favicon')) return;
            errors.push(`log: ${(entry.text || entry.url || '').slice(0, 400)}`);
        });
        // O aviso ao fechar a página (texto não salvo) não pode travar o recarregar do teste:
        // aceita-se o diálogo como o usuário confirmaria.
        cdp.on('Page.javascriptDialogOpening', (params) => {
            logs.push(`diálogo: ${params.message}`);
            cdp.send('Page.handleJavaScriptDialog', { accept: true }).catch(() => {});
        });
        cdp.on('Network.requestWillBeSent', (params) => {
            requests.set(params.requestId, params.request);
        });
        cdp.on('Network.responseReceived', (params) => {
            responses.push({
                id: params.requestId,
                url: params.response.url,
                status: params.response.status,
                at: ++sequence,
            });
        });
        cdp.on('Network.loadingFinished', (params) => {
            finished.add(params.requestId);
        });
        cdp.on('Network.webSocketCreated', (params) => {
            wsSockets.push(params.url);
        });
        cdp.on('Network.webSocketHandshakeResponseReceived', (params) => {
            wsHandshakes.push(params.response?.status ?? 0);
        });
        cdp.on('Network.webSocketFrameReceived', (params) => {
            if (typeof params.response?.payloadData === 'string') wsFrames.push(params.response.payloadData);
        });
        cdp.on('Network.webSocketFrameSent', (params) => {
            if (typeof params.response?.payloadData === 'string') wsSent.push(params.response.payloadData);
        });

        await cdp.send('Runtime.enable');
        await cdp.send('Page.enable');
        await cdp.send('Network.enable');
        await cdp.send('Log.enable');
        await cdp.send('Page.setLifecycleEventsEnabled', { enabled: true });
        await cdp.send('Emulation.setDeviceMetricsOverride', SCREEN.viewport);
        await cdp.send('Page.bringToFront');
        // Guarda os WebSocket da página para o teste de reconexão poder derrubar o socket.
        await cdp.send('Page.addScriptToEvaluateOnNewDocument', {
            source: `(() => {
                const Original = window.WebSocket;
                const sockets = [];
                function Wrapped(url, protocols) {
                    const ws = protocols === undefined ? new Original(url) : new Original(url, protocols);
                    sockets.push(ws);
                    return ws;
                }
                Wrapped.prototype = Original.prototype;
                for (const name of Object.getOwnPropertyNames(Original)) {
                    try { Wrapped[name] = Original[name]; } catch { /* somente leitura */ }
                }
                window.WebSocket = Wrapped;
                window.__mcSockets = sockets;
            })();`,
        });

        // 1. Carregar a página. A própria interface pede o ambiente, o estado guardado,
        //    a lista de kernels e, por fim, a pasta do projeto — tudo pela sessão WebSocket.
        await cdp.send('Page.navigate', { url });
        await waitFor(
            'a interface pedir o ambiente pela sessão',
            () => findSent(sentAfter(0), 'environment'),
            SCREEN.bootTimeoutMs,
        );
        const listed = await waitFor(
            'a lista da pasta voltar pelo WebSocket',
            () => findEvent(receivedAfter(0), 'listed'),
            SCREEN.bootTimeoutMs,
        );
        const names = (listed.body.entries || []).map((entry) => entry.name);
        if (!names.includes(FILE.name)) {
            throw new Error(`a lista recebida não tem ${FILE.name}: ${JSON.stringify(names)}`);
        }
        const bootOps = sentAfter(0).map((frame) => frame.body?.op);
        const order = ['environment', 'read_state', 'startup', 'list_dir'].map((op) => bootOps.indexOf(op));
        if (order.some((index) => index < 0) || order.some((index, i) => i > 0 && index < order[i - 1])) {
            throw new Error(`a abertura não seguiu ambiente → estado → kernels → pasta: ${JSON.stringify(bootOps)}`);
        }
        note(`página carregada pela sessão; ${FILE.name} apareceu na lista (ambiente → estado → kernels → pasta)`);
        await screenshot(cdp, path.join(artifacts, '01-carregada.png'));

        // 2. Abrir o arquivo pelo clique na linha do painel Files.
        let readRequest = null;
        let openPoint = null;
        let readMark = 0;
        for (const point of SCREEN.fileRows) {
            const mark = wsSent.length;
            readMark = wsFrames.length;
            await clickFileRow(cdp, point);
            try {
                readRequest = await waitFor(
                    `o pedido de leitura depois do clique (${point.x},${point.y})`,
                    () => findSent(sentAfter(mark), 'read'),
                    900,
                    100,
                );
                openPoint = point;
                break;
            } catch {
                // Ponto fora da linha: tenta o próximo.
            }
        }
        if (!readRequest) {
            throw new Error(
                'não achei a linha do arquivo no painel; ajuste app/tests/web/ui.mjs (SCREEN.fileRows)',
            );
        }
        const opened = await waitFor(
            'o conteúdo do arquivo aberto',
            () => {
                const event = findEvent(receivedAfter(readMark), 'read');
                return event && event.id === readRequest.id ? event : null;
            },
            SCREEN.bootTimeoutMs,
        );
        if (opened.body.content !== FILE.initial) {
            throw new Error(
                `o arquivo aberto não tem o conteúdo esperado (clique em ${openPoint.x},${openPoint.y})`,
            );
        }
        note(`arquivo aberto pelo clique em (${openPoint.x},${openPoint.y})`);
        await screenshot(cdp, path.join(artifacts, '02-arquivo-aberto.png'));

        // 3. Editar e salvar. O Ctrl+S tem de gravar no disco o texto novo.
        let typedPoint = null;
        let writeRequest = null;
        for (const point of SCREEN.editorPoints) {
            await focusEditor(cdp, point);
            await sleep(SCREEN.stepMs);
            await clearEditor(cdp);
            await sleep(100);
            await typeIntoEditor(cdp, FILE.edited);
            await sleep(SCREEN.stepMs);
            const saveMark = wsSent.length;
            await save(cdp);
            let request = null;
            try {
                request = await waitFor(
                    `o pedido de gravação depois do Ctrl+S (editor em ${point.x},${point.y})`,
                    () => findSent(sentAfter(saveMark), 'write'),
                    5000,
                );
            } catch {
                continue;
            }
            if (request.body.content !== FILE.edited) continue;
            writeRequest = request;
            typedPoint = point;
            break;
        }
        if (!writeRequest) {
            throw new Error(
                'o texto digitado não chegou ao editor; ajuste app/tests/web/ui.mjs (SCREEN.editorPoints)',
            );
        }
        await waitFor(
            'a confirmação da gravação',
            () => {
                const event = findEvent(receivedAfter(0), 'written');
                return event && event.id === writeRequest.id ? event : null;
            },
            15000,
        );
        const onDisk = await readFile(path.join(project, FILE.name), 'utf8');
        if (onDisk !== FILE.edited) {
            throw new Error(
                `o disco não recebeu o texto digitado; conteúdo atual: ${JSON.stringify(onDisk.slice(0, 200))}`,
            );
        }
        note(`editor focado em (${typedPoint.x},${typedPoint.y}) e Ctrl+S gravou o texto no disco`);
        await screenshot(cdp, path.join(artifacts, '03-editado.png'));

        // 4. Executar. Espera o ExecDone e confere a saída e o Workspace.
        const frameMark = wsFrames.length;
        const executeMark = wsSent.length;
        let done;
        let userRunId = null;
        let lastError = null;
        // O primeiro Ctrl+Enter também inicia o kernel: a execução fica na fila até ele ficar
        // pronto. Se o foco se perder, repete-se uma vez (x = 40 não se altera).
        for (let attempt = 0; attempt < 2 && !done; attempt++) {
            await focusEditor(cdp, typedPoint);
            await sleep(SCREEN.stepMs);
            await run(cdp);
            try {
                const sent = await waitFor(
                    'o pedido de execução de x = 40',
                    () => sentAfter(executeMark).find((frame) => frame.body?.op === 'execute' && hasCode(frame, '40')),
                    10000,
                    100,
                );
                userRunId = sent.body.run_id;
                done = await waitFor(
                    'resultado da execução no WebSocket',
                    () => {
                        const frames = wsFrames.slice(frameMark).map(parseFrame).filter(Boolean);
                        for (const frame of frames) {
                            if (frame.body?.Started?.result?.Err) {
                                throw new Error(`o kernel não iniciou: ${frame.body.Started.result.Err}`);
                            }
                            if (frame.body?.ExecDone?.run_id === userRunId) return frame.body.ExecDone;
                        }
                        return null;
                    },
                    SCREEN.kernelTimeoutMs,
                    200,
                );
            } catch (error) {
                lastError = error;
            }
        }
        if (!done) {
            const tail = frameText(frameMark).slice(-1200);
            throw new Error(`${lastError?.message ?? 'execução não chegou'}\núltimos frames do kernel:\n${tail}`);
        }
        const result = done.result.Ok;
        if (result.error) {
            throw new Error(`erro do Octave: ${result.error.ename}: ${result.error.evalue}`);
        }
        if (result.interrupted) throw new Error('a execução foi interrompida');
        if (!FILE.expected.test(frameText(frameMark))) {
            throw new Error(`a saída esperada não apareceu no WebSocket:\n${frameText(frameMark).slice(-1200)}`);
        }
        note('Ctrl+Enter executou no Octave e a saída esperada chegou à página');

        // O Workspace pedido ao fim da execução tem de trazer a variável criada. A interface
        // aplica o evento no ciclo seguinte, por isso se espera pelo evento e se deixa repintar.
        const workspaceRequest = await waitFor(
            'o pedido de Workspace depois de executar x = 40',
            () => findSent(sentAfter(executeMark), 'workspace'),
            8000,
        );
        const workspaceEvent = await waitFor(
            'o Workspace com a variável x',
            () => receivedAfter(frameMark).find((frame) => {
                const ws = frame.body?.Workspace?.result?.Ok;
                return ws?.variables?.some((variable) => variable.name === 'x' && variable.summary === '40');
            }),
            8000,
        );
        if (!workspaceEvent) throw new Error(`o Workspace não mostrou x: ${JSON.stringify(workspaceRequest)}`);
        note('o Workspace recebeu x = 40 depois da execução');
        await sleep(800);
        await screenshot(cdp, path.join(artifacts, '04-executado.png'));

        // 5. Texto não salvo: o estado no servidor guarda-o e a página recarregada volta com ele.
        const unsavedPoint = await typeInEditor(cdp, FILE.unsaved);
        const stateMark = wsSent.length;
        const savedState = await waitFor(
            'o estado guardado com o texto não salvo',
            () => {
                const frame = findSent(sentAfter(stateMark), 'write_state');
                return frame && frame.body.content.includes('y = 41') ? frame : null;
            },
            15000,
            100,
        );
        note(`texto não salvo guardado no servidor (editor em ${unsavedPoint.x},${unsavedPoint.y}); ${savedState.body.content.length} bytes`);

        const reloadSentMark = wsSent.length;
        const reloadReceivedMark = wsFrames.length;
        const reloadErrors = errors.length;
        await cdp.send('Page.reload', { ignoreCache: true });
        await waitFor(
            'o ambiente pedido de novo depois de recarregar',
            () => findSent(sentAfter(reloadSentMark), 'environment'),
            SCREEN.bootTimeoutMs,
        );
        const reloadListed = await waitFor(
            'a lista da pasta depois de recarregar',
            () => findEvent(receivedAfter(reloadReceivedMark), 'listed'),
            SCREEN.bootTimeoutMs,
        );
        if (!(reloadListed.body.entries || []).some((entry) => entry.name === FILE.name)) {
            throw new Error('a lista não voltou depois de recarregar');
        }
        let restoredWorkspace;
        try {
            restoredWorkspace = await waitFor(
                'o Workspace do kernel retomado depois de recarregar',
                () => findSent(sentAfter(reloadSentMark), 'workspace'),
                SCREEN.bootTimeoutMs,
            );
        } catch (error) {
            const ops = sentAfter(reloadSentMark).map((frame) => frame.body?.op);
            const events = receivedAfter(reloadReceivedMark).map((frame) => frame.body && Object.keys(frame.body)[0]);
            throw new Error(`${error.message}; enviados: ${JSON.stringify(ops)}; recebidos: ${JSON.stringify(events)}`);
        }
        await waitFor(
            'as variáveis do kernel retomado',
            () => receivedAfter(reloadReceivedMark).find((frame) => {
                const ws = frame.body?.Workspace?.result?.Ok;
                return ws?.variables?.some((variable) => variable.name === 'x');
            }),
            SCREEN.bootTimeoutMs,
        );
        const reloadStarts = sentAfter(reloadSentMark).filter((frame) => frame.body?.op === 'start').map((frame) => frame.body.name);
        if (reloadStarts.includes('julia')) {
            throw new Error(`depois de recarregar arrancou o kernel errado: ${JSON.stringify(reloadStarts)}`);
        }
        note(`página recarregada com o kernel ativo de antes (${restoredWorkspace.body.kernel}) e o Workspace recuperado`);
        if (errors.length > reloadErrors) {
            throw new Error(`erro no console depois de recarregar:\n${errors.slice(reloadErrors).join('\n')}`);
        }

        // O texto não salvo tem de estar no editor: gravar sem escrever nada mostra-o no disco.
        const reloadSaveMark = wsSent.length;
        await focusEditor(cdp, SCREEN.editorPoints[0]);
        await sleep(SCREEN.stepMs);
        await save(cdp);
        await waitFor(
            'a gravação do texto restaurado',
            () => {
                const frame = findSent(sentAfter(reloadSaveMark), 'write');
                return frame && frame.body.content === FILE.unsaved ? frame : null;
            },
            15000,
        );
        const restoredDisk = await readFile(path.join(project, FILE.name), 'utf8');
        if (restoredDisk !== FILE.unsaved) {
            throw new Error(
                `o texto não salvo não voltou depois de recarregar; no disco: ${JSON.stringify(restoredDisk.slice(0, 200))}`,
            );
        }
        note('o texto não salvo voltou ao editor e foi gravado no arquivo certo');
        await screenshot(cdp, path.join(artifacts, '05-recarregada.png'));

        // 6. Reconexão: derruba o socket durante uma execução demorada. O servidor avisa que o
        //    resultado ficou por confirmar, a interface recupera o estado e o pedido não se repete.
        await typeInEditor(cdp, FILE.slow);
        const slowSaveMark = wsSent.length;
        await save(cdp);
        let slowWrite;
        try {
            slowWrite = await waitFor(
                'a gravação do texto da execução demorada',
                () => {
                    const frame = findSent(sentAfter(slowSaveMark), 'write');
                    return frame && frame.body.content === FILE.slow ? frame : null;
                },
                15000,
            );
        } catch (error) {
            const writes = sentAfter(slowSaveMark).filter((frame) => frame.body?.op === 'write');
            throw new Error(`${error.message}; gravações: ${JSON.stringify(writes)}`);
        }
        // Só depois de a interface saber que o arquivo foi gravado é que o kernel deixa de pedir
        // confirmação para executar o texto do editor.
        await waitFor(
            'a confirmação da gravação da execução demorada',
            () => receivedAfter(0).find((frame) => frame.body?.event === 'written' && frame.id === slowWrite.id),
            15000,
        );
        const slowRunMark = wsSent.length;
        await run(cdp);
        const slowExecute = await waitFor(
            'o pedido de execução demorada',
            () => sentAfter(slowRunMark).find((frame) => frame.body?.op === 'execute' && hasCode(frame, 'pause')),
            10000,
        );
        const runId = slowExecute.body.run_id;
        const socketsBefore = wsSockets.length;
        const dropped = await dropSockets(cdp);
        if (dropped < 1) throw new Error('não achei o WebSocket da página para derrubar');
        const reconnectSentMark = wsSent.length;
        const reconnectReceivedMark = wsFrames.length;
        await waitFor(
            'a ligação ser refeita sozinha',
            () => wsSockets.length > socketsBefore,
            SCREEN.bootTimeoutMs,
        );
        await waitFor(
            'a interface pedir os kernels ao religar',
            () => findSent(sentAfter(reconnectSentMark), 'startup'),
            SCREEN.bootTimeoutMs,
        );
        const unconfirmed = await waitFor(
            'o aviso de execução sem resultado confirmado',
            () => receivedAfter(slowRunMark).find((frame) => frame.body?.Unconfirmed),
            SCREEN.bootTimeoutMs,
        );
        if (unconfirmed.body.Unconfirmed.run_id !== runId) {
            throw new Error(`aviso de outra execução: ${JSON.stringify(unconfirmed.body.Unconfirmed)} (esperava ${runId})`);
        }
        const reconnectWorkspace = await waitFor(
            'o Workspace recuperado depois de religar',
            () => findSent(sentAfter(reconnectSentMark), 'workspace'),
            SCREEN.bootTimeoutMs,
        );
        await waitFor(
            'as variáveis do kernel depois de religar',
            () => receivedAfter(reconnectReceivedMark).find((frame) => {
                const ws = frame.body?.Workspace?.result?.Ok;
                return ws?.variables?.some((variable) => variable.name === 'x');
            }),
            SCREEN.bootTimeoutMs,
        );
        const slowDone = await waitFor(
            'o resultado da execução que ficou sem confirmação',
            () => receivedAfter(slowRunMark).find((frame) => frame.body?.ExecDone?.run_id === runId),
            SCREEN.kernelTimeoutMs,
            200,
        );
        if (slowDone.body.ExecDone.result?.Err) {
            throw new Error(`a execução demorada falhou: ${slowDone.body.ExecDone.result.Err}`);
        }
        const repeated = sentAfter(slowRunMark).filter((frame) => frame.body?.op === 'execute').length;
        if (repeated !== 1) {
            throw new Error(`a execução demorada foi enviada ${repeated} vezes; não podia ser repetida`);
        }
        note(`socket derrubado no meio; aviso de resultado não confirmado, ligação refeita (${reconnectWorkspace.body.kernel}) e execução enviada uma só vez`);
        await sleep(500);
        await screenshot(cdp, path.join(artifacts, '06-reconectado.png'));

        // 7. Portões do servidor: origem externa 403 e sem credencial 401.
        const cookie = `matcraft_session=${token}`;
        const external = await fetch(`${origin}/api/files`, {
            headers: { Origin: 'http://evil.example', Cookie: cookie },
        });
        if (external.status !== 403) {
            throw new Error(`origem externa devolveu ${external.status}; esperava 403`);
        }
        const noCredential = await fetch(`${origin}/api/files`);
        if (noCredential.status !== 401) {
            throw new Error(`chamada sem credencial devolveu ${noCredential.status}; esperava 401`);
        }
        note('origem externa recusada (403) e chamada sem credencial recusada (401)');

        if (errors.length) {
            throw new Error(`erro no console do navegador:\n${errors.join('\n')}`);
        }
        note('sem erro no console do navegador');
        console.log('TESTE DE NAVEGADOR: PASSOU');
    } catch (error) {
        if (cdp) {
            try {
                await screenshot(cdp, path.join(artifacts, '99-falha.png'));
            } catch {
                // Sem captura se o Chrome já tiver saído; a mensagem basta.
            }
        }
        console.error(`FALHOU: ${error.message}`);
        console.error(`diagnóstico: sockets=${JSON.stringify(wsSockets)} handshakes=${JSON.stringify(wsHandshakes)} enviados=${wsSent.length} recebidos=${wsFrames.length}`);
        if (logs.length) console.error(`console do navegador:\n${logs.join('\n')}`);
        if (errors.length) console.error(`erros no console do navegador:\n${errors.join('\n')}`);
        process.exitCode = 1;
    } finally {
        if (cdp) {
            try {
                await cdp.send('Browser.close', {}, 5000);
            } catch {
                // O navegador pode fechar antes de responder.
            }
            cdp.close();
        }
    }
}

await main();
