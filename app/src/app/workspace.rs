// SPDX-License-Identifier: AGPL-3.0-or-later
//! Operações sobre variáveis e estado do Workspace.

use super::*;

pub(super) fn octave_var_name(name: &str) -> bool {
    let mut chars = name.chars();
    match chars.next() {
        Some(ch) if ch.is_ascii_alphabetic() || ch == '_' => {}
        _ => return false,
    }
    chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_') && name.len() <= 100
}

pub(super) fn octave_name_args(names: &[String]) -> Option<String> {
    if names.is_empty() || !names.iter().all(|name| octave_var_name(name)) {
        return None;
    }
    Some(names.iter().map(|name| format!("'{name}'")).collect::<Vec<_>>().join(", "))
}

/// `clear('a','b')` na sessão Octave ativa. Recusa nome que não seja identificador.
pub(super) fn octave_clear_code(names: &[String]) -> Option<String> {
    let args = octave_name_args(names)?;
    Some(format!("clear({args});"))
}

/// Comando Octave que desenha `name` e deixa o kernel devolver a imagem.
/// `None` quando o tipo não tem comando nesta etapa (edição interativa fica de fora).
pub(super) fn octave_plot_code(kind: crate::figure::FigKind, name: &str) -> Option<String> {
    if !octave_var_name(name) {
        return None;
    }
    use crate::figure::FigKind::*;
    let draw = match kind {
        Plot => format!("plot({name});"),
        Area => format!("area({name});"),
        Bar => format!("bar({name});"),
        Scatter => format!("scatter(1:numel({name}), {name}(:));"),
        Pie => format!("pie(abs({name}(:)));"),
        Histogram => format!("hist({name}(:));"),
        Stairs => format!("stairs({name});"),
        Stem => format!("stem({name});"),
        Semilogx => format!("semilogx({name});"),
        Semilogy => format!("semilogy({name});"),
        Loglog => format!("loglog({name});"),
        Heatmap | Imagesc => format!("imagesc({name});\ncolorbar;"),
        Contour => format!("contour({name});\ncolorbar;"),
        Surf => format!("surf({name});"),
        Barh => format!("barh({name});"),
        BarStacked => format!("bar({name}, \"stacked\");"),
        BarhStacked => format!("barh({name}, \"stacked\");"),
        Pareto => format!("pareto({name}(:));"),
        Bubblechart => format!(
            "scatter(1:numel({name}), {name}(:), 20 + 80 * abs({name}(:)) / max(1e-12, max(abs({name}(:)))));"
        ),
        Spy => format!("spy({name});"),
        Polarplot => format!("polar(linspace(0, 2 * pi, numel({name}))', {name}(:));"),
        Polarscatter => format!("polar(linspace(0, 2 * pi, numel({name}))', {name}(:), \"o\");"),
        Polarhistogram => format!("rose({name}(:));"),
        Contourf => format!("contourf({name});\ncolorbar;"),
        Image => format!("image({name});"),
        Pcolor => format!("pcolor({name});\nshading faceted;\ncolorbar;"),
        Mesh => format!("mesh({name});"),
        Plot3 => format!("plot3({name}(:,1), {name}(:,2), {name}(:,3));"),
        Scatter3 => format!("scatter3({name}(:,1), {name}(:,2), {name}(:,3));"),
        Stem3 => format!("stem3({name}(:,1), {name}(:,2), {name}(:,3));"),
        Surfc => format!("surfc({name});"),
        Contour3 => format!("contour3({name});"),
        Waterfall => format!("waterfall({name});"),
        Ribbon => format!("ribbon({name});"),
        Bar3 | Donut => return None,
    };
    Some(format!("{draw}\ntitle('{name}');"))
}

/// Importa csv, tsv ou txt para `name`. `None` se o formato não for desses.
pub(super) fn octave_import_code(path: &Path, name: &str) -> Option<String> {
    if !octave_var_name(name) {
        return None;
    }
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    let file = super::script_execution::octave_path_expr(path);
    let call = match ext.as_str() {
        "csv" => format!("dlmread({file}, ',')"),
        "tsv" => format!("dlmread({file}, char(9))"),
        "txt" => format!("dlmread({file})"),
        _ => return None,
    };
    Some(format!("{name} = {call};"))
}

