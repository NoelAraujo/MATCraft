// SPDX-License-Identifier: AGPL-3.0-or-later
// Cliente mínimo do protocolo DevTools do Chrome, em Node puro (sem npm).
// Usa o WebSocket e o fetch que já vêm no Node 22.

import { writeFile } from 'node:fs/promises';

export const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

/// Repete `check` até devolver algo verdadeiro ou estourar o prazo.
export async function waitFor(label, check, timeoutMs, intervalMs = 100) {
    const deadline = Date.now() + timeoutMs;
    while (Date.now() < deadline) {
        const found = await check();
        if (found) return found;
        await sleep(intervalMs);
    }
    throw new Error(`esperei ${timeoutMs} ms por ${label}`);
}

async function getJson(url) {
    const response = await fetch(url);
    if (!response.ok) throw new Error(`HTTP ${response.status} em ${url}`);
    return response.json();
}

/// Acha a aba de `about:blank` que o Chrome abriu e liga o WebSocket do DevTools.
export async function connect(port, timeoutMs = 20000) {
    const base = `http://127.0.0.1:${port}`;
    const target = await waitFor(
        `a porta DevTools ${base}`,
        async () => {
            try {
                const list = await getJson(`${base}/json/list`);
                return list.find((item) => item.type === 'page' && item.webSocketDebuggerUrl);
            } catch {
                return null;
            }
        },
        timeoutMs,
        200,
    );

    const socket = new WebSocket(target.webSocketDebuggerUrl);
    await new Promise((resolve, reject) => {
        const timer = setTimeout(() => reject(new Error('o WebSocket do DevTools não abriu')), 5000);
        socket.addEventListener(
            'open',
            () => {
                clearTimeout(timer);
                resolve();
            },
            { once: true },
        );
        socket.addEventListener(
            'error',
            () => {
                clearTimeout(timer);
                reject(new Error('falha ao abrir o WebSocket do DevTools'));
            },
            { once: true },
        );
    });
    return new Cdp(socket);
}

/// Teclas que precisam do código físico e de Shift (layout US), como no teclado de verdade.
const PHYSICAL = {
    ' ': { code: 'Space', vk: 32, modifiers: 0 },
    '!': { code: 'Digit1', vk: 49, modifiers: 8 },
    '"': { code: 'Quote', vk: 222, modifiers: 8 },
    '#': { code: 'Digit3', vk: 51, modifiers: 8 },
    '$': { code: 'Digit4', vk: 52, modifiers: 8 },
    '%': { code: 'Digit5', vk: 53, modifiers: 8 },
    '&': { code: 'Digit7', vk: 55, modifiers: 8 },
    "'": { code: 'Quote', vk: 222, modifiers: 0 },
    '(': { code: 'Digit9', vk: 57, modifiers: 8 },
    ')': { code: 'Digit0', vk: 48, modifiers: 8 },
    '*': { code: 'Digit8', vk: 56, modifiers: 8 },
    '+': { code: 'Equal', vk: 187, modifiers: 8 },
    ',': { code: 'Comma', vk: 188, modifiers: 0 },
    '-': { code: 'Minus', vk: 189, modifiers: 0 },
    '.': { code: 'Period', vk: 190, modifiers: 0 },
    '/': { code: 'Slash', vk: 191, modifiers: 0 },
    ':': { code: 'Semicolon', vk: 186, modifiers: 8 },
    ';': { code: 'Semicolon', vk: 186, modifiers: 0 },
    '<': { code: 'Comma', vk: 188, modifiers: 8 },
    '=': { code: 'Equal', vk: 187, modifiers: 0 },
    '>': { code: 'Period', vk: 190, modifiers: 8 },
    '?': { code: 'Slash', vk: 191, modifiers: 8 },
    '[': { code: 'BracketLeft', vk: 219, modifiers: 0 },
    '\\': { code: 'Backslash', vk: 220, modifiers: 0 },
    ']': { code: 'BracketRight', vk: 221, modifiers: 0 },
    '^': { code: 'Digit6', vk: 54, modifiers: 8 },
    '_': { code: 'Minus', vk: 189, modifiers: 8 },
    '`': { code: 'Backquote', vk: 192, modifiers: 0 },
    '{': { code: 'BracketLeft', vk: 219, modifiers: 8 },
    '|': { code: 'Backslash', vk: 220, modifiers: 8 },
    '}': { code: 'BracketRight', vk: 221, modifiers: 8 },
    '~': { code: 'Backquote', vk: 192, modifiers: 8 },
};

class Cdp {
    constructor(socket) {
        this.socket = socket;
        this.nextId = 0;
        this.pending = new Map();
        this.handlers = new Map();
        this.closed = false;
        socket.addEventListener('message', (event) => this.receive(event));
        socket.addEventListener('close', () => {
            this.closed = true;
            for (const { reject, timer } of this.pending.values()) {
                clearTimeout(timer);
                reject(new Error('a conexão DevTools foi encerrada'));
            }
            this.pending.clear();
        });
        socket.addEventListener('error', () => {});
    }

    receive(event) {
        let message;
        try {
            message = JSON.parse(event.data);
        } catch {
            return;
        }
        if (message.id) {
            const waiting = this.pending.get(message.id);
            if (!waiting) return;
            clearTimeout(waiting.timer);
            this.pending.delete(message.id);
            if (message.error) waiting.reject(new Error(message.error.message || 'erro no DevTools'));
            else waiting.resolve(message.result);
            return;
        }
        for (const handler of this.handlers.get(message.method) || []) {
            try {
                handler(message.params);
            } catch {
                // Um erro do próprio teste não pode derrubar a leitura dos eventos.
            }
        }
    }

