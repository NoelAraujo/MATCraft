// SPDX-License-Identifier: AGPL-3.0-or-later
// Figuras da fase 5 no navegador: janelas soltas, figuras do kernel (SVG) e o desenho interno,
// exportação SVG/PNG/.fig e abertura de um .fig salvo. Roda num servidor e pasta próprios.
//
// A tela do egui é um canvas opaco: além das capturas, o teste lê o resumo que a interface
// publica em `canvas[data-matcraft-state]` (só no alvo web) e intercepta os Blobs de download.

import { mkdir, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { inflateSync } from 'node:zlib';

import { connect, screenshot, sleep, waitFor } from './cdp.mjs';
import { SCREEN, clearEditor, run, typeIntoEditor } from './ui.mjs';

const [url, portText, project, artifacts] = process.argv.slice(2);
if (!url || !portText || !project || !artifacts) {
    console.error('uso: node figuras-test.mjs <url> <porta-devtools> <pasta-do-projeto> <artefatos>');
    process.exit(2);
}

const port = Number(portText);
const parsedUrl = new URL(url);
const origin = parsedUrl.origin;

const errors = [];
const logs = [];
const wsFrames = [];
const wsSent = [];
let sequence = 0;

const note = (text) => console.log(`[ok] ${text}`);
const sentAfter = (mark) => wsSent.slice(mark).map(parseFrame).filter(Boolean);
const receivedAfter = (mark) => wsFrames.slice(mark).map(parseFrame).filter(Boolean);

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

// ── PNG mínimo (8 bits, RGB/RGBA) para conferir o que a captura mostra ──────────────
function decodePng(buffer) {
    if (buffer.readUInt32BE(0) !== 0x89504e47) throw new Error('a captura não é um PNG');
    let pos = 8;
    let width = 0;
    let height = 0;
    let colorType = 0;
    const idat = [];
    while (pos < buffer.length) {
        const length = buffer.readUInt32BE(pos);
        const type = buffer.toString('ascii', pos + 4, pos + 8);
        const data = buffer.subarray(pos + 8, pos + 8 + length);
        pos += 12 + length;
        if (type === 'IHDR') {
            width = data.readUInt32BE(0);
            height = data.readUInt32BE(4);
            if (data[8] !== 8 || (data[9] !== 2 && data[9] !== 6)) {
                throw new Error(`PNG inesperado: profundidade ${data[8]}, cor ${data[9]}`);
            }
            colorType = data[9];
        } else if (type === 'IDAT') {
            idat.push(data);
        } else if (type === 'IEND') {
            break;
        }
    }
    const raw = inflateSync(Buffer.concat(idat));
    const bpp = colorType === 6 ? 4 : 3;
    const stride = width * bpp;
    const pixels = Buffer.alloc(width * height * bpp);
    let previous = Buffer.alloc(stride);
    for (let y = 0; y < height; y++) {
        const filter = raw[y * (stride + 1)];
        const line = raw.subarray(y * (stride + 1) + 1, (y + 1) * (stride + 1));
        const current = Buffer.alloc(stride);
        for (let x = 0; x < stride; x++) {
            const left = x >= bpp ? current[x - bpp] : 0;
            const up = previous[x];
            const upLeft = x >= bpp ? previous[x - bpp] : 0;
            let value = line[x];
            if (filter === 1) value = (value + left) & 255;
            else if (filter === 2) value = (value + up) & 255;
            else if (filter === 3) value = (value + ((left + up) >> 1)) & 255;
            else if (filter === 4) {
                const p = left + up - upLeft;
                const pa = Math.abs(p - left);
                const pb = Math.abs(p - up);
                const pc = Math.abs(p - upLeft);
                const predictor = pa <= pb && pa <= pc ? left : pb <= pc ? up : upLeft;
                value = (value + predictor) & 255;
            } else if (filter !== 0) {
                throw new Error(`filtro PNG ${filter} não suportado`);
            }
            current[x] = value;
        }
        current.copy(pixels, y * stride);
        previous = current;
    }
    return {
        width,
        height,
        pixel(x, y) {
            const index = (y * width + x) * bpp;
            return [pixels[index], pixels[index + 1], pixels[index + 2]];
        },
        /// Caixa e quantidade de pixels exatamente desta cor (tolerância por canal).
        colorBox([r, g, b], tolerance = 4) {
            let count = 0;
            let box = null;
            for (let y = 0; y < height; y++) {
                for (let x = 0; x < width; x++) {
                    const [pr, pg, pb] = this.pixel(x, y);
                    if (Math.abs(pr - r) <= tolerance && Math.abs(pg - g) <= tolerance && Math.abs(pb - b) <= tolerance) {
                        count++;
                        box = box ? [Math.min(box[0], x), Math.min(box[1], y), Math.max(box[2], x), Math.max(box[3], y)] : [x, y, x, y];
                    }
                }
            }
            return { count, box };
        },
    };
}

async function capture(cdp, file) {
    const result = await cdp.send('Page.captureScreenshot', { format: 'png' });
    const bytes = Buffer.from(result.data, 'base64');
    if (file) await writeFile(file, bytes);
    return decodePng(bytes);
}

// ── Estado publicado pela interface no canvas ─────────────────────────────────────
async function uiState(cdp) {
    const result = await cdp.send('Runtime.evaluate', {
        expression: "document.getElementById('matcraft')?.getAttribute('data-matcraft-state') || ''",
        returnByValue: true,
    });
    const text = result.result?.value;
    return text ? JSON.parse(text) : null;
}

async function waitState(cdp, label, predicate, timeoutMs = 15000) {
    let last = null;
    try {
        return await waitFor(
            label,
            async () => {
                last = await uiState(cdp);
                return last && predicate(last) ? last : null;
            },
            timeoutMs,
            100,
        );
    } catch (error) {
        throw new Error(`${error.message}\nestado atual: ${JSON.stringify(last)?.slice(0, 1200)}`);
    }
}

// ── Downloads: o app monta um Blob e clica num link; aqui o conteúdo é guardado ────
const DOWNLOAD_HOOK = `(() => {
    if (window.__matcraftDownloads) return;
    window.__matcraftDownloads = [];
    const blobs = new Map();
    const create = URL.createObjectURL.bind(URL);
    URL.createObjectURL = function (blob) {
        const url = create(blob);
        const record = { name: '', type: blob.type || '', size: blob.size || 0, data: null, url };
        blobs.set(url, record);
        window.__matcraftDownloads.push(record);
        try {
            const reader = new FileReader();
            reader.onload = () => { record.data = reader.result; };
            reader.readAsDataURL(blob);
        } catch (error) {
            record.error = String(error);
        }
        return url;
    };
    const click = HTMLAnchorElement.prototype.click;
    HTMLAnchorElement.prototype.click = function () {
        const record = blobs.get(this.href);
        if (record) record.name = this.download || '';
        return click.call(this);
    };
})();`;

async function downloads(cdp) {
    const result = await cdp.send('Runtime.evaluate', {
        expression: 'window.__matcraftDownloads || []',
        returnByValue: true,
    });
    return result.result?.value || [];
}

async function waitDownload(cdp, mark, name, timeoutMs = 20000) {
    return waitFor(
        `o download ${name}`,
        async () => {
            const list = await downloads(cdp);
            return list.slice(mark).find((item) => item.name === name && typeof item.data === 'string') || null;
        },
        timeoutMs,
        100,
    );
}

function dataUrlBytes(dataUrl) {
    return Buffer.from(dataUrl.slice(dataUrl.indexOf(',') + 1), 'base64');
}

// ── Ações na janela Figures: a posição vem da cor da barra de abas ───────────────
async function figureGeometry(cdp, label) {
    const image = await capture(cdp);
    const { count, box } = image.colorBox([21, 111, 198], 2);
    if (!box || count < 500) {
        throw new Error(`a janela Figures não apareceu (${label}): ${count} pixels da barra de abas`);
    }
    const [left, top] = box;
    return {
        left,
        top,
        tabsY: top + 14,
        ribbonY: top + 67,
        tab: (index) => left + 105 * index + 52,
        saveAs: { x: left + 34, y: top + 67 },
        // itens do menu Save As, medidos a partir do fundo do botão (74 px de altura + 30 do início do ribbon)
        menu: (index) => ({ x: left + 22, y: top + 118 + [0, 32, 56, 88, 112][index] }),
    };
}

async function openSaveMenu(cdp, geometry) {
    const before = await uiState(cdp);
    if (before?.save_menu) return;
    await cdp.click(geometry.saveAs.x, geometry.saveAs.y);
    await waitState(cdp, 'o menu Save As', (state) => state.save_menu === true, 5000);
}

// Teclas sem Shift para o mapa do Chrome sem janela.
const KEYS = {
    enter: { key: 'Enter', code: 'Enter', vk: 13 },
    tab: { key: 'Tab', code: 'Tab', vk: 9 },
};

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
            if (params.type === 'error' || params.type === 'assert') errors.push(`console.${params.type}: ${text.slice(0, 400)}`);
        });
        cdp.on('Log.entryAdded', (params) => {
            if (params.entry.level === 'error' && !(params.entry.url || '').includes('favicon')) {
                errors.push(`log: ${(params.entry.text || '').slice(0, 400)}`);
            }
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
        await cdp.send('Page.addScriptToEvaluateOnNewDocument', { source: 'window.__matcraftTest = true;' });
        await cdp.send('Page.addScriptToEvaluateOnNewDocument', { source: DOWNLOAD_HOOK });

        const scriptName = 'figuras.py';
        const script = `import math
from IPython.display import display, SVG

sinal = [math.sin(i / 4.0) for i in range(32)]
matriz = [[math.cos(r + c / 3.0) for c in range(10)] for r in range(6)]

_pontos = " ".join(f"{10 + i * 9},{150 - 60 * math.sin(i / 3.0):.1f}" for i in range(33))
display(SVG(f"""<svg xmlns="http://www.w3.org/2000/svg" width="360" height="200" viewBox="0 0 360 200">
<rect width="360" height="200" fill="#ffffff"/>
<rect x="8" y="8" width="80" height="40" fill="#ff00ff"/>
<polyline points="{_pontos}" fill="none" stroke="#0072bd" stroke-width="3"/>
<circle cx="300" cy="160" r="20" fill="#00a000"/>
</svg>"""))
print("figuras prontas:", len(sinal), "e", len(matriz), "x", len(matriz[0]))
`;
        await writeFile(path.join(project, scriptName), script);

        // 1. A pasta tem o script novo e ele abre pelo painel Files.
        await cdp.send('Page.navigate', { url });
        const listed = await waitFor(
            'a lista da pasta',
            () => receivedAfter(0).map((frame) => frame.body).find((body) => body?.event === 'listed'),
            30000,
        );
        const names = (listed.entries || []).map((entry) => entry.name);
        if (!names.includes(scriptName)) throw new Error(`a lista não tem ${scriptName}: ${JSON.stringify(names)}`);
        const readMark = wsSent.length;
        await cdp.click(SCREEN.fileRows[0].x, SCREEN.fileRows[0].y);
        const read = await waitFor(
            'a leitura de figuras.py',
            () => sentAfter(readMark).find((frame) => frame.body?.op === 'read' && frame.body?.path === scriptName),
            10000,
        );
        await waitFor('o conteúdo de figuras.py', () => receivedAfter(0).find((frame) => frame.body?.event === 'read' && frame.id === read.id), 10000);
        note(`${scriptName} aberto pelo painel Files`);

        // 2. Script solto: a aba vira uma janela do egui; depois Dock devolve ao centro.
        await cdp.rightClick(345, 200);
        await sleep(250);
        await cdp.click(380, 431);
        await waitState(cdp, 'o script solto', (state) => (state.undocked || []).includes('figuras.py'), 5000);
        await sleep(300);
        await capture(cdp, path.join(artifacts, '17-script-solto.png'));
        note('script solto abriu como janela do egui na página');
        await cdp.click(360, 226);
        await waitState(cdp, 'o script de volta ao centro', (state) => (state.undocked || []).length === 0, 5000);
        note('Dock devolveu o script ao centro');

        // 3. Executar no kernel Python: o SVG do kernel vira uma figura.
        const runMark = wsFrames.length;
        await run(cdp);
        const svgFrame = await waitFor(
            'o SVG do kernel Python',
            () => receivedAfter(runMark).map((frame) => frame.body?.Iopub).find((event) => event?.content?.data?.['image/svg+xml']) || null,
            90000,
            200,
        );
        const svgBytes = Buffer.from(svgFrame.content.data['image/svg+xml'], 'utf8');
        await writeFile(path.join(artifacts, '10-kernel.svg'), svgBytes);
        const withSvg = await waitState(
            cdp,
            'a figura SVG na janela Figures',
            (state) => state.figures.some((figure) => figure.svg_len > 0 && figure.has_png),
            30000,
        );
        note(`SVG do kernel Python (${svgBytes.length} bytes) virou a Figure ${withSvg.figures.find((figure) => figure.svg_len > 0).number}`);

        // 4. A imagem foi rasterizada e aparece na tela: o magenta do SVG tem de estar lá.
        await sleep(400);
        const figureShot = await capture(cdp, path.join(artifacts, '11-svg-na-tela.png'));
        const magenta = figureShot.colorBox([255, 0, 255], 8);
        if (magenta.count < 200) throw new Error(`o SVG não apareceu na tela: ${magenta.count} pixels magenta`);
        note(`SVG desenhado na página (${magenta.count} pixels magenta)`);

        // 5. Exportar SVG pela janela Figures e comparar com o SVG que veio do kernel.
        let geometry = await figureGeometry(cdp, 'exportar SVG');
        const svgMark = (await downloads(cdp)).length;
        await openSaveMenu(cdp, geometry);
        await capture(cdp, path.join(artifacts, '11b-menu-svg.png'));
        const menuState = await uiState(cdp);
        await cdp.click(geometry.menu(4).x, geometry.menu(4).y);
        await sleep(400);
        console.log(`[debug] downloads após Export to SVG: ${JSON.stringify((await downloads(cdp)).slice(svgMark).map((item) => ({ name: item.name, type: item.type, size: item.size, data: typeof item.data })))}`);
        console.log(`[debug] menu aberto=${menuState?.save_menu} figura=${JSON.stringify(menuState?.figures?.find((figure) => figure.svg_len > 0))}`);
        const svgDownload = await waitDownload(cdp, svgMark, 'figure1.svg');
        const exportedSvg = dataUrlBytes(svgDownload.data);
        if (exportedSvg.toString() !== svgBytes.toString()) {
            throw new Error(`o SVG exportado difere do SVG do kernel (${exportedSvg.length} × ${svgBytes.length} bytes)`);
        }
        note(`Export to SVG baixou o mesmo SVG do kernel (${exportedSvg.length} bytes)`);

        // 6. Plotar a variável pelo desenho interno (menu da variável no Workspace).
        await waitState(
            cdp,
            'as variáveis no Workspace',
            (state) => (state.vars || []).includes('sinal') && (state.vars || []).includes('matriz'),
            90000,
        );
        await cdp.click(100, 517);
        await waitState(cdp, 'a variável sinal selecionada', (state) => state.var_sel === 'sinal', 5000);
        let internal = null;
        let capturedMenu = false;
        for (const itemY of [597, 600, 594, 590, 604, 588, 606]) {
            await cdp.rightClick(100, 517);
            await sleep(150);
            if (!capturedMenu) {
                await capture(cdp, path.join(artifacts, '12a-menu-variavel.png'));
                capturedMenu = true;
            }
            await cdp.click(160, itemY);
            await sleep(200);
            console.log(`[debug] item ${itemY}: ${JSON.stringify((await uiState(cdp))?.figures?.map((figure) => ({ number: figure.number, external: figure.external, renderer: figure.renderer })))}`);
            try {
                await waitState(
                    cdp,
                    'o desenho interno no menu da variável',
                    (state) => state.figures.some((figure) => !figure.external && figure.renderer.includes('interno')),
                    5000,
                );
                internal = (await uiState(cdp)).figures.find((figure) => !figure.external && figure.renderer.includes('interno'));
                break;
            } catch {
                await cdp.keyChord({ key: 'Escape', code: 'Escape', vk: 27 });
                await sleep(100);
            }
        }
        if (!internal) throw new Error('não abri o desenho interno pelo menu da variável no Workspace');
        note(`variável sinal desenhada pelo renderizador interno (Figure ${internal.number})`);
        geometry = await figureGeometry(cdp, 'figura interna');
        await capture(cdp, path.join(artifacts, '12-desenho-interno.png'));

        // 7. Exportar PNG da figura interna (captura do canvas) e conferir a cor do traço.
        const pngMark = (await downloads(cdp)).length;
        await openSaveMenu(cdp, geometry);
        await cdp.click(geometry.menu(1).x, geometry.menu(1).y);
        const pngDownload = await waitDownload(cdp, pngMark, `figure${internal.number}.png`);
        const exportedPng = dataUrlBytes(pngDownload.data);
        await writeFile(path.join(artifacts, '13-interno.png'), exportedPng);
        const pngImage = decodePng(exportedPng);
        const blue = pngImage.colorBox([0, 114, 189], 90);
        if (blue.count < 100) throw new Error(`o PNG do desenho interno não tem o traço azul (${blue.count} pixels)`);
        note(`Export to PNG capturou o desenho interno (${pngImage.width}×${pngImage.height}, ${blue.count} pixels do traço)`);

        // 8. Save As FIG e abrir o .fig salvo de novo pelo painel Files.
        const figMark = (await downloads(cdp)).length;
        await openSaveMenu(cdp, geometry);
        await cdp.click(geometry.menu(0).x, geometry.menu(0).y);
        const figDownload = await waitDownload(cdp, figMark, `figure${internal.number}.fig`);
        const figBytes = dataUrlBytes(figDownload.data);
        await writeFile(path.join(artifacts, '14-figura.fig'), figBytes);
        const saved = JSON.parse(figBytes.toString('utf8'));
        if (saved.format !== 'matcraft-figure' || saved.var !== 'sinal') {
            throw new Error(`o .fig não guardou a figura de sinal: ${JSON.stringify(saved).slice(0, 200)}`);
        }
        await writeFile(path.join(project, 'salva.fig'), figBytes);
        // a lista do navegador não relê o disco: Refrescar no menu do cabeçalho do painel Files
        let refreshed = false;
        for (const y of [236, 240, 244, 248, 252, 232, 256]) {
            const mark = wsSent.length;
            await cdp.rightClick(120, 176);
            await sleep(150);
            await cdp.click(160, y);
            try {
                await waitFor('a lista depois do Refresh', () => sentAfter(mark).find((frame) => frame.body?.op === 'list_dir'), 1500, 100);
                refreshed = true;
                break;
            } catch {
                // ponto fora do Refresh: abre de novo
            }
        }
        if (!refreshed) throw new Error('não consegui Refrescar a lista do painel Files');
        const refreshedList = await waitFor(
            'o salva.fig na lista',
            () => receivedAfter(0).map((frame) => frame.body).filter((body) => body?.event === 'listed').some((body) => (body.entries || []).some((entry) => entry.name === 'salva.fig')),
            15000,
        );
        const beforeOpen = await uiState(cdp);
        await cdp.click(120, 238);
        const openedFig = await waitState(
            cdp,
            'o .fig salvo aberto',
            (state) => state.figures.length > beforeOpen.figures.length && state.figures.some((figure) => figure.var === 'sinal'),
            15000,
        );
        note(`salva.fig aberto de novo: ${openedFig.figures.filter((figure) => figure.var === 'sinal').length} figura(s) de sinal`);

        // 9. Painel solto (Workspace) e Find Files.
        let detached = false;
        let detachedMenu = false;
        for (const y of [452, 456, 448, 460, 464]) {
            await cdp.rightClick(120, y);
            await sleep(180);
            if (!detachedMenu) {
                await capture(cdp, path.join(artifacts, '16a-menu-painel.png'));
                detachedMenu = true;
            }
            await cdp.click(160, y + 16);
            const now = await uiState(cdp);
            console.log(`[debug] painel ${y}: ${JSON.stringify(now?.detached)}`);
            if ((now?.detached || []).includes('Workspace')) { detached = true; break; }
            await cdp.keyChord({ key: 'Escape', code: 'Escape', vk: 27 });
        }
        if (!detached) throw new Error('não abri o painel Workspace solto');
        await sleep(300);
        await capture(cdp, path.join(artifacts, '16-painel-solto.png'));
        note('painel Workspace solto abriu como janela do egui na página');

        // Find Files: HOME → Find Files, busca de verdade e depois o painel solto.
        await cdp.click(40, 15);
        await sleep(250);
        let findOpen = false;
        for (const x of [228, 230, 226, 234, 240]) {
            await cdp.click(x, 70);
            const now = await uiState(cdp);
            if (now?.find_open) { findOpen = true; break; }
        }
        if (!findOpen) throw new Error('não abri o painel Find Files');
        await sleep(300);
        const searchMark = wsSent.length;
        await cdp.click(150, 205);
        await typeIntoEditor(cdp, 'sinal');
        await cdp.keyChord(KEYS.enter);
        const searchRequest = await waitFor(
            'o pedido de busca ao servidor',
            () => sentAfter(searchMark).find((frame) => frame.body?.op === 'search'),
            15000,
        );
        if (searchRequest.body.query !== 'sinal') throw new Error(`a busca pediu ${JSON.stringify(searchRequest.body.query)}`);
        const searchHits = await waitFor(
            'os resultados da busca',
            () => receivedAfter(0).find((frame) => frame.body?.event === 'search_results' && frame.body?.token === searchRequest.body.token) || null,
            20000,
        );
        if (!(searchHits.body.hits || []).some((hit) => hit.path === 'figuras.py')) {
            throw new Error(`a busca não achou figuras.py: ${JSON.stringify(searchHits.body.hits)}`);
        }
        note('Find Files buscou "sinal" no servidor e achou figuras.py');
        // soltar o painel de busca pelo menu do cabeçalho
        let findFloating = false;
        for (const y of [170, 174, 178, 166, 182]) {
            await cdp.rightClick(120, y);
            await sleep(180);
            await cdp.click(160, y + 16);
            const now = await uiState(cdp);
            if (now?.find_floating) { findFloating = true; break; }
            await cdp.keyChord({ key: 'Escape', code: 'Escape', vk: 27 });
        }
        if (!findFloating) throw new Error('não abri o painel Find Files solto');
        await sleep(300);
        await capture(cdp, path.join(artifacts, '18-busca-solta.png'));
        note('Find Files solto abriu como janela do egui na página');

        // 10. Basic Fitting e Data Statistics como janelas dentro da página. Data Statistics
        //    abre primeiro: a janela dela (y=220) não tapa os botões do ribbon (y=196).
        geometry = await figureGeometry(cdp, 'ajuste e estatística');
        await cdp.click(geometry.tab(2), geometry.tabsY);
        await sleep(200);
        let stats = false;
        for (const x of [geometry.left + 90, geometry.left + 100, geometry.left + 110, geometry.left + 120]) {
            await cdp.click(x, geometry.ribbonY);
            const now = await uiState(cdp);
            if (now?.stats_open) { stats = true; break; }
        }
        if (!stats) throw new Error('o botão Data Statistics não abriu a janela');
        let fitting = false;
        for (const x of [geometry.left + 34, geometry.left + 44, geometry.left + 54]) {
            await cdp.click(x, geometry.ribbonY);
            const now = await uiState(cdp);
            if (now?.fitting_open) { fitting = true; break; }
        }
        if (!fitting) throw new Error('o botão Basic Fitting não abriu a janela');
        await sleep(300);
        await capture(cdp, path.join(artifacts, '15-ajuste-estatistica.png'));
        note('Basic Fitting e Data Statistics abriram como janelas do egui na página');
        // Fecha o Basic Fitting (a janela começa em [330,190], o × fica no canto da barra de título):
        // a janela dele taparia a aba do script usada no passo seguinte.
        for (const x of [760, 756, 764, 752, 768, 748]) {
            await cdp.click(x, 200);
            const now = await uiState(cdp);
            if (!now?.fitting_open) break;
        }
        if ((await uiState(cdp))?.fitting_open) throw new Error('não fechei a janela Basic Fitting');

        // 11. Profiler como janela: Run and Time no ribbon HOME, no script Python.
        await cdp.click(40, 15);
        await sleep(250);
        let profiler = false;
        for (const x of [668, 690, 650]) {
            await cdp.click(x, 47);
            const now = await uiState(cdp);
            if (now?.profiler_open) { profiler = true; break; }
        }
        if (!profiler) throw new Error('Run and Time não abriu a janela do Profiler');
        await waitState(cdp, 'o relatório do Profiler', (state) => state.profile_report === true && !state.profile_running, 60000);
        await sleep(300);
        await capture(cdp, path.join(artifacts, '19-profiler.png'));
        note('Profiler abriu como janela do egui na página e recebeu o relatório');

        // 12. O run.sh confere o Octave do servidor no fim; este roteiro usa Python, então deixa
        //     um Octave vivo pela barra de estado (o menu abre para cima, com um item por kernel).
        // A janela do Profiler fecha primeiro. O menu abre para cima: R, Julia, Octave, Python.
        await cdp.click(1182, 98);
        await sleep(400);
        const octaveMark = wsSent.length;
        await cdp.click(80, 737);
        await sleep(600);
        await cdp.click(150, 529);
        await waitFor(
            'o pedido de início do Octave',
            () => sentAfter(octaveMark).find((frame) => frame.body?.op === 'start' && frame.body.name === 'octave'),
            15000,
        );
        await waitFor(
            'o Octave iniciado',
            () => receivedAfter(0).find((frame) => frame.body?.Started?.result?.Ok?.language === 'octave'),
            90000,
            200,
        );
        note('Octave iniciado para a conferência de processos do run.sh');

        // 13. Nada de erro no console.
        if (errors.length) throw new Error(`erro no console do navegador:\n${errors.join('\n')}`);
        note('sem erro no console do navegador');
        console.log('TESTE DE NAVEGADOR (figuras): PASSOU');
    } catch (error) {
        if (cdp) {
            try {
                await screenshot(cdp, path.join(artifacts, '99-falha.png'));
            } catch {
                // o Chrome pode já ter saído
            }
        }
        console.error(`FALHOU: ${error.message}`);
        console.error(`diagnóstico: enviados=${wsSent.length} recebidos=${wsFrames.length}`);
        if (cdp) {
            try {
                console.error(`downloads: ${JSON.stringify((await downloads(cdp)).map((item) => ({ name: item.name, type: item.type, size: item.size, data: typeof item.data })))}`);
                console.error(`estado: ${JSON.stringify(await uiState(cdp))?.slice(0, 1200)}`);
            } catch {
                // o Chrome pode já ter saído
            }
        }
        if (logs.length) console.error(`console do navegador:\n${logs.slice(-30).join('\n')}`);
        if (errors.length) console.error(`erros no console do navegador:\n${errors.join('\n')}`);
        process.exitCode = 1;
    } finally {
        if (cdp) {
            try {
                await cdp.send('Browser.close', {}, 5000);
            } catch {
                // o navegador pode fechar antes de responder
            }
            cdp.close();
        }
    }
}

await main();
