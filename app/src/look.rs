// SPDX-License-Identifier: AGPL-3.0-or-later
//! Confere o nosso visual contra as capturas do MATLAB que estiverem em `reference/`.
//!
//! Uso: `matcraft --selftest look [shots/now.png]`
//!
//! A comparação é grosseira de propósito: as duas imagens são reduzidas a uma grelha (48x30) e
//! comparam-se as cores médias de cada quadrícula. Não é uma comparação pixel a pixel — as janelas
//! têm tamanhos diferentes e o texto nunca coincide — serve para dizer *onde* o nosso desenho está
//! mais longe do original (ribbon mais baixo/escuro, faixa de baixo mais clara, etc.).
//!
//! Códigos de saída: 0 comparou, 1 não consegui abrir uma imagem, 2 não há capturas em `reference/`.

use image::GenericImageView;
use std::path::{Path, PathBuf};

const GW: u32 = 48;
const GH: u32 = 30;

/// Nome das faixas horizontais, de cima para baixo (GH dividido em 10).
const BANDAS: [&str; 10] = [
    "barra de menus",
    "ribbon",
    "abas dos documentos",
    "colunas (topo)",
    "colunas (meio)",
    "colunas (meio-baixo)",
    "faixa de baixo",
    "parte de baixo",
    "fundo",
    "barra de status",
];

/// Reduz a imagem a `GW`x`GH` cores médias.
fn grid_of(path: &Path) -> Result<Vec<[f32; 3]>, String> {
    let img = image::open(path).map_err(|e| format!("não consegui abrir {}: {e} (usa PNG)", path.display()))?;
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return Err(format!("{} está vazia", path.display()));
    }
    let rgba = img.to_rgba8();
    let mut out = Vec::with_capacity((GW * GH) as usize);
    for gy in 0..GH {
        for gx in 0..GW {
            let x0 = gx * w / GW;
            let x1 = ((gx + 1) * w / GW).max(x0 + 1).min(w);
            let y0 = gy * h / GH;
            let y1 = ((gy + 1) * h / GH).max(y0 + 1).min(h);
            let (mut r, mut g, mut b, mut n) = (0f64, 0f64, 0f64, 0f64);
            for y in y0..y1 {
                for x in x0..x1 {
                    let p = rgba.get_pixel(x, y);
                    r += p[0] as f64;
                    g += p[1] as f64;
                    b += p[2] as f64;
                    n += 1.0;
                }
            }
            out.push([(r / n) as f32, (g / n) as f32, (b / n) as f32]);
        }
    }
    Ok(out)
}

/// 100 = cores médias iguais, 0 = preto contra branco.
fn similarity(a: &[[f32; 3]], b: &[[f32; 3]]) -> f32 {
    if a.is_empty() || a.len() != b.len() {
        return 0.0;
    }
    let mut sum = 0f64;
    for (p, q) in a.iter().zip(b) {
        for c in 0..3 {
            sum += (p[c] - q[c]).abs() as f64;
        }
    }
    let diff = sum / (a.len() as f64 * 3.0);
    (100.0 * (1.0 - diff / 255.0)).clamp(0.0, 100.0) as f32
}

/// Diferença média por faixa horizontal; devolve (índice da faixa, diferença 0..255).
fn band_diff(a: &[[f32; 3]], b: &[[f32; 3]]) -> Vec<(usize, f32)> {
    let rows_por_faixa = (GH / 10).max(1);
    let mut out = Vec::new();
    for banda in 0..BANDAS.len() {
        let y0 = banda * rows_por_faixa as usize;
        let y1 = ((banda + 1) * rows_por_faixa as usize).min(GH as usize);
        let (mut sum, mut n) = (0f64, 0u64);
        for y in y0..y1 {
            for x in 0..GW as usize {
                let i = y * GW as usize + x;
                if i >= a.len() || i >= b.len() {
                    continue;
                }
                for c in 0..3 {
                    sum += (a[i][c] - b[i][c]).abs() as f64;
                }
                n += 3;
            }
        }
        if n > 0 {
            out.push((banda, (sum / n as f64) as f32));
        }
    }
    out
}

/// Quanta "tinta" (células não brancas) há em cada uma de 10 faixas verticais, em %.
/// Apanha painéis que estão num lado no original e no outro no nosso, coisa que a cor média não vê.
fn ink_columns(g: &[[f32; 3]]) -> Vec<f32> {
    let strip = (GW / 10).max(1) as usize;
    let mut out = Vec::new();
    for s in 0..10 {
        let x0 = s * strip;
        let x1 = ((s + 1) * strip).min(GW as usize);
        let (mut tinta, mut n) = (0u64, 0u64);
        for y in 0..GH as usize {
            for x in x0..x1 {
                let i = y * GW as usize + x;
                if i >= g.len() {
                    continue;
                }
                let c = g[i];
                let luma = 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
                if luma < 235.0 {
                    tinta += 1;
                }
                n += 1;
            }
        }
        out.push(if n == 0 { 0.0 } else { tinta as f32 * 100.0 / n as f32 });
    }
    out
}