    on(method, handler) {
        if (!this.handlers.has(method)) this.handlers.set(method, []);
        this.handlers.get(method).push(handler);
    }

    send(method, params = {}, timeoutMs = 30000) {
        if (this.closed) return Promise.reject(new Error(`CDP ${method}: conexão fechada`));
        const id = ++this.nextId;
        return new Promise((resolve, reject) => {
            const timer = setTimeout(() => {
                this.pending.delete(id);
                reject(new Error(`CDP ${method} sem resposta em ${timeoutMs} ms`));
            }, timeoutMs);
            this.pending.set(id, { resolve, reject, timer });
            try {
                this.socket.send(JSON.stringify({ id, method, params }));
            } catch (error) {
                clearTimeout(timer);
                this.pending.delete(id);
                reject(error);
            }
        });
    }

    close() {
        if (!this.closed) this.socket.close();
    }

    async click(x, y) {
        await this.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y });
        await this.send('Input.dispatchMouseEvent', {
            type: 'mousePressed',
            x,
            y,
            button: 'left',
            buttons: 1,
            clickCount: 1,
        });
        await this.send('Input.dispatchMouseEvent', {
            type: 'mouseReleased',
            x,
            y,
            button: 'left',
            buttons: 0,
            clickCount: 1,
        });
    }

    async rightClick(x, y) {
        await this.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y });
        await this.send('Input.dispatchMouseEvent', {
            type: 'mousePressed',
            x,
            y,
            button: 'right',
            buttons: 2,
            clickCount: 1,
        });
        await this.send('Input.dispatchMouseEvent', {
            type: 'mouseReleased',
            x,
            y,
            button: 'right',
            buttons: 0,
            clickCount: 1,
        });
    }

    /// `nodeId` do primeiro elemento que casa com o seletor, ou 0.
    async querySelector(selector) {
        const { root } = await this.send('DOM.getDocument', { depth: 0 });
        const { nodeId } = await this.send('DOM.querySelector', { nodeId: root.nodeId, selector });
        return nodeId || 0;
    }

    /// Coloca arquivos num `<input type="file">` da página, como o seletor do sistema faria.
    async setFileInputFiles(selector, files) {
        const nodeId = await this.querySelector(selector);
        if (!nodeId) throw new Error(`não achei o input ${selector}`);
        await this.send('DOM.setFileInputFiles', { nodeId, files });
    }

    /// Ctrl/Shift/etc. já vêm em `modifiers` (2 = Ctrl no protocolo).
    async keyChord({ key, code, vk, modifiers = 0 }) {
        for (const type of ['keyDown', 'keyUp']) {
            await this.send('Input.dispatchKeyEvent', {
                type,
                key,
                code,
                windowsVirtualKeyCode: vk,
                nativeVirtualKeyCode: vk,
                modifiers,
            });
        }
    }

    /// Texto como se fosse digitado. O egui recebe pelo evento de teclado do canvas.
    /// Os símbolos usam o código da tecla física: o `charCode` de `(` é 40, que o Chrome lê
    /// como seta para baixo, e a tecla era engolida.
    async typeText(text) {
        for (const char of text) {
            if (char === '\n') {
                await this.keyChord({ key: 'Enter', code: 'Enter', vk: 13 });
                continue;
            }
            const key = keyOf(char);
            await this.send('Input.dispatchKeyEvent', {
                type: 'keyDown',
                key: key.key,
                code: key.code,
                text: char,
                unmodifiedText: char,
                windowsVirtualKeyCode: key.vk,
                nativeVirtualKeyCode: key.vk,
                modifiers: key.modifiers,
            });
            await this.send('Input.dispatchKeyEvent', {
                type: 'keyUp',
                key: key.key,
                code: key.code,
                windowsVirtualKeyCode: key.vk,
                nativeVirtualKeyCode: key.vk,
                modifiers: key.modifiers,
            });
        }
    }
}

/// O nome da tecla no mapa do Chrome, com código e código virtual. Sem isso o `.` some.
function keyOf(char) {
    if (char >= 'a' && char <= 'z') {
        const upper = char.toUpperCase();
        return { key: char, code: `Key${upper}`, vk: upper.charCodeAt(0) };
    }
    if (char >= 'A' && char <= 'Z') {
        return { key: char, code: `Key${char}`, vk: char.charCodeAt(0), modifiers: 8 };
    }
    if (char >= '0' && char <= '9') {
        return { key: char, code: `Digit${char}`, vk: char.charCodeAt(0) };
    }
    const punctuation = {
        ' ': { key: ' ', code: 'Space', vk: 32 },
        '.': { key: '.', code: 'Period', vk: 190 },
        ',': { key: ',', code: 'Comma', vk: 188 },
        '=': { key: '=', code: 'Equal', vk: 187 },
        '-': { key: '-', code: 'Minus', vk: 189 },
        '/': { key: '/', code: 'Slash', vk: 191 },
        ';': { key: ';', code: 'Semicolon', vk: 186 },
        ':': { key: ':', code: 'Semicolon', vk: 186, modifiers: 8 },
        '_': { key: '_', code: 'Minus', vk: 189, modifiers: 8 },
        '(': { key: '(', code: 'Digit9', vk: 57, modifiers: 8 },
        ')': { key: ')', code: 'Digit0', vk: 48, modifiers: 8 },
        '*': { key: '*', code: 'Digit8', vk: 56, modifiers: 8 },
        "'": { key: "'", code: 'Quote', vk: 222 },
    };
    return punctuation[char] || { key: char, code: '', vk: char.toUpperCase().charCodeAt(0) };
}

export async function screenshot(cdp, file) {
    const result = await cdp.send('Page.captureScreenshot', { format: 'png' });
    await writeFile(file, Buffer.from(result.data, 'base64'));
}
