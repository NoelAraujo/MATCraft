// SPDX-License-Identifier: AGPL-3.0-or-later
//! Confere uma captura de tela do próprio app: tamanho e cor média em regiões conhecidas.
//!
//! Uso: `matcraft --selftest shot shots/now.png`
//!
//! Serve para provar, sem olhos humanos, que cada zona do layout do MATLAB realmente apareceu
//! (coluna da esquerda, área de documentos, faixa de baixo, ribbon e barra de status).

use image::GenericImageView;

pub fn shot(path: &str) -> i32 {
    let Ok(img) = image::open(path) else {
        println!("shot: não consegui abrir {path}");
        return 1;
    };
    let (w, h) = img.dimensions();
    let rgba = img.to_rgba8();
    println!("shot: {path} {w}x{h}");

    // (nome, x0, y0, x1, y1) em frações da largura/altura.
    let regioes: [(&str, f32, f32, f32, f32); 6] = [
        ("ribbon", 0.02, 0.03, 0.98, 0.12),
        ("coluna esquerda", 0.01, 0.13, 0.18, 0.30),
        ("documentos", 0.35, 0.30, 0.62, 0.70),
        ("faixa de baixo", 0.30, 0.652, 0.70, 0.75),
        ("barra de status", 0.02, 0.975, 0.98, 0.995),
        ("coluna direita", 0.84, 0.13, 0.98, 0.30),
    ];
    // Perfil vertical da coluna central: diz em que faixas de altura há tinta.
    println!("shot: perfil (centro, 5% por linha):");
    for band in 0..20 {
        let y0 = (h as f32 * band as f32 * 0.05) as u32;
        let y1 = ((h as f32 * (band as f32 + 1.0) * 0.05) as u32).min(h);
        let (x0, x1) = ((0.30 * w as f32) as u32, (0.70 * w as f32) as u32);
        let mut n = 0u64;
        let mut tinta = 0u64;
        for y in y0..y1 {
            for x in x0..x1 {
                let p = rgba.get_pixel(x, y);
                n += 1;
                if !(p[0] > 240 && p[1] > 240 && p[2] > 240) {
                    tinta += 1;
                }
            }
        }
        let pct = if n == 0 { 0.0 } else { tinta as f64 * 100.0 / n as f64 };
        println!("shot:   {:>3}%..{:>3}%  {:>5.1}% com tinta", band * 5, (band + 1) * 5, pct);
    }

    let mut problemas = 0;
    for (nome, x0, y0, x1, y1) in regioes {
        let (px0, py0) = ((x0 * w as f32) as u32, (y0 * h as f32) as u32);
        let (px1, py1) = ((x1 * w as f32) as u32, (y1 * h as f32) as u32);
        let (mut r, mut g, mut b, mut n) = (0u64, 0u64, 0u64, 0u64);
        let mut brancos = 0u64;
        let mut escuros = 0u64;
        for y in py0..py1.min(h) {
            for x in px0..px1.min(w) {
                let p = rgba.get_pixel(x, y);
                r += p[0] as u64;
                g += p[1] as u64;
                b += p[2] as u64;
                n += 1;
                if p[0] > 240 && p[1] > 240 && p[2] > 240 {
                    brancos += 1;
                }
                if (p[0] as u32 + p[1] as u32 + p[2] as u32) < 420 {
                    escuros += 1;
                }
            }
        }
        if n == 0 {
            println!("shot: {nome}: região vazia");
            problemas += 1;
            continue;
        }
        let (ar, ag, ab) = (r / n, g / n, b / n);
        let br = brancos as f64 * 100.0 / n as f64;
        let es = escuros as f64 * 100.0 / n as f64;
        println!("shot: {nome}: média #{ar:02x}{ag:02x}{ab:02x}, branco {br:.1}%, escuro {es:.1}%");
        if br > 99.5 {
            println!("shot: {nome}: está toda branca (nada foi desenhado)");
            problemas += 1;
        }
    }
    if problemas == 0 {
        println!("shot: todas as zonas têm conteúdo");
        0
    } else {
        println!("shot: {problemas} zona(s) sem conteúdo");
        1
    }
}