fn reference_dirs() -> Vec<PathBuf> {    let mut dirs = Vec::new();
    if let Some(dir) = crate::app_env::var_os("MATCRAFT_REFERENCE") {
        dirs.push(PathBuf::from(dir));
    }
    dirs.push(PathBuf::from("reference"));
    dirs.push(PathBuf::from("../reference"));
    dirs
}

/// Capturas do MATLAB em `reference/` (e um nível de subpastas).
fn reference_shots() -> (Vec<PathBuf>, Vec<PathBuf>) {
    let mut encontrados = Vec::new();
    let mut vistos = Vec::new();
    for dir in reference_dirs() {
        if !dir.is_dir() || vistos.contains(&dir) {
            continue;
        }
        vistos.push(dir.clone());
        let mut ler = |d: &Path| {
            if let Ok(entradas) = std::fs::read_dir(d) {
                for entrada in entradas.flatten() {
                    let caminho = entrada.path();
                    if caminho.is_dir() {
                        continue;
                    }
                    let nome = caminho.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
                    if nome.ends_with(".png") {
                        encontrados.push(caminho);
                    }
                }
            }
        };
        ler(&dir);
        if let Ok(entradas) = std::fs::read_dir(&dir) {
            for entrada in entradas.flatten() {
                let sub = entrada.path();
                if sub.is_dir() {
                    ler(&sub);
                }
            }
        }
    }
    encontrados.sort();
    (encontrados, vistos)
}

