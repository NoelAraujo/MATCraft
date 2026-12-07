// SPDX-License-Identifier: AGPL-3.0-or-later
//! Introspecção do Workspace (ADR-005): os scripts por linguagem (`kernels/<linguagem>/introspect.*`) rodam no
//! kernel e imprimem UMA linha `MARKER + JSON` no esquema único de `kernels/schema.json`. Este módulo entrega o
//! script certo e lê/valida o resultado. Os scripts vão embutidos no binário.

use crate::error::{HostError, Result};


/// Prefixo da linha com o JSON; o host procura a linha por ele e não a mostra no Console.
pub const MARKER: &str = "@@sci-ide:workspace@@";
pub const SCHEMA_VERSION: u32 = 1;

pub use wire::{Kind, SliceColumn, SliceKind, VarSlice, Variable, Workspace};

/// Código a enviar ao kernel (num `execute_request` normal com `store_history=false`, ver ADR-005).
pub fn script(language: &str) -> Option<&'static str> {
    Some(match language.to_ascii_lowercase().as_str() {
        "python" => include_str!("../../../kernels/python/introspect.py"),
        "julia" => include_str!("../../../kernels/julia/introspect.jl"),
        "r" => include_str!("../../../kernels/r/introspect.R"),
        "octave" => include_str!("../../../kernels/octave/introspect.m"),
        _ => return None,
    })
}

/// Prefixo da linha do caminho de busca (`kernels/<linguagem>/paths.*`): marcador + array JSON de textos.
pub const PATHS_MARKER: &str = "@@sci-ide:paths@@";

/// Código que lista o caminho de busca de módulos/pacotes do kernel (Python `sys.path`, Julia `LOAD_PATH`, R `.libPaths()`).
pub fn paths_script(language: &str) -> Option<&'static str> {
    Some(match language.to_ascii_lowercase().as_str() {
        "python" => include_str!("../../../kernels/python/paths.py"),
        "julia" => include_str!("../../../kernels/julia/paths.jl"),
        "r" => include_str!("../../../kernels/r/paths.R"),
        "octave" => include_str!("../../../kernels/octave/paths.m"),
        _ => return None,
    })
}

pub fn parse_paths(stdout: &str) -> Result<Vec<String>> {
    let line = stdout
        .lines()
        .find_map(|l| l.find(PATHS_MARKER).map(|i| &l[i + PATHS_MARKER.len()..]))
        .ok_or_else(|| HostError::Introspection(format!("o script de caminhos não imprimiu a linha marcada; saída: {:?}", stdout.chars().take(200).collect::<String>())))?;
    serde_json::from_str(line).map_err(|e| HostError::Introspection(format!("caminhos fora do formato: {e}")))
}

/// Prefixo da linha da fatia de uma variável (`kernels/<linguagem>/slice.*`).
pub const SLICE_MARKER: &str = "@@sci-ide:slice@@";
pub const MAX_SLICE_ROWS: u64 = 1000;
pub const MAX_SLICE_COLS: u64 = 200;



/// Nome de variável aceito nos scripts de fatia (vai para dentro do código do kernel: só caracteres seguros).
pub fn valid_var_name(name: &str) -> bool {
    let mut c = name.chars();
    c.next().is_some_and(|f| f.is_ascii_alphabetic() || f == '_' || f == '.')
        && c.all(|x| x.is_ascii_alphanumeric() || x == '_' || x == '.' || x == '!')
        && name.len() <= 100
}

/// Código da fatia: o script da linguagem com a janela pedida. Rejeita nome inválido e limites exagerados.
pub fn slice_code(language: &str, name: &str, row_offset: u64, row_limit: u64, col_offset: u64, col_limit: u64) -> Result<String> {
    let language = language.to_ascii_lowercase();
    let script = match language.as_str() {
        "python" => include_str!("../../../kernels/python/slice.py"),
        "julia" => include_str!("../../../kernels/julia/slice.jl"),
        "r" => include_str!("../../../kernels/r/slice.R"),
        "octave" => include_str!("../../../kernels/octave/slice.m"),
        l => return Err(HostError::Introspection(format!("sem visualizador de variáveis para '{l}'"))),
    };
    if !valid_var_name(name) {
        return Err(HostError::Introspection(format!("nome de variável inválido: {name:?}")));
    }
    if row_limit == 0 || row_limit > MAX_SLICE_ROWS || col_limit == 0 || col_limit > MAX_SLICE_COLS {
        return Err(HostError::Introspection(format!("janela fora dos limites ({MAX_SLICE_ROWS} linhas × {MAX_SLICE_COLS} colunas por pedido)")));
    }
    // Julia usa literais válidos com comentários como marcadores para permitir análise do arquivo original.
    let marker = |key| {
        if language == "julia" { format!("0 #=@@{key}@@=#") } else { format!("@@{key}@@") }
    };
    Ok(script
        .replace("@@NAME@@", name)
        .replace(&marker("R0"), &row_offset.to_string())
        .replace(&marker("RN"), &row_limit.to_string())
        .replace(&marker("C0"), &col_offset.to_string())
        .replace(&marker("CN"), &col_limit.to_string()))
}

