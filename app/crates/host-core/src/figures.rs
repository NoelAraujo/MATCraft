// SPDX-License-Identifier: AGPL-3.0-or-later
//! Armazém das saídas HTML/JavaScript dos kernels (ADR-006), servidas ao `<iframe>` por um protocolo próprio.
//!
//! Por que um protocolo e não `srcdoc`/`blob:`/`data:`: esses três HERDAM o CSP da página do app (que tem *nonces*, então
//! `'unsafe-inline'` não vale) e por isso não conseguem rodar o script de um Plotly ou Bokeh. Um documento servido por um
//! esquema próprio tem o CSP que NÓS mandamos no cabeçalho, independente do app, e ainda carrega a diretiva `sandbox`
//! (a proteção vale mesmo que alguém abra a URL fora do `<iframe sandbox>`).
//!
//! O que o documento pode: rodar scripts e estilos inline, mostrar imagens/fontes embutidas (`data:`/`blob:`).
//! O que não pode: nenhuma rede (`connect-src`, scripts e imagens externos), formulários, quadros, `<base>`; e, pela
//! origem opaca do sandbox, nada do app (DOM, armazenamento, cookies, ponte com o Rust).

use std::collections::{HashMap, VecDeque};
use std::hash::{BuildHasher, RandomState};
use std::sync::Mutex;

/// Esquema do protocolo (`scifigure://localhost/<token>`; no Windows, `http://scifigure.localhost/<token>`).
pub const SCHEME: &str = "scifigure";
pub const MAX_ENTRIES: usize = 32;
pub const MAX_TOTAL_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_DOC_BYTES: usize = 16 * 1024 * 1024;

/// CSP do documento. Mantido igual a `FIGURE_CSP` em `src/lib/figures.ts` (a interface também o põe num `<meta>`).
pub const CSP: &str = "default-src 'none'; script-src 'unsafe-inline' 'unsafe-eval'; style-src 'unsafe-inline'; img-src data: blob:; \
font-src data:; media-src data: blob:; connect-src 'none'; form-action 'none'; base-uri 'none'; frame-src 'none'; sandbox allow-scripts";

#[derive(Debug, PartialEq, Eq)]
pub struct Reply {
    pub status: u16,
    pub headers: Vec<(&'static str, String)>,
    pub body: Vec<u8>,
}

#[derive(Default)]
struct Inner {
    docs: HashMap<String, Vec<u8>>,
    order: VecDeque<String>,
    bytes: usize,
    counter: u64,
}

#[derive(Default)]
pub struct FigureStore(Mutex<Inner>);

impl FigureStore {
    /// Guarda um documento e devolve o token (128 bits, imprevisível) que o identifica na URL.
    /// Os mais antigos saem quando passa de `MAX_ENTRIES` ou `MAX_TOTAL_BYTES`.
    pub fn put(&self, html: &str) -> Result<String, String> {
        if html.len() > MAX_DOC_BYTES {
            return Err(format!("saída HTML grande demais ({} MB; limite {} MB)", html.len() / 1_000_000, MAX_DOC_BYTES / 1_000_000));
        }
        let mut g = self.0.lock().map_err(|e| e.to_string())?;
        g.counter += 1;
        let (a, b) = (RandomState::new().hash_one(g.counter), RandomState::new().hash_one(!g.counter));
        let token = format!("{a:016x}{b:016x}");
        g.bytes += html.len();
        g.docs.insert(token.clone(), html.as_bytes().to_vec());
        g.order.push_back(token.clone());
        while (g.order.len() > MAX_ENTRIES || g.bytes > MAX_TOTAL_BYTES) && g.order.len() > 1 {
            if let Some(old) = g.order.pop_front() {
                if let Some(d) = g.docs.remove(&old) {
                    g.bytes -= d.len();
                }
            }
        }
        Ok(token)
    }

    pub fn drop_token(&self, token: &str) {
        if let Ok(mut g) = self.0.lock() {
            if let Some(d) = g.docs.remove(token) {
                g.bytes -= d.len();
                g.order.retain(|t| t != token);
            }
        }
    }

