// SPDX-License-Identifier: AGPL-3.0-or-later
// Fase 7: os recursos ligados ao kernel, conferidos na interface do desktop dentro do
// navegador. Roda no Chrome sem janela (só protocolo DevTools) e confere o efeito pelos
// pedidos e eventos da sessão WebSocket, além das capturas.
//
// Recebe do run.sh: URL com ?session=, porta do DevTools, pasta do projeto e artefatos.
// Octave é o kernel principal. Python e R são conferidos no essencial; o Julia entra como
// tentativa (no isolamento de HOME só de leitura o launcher dele falha e isso é registrado).

import { mkdir, readFile, unlink, writeFile } from 'node:fs/promises';
import path from 'node:path';

import { connect, screenshot, sleep, waitFor } from './cdp.mjs';
import {
    KEYS,
    SCREEN,
    arrowDown,
    clickFileRow,
    focusEditor,
    openDialog,
    pressEnter,
    run,
    selectAll,
    typeCommand,
    typeIntoEditor,
} from './ui.mjs';

const [url, portText, project, artifacts] = process.argv.slice(2);
if (!url || !portText || !project || !artifacts) {
    console.error('uso: node kernels-test.mjs <url> <porta-devtools> <pasta-do-projeto> <artefatos>');
    process.exit(2);
}

// Coordenadas da interface (janela de 1200×750), junto dos casos desta tarefa.
// A caixa "Search commands" fica no alto à direita; o primeiro item do menu abre logo
// abaixo do campo. O menu de kernels sobe a partir do botão da barra de status.
const GEOM = {
    searchBox: { x: 1050, y: 15 },
    searchFirstItem: { x: 950, y: 43 },
    homeTab: { x: 40, y: 15 },
    runAndTime: { x: 722, y: 49 },
    statusKernel: { x: 80, y: 737 },
    // itens do menu de kernels (4 kernels; cabeçalho de 22 px e itens de 24 px)
    kernelR: { x: 150, y: 481 },
    kernelJulia: { x: 150, y: 505 },
    kernelOctave: { x: 150, y: 529 },
    kernelPython: { x: 150, y: 553 },
    addonsIcon: { x: 17, y: 270 },
    // linha da variável `b` (matriz) no Workspace: cabeçalho em y 443, linhas de 21 px
    workspaceMatrixRow: { x: 120, y: 518 },
    // botão "Importar" do diálogo de variáveis do .mat
    matImportButton: { x: 475, y: 420 },
};

const shots = process.env.MATCRAFT_WEB_SHOTS || artifacts;
const port = Number(portText);
const parsedUrl = new URL(url);
if (!parsedUrl.searchParams.get('session')) throw new Error('a URL do servidor não tem ?session=');

const errors = [];
const logs = [];
const wsFrames = [];
const wsSent = [];
const notes = [];

const parse = (raw) => {
    try {
        return JSON.parse(raw);
    } catch {
        return null;
    }
};
const sent = () => wsSent.map(parse).filter(Boolean);
const received = () => wsFrames.map(parse).filter(Boolean);
const body = (frame) => frame?.body;
const sentAfter = (mark) => wsSent.slice(mark).map(parse).filter(Boolean);
const receivedAfter = (mark) => wsFrames.slice(mark).map(parse).filter(Boolean);
const findSent = (frames, op) => frames.find((frame) => body(frame)?.op === op);
const findEvent = (frames, event) => frames.find((frame) => body(frame)?.event === event || body(frame)?.[event] !== undefined);
const note = (text) => {
    notes.push(text);
    console.log(`[ok] ${text}`);
};

function fail(message) {
    throw new Error(message);
}