const OCTAVE_NEW_VARIABLE: &str = r#"__sci_i = 0;
__sci_nm = "unnamed";
while exist(__sci_nm, "var")
  __sci_i = __sci_i + 1;
  __sci_nm = sprintf("unnamed%d", __sci_i);
endwhile
eval(sprintf("%s = 0;", __sci_nm));
clear __sci_i __sci_nm"#;

impl MATCraft {
    pub(super) fn kernel_is_octave(&self, kernel: &str) -> bool {
        self.kernels.iter().any(|spec| spec.name == kernel && spec.language.eq_ignore_ascii_case("octave"))
    }

    pub(super) fn workspace_kernel_ready(&self, kernel: &str) -> bool {
        self.active.as_deref() == Some(kernel)
            && self.status(kernel) == KStatus::Idle
            && !self.busy(kernel)
            && (self.lang_of(kernel) != Lang::Other || self.kernel_is_octave(kernel))
    }

    pub(super) fn new_unnamed_variable(&mut self) {
        let Some(kernel) = self.active.clone().filter(|kernel| self.workspace_kernel_ready(kernel)) else {
            return;
        };
        // Pick a free name in the kernel so a stale Workspace table cannot cause an overwrite.
        let code = match self.lang_of(&kernel) {
            Lang::Python => r#"globals().__setitem__(next(name for name in ('unnamed' if i == 0 else f'unnamed{i}' for i in __import__('itertools').count()) if name not in globals()), 0.0)"#,
            Lang::Julia => r#"let name = :unnamed, i = 0
    while isdefined(Main, name)
        i += 1
        name = Symbol("unnamed", i)
    end
    Core.eval(Main, Expr(:(=), name, 0.0))
    nothing
end"#,
            Lang::R => r#"local({
    name <- "unnamed"
    i <- 0L
    while (exists(name, envir = .GlobalEnv, inherits = FALSE)) {
        i <- i + 1L
        name <- paste0("unnamed", i)
    }
    assign(name, 0.0, envir = .GlobalEnv)
})"#,
            Lang::Matlab | Lang::Other if self.kernel_is_octave(&kernel) => OCTAVE_NEW_VARIABLE,
            Lang::Matlab | Lang::Other => return,
        };
        self.run_in(&kernel, code, None);
    }

    pub(super) fn delete_workspace(&mut self, kernel: &str) {
        if !self.workspace_kernel_ready(kernel) {
            return;
        }
        if self.lang_of(kernel) == Lang::Julia {
            // Julia cannot remove global bindings from Main. Restart to release them.
            self.bridge.restart(kernel);
            self.vars.clear();
            self.var_selection.clear();
            self.var_sel = None;
        } else {
            self.clear_workspace_variables(kernel);
        }
    }

    pub(super) fn clear_workspace_variables(&mut self, kernel: &str) {
        let names = self.vars.iter().map(|var| var.name.clone()).collect::<Vec<_>>();
        self.delete_workspace_variables(kernel, &names);
    }

    pub(super) fn delete_workspace_variables(&mut self, kernel: &str, names: &[String]) {
        if names.is_empty() || !self.workspace_kernel_ready(kernel) {
            return;
        }
        if self.kernel_is_octave(kernel) {
            let Some(code) = octave_clear_code(names) else {
                self.err("Nome de variável Octave inválido. Nada foi apagado.");
                return;
            };
            self.run_in(kernel, &code, Some("% apagar variáveis selecionadas do workspace".into()));
            return;
        }
        let lang = self.lang_of(kernel);
        let names_literal = names.iter().map(|name| crate::lang::quote_for(lang, name))
            .collect::<Vec<_>>().join(", ");
        let code = match lang {
            Lang::Python => format!("(lambda namespace: [namespace.pop(name, None) for name in [{names_literal}]])(globals());"),
            Lang::R => format!("rm(list = intersect(c({names_literal}), ls(.GlobalEnv, all.names = TRUE)), envir = .GlobalEnv)"),
            Lang::Julia => format!(r#"for name in [{names_literal}]
    symbol = Symbol(name)
    if isdefined(Main, symbol)
        if isdefined(Base, :delete_binding)
            Base.delete_binding(Main, symbol)
        elseif !isconst(Main, symbol)
            Core.eval(Main, Expr(:(=), symbol, nothing))
        else
            @warn "Cannot clear a constant on this Julia version" name
        end
    end
end"#),
            Lang::Matlab | Lang::Other => return,
        };
        self.run_in(kernel, &code, Some("% apagar variáveis selecionadas do workspace".into()));
    }

    pub(super) fn save_workspace(&mut self, selection: Option<&[String]>) {
        if self.active.as_ref().is_some_and(|kernel| self.kernel_is_octave(kernel)) {
            self.save_octave_mat(selection);
            return;
        }
        let lang = self.active_lang();
        let ext = match lang {
            Lang::Python => "pkl",
            Lang::Julia => "jls",
            Lang::R => "RData",
            Lang::Matlab | Lang::Other => return,
        };
        let names: Vec<String> = self.vars.iter()
            .filter(|variable| selection.is_none_or(|names| names.contains(&variable.name)))
            .map(|variable| variable.name.clone()).collect();
        if names.is_empty() { return; }
        let request = DialogRequest::save()
            .directory(self.cwd.clone())
            .file_name(format!("workspace.{ext}"))
            .filter("Workspace", &[ext]);
        self.file_dialog(request, move |app, path| app.save_workspace_to(path, lang, names));
    }

    /// Grava as variáveis no caminho escolhido, no formato da linguagem do kernel.
    fn save_workspace_to(&mut self, path: PathBuf, lang: Lang, names: Vec<String>) {
        let path = crate::lang::quote_for(lang, &path.to_string_lossy());
        let names: Vec<_> = names.iter().map(|name| crate::lang::quote_for(lang, name)).collect();
        if names.is_empty() { return; }
        let names = names.join(", ");
        let code = match lang {
            Lang::Python => format!("__import__('pathlib').Path({path}).write_bytes(__import__('pickle').dumps({{n: globals()[n] for n in [{names}]}}))"),
            Lang::Julia => format!("import Serialization\nSerialization.serialize({path}, Dict(n => getfield(Main, Symbol(n)) for n in [{names}]))"),
            Lang::R => format!("save(list = c({names}), file = {path})"),
            Lang::Matlab | Lang::Other => return,
        };
        self.run_active(&code, Some("% salvar workspace".into()));
    }

    pub(super) fn clean_variable(&mut self) {
        let Some(name) = self.var_sel.as_deref() else { return };
        let lang = self.active_lang();
        let target = crate::lang::quote_for(lang, name);
        let code = match lang {
            Lang::Python => format!("globals()[{target} + '_clean'] = globals()[{target}].dropna()"),
            Lang::Julia => format!(r#"Core.eval(Main, Expr(:(=), Symbol({target} * "_clean"), QuoteNode(collect(skipmissing(getfield(Main, Symbol({target})))))))"#),
            Lang::R => format!("assign(paste0({target}, '_clean'), na.omit(get({target}, envir = .GlobalEnv)), envir = .GlobalEnv)"),
            Lang::Matlab | Lang::Other => return,
        };
        if self.vars.iter().any(|v| v.name == format!("{name}_clean")) {
            self.toast("Já existe uma variável com o sufixo _clean.".into());
            return;
        }
        self.run_active(&code, Some("% remover valores ausentes".into()));
    }

    pub(super) fn clear_workspace(&mut self) {
        let Some(k) = self.active.clone() else { return };
        if self.status(&k) != KStatus::Idle {
            return;
        }
        if self.kernel_is_octave(&k) {
            self.run_in(&k, "clear", None);
        } else if let Some(code) = self.lang_of(&k).clear_workspace() {
            self.run_in(&k, code, None);
        }
        self.var_sel = None;
        self.var_selection.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::{octave_clear_code, octave_import_code, octave_plot_code};
    use std::path::Path;

    #[test]
    fn clear_quotes_only_identifiers() {
        let code = octave_clear_code(&["a".into(), "b_2".into()]).unwrap();
        assert_eq!(code, "clear('a', 'b_2');");
        assert!(octave_clear_code(&["a';system('rm')".into()]).is_none());
        assert!(octave_clear_code(&[]).is_none());
    }

    #[test]
    fn import_uses_path_bytes_and_rejects_npy() {
        let csv = octave_import_code(Path::new("/tmp/ação dados.csv"), "medicao").unwrap();
        assert!(csv.starts_with("medicao = dlmread(char(["));
        assert!(csv.contains(", ',')"));
        let tsv = octave_import_code(Path::new("t.tsv"), "t").unwrap();
        assert!(tsv.contains("char(9)"));
        assert!(octave_import_code(Path::new("v.npy"), "v").is_none());
        assert!(octave_import_code(Path::new("v.csv"), "1bad").is_none());
    }

    #[test]
    fn plot_code_covers_line_and_surface_and_skips_missing_commands() {
        use crate::figure::FigKind;
        let line = octave_plot_code(FigKind::Plot, "y").unwrap();
        assert!(line.starts_with("plot(y);"));
        assert!(line.contains("title('y');"));
        let surface = octave_plot_code(FigKind::Surf, "Z").unwrap();
        assert!(surface.contains("surf(Z);"));
        assert!(octave_plot_code(FigKind::Mesh, "Z").unwrap().contains("mesh(Z);"));
        assert!(octave_plot_code(FigKind::Bar3, "Z").is_none());
        assert!(octave_plot_code(FigKind::Donut, "y").is_none());
        assert!(octave_plot_code(FigKind::Plot, "a';system('rm')").is_none());
    }
}

/// Dá um id estável a cada variável da lista (livre de `MATCraft`, para poder ser testado).
fn assign_ids(
    vars: &[Variable],
    ids: &mut std::collections::BTreeMap<String, u64>,
    next: &mut u64,
) {
    for variable in vars {
        if !ids.contains_key(&variable.name) {
            ids.insert(variable.name.clone(), *next);
            *next += 1;
        }
    }
    let names: std::collections::BTreeSet<&String> = vars.iter().map(|v| &v.name).collect();
    ids.retain(|name, _| names.contains(name));
}

impl MATCraft {
    /// Dá um id estável a cada variável: o nome que já tinha id mantém-no, nome novo ganha o
    /// próximo, nome que desapareceu sai do mapa. É o que a `Table` do framework usa como chave
    /// (e o que sobrevive a reordenar a lista ou renomear).
    pub(super) fn sync_var_ids(&mut self) {
        assign_ids(&self.vars, &mut self.var_ids, &mut self.next_var_id);
    }

    /// O id da variável `name`.
    pub(super) fn var_id(&self, name: &str) -> Option<u64> {
        self.var_ids.get(name).copied()
    }
}

#[cfg(test)]
mod id_tests {
    use super::assign_ids;
    use std::collections::BTreeMap;
    use wire::Variable;

    fn var(name: &str) -> Variable {
        Variable {
            name: name.to_string(),
            type_name: "double".into(),
            size_bytes: 8,
            summary: "1".into(),
            shape: Some(vec![1, 1]),
            kind: wire::Kind::Scalar,
        }
    }

    #[test]
    fn the_variable_ids_survive_a_refresh_and_a_rename_gets_a_new_one() {
        let mut ids = BTreeMap::new();
        let mut next = 1;
        assign_ids(&[var("a"), var("b")], &mut ids, &mut next);
        let (a, b) = (ids["a"], ids["b"]);
        assert_ne!(a, b);

        // A lista volta noutra ordem: os ids não mudam.
        assign_ids(&[var("b"), var("a")], &mut ids, &mut next);
        assert_eq!((ids["a"], ids["b"]), (a, b));

        // Uma variável nova ganha um id novo, e a que saiu perde o seu.
        assign_ids(&[var("b"), var("c")], &mut ids, &mut next);
        assert_eq!(ids["b"], b);
        assert_ne!(ids["c"], a);
        assert!(!ids.contains_key("a"));
    }
}
