// SPDX-License-Identifier: AGPL-3.0-or-later
// Único lugar com a geometria e os gestos da interface do desktop no navegador.
//
// A interface do desktop (`app::MATCraft`) desenha tudo num canvas, por isso o
// teste não consegue ler o texto por DOM: ele clica nas coordenadas e confere o
// efeito pelos pedidos e eventos da sessão WebSocket.
//
// Layout medido na janela de 1200×750: faixas de menu (30), ribbon (100),
// barra de endereço (28) e barra de estado (28) em cima e em baixo; barra de
// ícones (34) e coluna esquerda (300) com Files em cima e Workspace em baixo;
// o editor fica na área central, depois do cabeçalho e das abas.
// Se o layout mudar, ajuste só este arquivo.

import { readFileSync } from 'node:fs';

export const SCREEN = {
    canvas: '#matcraft',
    viewport: { width: 1200, height: 750, deviceScaleFactor: 1, mobile: false },

    // Prazos (ms). O kernel do Octave pode demorar na primeira execução.
    bootTimeoutMs: 30000,
    kernelTimeoutMs: 90000,
    stepMs: 200,

    // Pontos candidatos para a primeira linha do painel Files. A ordem é da
    // posição mais provável para as vizinhas. Clicar fora de uma linha não faz
    // nada; o teste tenta o próximo ponto até ver o pedido `read`.
    fileRows: [217, 210, 224, 203, 231, 196, 238, 189, 245, 182].map((y) => ({ x: 120, y })),

    // Área do Command Window (painel de baixo): o clique dá o teclado ao terminal.
    // O teste tenta os pontos em ordem até um deles mandar o texto ao console.
    consolePoints: [
        { x: 600, y: 650 },
        { x: 400, y: 620 },
        { x: 800, y: 680 },
        { x: 600, y: 560 },
    ],
    // Segunda linha do painel Files: zplot.m vem depois de teste.m.
    fileRowsSecond: [231, 238, 224, 245, 217, 210, 252, 203].map((y) => ({ x: 120, y })),
    // Ícones da barra de endereço: voltar, avançar, subir, procurar pasta, enviar e baixar.
    // A barra fica entre a ribbon e o painel central (y 130..158); cada ícone ocupa 24 px.
    upload: { x: 122, y: 145 },
    download: { x: 148, y: 145 },

    // Área do editor (painel central), na linha do texto. A primeira linha fica
    // logo abaixo da barra do caminho do arquivo; o TextEdit é alto, por isso
    // qualquer ponto desta lista coloca o cursor. O teste tenta-os em ordem.
    editor: { x: 460, y: 250 },
    editorPoints: [
        { x: 460, y: 250 },
        { x: 450, y: 245 },
        { x: 470, y: 255 },
        { x: 500, y: 250 },
        { x: 440, y: 260 },
        { x: 600, y: 260 },
        { x: 600, y: 300 },
    ],
};

export const FILE = {
    name: 'teste.m',
    // Conteúdo inicial copiado de proj/teste.m; abrir deve trazer este texto.
    initial: readFileSync(new URL('./proj/teste.m', import.meta.url), 'utf8'),
    // Texto digitado depois de abrir. Só usa teclas sem Shift para não depender
    // do mapa de teclado do Chrome sem janela. Uma linha evita o Enter.
    edited: 'x = 40',
    // Segundo arquivo, com um plot do Octave; a imagem tem de chegar à página e
    // abrir a janela Figures.
    plotName: 'zplot.m',
    plot: readFileSync(new URL('./proj/zplot.m', import.meta.url), 'utf8'),
    // Saída esperada no Command Window (e no frame do kernel).
    expected: /x\s*=\s*40/,
    // Texto não salvo: recarregar a página tem de trazer este mesmo texto.
    unsaved: 'x = 40\ny = 41',
    // Execução demorada, para derrubar o socket no meio e conferir a reconexão.
    slow: 'pause(3); disp(9)',
};

// Teclas da interface: Ctrl+A seleciona, Backspace apaga, Ctrl+S salva, Ctrl+Enter executa,
// Ctrl+` mostra o painel Terminal e Enter confirma no Command Window.
export const KEYS = {
    selectAll: { key: 'a', code: 'KeyA', vk: 65, modifiers: 2 },
    backspace: { key: 'Backspace', code: 'Backspace', vk: 8 },
    delete: { key: 'Delete', code: 'Delete', vk: 46 },
    enter: { key: 'Enter', code: 'Enter', vk: 13 },
    save: { key: 's', code: 'KeyS', vk: 83, modifiers: 2 },
    newScript: { key: 'n', code: 'KeyN', vk: 78, modifiers: 2 },
    open: { key: 'o', code: 'KeyO', vk: 79, modifiers: 2 },
    run: { key: 'Enter', code: 'Enter', vk: 13, modifiers: 2 },
    toggleTerminal: { key: '`', code: 'Backquote', vk: 192, modifiers: 2 },
    enter: { key: 'Enter', code: 'Enter', vk: 13 },
    arrowDown: { key: 'ArrowDown', code: 'ArrowDown', vk: 40 },
};

export async function clickFileRow(cdp, point) {
    await cdp.click(point.x, point.y);
}

export async function focusEditor(cdp, point = SCREEN.editor) {
    await cdp.click(point.x, point.y);
}

export async function selectAll(cdp) {
    await cdp.keyChord(KEYS.selectAll);
}

/// Apaga o texto sem depender do Ctrl+A do navegador. Apaga para os dois lados porque,
/// depois de recarregar, o cursor pode ficar no início do texto e o Backspace não fazer nada.
export async function clearEditor(cdp, times = 16) {
    for (let i = 0; i < times; i++) await cdp.keyChord(KEYS.backspace);
    for (let i = 0; i < times; i++) await cdp.keyChord(KEYS.delete);
}

export async function typeIntoEditor(cdp, text) {
    await cdp.typeText(text);
}

export async function save(cdp) {
    await cdp.keyChord(KEYS.save);
}

export async function run(cdp) {
    await cdp.keyChord(KEYS.run);
}

export async function toggleTerminal(cdp) {
    await cdp.keyChord(KEYS.toggleTerminal);
}

/// Digita no widget que tem o foco (depois do clique no Command Window) e confirma.
export async function typeCommand(cdp, text) {
    await cdp.typeText(text);
    await cdp.keyChord(KEYS.enter);
}

export async function newScript(cdp) {
    await cdp.keyChord(KEYS.newScript);
}

export async function openDialog(cdp) {
    await cdp.keyChord(KEYS.open);
}

export async function pressEnter(cdp) {
    await cdp.keyChord(KEYS.enter);
}

export async function arrowDown(cdp) {
    await cdp.keyChord(KEYS.arrowDown);
}