// A tela do terminal não está no DOM: reconstrói-se a grade a partir dos retratos
// (`grid`) e das diferenças (`diff`) que o servidor manda pelo socket.
function consoleText() {
    let grid = null;
    for (const frame of received()) {
        const b = frame.body;
        if (!b) continue;
        if (b.op === 'grid' && b.grid) {
            grid = b.grid;
        } else if (b.op === 'diff' && grid && b.diff) {
            const diff = b.diff;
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
        for (let column = 0; column < grid.columns; column++) line += grid.cells[row * grid.columns + column]?.c ?? ' ';
        line = line.replace(/\s+$/, '');
        if (line) lines.push(line);
    }
    return lines.join('\n');
}

function lastLine(text) {
    return (text || '').trimEnd().split('\n').at(-1) ?? '';
}

async function shot(cdp, name) {
    await screenshot(cdp, path.join(shots, name));
}

async function replaceEditor(cdp, text) {
    await focusEditor(cdp, SCREEN.editor);
    await sleep(SCREEN.stepMs);
    await selectAll(cdp);
    await cdp.keyChord(KEYS.backspace);
    await sleep(80);
    await typeIntoEditor(cdp, text);
    await sleep(SCREEN.stepMs);
}

/// Digita um comando na caixa "Search commands" e clica no primeiro item do menu.
async function commandSearch(cdp, text) {
    await cdp.click(GEOM.searchBox.x, GEOM.searchBox.y);
    await sleep(150);
    await selectAll(cdp);
    await cdp.keyChord(KEYS.backspace);
    await cdp.typeText(text);
    await sleep(400);
    await cdp.click(GEOM.searchFirstItem.x, GEOM.searchFirstItem.y);
    await sleep(300);
}

async function doubleClick(cdp, point) {
    // Duas pressões curtas: o egui conta o duplo clique pelo intervalo dos eventos.
    await cdp.click(point.x, point.y);
    await sleep(90);
    await cdp.send('Input.dispatchMouseEvent', {
        type: 'mousePressed', x: point.x, y: point.y, button: 'left', buttons: 1, clickCount: 2,
    });
    await cdp.send('Input.dispatchMouseEvent', {
        type: 'mouseReleased', x: point.x, y: point.y, button: 'left', buttons: 0, clickCount: 2,
    });
}

/// Escolhe `name` no seletor de arquivos que já está aberto. As setas vão até a linha
/// (a primeira seta seleciona o primeiro item da lista do servidor) e Enter confirma.
async function selectInDialog(cdp, name, sentMark, receivedMark) {
    const listRequest = await waitFor(
        'o seletor de arquivos pedir a pasta',
        () => findSent(sentAfter(sentMark), 'list_dir'),
        15000,
    );
    const listed = await waitFor(
        'a lista da pasta no seletor',
        () => receivedAfter(receivedMark).find((frame) => frame.id === listRequest.id && body(frame)?.event === 'listed'),
        15000,
    );
    const entries = body(listed).entries || [];
    const index = entries.findIndex((entry) => entry.name === name);
    if (index < 0) fail(`o seletor não listou ${name}: ${JSON.stringify(entries.map((entry) => entry.name))}`);
    await sleep(400);
    for (let i = 0; i <= index; i++) {
        await arrowDown(cdp);
        await sleep(60);
    }
    await pressEnter(cdp);
}

/// Abre o seletor (Ctrl+O) e escolhe `name`.
async function pickFile(cdp, name) {
    // O teclado pode estar no Command Window (terminal), que engole os atalhos: o foco
    // volta ao editor antes do Ctrl+O.
    await focusEditor(cdp, SCREEN.editor);
    await sleep(150);
    const sentMark = wsSent.length;
    const receivedMark = wsFrames.length;
    await openDialog(cdp);
    await selectInDialog(cdp, name, sentMark, receivedMark);
    return sentMark;
}

async function openFile(cdp, name) {
    const mark = await pickFile(cdp, name);
    const read = await waitFor(
        `a leitura de ${name}`,
        () => findSent(sentAfter(mark), 'read'),
        15000,
    );
    if (read.body.path !== name) fail(`o seletor abriu ${JSON.stringify(read.body)}; esperava ${name}`);
    await waitFor(
        `o conteúdo de ${name}`,
        () => receivedAfter(mark).find((frame) => frame.id === read.id && body(frame)?.event === 'read'),
        15000,
    );
    await sleep(400);
    return read;
}

/// Espera o `ExecDone` de uma execução. Com `runId`, ignora os `ExecDone` de outras
/// execuções (o `cd` que acompanha o início do kernel chega na mesma altura).
async function waitExecDone(mark, label, timeoutMs = SCREEN.kernelTimeoutMs, runId = null) {
    const done = await waitFor(
        label,
        () => receivedAfter(mark).find((frame) => {
            const event = body(frame)?.ExecDone;
            return event && (runId === null || event.run_id === runId);
        }),
        timeoutMs,
        200,
    );
    const result = body(done).ExecDone.result;
    if (result.Err) fail(`${label}: o kernel recusou a execução: ${result.Err}`);
    if (result.Ok.error) fail(`${label}: erro do kernel: ${JSON.stringify(result.Ok.error)}`);
    return result.Ok;
}

/// Acha o pedido `execute` que contém `needle` e devolve o `run_id` dele.
async function executedRun(mark, needle, label, timeoutMs = 15000) {
    const request = await waitFor(
        label,
        () => sentAfter(mark).find((frame) => body(frame)?.op === 'execute' && body(frame).code.includes(needle)),
        timeoutMs,
    );
    return body(request);
}

function workspaceVariables(frame) {
    return body(frame)?.Workspace?.result?.Ok?.variables ?? [];
}

async function waitWorkspace(mark, predicate, label, timeoutMs = 20000) {
    return waitFor(
        label,
        () => {
            const frame = receivedAfter(mark).find((item) => body(item)?.Workspace && predicate(workspaceVariables(item)));
            return frame || null;
        },
        timeoutMs,
        200,
    );
}

async function waitConsolePrompt(predicate, label) {
    return waitFor(
        label,
        () => {
            const text = consoleText();
            return text && predicate(text) ? text : null;
        },
        40000,
        200,
    );
}

async function typeInConsole(cdp, text) {
    await cdp.click(600, 650);
    await sleep(300);
    await typeCommand(cdp, text);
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
            const text = params.args.map((arg) => arg.value ?? arg.description ?? arg.type ?? '').join(' ');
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
        await cdp.send('Emulation.setDeviceMetricsOverride', SCREEN.viewport);
        await cdp.send('Page.bringToFront');
        await cdp.send('Page.navigate', { url });

        // 0. A página abre pela sessão: ambiente, estado, kernels e pasta.
        await waitFor(
            'a pasta do projeto pela sessão',
            () => findEvent(receivedAfter(0), 'listed'),
            SCREEN.bootTimeoutMs,
        );

        // 1. Workspace, prévia e editor de variáveis. Abre teste.m (primeira linha do painel
        //    Files) e executa um script com escalar, matriz e texto no Octave.
        await clickFileRow(cdp, SCREEN.fileRows[0]);
        await waitFor('a leitura de teste.m', () => findSent(sentAfter(0), 'read'), 10000);
        await sleep(400);
        await replaceEditor(cdp, 'a = 42;\nb = magic(3);\nmsg = "oi";\ndisp(a)');
        const workspaceMark = wsFrames.length;
        const sentMark = wsSent.length;
        await run(cdp);
        const firstRun = await executedRun(sentMark, 'magic(3)', 'o pedido do script de variáveis');
        const exec = await waitExecDone(workspaceMark, 'a execução do Workspace', SCREEN.kernelTimeoutMs, firstRun.run_id);
        if (!/42/.test(exec.stdout + (exec.result_text || ''))) {
            fail(`o resultado do script não apareceu: ${JSON.stringify(exec).slice(0, 300)}`);
        }
        const workspace = await waitWorkspace(workspaceMark, (vars) => vars.some((v) => v.name === 'b'), 'o Workspace com b');
        const variables = workspaceVariables(workspace);
        const b = variables.find((v) => v.name === 'b');
        if (!b || JSON.stringify(b.shape) !== '[3,3]' || !/3\s*3/.test(b.summary)) {
            fail(`o Workspace não descreveu b: ${JSON.stringify(variables)}`);
        }
        if (!findSent(sentAfter(sentMark), 'workspace')) fail('a interface não pediu o Workspace depois de executar');
        note(`Workspace mostrou ${variables.map((v) => v.name).join(', ')} (b: ${b.summary})`);

        // Duplo clique numa matriz abre o editor de variável (pedido `slice`).
        const sliceMark = wsSent.length;
        await doubleClick(cdp, GEOM.workspaceMatrixRow);
        const sliceRequest = await waitFor(
            'o editor de variável pedir a matrix b',
            () => sentAfter(sliceMark).find((frame) => body(frame)?.op === 'slice' && body(frame).name === 'b'),
            8000,
        );
        const slice = await waitFor(
            'os valores de b no editor',
            () => receivedAfter(0).find((frame) => body(frame)?.Slice?.name === 'b' && body(frame).Slice.result.Ok),
            15000,
        );
        const values = body(slice).Slice.result.Ok;
        if (JSON.stringify(values.shape) !== '[3,3]' || values.rows.length < 3) {
            fail(`o editor de variável recebeu ${JSON.stringify(values).slice(0, 300)}`);
        }
        if (!sliceRequest) fail('sem pedido de fatia');
        note(`editor de variável abriu b ${values.shape[0]}×${values.shape[1]} pelo duplo clique`);
        // Passar o rato na linha de b mostra a prévia (tipo, tamanho e resumo).
        await cdp.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 120, y: 518 });
        await sleep(700);
        await shot(cdp, '10-workspace-previa.png');
        await shot(cdp, '10-workspace-variavel.png');

        // 2. New Script com Octave ativo cria .m (e não .txt). O estado guardado mostra o nome.
        await focusEditor(cdp, SCREEN.editor);
        await sleep(250);
        const newScriptMark = wsSent.length;
        await cdp.keyChord(KEYS.newScript);
        const newScript = await waitFor(
            'o New Script gravar um documento .m no estado',
            () => {
                for (const frame of sentAfter(newScriptMark)) {
                    const b = body(frame);
                    if (b?.op !== 'write_state') continue;
                    const saved = JSON.parse(b.content);
                    const names = (saved.open_files || []).map((file) => file.name);
                    const m = names.find((name) => name.startsWith('untitled') && name.endsWith('.m'));
                    if (m) return m;
                    const txt = names.find((name) => name.startsWith('untitled') && name.endsWith('.txt'));
                    if (txt) fail(`New Script criou ${txt} em vez de .m`);
                }
                return null;
            },
            10000,
            100,
        );
        note(`New Script com Octave ativo criou ${newScript}`);
        await shot(cdp, '11-new-script.png');

        // 3. Executar seção, até o fim e uma função auxiliar da pasta. O arquivo é criado no
        //    projeto e aberto pelo seletor, como um usuário faria.
        await writeFile(path.join(project, 'dobro.m'), 'function y = dobro(x)\n  y = 2 * x;\nend\n');
        await writeFile(path.join(project, '0-secoes.m'), '%% Usa a função da pasta\nv = 1;\nv = v + dobro(4);\ndisp(v)\n');
        await openFile(cdp, '0-secoes.m');
        const sectionMark = wsFrames.length;
        const sectionSent = wsSent.length;
        await focusEditor(cdp, { x: SCREEN.editor.x, y: SCREEN.editor.y - 22 });
        await sleep(200);
        await cdp.keyChord(KEYS.run); // Ctrl+Enter = Executar seção
        const sectionRequest = await waitFor(
            'o pedido da seção',
            () => sentAfter(sectionSent).find((frame) => body(frame)?.op === 'execute'),
            10000,
        );
        if (!body(sectionRequest).code.includes('dobro(4)')) {
            fail(`a seção enviada não tinha a chamada da função: ${body(sectionRequest).code}`);
        }
        const sectionDone = await waitExecDone(sectionMark, 'a execução da seção', SCREEN.kernelTimeoutMs, body(sectionRequest).run_id);
        if (!/9/.test(sectionDone.stdout + (sectionDone.result_text || ''))) {
            fail(`a função da pasta não devolveu 9: ${JSON.stringify(sectionDone).slice(0, 300)}`);
        }
        const runToEndMark = wsSent.length;
        const runToEndFrames = wsFrames.length;
        await commandSearch(cdp, 'Run to End');
        const toEnd = await executedRun(runToEndMark, 'dobro(4)', 'o pedido do Run to End');
        await waitExecDone(runToEndFrames, 'a execução até o fim', SCREEN.kernelTimeoutMs, toEnd.run_id);
        note('Ctrl+Enter executou a seção e Run to End executou o resto, usando dobro.m da pasta');
        await shot(cdp, '12-secao-funcao.png');

        // 4. Importar dados (csv) pelo seletor: o kernel recebe um `dlmread` e a variável
        //    aparece no Workspace.
        await writeFile(path.join(project, 'dados.csv'), '1,2\n3,4\n');
        const importSent = wsSent.length;
        const importFrames = wsFrames.length;
        await commandSearch(cdp, 'Import Data...');
        await selectInDialog(cdp, 'dados.csv', importSent, importFrames);
        const importRequest = await waitFor(
            'o dlmread do Import Data',
            () => sentAfter(importSent).find((frame) => body(frame)?.op === 'execute' && body(frame).code.includes('dlmread')),
            10000,
        );
        if (!body(importRequest).kernel) fail('o Import Data não escolheu kernel');
        await waitExecDone(importFrames, 'a importação do csv', SCREEN.kernelTimeoutMs, body(importRequest).run_id);
        const imported = await waitWorkspace(importFrames, (vars) => vars.some((v) => v.name.includes('dados')), 'a variável importada');
        const importedVar = workspaceVariables(imported).find((v) => v.name.includes('dados'));
        note(`Import Data leu dados.csv como ${importedVar.name}`);
        await shot(cdp, '13-importar-dados.png');

        // 5. Importar .mat do Octave. O arquivo é criado no próprio kernel; o app lista as
        //    variáveis (`mat_names`) e carrega (`load`) as escolhidas.
        await unlink(path.join(project, 'dados.csv')).catch(() => {});
        await typeInConsole(cdp, "m = [1 2; 3 4]; save('-mat7-binary', 'dados.mat', 'm');");
        await waitFor(
            'o dados.mat no disco',
            async () => {
                try {
                    return (await readFile(path.join(project, 'dados.mat'))).length > 0;
                } catch {
                    return null;
                }
            },
            30000,
            300,
        );
        const clearFrames = wsFrames.length;
        await typeInConsole(cdp, 'clear m');
        await waitFor(
            'o Workspace sem m depois de clear',
            () => {
                const frame = receivedAfter(clearFrames).find((item) => body(item)?.Workspace);
                return frame && !workspaceVariables(frame).some((v) => v.name === 'm') ? frame : null;
            },
            20000,
            200,
        );
        const matSent = wsSent.length;
        const matFrames = wsFrames.length;
        await commandSearch(cdp, 'Import Data...');
        await selectInDialog(cdp, 'dados.mat', matSent, matFrames);
        const matNamesRequest = await waitFor(
            'o pedido whos do .mat',
            () => sentAfter(matSent).find((frame) => body(frame)?.op === 'mat_names'),
            15000,
        );
        if (!body(matNamesRequest).code.includes('whos')) fail('o .mat não foi consultado com whos');
        const matNames = await waitFor(
            'as variáveis do .mat',
            () => receivedAfter(matFrames).find((frame) => body(frame)?.MatNames),
            15000,
        );
        const matListing = body(matNames).MatNames.result.Ok;
        if (typeof matListing !== 'string' || !/^m\tdouble/m.test(matListing)) {
            fail(`a lista do .mat não trouxe m: ${JSON.stringify(body(matNames).MatNames).slice(0, 300)}`);
        }
        await sleep(500);
        await cdp.click(GEOM.matImportButton.x, GEOM.matImportButton.y);
        const loadRequest = await waitFor(
            'o load das variáveis escolhidas',
            () => sentAfter(matSent).find((frame) => body(frame)?.op === 'execute' && /load\s*\(/.test(body(frame).code)),
            15000,
        );
        await waitExecDone(matFrames, 'a carga do .mat', SCREEN.kernelTimeoutMs, body(loadRequest).run_id);
        const matWorkspace = await waitWorkspace(matFrames, (vars) => vars.some((v) => v.name === 'm'), 'a variável m do .mat');
        const m = workspaceVariables(matWorkspace).find((v) => v.name === 'm');
        if (!m || JSON.stringify(m.shape) !== '[2,2]') fail(`m não veio do .mat: ${JSON.stringify(m)}`);
        note('Import .mat listou e carregou m 2×2 do Octave');
        await shot(cdp, '14-importar-mat.png');

        // 6. input() no Octave: o pedido de entrada vira um campo no Command Window e a
        //    resposta volta como pedido `input`.
        await replaceEditor(cdp, "x = input('valor: ');");
        const inputMark = wsFrames.length;
        const inputSent = wsSent.length;
        await run(cdp);
        const firstInputRun = await executedRun(inputSent, "input('valor: ')", 'o pedido de execução do input()');
        const inputRequest = await waitFor(
            'o pedido de entrada do Octave',
            () => receivedAfter(inputMark).find((frame) => body(frame)?.InputRequest),
            20000,
        );
        const input = body(inputRequest).InputRequest;
        if (input.kernel !== 'octave' || input.password !== false || !input.prompt.includes('valor')) {
            fail(`pedido de entrada inesperado: ${JSON.stringify(input)}`);
        }
        await shot(cdp, '15-input-pedido.png');
        await sleep(300);
        await typeIntoEditor(cdp, '5');
        await pressEnter(cdp);
        const answer = await waitFor(
            'a resposta da entrada',
            () => sentAfter(inputSent).find((frame) => body(frame)?.op === 'input'),
            10000,
        );
        if (body(answer).value !== '5') fail(`a resposta foi ${JSON.stringify(body(answer))}`);
        await waitExecDone(inputMark, 'a execução com input()', SCREEN.kernelTimeoutMs, firstInputRun.run_id);
        note('input() do Octave pediu, recebeu 5 e terminou');
        await shot(cdp, '15-input.png');

        // 7. Interromper: uma execução longa termina por Stop/Interrupt.
        await replaceEditor(cdp, 'pause(30); disp(1)');
        const interruptStart = Date.now();
        const interruptMark = wsFrames.length;
        const interruptRunMark = wsSent.length;
        await run(cdp);
        const pauseRun = await executedRun(interruptRunMark, 'pause(30)', 'o pedido do pause(30)');
        await sleep(1800);
        const interruptSent = wsSent.length;
        await commandSearch(cdp, 'Stop / Interrupt Kernel');
        await waitFor(
            'o pedido de interrupção',
            () => sentAfter(interruptSent).find((frame) => body(frame)?.op === 'interrupt' && body(frame).kernel === 'octave'),
            10000,
        );
        await waitExecDone(interruptMark, 'a execução interrompida', 25000, pauseRun.run_id);
        const interruptElapsed = Date.now() - interruptStart;
        if (interruptElapsed > 20000) fail(`a interrupção levou ${interruptElapsed} ms`);
        note(`Stop/Interrupt encerrou pause(30) em ${interruptElapsed} ms`);
        await shot(cdp, '16-interromper.png');

        // 8. Reiniciar, e conferir o Command Window: o console se reabre e responde.
        const restartSent = wsSent.length;
        const restartFrames = wsFrames.length;
        await commandSearch(cdp, 'Restart Kernel');
        await waitFor(
            'o pedido de reinício',
            () => sentAfter(restartSent).find((frame) => body(frame)?.op === 'restart'),
            10000,
        );
        await waitFor(
            'o aviso de kernel reiniciado',
            () => receivedAfter(restartFrames).find((frame) => String(body(frame)?.Info || '').includes('reiniciado')),
            45000,
            200,
        );
        await waitFor(
            'o Command Window reabrir o console depois do reinício',
            () => sentAfter(restartSent).find((frame) => body(frame)?.op === 'open'),
            45000,
        );
        const prompt = await waitConsolePrompt((text) => lastLine(text) === '>>', 'o prompt >> no Command Window');
        if (!prompt.includes('>>')) fail('o prompt não voltou');
        await typeInConsole(cdp, '1+1');
        await waitConsolePrompt((text) => /ans\s*=\s*2/.test(text), 'a resposta 1+1 depois do reinício');
        note('reiniciar reabriu o Command Window e ele respondeu 1+1');
        await shot(cdp, '17-reiniciar.png');

        // 9. Desligar o Octave e trocar de kernel pelo menu da barra de status.
        const stopSent = wsSent.length;
        const stopFrames = wsFrames.length;
        await commandSearch(cdp, 'Shut Down Kernel');
        await waitFor(
            'o pedido de desligar',
            () => sentAfter(stopSent).find((frame) => body(frame)?.op === 'shutdown'),
            10000,
        );
        await waitFor(
            'o evento de kernel encerrado',
            () => receivedAfter(stopFrames).find((frame) => body(frame)?.Stopped?.name === 'octave'),
            30000,
            200,
        );
        note('Shut Down encerrou o Octave');

        const rFrames = wsFrames.length;
        await cdp.click(GEOM.statusKernel.x, GEOM.statusKernel.y);
        await sleep(600);
        await cdp.click(GEOM.kernelR.x, GEOM.kernelR.y);
        const startedR = await waitFor(
            'o kernel R iniciar pela troca',
            () => receivedAfter(rFrames).find((frame) => body(frame)?.Started?.name === 'ir'),
            45000,
            200,
        );
        if (body(startedR).Started.result.Err) fail(`o R não iniciou: ${body(startedR).Started.result.Err}`);
        await waitFor(
            'o console do R abrir depois da troca',
            () => receivedAfter(rFrames).find((frame) => body(frame)?.op === 'opened' && body(frame).kernel === 'ir'),
            30000,
        );
        await waitFor(
            'o retrato do console do R',
            () => receivedAfter(rFrames).find((frame) => body(frame)?.op === 'grid' && (body(frame).grid?.rows ?? 0) > 0),
            30000,
        );
        await sleep(600);
        await typeInConsole(cdp, '1+1');
        await waitConsolePrompt((text) => /\[1\]\s*2/.test(text), 'a resposta do R');
        note('trocar para R abriu o console e o R respondeu 1+1');
        await shot(cdp, '18-trocar-r.png');

        // 10. Trocar para Python pelo script: abrir um .py e executar escolhe o kernel Python.
        await writeFile(path.join(project, '0-pass.py'), "import getpass\np = getpass.getpass('senha: ')\nprint(p)\n");
        const pyFrames = wsFrames.length;
        await openFile(cdp, '0-pass.py');
        await run(cdp);
        await waitFor(
            'o kernel Python iniciar pelo script',
            () => receivedAfter(pyFrames).find((frame) => body(frame)?.Started?.name === 'python3'),
            60000,
            200,
        );

        // 11. Senha: `getpass` pede entrada com password=true e a resposta não aparece na tela.
        const passwordMark = wsFrames.length;
        const passwordSent = wsSent.length;
        const password = await waitFor(
            'o pedido de senha do Python',
            () => receivedAfter(passwordMark).find((frame) => body(frame)?.InputRequest?.password === true),
            45000,
            200,
        );
        const passwordRequest = body(password).InputRequest;
        if (passwordRequest.kernel !== 'python3' || !passwordRequest.prompt.includes('senha')) {
            fail(`pedido de senha inesperado: ${JSON.stringify(passwordRequest)}`);
        }
        await shot(cdp, '19-senha-pedido.png');
        await sleep(300);
        await typeIntoEditor(cdp, 'segredo');
        await pressEnter(cdp);
        const passwordAnswer = await waitFor(
            'o pedido input da senha',
            () => sentAfter(passwordSent).find((frame) => body(frame)?.op === 'input'),
            10000,
        );
        if (body(passwordAnswer).value !== 'segredo') fail(`a senha enviada foi ${JSON.stringify(body(passwordAnswer))}`);
        const passwordDone = await waitFor(
            'o ExecDone do getpass',
            () => receivedAfter(passwordMark).find((frame) => body(frame)?.ExecDone && body(frame).ExecDone.kernel === 'python3'),
            30000,
            200,
        );
        if (body(passwordDone).ExecDone.result.Err) fail(`getpass não terminou: ${body(passwordDone).ExecDone.result.Err}`);
        note('getpass() do Python pediu senha (password=true), recebeu e terminou');
        await shot(cdp, '19-senha.png');

        // 12. Pacotes: o painel Add-Ons pede a lista de pacotes do kernel ativo.
        const addonsSent = wsSent.length;
        await cdp.click(GEOM.addonsIcon.x, GEOM.addonsIcon.y);
        await waitFor(
            'a lista de pacotes do Python',
            () => sentAfter(addonsSent).find((frame) => body(frame)?.op === 'packages' && body(frame).kernel === 'python3'),
            15000,
        );
        const packagesEvent = await waitFor(
            'a resposta dos pacotes',
            () => receivedAfter(0).find((frame) => body(frame)?.Packages?.kernel === 'python3' && body(frame).Packages.result.Ok),
            30000,
            200,
        );
        const packages = body(packagesEvent).Packages.result.Ok;
        if (!Array.isArray(packages) || packages.length === 0) fail(`a lista de pacotes veio vazia: ${JSON.stringify(packages)}`);
        note(`Add-Ons listou ${packages.length} pacotes do Python`);
        await shot(cdp, '20-pacotes.png');

        // 13. Profiler (Run and Time): executa o script com a instrumentação e mostra a janela.
        await writeFile(path.join(project, '0-prof.py'), 'total = 0\nfor i in range(5):\n    total += i\nprint(total)\n');
        await openFile(cdp, '0-prof.py');
        await cdp.click(GEOM.homeTab.x, GEOM.homeTab.y);
        await sleep(400);
        const profileSent = wsSent.length;
        const profileFrames = wsFrames.length;
        await cdp.click(GEOM.runAndTime.x, GEOM.runAndTime.y);
        const profileRequest = await waitFor(
            'o Run and Time enviar o código instrumentado',
            () => sentAfter(profileSent).find((frame) => body(frame)?.op === 'execute' && body(frame).code.includes('__MATCRAFT_PROFILE_BEGIN')),
            15000,
        );
        await waitExecDone(profileFrames, 'a execução do profiler', 60000, body(profileRequest).run_id);
        note('Run and Time instrumentou e executou 0-prof.py');
        await shot(cdp, '21-profiler.png');

        // 14. Julia: no isolamento de HOME só de leitura o launcher falha; registra e segue.
        //     Fora do isolamento a mesma troca deve iniciar e responder.
        // A janela do Profiler cobre o Command Window: fecha-se antes de voltar a digitar.
        await cdp.click(1182, 98);
        await sleep(500);
        const juliaFrames = wsFrames.length;
        await cdp.click(GEOM.statusKernel.x, GEOM.statusKernel.y);
        await sleep(600);
        await cdp.click(GEOM.kernelJulia.x, GEOM.kernelJulia.y);
        let juliaReady = false;
        try {
            const startedJulia = await waitFor(
                'o kernel Julia iniciar',
                () => receivedAfter(juliaFrames).find((frame) => body(frame)?.Started?.name?.startsWith('julia')),
                45000,
                200,
            );
            if (body(startedJulia).Started.result.Err) {
                const reason = body(startedJulia).Started.result.Err;
                if (!/Read-only file system|Could not create lockfile/i.test(reason)) {
                    fail(`o Julia não iniciou: ${reason}`);
                }
                note(`Julia indisponível no isolamento (HOME só de leitura): ${reason.slice(0, 160)}`);
            } else {
                juliaReady = true;
            }
        } catch (error) {
            note(`Julia não iniciou no tempo do teste (isolamento?): ${error.message}`);
        }
        if (juliaReady) {
            await waitConsolePrompt((text) => lastLine(text) === '>>', 'o prompt do Julia');
            await typeInConsole(cdp, '1+1');
            await waitConsolePrompt((text) => /^\s*2\s*$/m.test(text) && lastLine(text) === '>>', 'a resposta do Julia');
            note('Julia respondeu 1+1');
        }

        // 15. Voltar ao Octave (o teste do run.sh exige um Octave na árvore do servidor) e
        //     conferir Set Path e o diagnóstico com um kernel pronto.
        const octaveFrames = wsFrames.length;
        await cdp.click(GEOM.statusKernel.x, GEOM.statusKernel.y);
        await sleep(600);
        await cdp.click(GEOM.kernelOctave.x, GEOM.kernelOctave.y);
        await waitFor(
            'o Octave voltar',
            () => receivedAfter(octaveFrames).find((frame) => body(frame)?.Started?.name === 'octave' && !body(frame).Started.result.Err),
            60000,
            200,
        );
        await waitConsolePrompt((text) => lastLine(text) === '>>', 'o prompt do Octave de volta');

        const pathsSent = wsSent.length;
        await commandSearch(cdp, 'Set Path');
        await waitFor(
            'o pedido de caminhos',
            () => sentAfter(pathsSent).find((frame) => body(frame)?.op === 'paths' && body(frame).kernel === 'octave'),
            15000,
        );
        const pathsEvent = await waitFor(
            'a resposta dos caminhos',
            () => receivedAfter(0).find((frame) => body(frame)?.Paths?.kernel === 'octave' && body(frame).Paths.result.Ok),
            30000,
            200,
        );
        const paths = body(pathsEvent).Paths.result.Ok;
        if (!Array.isArray(paths) || paths.length === 0) fail(`Set Path veio vazio: ${JSON.stringify(paths)}`);
        note(`Set Path devolveu ${paths.length} pastas do Octave`);
        await shot(cdp, '22-set-path.png');

        const diagSent = wsSent.length;
        await commandSearch(cdp, 'Kernel Diagnostics');
        await waitFor(
            'o pedido de diagnóstico',
            () => sentAfter(diagSent).find((frame) => body(frame)?.op === 'diagnose'),
            15000,
        );
        const diagnosis = await waitFor(
            'o relatório de diagnóstico',
            () => receivedAfter(0).find((frame) => body(frame)?.Diagnostics),
            30000,
            200,
        );
        const report = body(diagnosis).Diagnostics;
        const languages = (report.kernels || []).map((kernel) => kernel.language);
        if (!languages.includes('octave') || !languages.includes('python') || !languages.includes('r')) {
            fail(`o diagnóstico não listou os kernels: ${JSON.stringify(languages)}`);
        }
        note(`Diagnóstico listou ${report.kernels.length} kernels (${languages.join(', ')})`);
        await shot(cdp, '23-diagnostico.png');

        if (errors.length) fail(`erro no console do navegador:\n${errors.join('\n')}`);
        note('sem erro no console do navegador');
        console.log(`TESTE DE KERNELS: PASSOU (${notes.length} conferências)`);
    } catch (error) {
        if (cdp) {
            try {
                await shot(cdp, '99-falha.png');
            } catch {
                // Sem captura se o Chrome já tiver saído; a mensagem basta.
            }
        }
        console.error(`FALHOU: ${error.message}`);
        if (error.stack) console.error(error.stack);
        if (notes.length) console.error(`conferências até aqui:\n${notes.join('\n')}`);
        if (logs.length) console.error(`console do navegador:\n${logs.join('\n')}`);
        if (errors.length) console.error(`erros no console do navegador:\n${errors.join('\n')}`);
        if (consoleText()) console.error(`Command Window:\n${consoleText()}`);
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