pub fn parse_slice(stdout: &str) -> Result<VarSlice> {
    let line = stdout
        .lines()
        .find_map(|l| l.find(SLICE_MARKER).map(|i| &l[i + SLICE_MARKER.len()..]))
        .ok_or_else(|| HostError::Introspection(format!("o script de fatia não imprimiu a linha marcada; saída: {:?}", stdout.chars().take(200).collect::<String>())))?;
    let s: VarSlice = serde_json::from_str(line).map_err(|e| HostError::Introspection(format!("fatia fora do esquema: {e}")))?;
    if s.schema != SCHEMA_VERSION {
        return Err(HostError::Introspection(format!("versão de esquema {} não suportada", s.schema)));
    }
    Ok(s)
}

/// Extrai o Workspace da saída do script. Aceita lixo antes/depois (a linha marcada é a que vale).
pub fn parse(stdout: &str) -> Result<Workspace> {
    let line = stdout
        .lines()
        .find_map(|l| l.find(MARKER).map(|i| &l[i + MARKER.len()..]))
        .ok_or_else(|| HostError::Introspection(format!("o script não imprimiu a linha marcada; saída: {:?}", stdout.chars().take(200).collect::<String>())))?;
    let ws: Workspace = serde_json::from_str(line).map_err(|e| HostError::Introspection(format!("JSON fora do esquema: {e}")))?;
    if ws.schema != SCHEMA_VERSION {
        return Err(HostError::Introspection(format!("versão de esquema {} não suportada (esperado {SCHEMA_VERSION})", ws.schema)));
    }
    Ok(ws)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_a_linha_marcada_no_meio_de_outras_saidas() {
        let out = format!("lixo\n{MARKER}{}\nmais lixo\n", r#"{"schema":1,"language":"python","variables":[{"name":"x","type":"int","size_bytes":28,"summary":"3","shape":null,"kind":"scalar"}]}"#);
        let ws = parse(&out).unwrap();
        assert_eq!(ws.variables[0].kind, Kind::Scalar);
        assert_eq!(ws.variables[0].shape, None);
    }

    #[test]
    fn recusa_saida_fora_do_esquema() {
        assert!(parse("nada aqui").is_err());
        assert!(parse(&format!("{MARKER}{{\"schema\":2,\"language\":\"r\",\"variables\":[]}}")).is_err());
        let kind_ruim = r#"{"schema":1,"language":"r","variables":[{"name":"x","type":"t","size_bytes":1,"summary":"","shape":null,"kind":"tensor"}]}"#;
        assert!(parse(&format!("{MARKER}{kind_ruim}")).is_err());
        let campo_extra = r#"{"schema":1,"language":"r","variables":[{"name":"x","type":"t","size_bytes":1,"summary":"","shape":null,"kind":"other","extra":1}]}"#;
        assert!(parse(&format!("{MARKER}{campo_extra}")).is_err());
    }

    #[test]
    fn caminhos_lidos_da_linha_marcada() {
        let out = format!("x\n{PATHS_MARKER}[\"/a\",\"/b c\",\"C:\\\\d\"]\n");
        assert_eq!(parse_paths(&out).unwrap(), ["/a", "/b c", "C:\\d"]);
        assert!(parse_paths("nada").is_err());
        assert!(parse_paths(&format!("{PATHS_MARKER}{{}}")).is_err());
        for l in ["python", "julia", "r", "octave"] {
            assert!(paths_script(l).unwrap().contains(PATHS_MARKER), "{l}");
        }
    }

    #[test]
    fn fatia_codigo_valida_nome_e_limites_e_troca_os_marcadores() {
        for l in ["python", "julia", "r", "octave"] {
            let c = slice_code(l, "M", 10, 100, 2, 30).unwrap();
            assert!(!c.contains("@@NAME@@") && !c.contains("@@R0@@") && !c.contains("@@CN@@"), "{l}");
            assert!(c.contains("@@sci-ide:slice@@"), "{l}");
            if l == "julia" {
                assert!(c.contains("r0 = 10\n    rn = 100\n    c0 = 2\n    cn = 30"));
            }
        }
        // o nome vai para dentro do código do kernel: nada que dê para injetar
        for ruim in ["", "1x", "a b", "a'; import os", "a\"b", "x$(y)", "a;b", "é"] {
            assert!(slice_code("python", ruim, 0, 10, 0, 10).is_err(), "{ruim:?}");
        }
        assert!(slice_code("python", "df.v2", 0, 10, 0, 10).is_ok());
        assert!(slice_code("python", "M", 0, 0, 0, 10).is_err());
        assert!(slice_code("python", "M", 0, MAX_SLICE_ROWS + 1, 0, 10).is_err());
        assert!(slice_code("python", "M", 0, 10, 0, MAX_SLICE_COLS + 1).is_err());
        assert!(slice_code("cobol", "M", 0, 10, 0, 10).is_err());
    }

    #[test]
    fn fatia_lida_e_validada() {
        let ok = r#"{"schema":1,"name":"M","kind":"matrix","shape":[3,2],"row_offset":1,"col_offset":0,"columns":[],"row_labels":null,"rows":[[1,"NaN"],[null,true]]}"#;
        let s = parse_slice(&format!("lixo\n{SLICE_MARKER}{ok}\n")).unwrap();
        assert_eq!((s.kind, s.shape, s.rows.len()), (SliceKind::Matrix, [3, 2], 2));
        assert!(parse_slice("nada").is_err());
        assert!(parse_slice(&format!("{SLICE_MARKER}{}", ok.replace("matrix", "cubo"))).is_err());
        assert!(parse_slice(&format!("{SLICE_MARKER}{}", ok.replace("\"schema\":1", "\"schema\":9"))).is_err());
        assert!(parse_slice(&format!("{SLICE_MARKER}{}", ok.replace("\"rows\"", "\"extra\":1,\"rows\""))).is_err());
    }

    /// `kernels/slice-schema.json` e os tipos Rust não podem divergir.
    #[test]
    fn slice_schema_json_e_os_tipos_concordam() {
        let schema: serde_json::Value = serde_json::from_str(include_str!("../../../kernels/slice-schema.json")).unwrap();
        let mut props: Vec<&str> = schema["properties"].as_object().unwrap().keys().map(String::as_str).collect();
        props.sort();
        assert_eq!(props, ["col_offset", "columns", "kind", "name", "row_labels", "row_offset", "rows", "schema", "shape"]);
        let kinds: Vec<&str> = schema["properties"]["kind"]["enum"].as_array().unwrap().iter().map(|k| k.as_str().unwrap()).collect();
        assert_eq!(kinds, ["vector", "matrix", "table"]);
        assert_eq!(schema["properties"]["schema"]["const"], SCHEMA_VERSION);
    }

    #[test]
    fn todo_script_tem_a_linguagem_e_o_marcador() {
        for l in ["python", "julia", "r", "octave"] {
            let s = script(l).unwrap();
            assert!(s.contains(MARKER) && s.contains("SPDX-License-Identifier"), "{l}");
        }
        assert!(script("cobol").is_none());
    }

    /// `kernels/schema.json` e os tipos Rust não podem divergir.
    #[test]
    fn schema_json_e_os_tipos_concordam() {
        let schema: serde_json::Value = serde_json::from_str(include_str!("../../../kernels/schema.json")).unwrap();
        let item = &schema["properties"]["variables"]["items"];
        let kinds: Vec<&str> = item["properties"]["kind"]["enum"].as_array().unwrap().iter().map(|k| k.as_str().unwrap()).collect();
        assert_eq!(kinds, ["scalar", "vector", "matrix", "table", "other"]);
        let mut props: Vec<&str> = item["properties"].as_object().unwrap().keys().map(String::as_str).collect();
        props.sort();
        assert_eq!(props, ["kind", "name", "shape", "size_bytes", "summary", "type"]);
        assert_eq!(schema["properties"]["schema"]["const"], SCHEMA_VERSION);
    }
}
