// SPDX-License-Identifier: AGPL-3.0-or-later
//! Arquivos do projeto. A interface nunca toca no disco: pede ao [`ProjectFs`].
//! Hoje só existe [`LocalFs`]; um provedor remoto (SFTP/agente) implementaria o mesmo trait.

use crate::error::{HostError, Result};
use async_trait::async_trait;
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct FsEntry {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    /// segundos desde 1970 (None se o sistema não informar)
    pub modified: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FileContent {
    pub content: String,
    /// o arquivo era maior que o limite e foi cortado
    pub truncated: bool,
}

#[async_trait]
pub trait ProjectFs: Send + Sync {
    /// Pasta inicial (home do usuário no provedor local).
    async fn home(&self) -> Result<String>;
    /// Lista uma pasta: pastas primeiro, depois arquivos, ambos em ordem alfabética sem distinguir maiúsculas.
    async fn list(&self, path: &str) -> Result<Vec<FsEntry>>;
    /// Lê um arquivo de TEXTO (UTF-8). Binários dão erro claro; arquivos grandes são cortados em `max_bytes`.
    async fn read_text(&self, path: &str, max_bytes: u64) -> Result<FileContent>;
    /// Grava de forma atômica (arquivo temporário + renomear): uma queda no meio nunca deixa o arquivo pela metade.
    async fn write_text(&self, path: &str, content: &str) -> Result<()> {
        self.write_bytes(path, content.as_bytes()).await
    }
    /// Igual a `write_text`, para conteúdo binário (figuras PNG).
    async fn write_bytes(&self, path: &str, content: &[u8]) -> Result<()>;
    /// Caminhos (relativos a `root`, com `/`) de todos os arquivos sob `root`, em ordem alfabética, até `limit`.
    /// Pula pastas ocultas e de dependências/artefatos (`.git`, `node_modules`, `target`, `dist`, `__pycache__`, `venv`).
    async fn walk(&self, root: &str, limit: usize) -> Result<Vec<String>>;
    /// Procura `query` no CONTEÚDO dos arquivos de texto sob `root` (mesmas pastas puladas de `walk`; ignora
    /// binários, não-UTF-8 e arquivos acima de 1 MiB). Até `limit` ocorrências.
    async fn search(&self, root: &str, query: &str, opts: &SearchOptions, limit: usize) -> Result<Vec<SearchHit>>;
    /// Substitui `query` por `replacement` nos `files` (relativos a `root`; gravação atômica) e devolve, por arquivo
    /// que mudou, quantas trocas fez. Com `only_line` (1-based), troca só naquela linha. Recusa caminhos fora de `root`.
    async fn replace(&self, root: &str, files: &[String], query: &str, replacement: &str, opts: &SearchOptions, only_line: Option<u32>) -> Result<Vec<ReplaceResult>>;
}

#[derive(Debug, Clone, Default)]
pub struct SearchOptions {
    pub case_sensitive: bool,
    /// só ocorrências que não estejam coladas em letras, dígitos ou `_`
    pub whole_word: bool,
    /// padrões de nome de arquivo (`*.py`, `dados?.csv`); vazio = todos. Sem `/` casa com o nome; com `/`, com o caminho relativo.
    pub include: Vec<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ReplaceResult {
    pub path: String,
    pub count: u32,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SearchHit {
    /// relativo a `root`, com `/`
    pub path: String,
    /// 1-based
    pub line: u32,
    /// a linha, sem espaços nas pontas e cortada em 200 caracteres
    pub text: String,
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Ocorrências de `needle` em `text` (intervalos de bytes, sem sobreposição). Sem diferenciar maiúsculas, compara
/// caractere a caractere em minúsculas (então `Ç` casa com `ç` e os intervalos continuam valendo no texto original).
pub fn find_matches(text: &str, needle: &str, case_sensitive: bool, whole_word: bool) -> Vec<(usize, usize)> {
    let fold = |c: char| if case_sensitive { c } else { c.to_lowercase().next().unwrap_or(c) };
    let n: Vec<char> = needle.chars().map(fold).collect();
    if n.is_empty() {
        return vec![];
    }
    let hay: Vec<(usize, char)> = text.char_indices().collect();
    let mut out = vec![];
    let mut i = 0;
    while i + n.len() <= hay.len() {
        if hay[i..i + n.len()].iter().zip(&n).all(|((_, c), nc)| fold(*c) == *nc) {
            let start = hay[i].0;
            let end = hay.get(i + n.len()).map_or(text.len(), |(b, _)| *b);
            let before_ok = i == 0 || !is_word(hay[i - 1].1);
            let after_ok = hay.get(i + n.len()).map_or(true, |(_, c)| !is_word(*c));
            if !whole_word || (before_ok && after_ok) {
                out.push((start, end));
                i += n.len();
                continue;
            }
        }
        i += 1;
    }
    out
}

/// `*` (qualquer sequência) e `?` (um caractere), sem diferenciar maiúsculas.
fn glob(pat: &[char], s: &[char]) -> bool {
    match (pat.first(), s.first()) {
        (None, None) => true,
        (Some('*'), _) => glob(&pat[1..], s) || (!s.is_empty() && glob(pat, &s[1..])),
        (Some('?'), Some(_)) => glob(&pat[1..], &s[1..]),
        (Some(p), Some(c)) if p.to_lowercase().eq(c.to_lowercase()) => glob(&pat[1..], &s[1..]),
        _ => false,
    }
}

fn included(rel: &str, patterns: &[String]) -> bool {
    if patterns.is_empty() {
        return true;
    }
    let name = rel.rsplit('/').next().unwrap_or(rel);
    patterns.iter().any(|p| {
        let target: Vec<char> = (if p.contains('/') { rel } else { name }).chars().collect();
        glob(&p.chars().collect::<Vec<_>>(), &target)
    })
}

/// Texto de um arquivo candidato à busca/troca: pequeno, sem NUL, UTF-8.
fn read_candidate(path: &Path) -> Option<String> {
    if std::fs::metadata(path).map_or(true, |m| m.len() > MAX_SEARCH_FILE) {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    if bytes[..bytes.len().min(4096)].contains(&0) {
        return None;
    }
    String::from_utf8(bytes).ok()
}

const SKIP_DIRS: [&str; 8] = ["node_modules", "target", "dist", "__pycache__", "venv", "build", "site-packages", ".git"];
const MAX_SEARCH_FILE: u64 = 1024 * 1024;

fn skip_dir(name: &str) -> bool {
    name.starts_with('.') || SKIP_DIRS.contains(&name)
}

/// Visita `root` em ordem alfabética (determinístico), sem seguir links simbólicos (evita ciclos).
fn visit(root: &Path, dir: &Path, f: &mut dyn FnMut(&Path, &str) -> bool) -> bool {
    let Ok(rd) = std::fs::read_dir(dir) else { return true };
    let mut entries: Vec<_> = rd.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let Ok(ft) = e.file_type() else { continue };
        let name = e.file_name().to_string_lossy().into_owned();
        let path = e.path();
        if ft.is_dir() {
            if !skip_dir(&name) && !visit(root, &path, f) {
                return false;
            }
        } else if ft.is_file() {
            let rel = path.strip_prefix(root).unwrap_or(&path).to_string_lossy().replace('\\', "/");
            if !f(&path, &rel) {
                return false;
            }
        }
    }
    true
}

#[derive(Debug, Clone, Default)]
pub struct LocalFs;

fn err(path: &Path, e: impl std::fmt::Display) -> HostError {
    HostError::Fs(format!("{}: {e}", path.display()))
}

#[async_trait]
impl ProjectFs for LocalFs {
    async fn home(&self) -> Result<String> {
        std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(|h| PathBuf::from(h).to_string_lossy().into_owned())
            .ok_or_else(|| HostError::Fs("não foi possível descobrir a pasta do usuário".into()))
    }

    async fn list(&self, path: &str) -> Result<Vec<FsEntry>> {
        let p = PathBuf::from(path);
        let mut rd = tokio::fs::read_dir(&p).await.map_err(|e| err(&p, e))?;
        let mut out = vec![];
        while let Some(e) = rd.next_entry().await.map_err(|e| err(&p, e))? {
            // metadata segue links simbólicos; um link quebrado vira arquivo de tamanho 0 em vez de derrubar a listagem
            let md = tokio::fs::metadata(e.path()).await.ok();
            out.push(FsEntry {
                name: e.file_name().to_string_lossy().into_owned(),
                is_dir: md.as_ref().map_or(false, |m| m.is_dir()),
                size: md.as_ref().map_or(0, |m| m.len()),
                modified: md
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_secs()),
            });
        }
        out.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
        Ok(out)
    }

    async fn read_text(&self, path: &str, max_bytes: u64) -> Result<FileContent> {
        use tokio::io::AsyncReadExt;
        let p = PathBuf::from(path);
        let f = tokio::fs::File::open(&p).await.map_err(|e| err(&p, e))?;
        let mut buf = Vec::new();
        // lê um byte além do limite para saber se houve corte
        f.take(max_bytes + 1).read_to_end(&mut buf).await.map_err(|e| err(&p, e))?;
        let truncated = buf.len() as u64 > max_bytes;
        buf.truncate(max_bytes as usize);
        if buf.contains(&0) {
            return Err(err(&p, "arquivo binário (contém bytes nulos)"));
        }
        match String::from_utf8(buf) {
            Ok(content) => Ok(FileContent { content, truncated }),
            // um corte no meio de um caractere UTF-8 não pode virar "binário": recua até a fronteira
            Err(e) if truncated && e.utf8_error().error_len().is_none() => {
                let valid = e.utf8_error().valid_up_to();
                let mut bytes = e.into_bytes();
                bytes.truncate(valid);
                Ok(FileContent { content: String::from_utf8(bytes).unwrap_or_default(), truncated })
            }
            Err(_) => Err(err(&p, "não é texto UTF-8")),
        }
    }

    async fn walk(&self, root: &str, limit: usize) -> Result<Vec<String>> {
        let root = PathBuf::from(root);
        tokio::task::spawn_blocking(move || {
            if !root.is_dir() {
                return Err(err(&root, "não é uma pasta"));
            }
            let mut out = vec![];
            visit(&root, &root, &mut |_, rel| {
                out.push(rel.to_string());
                out.len() < limit
            });
            Ok(out)
        })
        .await
        .map_err(|e| HostError::Fs(e.to_string()))?
    }

    async fn search(&self, root: &str, query: &str, opts: &SearchOptions, limit: usize) -> Result<Vec<SearchHit>> {
        let (root, query, opts) = (PathBuf::from(root), query.to_string(), opts.clone());
        tokio::task::spawn_blocking(move || {
            if query.is_empty() {
                return Ok(vec![]);
            }
            if !root.is_dir() {
                return Err(err(&root, "não é uma pasta"));
            }
            let mut hits = vec![];
            visit(&root, &root, &mut |path, rel| {
                if !included(rel, &opts.include) {
                    return true;
                }
                let Some(text) = read_candidate(path) else { return true };
                for (i, line) in text.lines().enumerate() {
                    if !find_matches(line, &query, opts.case_sensitive, opts.whole_word).is_empty() {
                        hits.push(SearchHit { path: rel.to_string(), line: i as u32 + 1, text: line.trim().chars().take(200).collect() });
                        if hits.len() >= limit {
                            return false;
                        }
                    }
                }
                true
            });
            Ok(hits)
        })
        .await
        .map_err(|e| HostError::Fs(e.to_string()))?
    }

    async fn replace(&self, root: &str, files: &[String], query: &str, replacement: &str, opts: &SearchOptions, only_line: Option<u32>) -> Result<Vec<ReplaceResult>> {
        let (root, files, query, replacement, opts) = (PathBuf::from(root), files.to_vec(), query.to_string(), replacement.to_string(), opts.clone());
        let changed = tokio::task::spawn_blocking(move || -> Result<Vec<(String, PathBuf, String, u32)>> {
            if query.is_empty() {
                return Ok(vec![]);
            }
            let mut out = vec![];
            for rel in files {
                // só dentro de `root`: nada de `..` nem caminho absoluto
                let rp = Path::new(&rel);
                if rp.is_absolute() || rp.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
                    return Err(HostError::Fs(format!("caminho fora da pasta de busca: {rel}")));
                }
                let path = root.join(rp);
                let Some(text) = read_candidate(&path) else { continue };
                let mut new = String::with_capacity(text.len());
                let (mut last, mut count) = (0usize, 0u32);
                let mut line_start = 0usize;
                for (line_no, line) in text.split_inclusive('\n').enumerate() {
                    if only_line.map_or(true, |l| l == line_no as u32 + 1) {
                        for (s, e) in find_matches(line, &query, opts.case_sensitive, opts.whole_word) {
                            new.push_str(&text[last..line_start + s]);
                            new.push_str(&replacement);
                            last = line_start + e;
                            count += 1;
                        }
                    }
                    line_start += line.len();
                }
                new.push_str(&text[last..]);
                if count > 0 {
                    out.push((rel, path, new, count));
                }
            }
            Ok(out)
        })
        .await
        .map_err(|e| HostError::Fs(e.to_string()))??;
        let mut results = vec![];
        for (rel, path, content, count) in changed {
            self.write_bytes(&path.to_string_lossy(), content.as_bytes()).await?;
            results.push(ReplaceResult { path: rel, count });
        }
        Ok(results)
    }

    async fn write_bytes(&self, path: &str, content: &[u8]) -> Result<()> {
        let p = PathBuf::from(path);
        let dir = p.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
        let tmp = dir.join(format!(".{}.tmp-{}", p.file_name().map(|n| n.to_string_lossy()).unwrap_or_default(), std::process::id()));
        tokio::fs::write(&tmp, content).await.map_err(|e| err(&tmp, e))?;
        if let Err(e) = tokio::fs::rename(&tmp, &p).await {
            let _ = tokio::fs::remove_file(&tmp).await;
            return Err(err(&p, e));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp() -> PathBuf {
        let d = std::env::temp_dir().join(format!("hc-fs-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn projeto() -> PathBuf {
        let d = tmp();
        std::fs::create_dir_all(d.join("src/sub")).unwrap();
        std::fs::create_dir_all(d.join("node_modules/pkg")).unwrap();
        std::fs::create_dir_all(d.join(".git")).unwrap();
        std::fs::write(d.join("a.py"), "x = 1\nCamelCase = 2\n").unwrap();
        std::fs::write(d.join("src/b.jl"), "  valor = 3  \n").unwrap();
        std::fs::write(d.join("src/sub/c.R"), "valor <- 4\n").unwrap();
        std::fs::write(d.join("node_modules/pkg/i.js"), "valor\n").unwrap();
        std::fs::write(d.join(".git/config"), "valor\n").unwrap();
        std::fs::write(d.join("bin.dat"), b"valor\0\x01").unwrap();
        std::fs::write(d.join("latin1.txt"), [0x76, 0x61, 0x6c, 0x6f, 0x72, 0xe9]).unwrap();
        d
    }

    #[tokio::test]
    async fn walk_lista_relativo_ordenado_e_pula_dependencias() {
        let d = projeto();
        let l = LocalFs.walk(d.to_str().unwrap(), 100).await.unwrap();
        assert_eq!(l, ["a.py", "bin.dat", "latin1.txt", "src/b.jl", "src/sub/c.R"]);
        assert_eq!(LocalFs.walk(d.to_str().unwrap(), 2).await.unwrap().len(), 2);
        assert!(LocalFs.walk(d.join("a.py").to_str().unwrap(), 10).await.is_err());
    }

    #[tokio::test]
    async fn search_acha_linha_e_pula_binarios_nao_utf8_e_pastas_de_dependencias() {
        let d = projeto();
        let r = LocalFs.search(d.to_str().unwrap(), "VALOR", &SearchOptions::default(), 100).await.unwrap();
        let v: Vec<_> = r.iter().map(|h| (h.path.as_str(), h.line, h.text.as_str())).collect();
        assert_eq!(v, [("src/b.jl", 1, "valor = 3"), ("src/sub/c.R", 1, "valor <- 4")]);
        // sensível a maiúsculas
        assert!(LocalFs.search(d.to_str().unwrap(), "VALOR", &SearchOptions { case_sensitive: true, ..Default::default() }, 100).await.unwrap().is_empty());
        let c = LocalFs.search(d.to_str().unwrap(), "CamelCase", &SearchOptions { case_sensitive: true, ..Default::default() }, 100).await.unwrap();
        assert_eq!((c[0].path.as_str(), c[0].line), ("a.py", 2));
        // limite e consulta vazia
        assert_eq!(LocalFs.search(d.to_str().unwrap(), "valor", &SearchOptions::default(), 1).await.unwrap().len(), 1);
        assert!(LocalFs.search(d.to_str().unwrap(), "", &SearchOptions::default(), 10).await.unwrap().is_empty());
    }

    #[test]
    fn find_matches_palavra_inteira_acento_e_posicoes() {
        assert_eq!(find_matches("a valor valores _valor valor", "valor", false, true), vec![(2, 7), (23, 28)]);
        assert_eq!(find_matches("a valor valores", "valor", false, false).len(), 2);
        // `Ç` casa com `ç` e os intervalos são do texto ORIGINAL (bytes UTF-8)
        let t = "AÇÃO ação";
        let m = find_matches(t, "ação", false, false);
        assert_eq!(m.iter().map(|(a, b)| &t[*a..*b]).collect::<Vec<_>>(), ["AÇÃO", "ação"]);
        assert!(find_matches(t, "ação", true, false).len() == 1);
        assert!(find_matches("x", "", false, false).is_empty());
    }

    #[test]
    fn glob_casa_nome_e_caminho() {
        let p = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(included("src/a.PY", &p(&["*.py"])));
        assert!(!included("src/a.jl", &p(&["*.py", "*.R"])));
        assert!(included("src/sub/c.R", &p(&["*.py", "*.R"])));
        assert!(included("src/a.py", &p(&["src/*.py"])));
        assert!(!included("lib/a.py", &p(&["src/*.py"])));
        assert!(included("dado1.csv", &p(&["dado?.csv"])));
        assert!(included("qualquer", &[]));
    }

    #[tokio::test]
    async fn search_filtra_por_padrao_e_palavra_inteira() {
        let d = projeto();
        let only_r = SearchOptions { include: vec!["*.R".into()], ..Default::default() };
        let r = LocalFs.search(d.to_str().unwrap(), "valor", &only_r, 100).await.unwrap();
        assert_eq!(r.iter().map(|h| h.path.as_str()).collect::<Vec<_>>(), ["src/sub/c.R"]);
        std::fs::write(d.join("w.py"), "valores\nvalor\n").unwrap();
        let ww = SearchOptions { whole_word: true, include: vec!["w.py".into()], ..Default::default() };
        let r = LocalFs.search(d.to_str().unwrap(), "valor", &ww, 100).await.unwrap();
        assert_eq!(r.iter().map(|h| h.line).collect::<Vec<_>>(), [2]);
    }

    #[tokio::test]
    async fn replace_troca_conta_e_so_grava_o_que_mudou() {
        let d = projeto();
        let root = d.to_str().unwrap();
        let files = vec!["src/b.jl".to_string(), "src/sub/c.R".to_string(), "a.py".to_string()];
        let r = LocalFs.replace(root, &files, "valor", "preco", &SearchOptions::default(), None).await.unwrap();
        assert_eq!(r, [ReplaceResult { path: "src/b.jl".into(), count: 1 }, ReplaceResult { path: "src/sub/c.R".into(), count: 1 }]);
        assert_eq!(std::fs::read_to_string(d.join("src/b.jl")).unwrap(), "  preco = 3  \n"); // resto da linha intacto
        assert_eq!(std::fs::read_to_string(d.join("a.py")).unwrap(), "x = 1\nCamelCase = 2\n"); // sem ocorrência: intocado
        // só numa linha
        std::fs::write(d.join("m.txt"), "x x\nx x\nx x\n").unwrap();
        let r = LocalFs.replace(root, &["m.txt".to_string()], "x", "y", &SearchOptions::default(), Some(2)).await.unwrap();
        assert_eq!(r[0].count, 2);
        assert_eq!(std::fs::read_to_string(d.join("m.txt")).unwrap(), "x x\ny y\nx x\n");
        // não sai da pasta
        assert!(LocalFs.replace(root, &["../fora.txt".to_string()], "a", "b", &SearchOptions::default(), None).await.is_err());
        assert!(LocalFs.replace(root, &["/etc/passwd".to_string()], "a", "b", &SearchOptions::default(), None).await.is_err());
        // binário e não-UTF-8 não são tocados
        let r = LocalFs.replace(root, &["bin.dat".to_string(), "latin1.txt".to_string()], "valor", "x", &SearchOptions::default(), None).await.unwrap();
        assert!(r.is_empty());
        assert_eq!(std::fs::read(d.join("latin1.txt")).unwrap(), [0x76, 0x61, 0x6c, 0x6f, 0x72, 0xe9]);
    }

    #[tokio::test]
    async fn lista_pastas_primeiro_e_sem_diferenciar_maiusculas() {
        let d = tmp();
        std::fs::write(d.join("b.txt"), "x").unwrap();
        std::fs::write(d.join("A.txt"), "xy").unwrap();
        std::fs::create_dir(d.join("zeta")).unwrap();
        std::fs::create_dir(d.join("Alfa")).unwrap();
        let l = LocalFs.list(d.to_str().unwrap()).await.unwrap();
        let nomes: Vec<_> = l.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(nomes, ["Alfa", "zeta", "A.txt", "b.txt"]);
        assert!(l[0].is_dir && !l[2].is_dir);
        assert_eq!(l[2].size, 2);
    }

    #[tokio::test]
    async fn pasta_inexistente_da_erro_com_o_caminho() {
        let e = LocalFs.list("/nao/existe/mesmo").await.unwrap_err().to_string();
        assert!(e.contains("/nao/existe/mesmo"), "{e}");
    }

    #[tokio::test]
    async fn link_quebrado_nao_derruba_a_listagem() {
        let d = tmp();
        std::os::unix::fs::symlink("/nao/existe", d.join("quebrado")).unwrap();
        std::fs::write(d.join("ok.txt"), "1").unwrap();
        let l = LocalFs.list(d.to_str().unwrap()).await.unwrap();
        assert_eq!(l.len(), 2);
    }

    #[tokio::test]
    async fn escreve_e_le_com_unicode_e_sem_deixar_temporario() {
        let d = tmp();
        let f = d.join("a.jl");
        LocalFs.write_text(f.to_str().unwrap(), "println(\"olá ✓\")\n").await.unwrap();
        let c = LocalFs.read_text(f.to_str().unwrap(), 1024).await.unwrap();
        assert_eq!(c.content, "println(\"olá ✓\")\n");
        assert!(!c.truncated);
        let restos: Vec<_> = std::fs::read_dir(&d).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().contains(".tmp-")).collect();
        assert!(restos.is_empty(), "ficou arquivo temporário");
    }

    #[tokio::test]
    async fn sobrescrever_substitui_o_conteudo() {
        let d = tmp();
        let f = d.join("x.txt");
        LocalFs.write_text(f.to_str().unwrap(), "primeiro").await.unwrap();
        LocalFs.write_text(f.to_str().unwrap(), "segundo").await.unwrap();
        assert_eq!(LocalFs.read_text(f.to_str().unwrap(), 100).await.unwrap().content, "segundo");
    }

    #[tokio::test]
    async fn arquivo_grande_e_cortado_e_avisa() {
        let d = tmp();
        let f = d.join("g.txt");
        std::fs::write(&f, "a".repeat(100)).unwrap();
        let c = LocalFs.read_text(f.to_str().unwrap(), 10).await.unwrap();
        assert_eq!(c.content.len(), 10);
        assert!(c.truncated);
    }

    #[tokio::test]
    async fn corte_no_meio_de_caractere_utf8_nao_vira_binario() {
        let d = tmp();
        let f = d.join("u.txt");
        std::fs::write(&f, "aé").unwrap(); // 'é' ocupa 2 bytes; cortar em 2 parte o caractere
        let c = LocalFs.read_text(f.to_str().unwrap(), 2).await.unwrap();
        assert_eq!(c.content, "a");
        assert!(c.truncated);
    }

    #[tokio::test]
    async fn binario_e_recusado_com_mensagem_clara() {
        let d = tmp();
        let f = d.join("b.bin");
        std::fs::write(&f, [0u8, 159, 146, 150]).unwrap();
        let e = LocalFs.read_text(f.to_str().unwrap(), 100).await.unwrap_err().to_string();
        assert!(e.contains("binário"), "{e}");
    }

    #[tokio::test]
    async fn texto_invalido_nao_utf8_e_recusado() {
        let d = tmp();
        let f = d.join("l.txt");
        std::fs::write(&f, [b'a', 0xE9, b'b']).unwrap(); // latin-1, sem byte nulo
        let e = LocalFs.read_text(f.to_str().unwrap(), 100).await.unwrap_err().to_string();
        assert!(e.contains("UTF-8"), "{e}");
    }
}