    pub fn len(&self) -> usize {
        self.0.lock().map_or(0, |g| g.docs.len())
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Resposta para `GET <path>` (o caminho é `/<token>`). Tudo o que não for um token guardado é 404.
    pub fn reply(&self, path: &str) -> Reply {
        let token = path.trim_start_matches('/');
        let doc = self.0.lock().ok().and_then(|g| g.docs.get(token).cloned());
        match doc {
            Some(body) => Reply {
                status: 200,
                headers: vec![
                    ("Content-Type", "text/html; charset=utf-8".into()),
                    ("Content-Security-Policy", CSP.into()),
                    ("X-Content-Type-Options", "nosniff".into()),
                    ("Referrer-Policy", "no-referrer".into()),
                    ("Cache-Control", "no-store".into()),
                ],
                body,
            },
            None => Reply { status: 404, headers: vec![("Content-Type", "text/plain; charset=utf-8".into())], body: b"nao encontrado".to_vec() },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header<'a>(r: &'a Reply, k: &str) -> Option<&'a str> {
        r.headers.iter().find(|(n, _)| n.eq_ignore_ascii_case(k)).map(|(_, v)| v.as_str())
    }

    #[test]
    fn serve_o_documento_com_csp_sandbox_e_sem_cache() {
        let s = FigureStore::default();
        let t = s.put("<p>oi</p><script>1</script>").unwrap();
        assert_eq!(t.len(), 32);
        let r = s.reply(&format!("/{t}"));
        assert_eq!((r.status, r.body.as_slice()), (200, b"<p>oi</p><script>1</script>".as_slice()));
        let csp = header(&r, "content-security-policy").unwrap();
        // sem rede, sem formulário/base/quadro; com a diretiva `sandbox` (vale mesmo fora do <iframe sandbox>)
        for need in ["default-src 'none'", "connect-src 'none'", "form-action 'none'", "base-uri 'none'", "frame-src 'none'", "sandbox allow-scripts"] {
            assert!(csp.contains(need), "{need}");
        }
        assert!(!csp.contains("allow-same-origin") && !csp.contains("http:") && !csp.contains("https:") && !csp.contains(" *"));
        assert_eq!(header(&r, "cache-control"), Some("no-store"));
        assert_eq!(header(&r, "x-content-type-options"), Some("nosniff"));
        assert!(header(&r, "content-type").unwrap().starts_with("text/html"));
    }

    #[test]
    fn so_responde_a_tokens_guardados() {
        let s = FigureStore::default();
        let t = s.put("x").unwrap();
        for p in ["/", "", "/nao-existe", "/../etc/passwd", &format!("/{t}/extra"), &format!("/{}", t.to_uppercase())] {
            assert_eq!(s.reply(p).status, 404, "{p}");
        }
        s.drop_token(&t);
        assert_eq!(s.reply(&format!("/{t}")).status, 404);
        assert!(s.is_empty());
    }

    #[test]
    fn tokens_sao_unicos_e_variam() {
        let s = FigureStore::default();
        let ts: std::collections::HashSet<_> = (0..200).map(|i| s.put(&i.to_string()).unwrap()).collect();
        assert_eq!(ts.len(), 200);
        assert!(ts.iter().all(|t| t.chars().all(|c| c.is_ascii_hexdigit())));
    }

    #[test]
    fn os_mais_antigos_saem_por_quantidade_e_por_bytes() {
        let s = FigureStore::default();
        let primeiro = s.put("primeiro").unwrap();
        for i in 0..MAX_ENTRIES {
            s.put(&format!("doc {i}")).unwrap();
        }
        assert_eq!(s.len(), MAX_ENTRIES);
        assert_eq!(s.reply(&format!("/{primeiro}")).status, 404, "o mais antigo deveria ter saído");
        // por bytes: documentos grandes empurram os antigos para fora, mas o novo fica
        let s = FigureStore::default();
        let a = s.put(&"a".repeat(MAX_DOC_BYTES)).unwrap();
        for _ in 0..(MAX_TOTAL_BYTES / MAX_DOC_BYTES) {
            s.put(&"b".repeat(MAX_DOC_BYTES)).unwrap();
        }
        assert_eq!(s.reply(&format!("/{a}")).status, 404);
        assert!(s.len() >= 1);
    }

    #[test]
    fn recusa_documento_acima_do_limite() {
        let s = FigureStore::default();
        assert!(s.put(&"x".repeat(MAX_DOC_BYTES + 1)).is_err());
        assert!(s.is_empty());
    }
}
