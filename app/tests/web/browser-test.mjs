// SPDX-License-Identifier: AGPL-3.0-or-later
// Teste de ponta a ponta no Chrome sem janela, só com o protocolo DevTools.
// Recebe do run.sh: URL com ?session=, porta do DevTools, pasta do projeto e
// pasta de artefatos. Sai com código 0 só se todos os passos passarem.

import { mkdir, readFile, writeFile } from 'node:fs/promises';
import path from 'node:path';

import { connect, screenshot, sleep, waitFor } from './cdp.mjs';
import {
    FILE,
    SCREEN,
    arrowDown,
    clickFileRow,
    clearEditor,
    focusEditor,
    newScript,
    openDialog,
    pressEnter,
    run,
    save,
    selectAll,
    toggleTerminal,
    typeCommand,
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
const downloadEvents = [];
const downloadState = new Map();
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

// O Flatpak do Chrome não deixa o teste abrir a pasta de downloads, mas informa
// cada download pelo protocolo DevTools: nome sugerido e bytes recebidos.
async function waitDownload(name, timeoutMs = 15000) {
    let found = null;
    await waitFor(
        `o download ${name}`,
        () => {
            for (const download of downloadState.values()) {
                if (download.name === name && download.state === 'completed') {
                    found = download;
                    return download;
                }
            }
            return null;
        },
        timeoutMs,
        100,
    );
    return found;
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

// A tela do terminal não está no DOM: reconstrói-se a grade a partir dos
// retratos (`grid`) e das diferenças (`diff`) que o servidor manda pelo socket.
function consoleText() {
    let grid = null;
    for (const frame of wsFrames.map(parseFrame).filter(Boolean)) {
        const body = frame.body;
        if (!body) continue;
        if (body.op === 'grid' && body.grid) {
            grid = body.grid;
        } else if (body.op === 'diff' && grid && body.diff) {
            const diff = body.diff;
            if (diff.columns !== grid.columns || diff.rows !== grid.rows) {
                grid = null;
                continue;
            }
            for (const run of diff.runs || []) {
                for (let i = 0; i < run.cells.length; i++) grid.cells[run.index + i] = run.cells[i];
            }
            Object.assign(grid, {
                cursor: diff.cursor,
                history_size: diff.history_size,
                display_offset: diff.display_offset,
                modes: diff.modes,
            });
        }
    }
    if (!grid) return null;
    const lines = [];
    for (let row = 0; row < grid.rows; row++) {
        let line = '';
        for (let column = 0; column < grid.columns; column++) {
            line += grid.cells[row * grid.columns + column]?.c ?? ' ';
        }
        line = line.replace(/\s+$/, '');
        if (line) lines.push(line);
    }
    return lines.join('\n');
}

function lastLine(text) {
    return (text || '').trimEnd().split('\n').at(-1) ?? '';
}

function noBanner(text) {
    return !/In \[\d+\]|Out\[\d+\]|Jupyter console/.test(text);
}

function inputText(frame) {
    const bytes = frame?.body?.request?.bytes;
    return Array.isArray(bytes) ? Buffer.from(bytes).toString('utf8') : '';
}

const sentAfter = (mark) => wsSent.slice(mark).map(parseFrame).filter(Boolean);
const receivedAfter = (mark) => wsFrames.slice(mark).map(parseFrame).filter(Boolean);
const findSent = (frames, op) => frames.find((frame) => frame.body?.op === op);
const findEvent = (frames, event) => frames.find((frame) => frame.body?.event === event);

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
        cdp.on('Browser.downloadWillBegin', (params) => {
            downloadEvents.push(`willBegin ${params.suggestedFilename || ''}`);
            downloadState.set(params.guid, {
                name: params.suggestedFilename || '',
                state: 'begin',
                received: 0,
                total: 0,
            });
        });
        cdp.on('Browser.downloadProgress', (params) => {
            downloadEvents.push(`progress ${params.state || ''}`);
            const download = downloadState.get(params.guid) || { name: '', state: '', received: 0, total: 0 };
            download.state = params.state || download.state;
            download.received = params.receivedBytes || 0;
            download.total = params.totalBytes || 0;
            downloadState.set(params.guid, download);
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
        await cdp.send('DOM.enable');
        await cdp.send('Log.enable');
        await cdp.send('Page.setLifecycleEventsEnabled', { enabled: true });
        await cdp.send('Emulation.setDeviceMetricsOverride', SCREEN.viewport);
        await cdp.send('Page.bringToFront');
        // O Flatpak do Chrome não deixa o teste abrir a pasta de downloads; o
        // protocolo DevTools informa o nome e os bytes de cada download.
        const downloads = path.join(artifacts, 'downloads');
        await mkdir(downloads, { recursive: true });
        await cdp.send('Browser.setDownloadBehavior', {
            behavior: 'allow',
            downloadPath: downloads,
            eventsEnabled: true,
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

        // 4. Executar. O Command Window é um terminal de verdade: a saída tem de aparecer
        //    no REPL e o prompt `>>` tem de voltar, sem numeração nem banner do Jupyter.
        const frameMark = wsFrames.length;
        await run(cdp);
        let screen;
        try {
            screen = await waitFor(
                'a primeira execução no REPL do Command Window',
                () => {
                    for (const frame of receivedAfter(frameMark)) {
                        const event = frame.body ?? {};
                        if (event.Started?.result?.Err) {
                            throw new Error(`o kernel não iniciou: ${event.Started.result.Err}`);
                        }
                        if (event.ExecDone?.result?.Err) {
                            throw new Error(`o kernel recusou a execução: ${event.ExecDone.result.Err}`);
                        }
                        if (event.ExecDone?.result?.Ok?.error) {
                            const error = event.ExecDone.result.Ok.error;
                            throw new Error(`erro do Octave: ${error.ename}: ${error.evalue}`);
                        }
                    }
                    const text = consoleText();
                    return text && FILE.expected.test(text) ? text : null;
                },
                SCREEN.kernelTimeoutMs,
                200,
            );
        } catch (error) {
            const tail = (consoleText() || frameText(frameMark)).slice(-1200);
            throw new Error(`${error.message}\núltimos frames do kernel:\n${tail}`);
        }
        if (lastLine(screen) !== '>>') {
            throw new Error(`o prompt >> não voltou depois da saída do REPL:\n${screen}`);
        }
        if (!noBanner(screen)) {
            throw new Error(`o REPL mostra numeração ou banner do Jupyter:\n${screen}`);
        }
        note('Ctrl+Enter executou no Octave e a saída apareceu no REPL, com o prompt >> de volta');
        await screenshot(cdp, path.join(artifacts, '04-executado.png'));

        // 4b. Teclado: o clique no Command Window dá-lhe o foco; o que se digita responde no REPL.
        const typedMark = wsFrames.length;
        let typed = null;
        for (const point of SCREEN.consolePoints) {
            const sentMark = wsSent.length;
            await cdp.click(point.x, point.y);
            await sleep(SCREEN.stepMs);
            await typeCommand(cdp, '6*7');
            try {
                typed = await waitFor(
                    `o teclado do Command Window chegar ao console (clique em ${point.x},${point.y})`,
                    () => {
                        // cada tecla chega num pedido próprio; o teste junta-os
                        const text = sentAfter(sentMark)
                            .filter((frame) => frame.body?.op === 'terminal')
                            .map(inputText)
                            .join('');
                        return text.includes('6*7\r') ? text : null;
                    },
                    1200,
                    100,
                );
                break;
            } catch {
                // Ponto fora do terminal: tenta o próximo.
            }
        }
        if (!typed) {
            const ops = wsSent.slice(-40).map((raw) => {
                const body = parseFrame(raw)?.body ?? {};
                return `${body.op}${body.request ? `:${body.request.op}` : ''}`;
            });
            throw new Error(`não achei o terminal no Command Window; ajuste app/tests/web/ui.mjs (SCREEN.consolePoints). Enviados: ${ops.join(', ')}`);
        }
        if (!typed.includes('\r')) {
            throw new Error('o Enter do Command Window não chegou ao console');
        }
        let typedScreen;
        try {
            typedScreen = await waitFor(
                'a resposta do comando digitado',
                () => {
                    const text = consoleText();
                    return text && /42/.test(text) ? text : null;
                },
                SCREEN.kernelTimeoutMs,
                200,
            );
        } catch (error) {
            const sentTail = wsSent.slice(-12).map((raw) => {
                const body = parseFrame(raw)?.body ?? {};
                return `${body.op}${body.request ? `:${body.request.op}@${body.console ?? ''}` : ''}`;
            });
            const receivedTail = wsFrames.slice(-12).map((raw) => {
                const body = parseFrame(raw)?.body ?? {};
                return `${body.op ?? Object.keys(body)[0]}@${body.console ?? ''}`;
            });
            throw new Error(`${error.message}\nentrada enviada: ${JSON.stringify(typed)}\nenviados: ${sentTail.join(', ')}\nrecebidos: ${receivedTail.join(', ')}\nREPL:\n${consoleText()}`);
        }
        if (lastLine(typedScreen) !== '>>') {
            throw new Error(`o prompt >> não voltou depois do comando digitado:\n${typedScreen}`);
        }
        if (!noBanner(typedScreen)) {
            throw new Error(`o REPL mostra numeração ou banner do Jupyter:\n${typedScreen}`);
        }
        note('comando digitado no Command Window respondeu no REPL, com o prompt >>');
        await screenshot(cdp, path.join(artifacts, '05-repl-digitado.png'));

        // 4c. Redimensionar a página chega ao console do servidor.
        const resizeMark = wsSent.length;
        await cdp.send('Emulation.setDeviceMetricsOverride', {
            ...SCREEN.viewport,
            width: 1000,
            height: 650,
        });
        const resized = await waitFor(
            'o pedido de redimensionamento do console',
            () => sentAfter(resizeMark).find((frame) => frame.body?.op === 'terminal' && frame.body?.request?.op === 'resize'),
            15000,
            100,
        );
        if (!(resized.body.request.columns > 0 && resized.body.request.rows > 0)) {
            throw new Error(`tamanho inválido no redimensionamento: ${JSON.stringify(resized.body.request)}`);
        }
        await sleep(SCREEN.stepMs);
        await cdp.send('Emulation.setDeviceMetricsOverride', SCREEN.viewport);
        note(`redimensionar a página chegou ao console (${resized.body.request.columns}×${resized.body.request.rows})`);

        // 4d. O painel Terminal: com `--shell` no servidor abre o shell; sem ele mostra a explicação.
        const shellMark = wsFrames.length;
        await toggleTerminal(cdp);
        if (process.env.MATCRAFT_WEB_SHELL === '1') {
            const opened = await waitFor(
                'o painel Terminal abrir o shell do servidor',
                () => {
                    for (const frame of receivedAfter(shellMark)) {
                        const body = frame.body ?? {};
                        if (body.op === 'opened' && (body.kernel === null || body.kernel === undefined)) return body;
                    }
                    return null;
                },
                15000,
                100,
            );
            await waitFor(
                'o retrato do shell',
                () => {
                    for (const frame of receivedAfter(shellMark)) {
                        const body = frame.body ?? {};
                        if (body.op === 'grid' && body.console === opened.console && body.grid?.columns > 0) return body;
                    }
                    return null;
                },
                15000,
                100,
            );
            note('o painel Terminal abriu o shell do servidor em retratos pelo socket');
        } else {
            await waitFor(
                'a explicação de que o shell está desligado',
                () => {
                    for (const frame of receivedAfter(shellMark)) {
                        const body = frame.body ?? {};
                        if (body.op === 'error' && String(body.message).includes('--shell')) return body;
                    }
                    return null;
                },
                15000,
                100,
            );
            note('o painel Terminal pediu o shell e recebeu a explicação de que falta --shell');
        }
        await screenshot(cdp, path.join(artifacts, '06-terminal.png'));

        // 4b. Um plot no Octave (zplot.m) chega à página como imagem e abre a janela Figures.
        let plotOpened = null;
        for (const point of SCREEN.fileRowsSecond) {
            const sentMark = wsSent.length;
            const readMark = wsFrames.length;
            await clickFileRow(cdp, point);
            try {
                const request = await waitFor(
                    `o pedido de leitura de ${FILE.plotName} (${point.x},${point.y})`,
                    () => findSent(sentAfter(sentMark), 'read'),
                    900,
                    100,
                );
                const opened = await waitFor(
                    `o conteúdo de ${FILE.plotName}`,
                    () => {
                        const event = findEvent(receivedAfter(readMark), 'read');
                        return event && event.id === request.id ? event : null;
                    },
                    5000,
                );
                if (opened.body.content !== FILE.plot) continue;
                plotOpened = point;
                break;
            } catch {
                // Ponto fora da linha de zplot.m: tenta o próximo.
            }
        }
        if (!plotOpened) {
            throw new Error(
                `não abri ${FILE.plotName} pelo painel Files; ajuste app/tests/web/ui.mjs (SCREEN.fileRowsSecond)`,
            );
        }
        note(`${FILE.plotName} aberto pelo clique em (${plotOpened.x},${plotOpened.y})`);
        await focusEditor(cdp, SCREEN.editor);
        await sleep(SCREEN.stepMs);
        const plotMark = wsFrames.length;
        await run(cdp);
        let plotDone;
        try {
            plotDone = await waitFor(
                'o fim da execução do plot',
                () => receivedAfter(plotMark).find((frame) => frame.body?.ExecDone),
                SCREEN.kernelTimeoutMs,
                200,
            );
        } catch (error) {
            throw new Error(`${error.message}\núltimos frames do plot:\n${frameText(plotMark).slice(-1600)}`);
        }
        if (plotDone.body.ExecDone.result.Err) {
            throw new Error(`o Octave recusou o plot: ${plotDone.body.ExecDone.result.Err}`);
        }
        if (plotDone.body.ExecDone.result.Ok.error) {
            const error = plotDone.body.ExecDone.result.Ok.error;
            throw new Error(`erro do Octave no plot: ${error.ename}: ${error.evalue}`);
        }
        const plotImage = receivedAfter(plotMark)
            .map((frame) => frame.body?.Iopub)
            .find((event) => {
                const data = event?.content?.data;
                return data && (data['image/png'] || data['image/svg+xml']);
            });
        if (!plotImage) {
            throw new Error(
                `o plot não devolveu imagem; frames do plot:\n${frameText(plotMark).slice(-1600)}`,
            );
        }
        const plotMime = plotImage.content.data['image/png'] ? 'image/png' : 'image/svg+xml';
        const plotBytes = plotImage.content.data[plotMime];
        const plotExt = plotMime === 'image/png' ? 'png' : 'svg';
        await writeFile(
            path.join(artifacts, `05-figura-octave.${plotExt}`),
            plotMime === 'image/png' ? Buffer.from(plotBytes, 'base64') : plotBytes,
        );
        await sleep(SCREEN.stepMs * 3);
        await screenshot(cdp, path.join(artifacts, '05-figura.png'));
        note(`plot do Octave chegou como ${plotMime} e abriu a janela Figures`);

        // 4c. Exportar pela janela Figures: PNG e PDF baixam pelo navegador.
        // O botão Save As fica no grupo FILE do ribbon; o menu abre por baixo dele.
        // (.fig fica desligado para imagens do código: não há modelo para guardar.)
        const saveAs = { x: 385, y: 196 };
        await cdp.click(saveAs.x, saveAs.y);
        await sleep(SCREEN.stepMs * 2);
        await screenshot(cdp, path.join(artifacts, '06-menu.png'));
        await cdp.click(400, 280);
        const pngDownload = await waitDownload('figure1.png');
        const expectedPng = Buffer.from(plotBytes, 'base64');
        if (pngDownload.total !== expectedPng.length) {
            throw new Error(
                `o PNG baixado tem ${pngDownload.total} bytes; a imagem do Octave tem ${expectedPng.length}`,
            );
        }

        await cdp.click(saveAs.x, saveAs.y);
        await sleep(SCREEN.stepMs * 2);
        await cdp.click(400, 307);
        const pdfDownload = await waitDownload('figure1.pdf');
        if (!(pdfDownload.total > 1000)) {
            throw new Error(`o PDF baixado ficou com ${pdfDownload.total} bytes`);
        }
        await screenshot(cdp, path.join(artifacts, '07-exportado.png'));
        note('PNG e PDF da Figure 1 baixaram pelo navegador');

        // 5. Recarregar: a página volta do zero e pede ambiente e pasta de novo.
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
        if (errors.length > reloadErrors) {
            throw new Error(`erro no console depois de recarregar:\n${errors.slice(reloadErrors).join('\n')}`);
        }
        note('página recarregada; ambiente e pasta pedidos de novo pela própria interface');
        await sleep(SCREEN.stepMs);
        await screenshot(cdp, path.join(artifacts, '07-recarregada.png'));

        // 6. Seletor de arquivos do navegador: Abrir pelo egui. Um arquivo novo, primeiro da
        //    lista e ainda sem aba: a primeira seta seleciona-o e Enter faz o pedido `read`.
        // as abas restauradas não pedem nova leitura; por isso o alvo é um arquivo ainda não aberto
        await writeFile(path.join(project, 'aaa.m'), 'a = 1\n');
        const pickerSent = wsSent.length;
        const pickerReceived = wsFrames.length;
        // Com o kernel restaurado o teclado volta no Command Window, que fica com os atalhos.
        await focusEditor(cdp, SCREEN.editor);
        await sleep(SCREEN.stepMs);
        await openDialog(cdp);
        await waitFor(
            'o seletor de Abrir pedir a pasta',
            () => findSent(sentAfter(pickerSent), 'list_dir'),
            15000,
        );
        await sleep(200);
        const pickerList = sentAfter(pickerSent).filter((frame) => frame.body?.op === 'list_dir').pop();
        await waitFor(
            'a lista da pasta no seletor de Abrir',
            () => receivedAfter(pickerReceived).find((frame) => frame.id === pickerList.id && frame.body?.event === 'listed'),
            15000,
        );
        await sleep(400);
        await arrowDown(cdp);
        await sleep(200);
        await pressEnter(cdp);
        const pickedRead = await waitFor(
            'a leitura do arquivo escolhido no seletor',
            () => findSent(sentAfter(pickerSent), 'read'),
            15000,
        );
        if (pickedRead.body.path !== 'aaa.m') {
            throw new Error(`o seletor abriu ${JSON.stringify(pickedRead.body)}; esperava aaa.m`);
        }
        await waitFor(
            'o conteúdo do arquivo escolhido',
            () => {
                const event = findEvent(receivedAfter(pickerReceived), 'read');
                return event && event.id === pickedRead.id ? event : null;
            },
            15000,
        );
        note('Abrir pelo seletor do egui leu aaa.m do projeto');
        await screenshot(cdp, path.join(artifacts, '06-abrir-seletor.png'));

        // 7. Salvar como pelo seletor: novo script, nome novo e Enter gravam no projeto.
        const saveSent = wsSent.length;
        const saveReceived = wsFrames.length;
        await newScript(cdp);
        await sleep(SCREEN.stepMs);
        // um documento ainda sem caminho não tem a linha do caminho: o texto começa mais acima
        await focusEditor(cdp, { x: SCREEN.editor.x, y: SCREEN.editor.y - 22 });
        await sleep(100);
        await typeIntoEditor(cdp, 'novo = 1');
        await sleep(SCREEN.stepMs);
        await save(cdp);
        await waitFor(
            'o seletor de Salvar como pedir a pasta',
            () => findSent(sentAfter(saveSent), 'list_dir'),
            15000,
        );
        await sleep(200);
        const saveList = sentAfter(saveSent).filter((frame) => frame.body?.op === 'list_dir').pop();
        await waitFor(
            'a lista da pasta no seletor de Salvar como',
            () => receivedAfter(saveReceived).find((frame) => frame.id === saveList.id && frame.body?.event === 'listed'),
            15000,
        );
        await sleep(400);
        await clearEditor(cdp, 16);
        await typeIntoEditor(cdp, 'novo.m');
        await sleep(150);
        await pressEnter(cdp);
        const savedAs = await waitFor(
            'a gravação do Salvar como',
            () => findSent(sentAfter(saveSent), 'write'),
            15000,
        );
        if (savedAs.body.path !== 'novo.m' || savedAs.body.content !== 'novo = 1') {
            throw new Error(`Salvar como pediu ${JSON.stringify(savedAs.body)}`);
        }
        await waitFor(
            'a confirmação do Salvar como',
            () => {
                const event = findEvent(receivedAfter(saveReceived), 'written');
                return event && event.id === savedAs.id ? event : null;
            },
            15000,
        );
        const saved = await readFile(path.join(project, 'novo.m'), 'utf8');
        if (saved !== 'novo = 1') {
            throw new Error(`Salvar como não gravou novo.m: ${JSON.stringify(saved)}`);
        }
        note('Salvar como pelo seletor do egui gravou novo.m no projeto');
        await screenshot(cdp, path.join(artifacts, '07-salvar-como.png'));

        // 8. Baixar: o ícone da barra de endereço pede /api/download ao servidor.
        await clickFileRow(cdp, SCREEN.fileRows[0]);
        await sleep(SCREEN.stepMs);
        const downloadMark = responses.length;
        await cdp.click(SCREEN.download.x, SCREEN.download.y);
        const download = await waitFor(
            'o download do arquivo',
            () => responses.slice(downloadMark).find((item) => item.url.includes('/api/download') && item.status === 200),
            15000,
        );
        const downloadedName = new URL(download.url).searchParams.get('path');
        if (!downloadedName) throw new Error(`o download não tem caminho: ${download.url}`);
        const downloadedBody = await responseBody(cdp, download.id).catch(() => null);
        const downloadedExpected = await readFile(path.join(project, downloadedName), 'utf8');
        if (downloadedBody !== null && downloadedBody !== downloadedExpected) {
            throw new Error(`o download de ${downloadedName} veio diferente do disco`);
        }
        note(`o ícone Baixar pediu ${downloadedName} ao servidor (200)`);
        await screenshot(cdp, path.join(artifacts, '08-baixar.png'));

        // 9. Enviar: escolhe um arquivo de fora da pasta e o servidor o grava no projeto.
        const uploadName = 'enviado-do-navegador.txt';
        const uploadBody = 'conteudo vindo de fora\n';
        const uploadMark = responses.length;
        await cdp.click(SCREEN.upload.x, SCREEN.upload.y);
        await waitFor(
            'o input de envio de arquivo aparecer',
            async () => (await cdp.querySelector('#matcraft-upload')) !== 0,
            10000,
        );
        // Entrega o arquivo como o seletor do sistema faria: um File no input e o evento change.
        await cdp.send('Runtime.evaluate', {
            expression: `(() => {
                const input = document.getElementById('matcraft-upload');
                if (!input) return 'sem input';
                const transfer = new DataTransfer();
                transfer.items.add(new File([${JSON.stringify(uploadBody)}], ${JSON.stringify(uploadName)}, { type: 'text/plain' }));
                input.files = transfer.files;
                input.dispatchEvent(new Event('change', { bubbles: true }));
                return input.files.length;
            })()`,
            returnByValue: true,
        });
        await waitFor(
            'o envio do arquivo ao servidor',
            () => responses.slice(uploadMark).find((item) => item.url.includes('/api/upload') && item.status === 200),
            20000,
        );
        const uploaded = await readFile(path.join(project, uploadName), 'utf8');
        if (uploaded !== uploadBody) {
            throw new Error(`o upload não gravou ${uploadName}: ${JSON.stringify(uploaded)}`);
        }
        note('Enviar arquivo de fora da pasta gravou o conteúdo no projeto');
        await screenshot(cdp, path.join(artifacts, '09-enviar.png'));

        // 10. Portões do servidor: origem externa 403 e sem credencial 401.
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
        if (downloadEvents.length) console.error(`downloads: ${downloadEvents.join(', ')}`);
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