pub fn run(ours: &str) -> i32 {
    let (capturas, pastas) = reference_shots();
    let onde: Vec<String> = pastas.iter().map(|p| p.display().to_string()).collect();
    println!("look: capturei o nosso aspeto em {ours}");
    if capturas.is_empty() {
        println!("look: não há capturas do MATLAB em {}.", onde.join(" nem "));
        println!("look: procura ficheiros PNG em reference/ — nada foi comparado.");
        println!("look: (para teres o que comparar, põe lá 2-3 capturas do MATLAB em PNG:");
        println!("look:  1) a janela inteira no layout Two Column;");
        println!("look:  2) só o ribbon, no separador Home;");
        println!("look:  3) a área de documentos com um script aberto.)");
        return 2;
    }
    let nosso = match grid_of(Path::new(ours)) {
        Ok(g) => g,
        Err(e) => {
            println!("look: {e}");
            return 1;
        }
    };
    let (nw, nh) = match image::open(ours) {
        Ok(img) => img.dimensions(),
        Err(e) => {
            println!("look: não consegui reler {ours}: {e}");
            return 1;
        }
    };
    let mut problemas = 0;
    for captura in &capturas {
        let deles = match grid_of(captura) {
            Ok(g) => g,
            Err(e) => {
                println!("look: {e}");
                problemas += 1;
                continue;
            }
        };
        let (rw, rh) = image::open(captura).map(|i| i.dimensions()).unwrap_or((0, 0));
        let nota = similarity(&nosso, &deles);
        println!(
            "look: {} ({rw}x{rh}) — parecença {nota:.1}/100 com a nossa {nw}x{nh}",
            captura.display()
        );
        let razao_nossa = nw as f32 / nh.max(1) as f32;
        let razao_deles = rw as f32 / rh.max(1) as f32;
        if (razao_nossa - razao_deles).abs() > 0.15 * razao_deles.max(0.1) {
            println!(
                "look:   aviso: proporções diferentes ({razao_nossa:.2} contra {razao_deles:.2}); a comparação por faixas fica enviesada"
            );
        }
        let (mut rn, mut rc) = (0f64, 0u64);
        for c in &nosso {
            rn += 0.299 * c[0] as f64 + 0.587 * c[1] as f64 + 0.114 * c[2] as f64;
            rc += 1;
        }
        let (mut rd, mut dc) = (0f64, 0u64);
        for c in &deles {
            rd += 0.299 * c[0] as f64 + 0.587 * c[1] as f64 + 0.114 * c[2] as f64;
            dc += 1;
        }
        let (nosso_tom, deles_tom) = (rn / rc.max(1) as f64, rd / dc.max(1) as f64);
        println!("look:   tom geral: nossa luma {nosso_tom:.0}, deles luma {deles_tom:.0}");
        if (nosso_tom - deles_tom).abs() >= 5.0 {
            let lado = if nosso_tom > deles_tom { "mais claro" } else { "mais escuro" };
            println!("look:   o nosso ecrã está {lado} do que a captura");
        }
        let mut faixas = band_diff(&nosso, &deles);
        faixas.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        for (banda, dif) in faixas.iter().take(3) {
            let nome = BANDAS.get(*banda).copied().unwrap_or("faixa");
            println!("look:   onde mais difere: {nome} (diferença média {dif:.0} de 255)");
        }
        // Tinta por coluna: apanha painéis que mudaram de lado.
        let (tinta_nossa, tinta_deles) = (ink_columns(&nosso), ink_columns(&deles));
        let mut pior = (0usize, 0f32);
        let mut soma = 0f32;
        for (coluna, (a, b)) in tinta_nossa.iter().zip(&tinta_deles).enumerate() {
            let d = (a - b).abs();
            soma += d;
            if d > pior.1 {
                pior = (coluna, d);
            }
        }
        let padrao = (100.0 - soma / tinta_nossa.len().max(1) as f32).clamp(0.0, 100.0);
        println!("look:   padrão de tinta (onde há texto/painéis) {padrao:.0}/100");
        if pior.1 >= 5.0 {
            println!(
                "look:   tinta por coluna difere mais na coluna {} ({}% nossa contra {}% deles)",
                pior.0 + 1,
                tinta_nossa[pior.0].round(),
                tinta_deles[pior.0].round()
            );
        }
    }
    if problemas > 0 {
        println!("look: {problemas} captura(s) não puderam ser lidas");
        1
    } else {
        println!("look: {} captura(s) comparadas (cores médias por faixa, não pixel a pixel)", capturas.len());
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uniforme(r: u8, g: u8, b: u8) -> Vec<[f32; 3]> {
        vec![[r as f32, g as f32, b as f32]; (GW * GH) as usize]
    }

    #[test]
    fn cores_iguais_dao_cem() {
        let a = uniforme(240, 241, 242);
        assert_eq!(similarity(&a, &a.clone()), 100.0);
    }

    #[test]
    fn branco_contra_preto_da_zero() {
        assert_eq!(similarity(&uniforme(0, 0, 0), &uniforme(255, 255, 255)), 0.0);
    }

    #[test]
    fn a_faixa_que_difere_e_a_do_ribbon() {
        let a = uniforme(250, 250, 250);
        let mut b = a.clone();
        // Escurece só a segunda faixa (o ribbon) para preto.
        for y in 3..6 {
            for x in 0..GW as usize {
                b[y * GW as usize + x] = [0.0, 0.0, 0.0];
            }
        }
        let mut faixas = band_diff(&a, &b);
        faixas.sort_by(|x, y| y.1.partial_cmp(&x.1).unwrap_or(std::cmp::Ordering::Equal));
        assert_eq!(faixas[0].0, 1);
        assert!(faixas[0].1 > 200.0);
    }

    #[test]
    fn painel_num_lado_mostra_se_na_tinta_por_coluna() {
        // Esquerda com tinta, direita branca — contra o contrário.
        let mut esquerda = uniforme(255, 255, 255);
        let mut direita = uniforme(255, 255, 255);
        for y in 0..GH as usize / 2 {
            for x in 0..10 {
                esquerda[y * GW as usize + x] = [40.0, 40.0, 40.0];
                direita[y * GW as usize + GW as usize - 1 - x] = [40.0, 40.0, 40.0];
            }
        }
        let a = ink_columns(&esquerda);
        let b = ink_columns(&direita);
        assert!(a[0] > 40.0 && b[0] < 5.0, "esquerda: {a:?} contra {b:?}");
        assert!(b[9] > 20.0 && a[9] < 5.0);
        assert_eq!(a.len(), 10);
    }

    #[test]
    fn grelha_de_uma_imagem_solida_da_a_cor() {
        // Escreve um PNG de verdade numa pasta temporária para exercitar o leitor real.
        let caminho = std::env::temp_dir().join(format!("matcraft-look-{}.png", std::process::id()));
        let img = image::RgbaImage::from_pixel(96, 60, image::Rgba([0x00, 0x72, 0xbd, 255]));
        img.save(&caminho).expect("gravar o PNG de teste");
        let g = grid_of(&caminho).expect("ler a grelha");
        let _ = std::fs::remove_file(&caminho);
        assert_eq!(g.len(), (GW * GH) as usize);
        let c = g[0];
        assert!(c[0].abs() < 2.0 && (c[2] - 0xbd as f32).abs() < 2.0, "cor lida: {c:?}");
    }
}
