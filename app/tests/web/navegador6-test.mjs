// SPDX-License-Identifier: AGPL-3.0-or-later
// Fase 6: o que é próprio do navegador. Verifica, no Chrome sem janela:
//   - título da aba, ícone e escala em tela de alta densidade;
//   - acentos no editor e no Command Window (texto e composição/teclas mortas);
//   - área de transferência de texto e o aviso quando o navegador recusa;
//   - atalhos que o navegador reserva e as alternativas da interface;
//   - aviso ao fechar a página com alterações não salvas;
//   - envio de arquivo sem substituir um existente sem perguntar;
//   - `git` executado no servidor e "Abrir no sistema" escondido com explicação.
// Recebe do run.sh: URL com ?session=, porta do DevTools, pasta do projeto e artefatos.

import { execFileSync } from 'node:child_process';
import { readFile } from 'node:fs/promises';
import path from 'node:path';

import { connect, screenshot, sleep, waitFor } from './cdp.mjs';
import {
    FILE,
    SCREEN,
    clearEditor,
    clickFileRow,
    focusEditor,
    run,
    save,
} from './ui.mjs';

const [url, portText, project, artifacts] = process.argv.slice(2);
if (!url || !portText || !project || !artifacts) {
    console.error('uso: node navegador6-test.mjs <url> <porta-devtools> <pasta-do-projeto> <artefatos>');
    process.exit(2);
}

const port = Number(portText);
const parsedUrl = new URL(url);
const token = parsedUrl.searchParams.get('session');
if (!token) throw new Error('a URL do servidor não tem ?session=');
const origin = parsedUrl.origin;

const errors = [];
const responses = [];
const wsFrames = [];
const wsSent = [];
const dialogs = [];
const logs = [];
let sequence = 0;

const note = (text) => console.log(`[ok] ${text}`);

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
const inputText = (frame) => {
    const bytes = frame?.body?.request?.bytes;
    return Array.isArray(bytes) ? Buffer.from(bytes).toString('utf8') : '';
};

async function evaluate(cdp, expression, awaitPromise = false) {
    const result = await cdp.send('Runtime.evaluate', {
        expression,
        returnByValue: true,
        awaitPromise,
    });
    if (result.exceptionDetails) {
        throw new Error(result.exceptionDetails.exception?.description || result.exceptionDetails.text);
    }
    return result.result?.value;
}

/// Espera por uma caixa de diálogo do navegador (confirm/alert) e responde.
async function answerDialog(cdp, accept, timeoutMs = 5000) {
    const dialog = await waitFor(
        `uma caixa de diálogo do navegador (${accept ? 'aceitar' : 'cancelar'})`,
        () => dialogs.shift(),
        timeoutMs,
        50,
    );
    await cdp.send('Page.handleJavaScriptDialog', { accept });
    return dialog;
}

/// Abre o seletor da página (via ícone Enviar) e entrega um arquivo ao input escondido.
async function uploadFile(cdp, name, content) {
    await cdp.click(SCREEN.upload.x, SCREEN.upload.y);
    await waitFor(
        'o input de envio de arquivo aparecer',
        async () => (await cdp.querySelector('#matcraft-upload')) !== 0,
        10000,
    );
    await cdp.send('Runtime.evaluate', {
        expression: `(() => {
            const input = document.getElementById('matcraft-upload');
            if (!input) return 'sem input';
            const transfer = new DataTransfer();
            transfer.items.add(new File([${JSON.stringify(content)}], ${JSON.stringify(name)}, { type: 'text/plain' }));
            input.files = transfer.files;
            input.dispatchEvent(new Event('change', { bubbles: true }));
            return input.files.length;
        })()`,
        returnByValue: true,
    });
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
            // O 409 do envio é esperado: é a pergunta antes de substituir.
            if ((entry.url || '').includes('/api/upload') && /409/.test(entry.text || '')) return;
            errors.push(`log: ${(entry.text || entry.url || '').slice(0, 400)}`);
        });
        cdp.on('Page.javascriptDialogOpening', (params) => {
            dialogs.push(params);
        });
        cdp.on('Network.responseReceived', (params) => {
            responses.push({
                id: params.requestId,
                url: params.response.url,
                status: params.response.status,
                at: ++sequence,
            });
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
        await cdp.send('Browser.grantPermissions', {
            origin,
            permissions: ['clipboardReadWrite', 'clipboardSanitizedWrite'],
        });

        // 1. Título da aba e ícone.
        await cdp.send('Page.navigate', { url });
        await waitFor(
            'a interface pedir o ambiente',
            () => findSent(sentAfter(0), 'environment'),
            SCREEN.bootTimeoutMs,
        );
        await waitFor(
            'a lista da pasta voltar',
            () => findEvent(receivedAfter(0), 'listed'),
            SCREEN.bootTimeoutMs,
        );
        const environment = await waitFor(
            'o ambiente com as capacidades do servidor',
            () => receivedAfter(0).find((frame) => frame.body?.event === 'environment'),
            SCREEN.bootTimeoutMs,
        );
        const caps = environment.body.capabilities || {};
        if (caps.open_external !== false || caps.native_dialogs !== false) {
            throw new Error(`o navegador devia esconder abrir-no-sistema e diálogos nativos: ${JSON.stringify(caps)}`);
        }
        note('capacidades do navegador: abrir no sistema e diálogos nativos desligados com explicação');
        const initialTitle = await waitFor(
            'o título da aba ser do MATCraft',
            async () => {
                const title = await evaluate(cdp, 'document.title');
                return title.includes('MATCraft') ? title : null;
            },
            10000,
        );
        if (!/^MATCraft$| — MATCraft$/.test(initialTitle)) {
            throw new Error(`o título da aba ficou estranho: ${initialTitle}`);
        }
        note(`título inicial da aba: ${initialTitle}`);
        const icon = await evaluate(
            cdp,
            `(() => { const link = document.querySelector('link[rel="icon"]'); return link ? link.href : ''; })()`,
        );
        if (!String(icon).startsWith('data:image/svg+xml')) {
            throw new Error(`o ícone da aba não é o SVG embutido: ${icon}`);
        }
        await screenshot(cdp, path.join(artifacts, '01-titulo-icone.png'));
        note('título da aba e ícone (SVG embutido) presentes');

        // 2. Abre o arquivo do projeto; o título passa a nomear o documento.
        let openPoint = null;
        let readRequest = null;
        for (const point of SCREEN.fileRows) {
            const mark = wsSent.length;
            const frameMark = wsFrames.length;
            await clickFileRow(cdp, point);
            try {
                readRequest = await waitFor(
                    `a leitura de ${FILE.name} (${point.x},${point.y})`,
                    () => findSent(sentAfter(mark), 'read'),
                    900,
                    100,
                );
                openPoint = point;
                await waitFor(
                    'o conteúdo do arquivo aberto',
                    () => {
                        const event = findEvent(receivedAfter(frameMark), 'read');
                        return event && event.id === readRequest.id ? event : null;
                    },
                    10000,
                );
                break;
            } catch {
                // Ponto fora da linha: tenta o próximo.
            }
        }
        if (!openPoint) throw new Error('não abri o arquivo pelo painel Files');
        await waitFor(
            'o título da aba com o nome do arquivo',
            async () => (await evaluate(cdp, 'document.title')).includes(FILE.name),
            10000,
        );
        note(`título da aba mostra ${FILE.name}`);

        // 3. Acentos no editor: primeiro pelo texto simples, depois pela composição
        //    (o caminho das teclas mortas do navegador).
        const accented = 'acentos = "áéíóú çãõ"';
        let typedPoint = null;
        let writeRequest = null;
        let writeFrameMark = 0;
        for (const point of SCREEN.editorPoints) {
            await focusEditor(cdp, point);
            await sleep(400);
            await clearEditor(cdp);
            await sleep(100);
            await cdp.send('Input.insertText', { text: accented });
            await sleep(SCREEN.stepMs);
            const mark = wsSent.length;
            const frameMark = wsFrames.length;
            await save(cdp);
            let request = null;
            try {
                request = await waitFor(
                    `a gravação do texto com acentos (${point.x},${point.y})`,
                    () => findSent(sentAfter(mark), 'write'),
                    5000,
                );
            } catch {
                continue;
            }
            if (request.body.content !== accented) continue;
            writeRequest = request;
            writeFrameMark = frameMark;
            typedPoint = point;
            break;
        }
        if (!writeRequest) {
            throw new Error('os acentos não chegaram ao editor');
        }
        await waitFor(
            'a confirmação da gravação com acentos',
            () => {
                const event = findEvent(receivedAfter(writeFrameMark), 'written');
                return event && event.id === writeRequest.id ? event : null;
            },
            15000,
        );
        const disk = await readFile(path.join(project, FILE.name), 'utf8');
        if (disk !== accented) throw new Error(`o disco não recebeu os acentos: ${JSON.stringify(disk)}`);
        note('editor aceitou e gravou áéíóú çãõ');

        // Composição (teclas mortas): o agente de texto do eframe recebe o commit.
        await focusEditor(cdp, typedPoint);
        await sleep(300);
        await clearEditor(cdp);
        await sleep(100);
        await cdp.send('Input.imeSetComposition', { text: '´', selectionStart: 1, selectionEnd: 1 });
        await cdp.send('Input.imeSetComposition', { text: 'é', selectionStart: 1, selectionEnd: 1 });
        await cdp.send('Input.insertText', { text: 'é' });
        await sleep(SCREEN.stepMs);
        const composedMark = wsSent.length;
        const composedFrames = wsFrames.length;
        await save(cdp);
        let composed;
        try {
            composed = await waitFor(
                'a gravação da tecla morta (´ + e = é)',
                () => {
                    const frame = findSent(sentAfter(composedMark), 'write');
                    return frame && frame.body.content === 'é' ? frame : null;
                },
                10000,
            );
        } catch (error) {
            const writes = sentAfter(composedMark).filter((frame) => frame.body?.op === 'write').map((frame) => frame.body.content);
            throw new Error(`${error.message}; gravações depois do Ctrl+S: ${JSON.stringify(writes)}`);
        }
        await waitFor(
            'a confirmação da gravação da tecla morta',
            () => {
                const event = findEvent(receivedAfter(composedFrames), 'written');
                return event && event.id === composed.id ? event : null;
            },
            15000,
        );
        note('tecla morta no editor: ´ + e virou é e foi gravado');

        // 4. Aviso ao fechar: o texto digitado (antes de salvar) liga o `beforeunload`.
        await focusEditor(cdp, typedPoint);
        await sleep(200);
        await clearEditor(cdp);
        await sleep(100);
        await cdp.send('Input.insertText', { text: 'nao_salvo = 1' });
        await sleep(SCREEN.stepMs);
        await waitFor(
            'o título marcar alterações não salvas',
            async () => (await evaluate(cdp, 'document.title')).includes('*'),
            10000,
        );
        const guarded = await evaluate(
            cdp,
            `(() => { const event = new Event('beforeunload', { cancelable: true }); window.dispatchEvent(event); return event.defaultPrevented; })()`,
        );
        if (!guarded) throw new Error('o beforeunload não foi cancelado com alterações não salvas');
        const savedFrames = wsFrames.length;
        const savedMark = wsSent.length;
        await save(cdp);
        let savedRequest;
        try {
            savedRequest = await waitFor(
                'a gravação antes de desligar o aviso',
                () => {
                    const frame = findSent(sentAfter(savedMark), 'write');
                    return frame && frame.body.content === 'nao_salvo = 1' ? frame : null;
                },
                15000,
            );
        } catch (error) {
            const writes = sentAfter(savedMark).filter((frame) => frame.body?.op === 'write').map((frame) => frame.body.content);
            throw new Error(`${error.message}; gravações: ${JSON.stringify(writes)}; título: ${await evaluate(cdp, 'document.title')}`);
        }
        await waitFor(
            'a confirmação da gravação antes de desligar o aviso',
            () => {
                const event = findEvent(receivedAfter(savedFrames), 'written');
                return event && event.id === savedRequest.id ? event : null;
            },
            15000,
        );
        await sleep(SCREEN.stepMs);
        await waitFor(
            'o título sem a marca de alterações',
            async () => !(await evaluate(cdp, 'document.title')).includes('*'),
            10000,
        );
        const released = await evaluate(
            cdp,
            `(() => { const event = new Event('beforeunload', { cancelable: true }); window.dispatchEvent(event); return event.defaultPrevented; })()`,
        );
        if (released) throw new Error('o beforeunload continuou cancelado depois de salvar');
        note('aviso ao fechar liga com alterações não salvas e desliga depois de salvar');

        // 5. Área de transferência de texto: Ctrl+C no editor grava o texto.
        await focusEditor(cdp, typedPoint);
        await sleep(200);
        await cdp.keyChord({ key: 'a', code: 'KeyA', vk: 65, modifiers: 2 });
        await sleep(100);
        await cdp.keyChord({ key: 'c', code: 'KeyC', vk: 67, modifiers: 2 });
        const copied = await waitFor(
            'o texto na área de transferência',
            async () => {
                const text = await evaluate(cdp, 'navigator.clipboard.readText()', true);
                return text === 'nao_salvo = 1' ? text : null;
            },
            10000,
        );
        if (copied !== 'nao_salvo = 1') throw new Error('o Ctrl+C não copiou o texto do editor');
        note('Ctrl+C copiou o texto do editor para a área de transferência');

        // A recusa do navegador vira aviso na tela.
        await evaluate(
            cdp,
            `(() => { window.__mcWriteText = navigator.clipboard.writeText.bind(navigator.clipboard);
                navigator.clipboard.writeText = () => Promise.reject(new Error('recusado pelo teste'));
                return true; })()`,
        );
        // O `alert` abre dentro do evento de cópia: o próprio keyDown fica à espera da resposta.
        const copyKey = cdp
            .keyChord({ key: 'c', code: 'KeyC', vk: 67, modifiers: 2 })
            .catch(() => {});
        const refusal = await answerDialog(cdp, true, 10000);
        await copyKey;
        if (!String(refusal.message).includes('área de transferência')) {
            throw new Error(`o aviso da prancheta não explicou a recusa: ${refusal.message}`);
        }
        await evaluate(
            cdp,
            `(() => { navigator.clipboard.writeText = window.__mcWriteText; return true; })()`,
        );
        note('a recusa da área de transferência mostrou o aviso do navegador');

        // 6. Acentos no Command Window (o terminal do servidor).
        const consoleMark = wsFrames.length;
        await focusEditor(cdp, typedPoint);
        await sleep(200);
        await run(cdp);
        await waitFor(
            'a execução que abre o Command Window',
            () => receivedAfter(consoleMark).find((frame) => frame.body?.ExecDone),
            SCREEN.kernelTimeoutMs,
            200,
        );
        let consolePoint = null;
        let typed = null;
        for (const point of SCREEN.consolePoints) {
            const mark = wsSent.length;
            await cdp.click(point.x, point.y);
            await sleep(400);
            await cdp.send('Input.insertText', { text: 'áéç' });
            try {
                typed = await waitFor(
                    `o texto acentuado no terminal (${point.x},${point.y})`,
                    () => {
                        const text = sentAfter(mark)
                            .filter((frame) => frame.body?.op === 'terminal')
                            .map(inputText)
                            .join('');
                        return text.includes('áéç') ? text : null;
                    },
                    2000,
                    100,
                );
                consolePoint = point;
                break;
            } catch {
                // Ponto fora do terminal: tenta o próximo.
            }
        }
        if (!typed) throw new Error('o Command Window não recebeu o texto acentuado');
        note(`Command Window recebeu áéç em bytes UTF-8 (clique em ${consolePoint.x},${consolePoint.y})`);
        await screenshot(cdp, path.join(artifacts, '02-acentos.png'));

        // 7. Atalhos reservados: F5 executa em vez de recarregar; Ctrl+Alt+T abre o terminal.
        await focusEditor(cdp, typedPoint);
        await sleep(200);
        const f5Mark = wsSent.length;
        await cdp.keyChord({ key: 'F5', code: 'F5', vk: 116 });
        await waitFor(
            'o F5 executar o script',
            () => sentAfter(f5Mark).find((frame) => frame.body?.op === 'execute'),
            10000,
        );
        const navigations = await evaluate(cdp, 'performance.getEntriesByType("navigation").length');
        if (navigations !== 1) throw new Error(`o F5 recarregou a página (${navigations} navegações)`);
        note('F5 executou o script sem recarregar a página');

        const altTMark = wsSent.length;
        await cdp.keyChord({ key: 't', code: 'KeyT', vk: 84, modifiers: 3 });
        await waitFor(
            'o Ctrl+Alt+T abrir o Terminal',
            () => sentAfter(altTMark).find((frame) => frame.body?.op === 'shell'),
            10000,
        );
        note('Ctrl+Alt+T abriu o Terminal (alternativa ao Ctrl+T do navegador)');

        // Ctrl+Alt+N cria um script e Ctrl+Alt+W fecha-o, sem tocar nos atalhos do navegador.
        await cdp.keyChord({ key: 'n', code: 'KeyN', vk: 78, modifiers: 3 });
        await waitFor(
            'o Ctrl+Alt+N criar um script',
            async () => (await evaluate(cdp, 'document.title')).startsWith('untitled'),
            10000,
        );
        await cdp.keyChord({ key: 'w', code: 'KeyW', vk: 87, modifiers: 3 });
        await waitFor(
            'o Ctrl+Alt+W fechar o script',
            async () => (await evaluate(cdp, 'document.title')).includes(FILE.name),
            10000,
        );
        note('Ctrl+Alt+N e Ctrl+Alt+W abrem e fecham um script');

        // 8. Área de transferência de imagem: o "Copy Figure" da janela Figures.
        let plotPoint = null;
        for (const point of SCREEN.fileRowsSecond) {
            const mark = wsSent.length;
            const frameMark = wsFrames.length;
            await clickFileRow(cdp, point);
            try {
                const request = await waitFor(
                    `a leitura de ${FILE.plotName} (${point.x},${point.y})`,
                    () => findSent(sentAfter(mark), 'read'),
                    900,
                    100,
                );
                const opened = await waitFor(
                    `o conteúdo de ${FILE.plotName}`,
                    () => {
                        const event = findEvent(receivedAfter(frameMark), 'read');
                        return event && event.id === request.id ? event : null;
                    },
                    5000,
                );
                if (opened.body.content !== FILE.plot) continue;
                plotPoint = point;
                break;
            } catch {
                // Ponto fora da linha de zplot.m: tenta o próximo.
            }
        }
        if (!plotPoint) throw new Error('não abri zplot.m para uma Figure');
        await focusEditor(cdp, SCREEN.editor);
        await sleep(SCREEN.stepMs);
        const plotMark = wsFrames.length;
        await run(cdp);
        const plotDone = await waitFor(
            'o fim da execução do plot',
            () => receivedAfter(plotMark).find((frame) => frame.body?.ExecDone),
            SCREEN.kernelTimeoutMs,
            200,
        );
        if (plotDone.body.ExecDone.result?.Err) {
            throw new Error(`o Octave recusou o plot: ${plotDone.body.ExecDone.result.Err}`);
        }
        await waitFor(
            'a imagem da Figure',
            () => receivedAfter(plotMark).find((frame) => {
                const data = frame.body?.Iopub?.content?.data;
                return data && (data['image/png'] || data['image/svg+xml']);
            }),
            SCREEN.kernelTimeoutMs,
            200,
        );
        await sleep(SCREEN.stepMs * 3);
        await cdp.click(430, 160); // Copy Figure na faixa FILE da janela Figures
        const imageTypes = await waitFor(
            'a imagem na área de transferência',
            async () => {
                const types = await evaluate(
                    cdp,
                    `(async () => { const items = await navigator.clipboard.read(); return items.flatMap((item) => item.types); })()`,
                    true,
                );
                return types.includes('image/png') ? types : null;
            },
            15000,
        );
        note(`Copy Figure pôs ${imageTypes.join(', ')} na área de transferência`);
        await screenshot(cdp, path.join(artifacts, '04-figura.png'));

        // 9. Envio de arquivo: um existente só é substituído depois de perguntar.
        const uploadName = 'ja-existe.txt';
        let mark = responses.length;
        await uploadFile(cdp, uploadName, 'primeiro\n');
        await waitFor(
            'o primeiro envio',
            () => responses.slice(mark).find((item) => item.url.includes('/api/upload') && item.status === 200),
            20000,
        );
        if ((await readFile(path.join(project, uploadName), 'utf8')) !== 'primeiro\n') {
            throw new Error('o primeiro envio não gravou o arquivo');
        }
        mark = responses.length;
        await uploadFile(cdp, uploadName, 'segundo\n');
        const confirm = await answerDialog(cdp, true, 15000);
        if (!String(confirm.message).includes(uploadName)) {
            throw new Error(`a pergunta do envio não nomeou ${uploadName}: ${confirm.message}`);
        }
        await waitFor(
            'o segundo envio com overwrite',
            () => responses.slice(mark).find((item) => item.url.includes('overwrite=true') && item.status === 200),
            20000,
        );
        if ((await readFile(path.join(project, uploadName), 'utf8')) !== 'segundo\n') {
            throw new Error('o envio confirmado não substituiu o arquivo');
        }
        mark = responses.length;
        await uploadFile(cdp, uploadName, 'terceiro\n');
        await answerDialog(cdp, false, 15000);
        await sleep(800);
        if ((await readFile(path.join(project, uploadName), 'utf8')) !== 'segundo\n') {
            throw new Error('o envio cancelado substituiu o arquivo');
        }
        if (responses.slice(mark).some((item) => item.url.includes('overwrite=true'))) {
            throw new Error('o envio cancelado tentou substituir o arquivo');
        }
        note('envio pergunta antes de substituir; cancelar preserva o arquivo');

        // 10. `git` corre no servidor. O projeto temporário passa a ser um repositório e o
        //     menu Source Control pede o estado pela plataforma (não há processo na página).
        execFileSync('git', ['init', '-q'], { cwd: project });
        const gitSentMark = wsSent.length;
        const gitFrameMark = wsFrames.length;
        await cdp.rightClick(120, SCREEN.fileRows[0].y);
        await sleep(400);
        await cdp.click(200, 356); // Source Control
        await sleep(400);
        await cdp.click(360, 356); // Git Status
        const gitRequest = await waitFor(
            'o pedido de git para o servidor',
            () => sentAfter(gitSentMark).find((frame) => frame.body?.op === 'git'),
            10000,
        );
        if (!(gitRequest.body.args || []).includes('status')) {
            throw new Error(`o pedido de git não é o status: ${JSON.stringify(gitRequest.body)}`);
        }
        const gitEvent = await waitFor(
            'a resposta do git vinda do servidor',
            () => receivedAfter(gitFrameMark).find((frame) => frame.body?.event === 'git'),
            15000,
        );
        note(`Git Status executou no servidor (${JSON.stringify(gitEvent.body.output).slice(0, 60)}…)`);

        // 11. Escala em tela de alta densidade: a página recarregada abre com o canvas
        //     no dobro de pixels por ponto, sem mudar o tamanho em pontos da interface.
        await cdp.send('Emulation.setDeviceMetricsOverride', {
            ...SCREEN.viewport,
            deviceScaleFactor: 2,
        });
        const densityMark = wsFrames.length;
        await cdp.send('Page.reload', { ignoreCache: true });
        await waitFor(
            'a pasta voltar na página de alta densidade',
            () => findEvent(receivedAfter(densityMark), 'listed'),
            SCREEN.bootTimeoutMs,
        );
        await sleep(1000);
        const density = await evaluate(
            cdp,
            `(() => { const canvas = document.querySelector('#matcraft'); return { dpr: window.devicePixelRatio, width: canvas.width, height: canvas.height, css: canvas.getBoundingClientRect().width, cssHeight: canvas.getBoundingClientRect().height }; })()`,
        );
        if (Math.abs(density.dpr - 2) > 0.1 || Math.abs(density.width / density.css - 2) > 0.1 || Math.abs(density.height / density.cssHeight - 2) > 0.1) {
            throw new Error(`a tela de alta densidade não escalou o canvas: ${JSON.stringify(density)}`);
        }
        await screenshot(cdp, path.join(artifacts, '05-alta-densidade.png'));
        note(`tela de alta densidade: devicePixelRatio ${density.dpr}, canvas ${density.width}×${density.height} para ${density.css}×${density.cssHeight} CSS`);

        await screenshot(cdp, path.join(artifacts, '06-fim.png'));

        if (errors.length) {
            throw new Error(`erro no console do navegador:\n${JSON.stringify(errors, null, 1)}`);
        }
        note('sem erro no console do navegador');
        console.log('TESTE DE NAVEGADOR (NAVEGADOR6): PASSOU');
    } catch (error) {
        if (cdp) {
            try {
                await screenshot(cdp, path.join(artifacts, '99-falha.png'));
            } catch {
                // Sem captura se o Chrome já tiver saído.
            }
        }
        console.error(`FALHOU: ${error.message}`);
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
