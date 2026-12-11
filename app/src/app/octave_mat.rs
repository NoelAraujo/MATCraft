// SPDX-License-Identifier: AGPL-3.0-or-later
//! Importação e exportação de variáveis Octave em arquivos MAT.

use super::*;
use std::io::Read;
use super::script_execution::octave_path_expr;
use super::workspace::{octave_name_args, octave_var_name};

const MAT_BEGIN: &str = "@@sci-ide:mat@@";
const MAT_END: &str = "@@sci-ide:mat-end@@";
/// Respiro entre os blocos de um diálogo `.mat` (desenho dos diálogos do arquivo).
const DIALOG_GAP: f32 = 8.0;
/// Respiro entre um rótulo e a lista que ele encabeça, dentro do diálogo.
const DIALOG_LIST_GAP: f32 = 6.0;

/// Uma variável de um `.mat`: nome, rótulo de tipo e se entra na importação.
pub(super) struct OctaveMatEntry {
    name: String,
    label: String,
    selected: bool,
}

/// Lista nome, classe e as marcas esparsa e complexa, sem mostrar a saída no Console.
fn octave_mat_names_code(path: &Path) -> String {
    let file = octave_path_expr(path);
    format!(
        r#"__sci_mat = whos("-file", {file});
printf("{MAT_BEGIN}\n");
for __sci_i = 1:numel(__sci_mat)
  printf("%s\t%s\t%d\t%d\n", __sci_mat(__sci_i).name, __sci_mat(__sci_i).class, __sci_mat(__sci_i).sparse, __sci_mat(__sci_i).complex);
endfor
printf("{MAT_END}\n");
clear __sci_mat __sci_i"#
    )
}

fn safe_type_label(label: &str) -> bool {
    !label.is_empty()
        && label.len() <= 80
        && label.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == ' ')
}

fn mat_type_label(class_name: &str, sparse: bool, complex: bool) -> String {
    let mut label = if safe_type_label(class_name) && !class_name.contains(' ') {
        class_name.to_string()
    } else {
        "desconhecido".into()
    };
    if sparse {
        label.push_str(" esparsa");
    }
    if complex {
        label.push_str(" complexa");
    }
    label
}

/// Variáveis aceitas e linhas recusadas. `Err` se o script não imprimiu a lista.
fn octave_mat_names(stdout: &str) -> Result<(Vec<OctaveMatEntry>, Vec<String>), String> {
    let Some(start) = stdout.find(MAT_BEGIN) else {
        return Err("O Octave não listou as variáveis do .mat.".into());
    };
    let rest = &stdout[start + MAT_BEGIN.len()..];
    let Some(end) = rest.find(MAT_END) else {
        return Err("A lista de variáveis do .mat veio incompleta.".into());
    };
    let mut entries = Vec::new();
    let mut skipped = Vec::new();
    for line in rest[..end].lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let columns: Vec<&str> = line.split('\t').collect();
        if columns.len() != 4 || !octave_var_name(columns[0]) || (columns[2] != "0" && columns[2] != "1") || (columns[3] != "0" && columns[3] != "1") {
            skipped.push(line.to_string());
            continue;
        }
        entries.push(OctaveMatEntry {
            name: columns[0].to_string(),
            label: mat_type_label(columns[1], columns[2] == "1", columns[3] == "1"),
            selected: false,
        });
    }
    Ok((entries, skipped))
}

/// `save("-v7", caminho, "a", "b")`. `None` se algum nome não for identificador.
fn octave_mat_save_code(path: &Path, names: &[String]) -> Option<String> {
    let args = octave_name_args(names)?;
    let file = octave_path_expr(path);
    Some(format!("save(\"-v7\", {file}, {args});"))
}

/// Carrega cada variável sozinha. Se uma falha, as outras seguem e o stderr diz o nome e o tipo.
fn octave_mat_load_code(path: &Path, entries: &[OctaveMatEntry]) -> Option<String> {
    if entries.is_empty() || !entries.iter().all(|entry| octave_var_name(&entry.name) && safe_type_label(&entry.label)) {
        return None;
    }
    let file = octave_path_expr(path);
    let mut code = String::new();
    for entry in entries {
        code.push_str(&format!(
            "try\n  assignin('base', '{name}', getfield(load({file}, '{name}'), '{name}'));\ncatch\n  fprintf(stderr, \"Não foi possível importar {name} ({label}).\\n\");\nend_try_catch\n",
            name = entry.name,
            label = entry.label,
        ));
    }
    Some(code)
}

fn is_mat_v73(path: &Path) -> std::io::Result<bool> {
    const HDF5_SIGNATURE: &[u8] = b"\x89HDF\r\n\x1a\n";
    let mut bytes = Vec::with_capacity(512 + HDF5_SIGNATURE.len());
    std::fs::File::open(path)?
        .take((512 + HDF5_SIGNATURE.len()) as u64)
        .read_to_end(&mut bytes)?;
    Ok(bytes.starts_with(b"MATLAB 7.3 MAT-file")
        || (bytes.starts_with(b"MATLAB 7.0 MAT-file")
            && bytes.get(512..) == Some(HDF5_SIGNATURE)))
}

fn ensure_mat_extension(path: PathBuf) -> PathBuf {
    if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("mat")) {
        path
    } else {
        let mut name = path.into_os_string();
        name.push(".mat");
        PathBuf::from(name)
    }
}

/// Variáveis marcadas para ler, e o arquivo `.mat`.
pub(super) struct OctaveMatChoice {
    pub path: PathBuf,
    pub entries: Vec<OctaveMatEntry>,
}

pub(super) enum OctaveMatPrompt {
    Save { path: PathBuf, names: Vec<String> },
    Choose(OctaveMatChoice),
    Replace { path: PathBuf, entries: Vec<OctaveMatEntry>, clashes: Vec<String> },
}

impl MATCraft {
    pub(super) fn import_octave_mat(&mut self) {
        let request = DialogRequest::open()
            .directory(self.cwd.clone())
            .filter("Arquivos MATLAB", &["mat"]);
        self.file_dialog(request, |app, path| app.start_octave_mat_import(path));
    }

    pub(super) fn start_octave_mat_import(&mut self, path: PathBuf) {
        let Some(kernel) = self.active.clone().filter(|kernel| self.kernel_is_octave(kernel)) else {
            self.err("Importe .mat com um kernel Octave ativo.");
            return;
        };
        if self.status(&kernel) != KStatus::Idle || self.busy(&kernel) {
            self.err("Aguarde o kernel Octave ficar ocioso para ler o .mat.");
            return;
        }
        // No desktop dá para ler o cabeçalho do arquivo; no navegador ele está no servidor e o
        // aviso de v7.3 não vale a pena uma ida a mais — o Octave dirá se não conseguir ler.
        if !self.platform.is_web() {
            match is_mat_v73(&path) {
                Ok(true) => self.info("MAT v7.3 detectado. A importação depende dos tipos HDF5 que esta instalação do Octave consegue ler."),
                Ok(false) => {}
                Err(error) => {
                    self.err(&format!("Não foi possível abrir {}: {error}", path.display()));
                    return;
                }
            }
        }
        self.uid += 1;
        let token = self.uid;
        self.mat_list = Some((token, path.clone()));
        self.bridge.mat_names(&kernel, octave_mat_names_code(&path), token);
    }

    pub(super) fn receive_mat_names(&mut self, token: u64, result: Result<String, String>) {
        let Some((pending, path)) = self.mat_list.take() else { return };
        if pending != token {
            self.mat_list = Some((pending, path));
            return;
        }
        let stdout = match result {
            Ok(stdout) => stdout,
            Err(error) => {
                self.err(&format!("Não foi possível ler {}: {error}", path.display()));
                return;
            }
        };
        let (entries, skipped) = match octave_mat_names(&stdout) {
            Ok(entries) => entries,
            Err(error) => {
                self.err(&format!("{error} {}", path.display()));
                return;
            }
        };
        if !skipped.is_empty() {
            self.info(&format!("Nomes ignorados no .mat: {}.", skipped.join(", ")));
        }
        if entries.is_empty() {
            self.err("O arquivo .mat não tem variáveis que o Octave possa carregar por aqui.");
            return;
        }
        self.octave_mat = Some(OctaveMatPrompt::Choose(OctaveMatChoice {
            path,
            entries: entries
                .into_iter()
                .map(|mut entry| {
                    entry.selected = true;
                    entry
                })
                .collect(),
        }));
    }

    pub(super) fn save_octave_mat(&mut self, selection: Option<&[String]>) {
        let names: Vec<String> = self
            .vars
            .iter()
            .filter(|variable| selection.is_none_or(|names| names.iter().any(|name| name == &variable.name)))
            .map(|variable| variable.name.clone())
            .collect();
        if names.is_empty() {
            return;
        }
        if !names.iter().all(|name| octave_var_name(name)) {
            self.err("Nome de variável Octave inválido. Nada foi gravado.");
            return;
        }
        let request = DialogRequest::save()
            .directory(self.cwd.clone())
            .file_name("workspace.mat")
            .filter("MATLAB v7", &["mat"]);
        self.file_dialog(request, move |app, path| app.save_octave_mat_to(ensure_mat_extension(path), names));
    }

    /// Depois do seletor: se o arquivo já existe, confirma antes de substituir.
    fn save_octave_mat_to(&mut self, path: PathBuf, names: Vec<String>) {
        match self.platform.stat(&path) {
            crate::platform::Reply::Ready(Ok(_)) => self.octave_mat = Some(OctaveMatPrompt::Save { path, names }),
            crate::platform::Reply::Ready(Err(_)) => self.run_octave_mat_save(&path, &names),
            crate::platform::Reply::Pending(id) => {
                self.platform_actions.insert(id, Box::new(move |app, result| match result {
                    crate::platform::PlatformResult::Stat { .. } => {
                        app.octave_mat = Some(OctaveMatPrompt::Save { path: path.clone(), names: names.clone() });
                    }
                    _ => app.run_octave_mat_save(&path, &names),
                }));
            }
        }
    }

    fn run_octave_mat_save(&mut self, path: &Path, names: &[String]) {
        let Some(code) = octave_mat_save_code(path, names) else {
            self.err("Nome de variável Octave inválido. Nada foi enviado.");
            return;
        };
        self.run_octave_mat(path, &names.join(", "), code);
    }

    fn run_octave_mat_load(&mut self, path: &Path, entries: &[OctaveMatEntry]) {
        let Some(code) = octave_mat_load_code(path, entries) else {
            self.err("Nome de variável Octave inválido. Nada foi enviado.");
            return;
        };
        let listed = entries.iter().map(|entry| entry.name.as_str()).collect::<Vec<_>>().join(", ");
        self.run_octave_mat(path, &listed, code);
    }

    fn run_octave_mat(&mut self, path: &Path, listed: &str, code: String) {
        let Some(kernel) = self.active.clone().filter(|kernel| self.kernel_is_octave(kernel)) else {
            self.err("Esta operação de .mat precisa de um kernel Octave ativo.");
            return;
        };
        if self.status(&kernel) != KStatus::Idle || self.busy(&kernel) {
            self.err("Aguarde o kernel Octave ficar ocioso.");
            return;
        }
        let verb = if code.starts_with("save(") { "salvar" } else { "importar" };
        self.run_in(&kernel, &code, Some(format!("% {verb} {listed} em {}", path.display())));
    }

    pub(super) fn show_octave_mat_prompt(&mut self, ctx: &egui::Context) {
        if let Some(prompt) = self.octave_mat.take() {
            match prompt {
                OctaveMatPrompt::Save { path, names } => {
                    let mut cancel = false;
                    let mut replace = false;
                    let response = egui::Modal::new(egui::Id::new("octave_mat_save")).show(ctx, |ui| {
                        ui.set_width(440.0);
                        ui.label(format!("{} já existe. Substituir o arquivo?", path.display()));
                        ui.label(format!("Variáveis: {}.", names.join(", ")));
                        ui.add_space(DIALOG_GAP);
                        ui.horizontal(|ui| {
                            cancel = ui.button("Cancelar").clicked();
                            replace = ui.button("Substituir").clicked();
                        });
                    });
                    if replace {
                        self.run_octave_mat_save(&path, &names);
                    } else if !cancel && !response.should_close() {
                        self.octave_mat = Some(OctaveMatPrompt::Save { path, names });
                    }
                }
                OctaveMatPrompt::Choose(mut choice) => {
                    let mut cancel = false;
                    let mut load = false;
                    let response = egui::Modal::new(egui::Id::new("octave_mat_choose")).show(ctx, |ui| {
                        ui.set_width(440.0);
                        ui.label(format!("Importar variáveis de {}", choice.path.display()));
                        ui.add_space(DIALOG_LIST_GAP);
                        egui::ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
                            for entry in &mut choice.entries {
                                ui.checkbox(&mut entry.selected, format!("{} ({})", entry.name, entry.label));
                            }
                        });
                        ui.horizontal(|ui| {
                            if ui.button("Selecionar todas").clicked() {
                                for entry in &mut choice.entries {
                                    entry.selected = true;
                                }
                            }
                            if ui.button("Limpar seleção").clicked() {
                                for entry in &mut choice.entries {
                                    entry.selected = false;
                                }
                            }
                        });
                        ui.add_space(DIALOG_GAP);
                        ui.horizontal(|ui| {
                            cancel = ui.button("Cancelar").clicked();
                            let any = choice.entries.iter().any(|entry| entry.selected);
                            load = ui.add_enabled(any, egui::Button::new("Importar")).clicked();
                        });
                    });
                    if load {
                        let path = choice.path.clone();
                        let entries: Vec<OctaveMatEntry> = choice.entries.into_iter().filter(|entry| entry.selected).collect();
                        let clashes: Vec<String> = entries.iter().filter(|entry| self.vars.iter().any(|var| var.name == entry.name)).map(|entry| entry.name.clone()).collect();
                        if clashes.is_empty() {
                            self.run_octave_mat_load(&path, &entries);
                        } else {
                            self.octave_mat = Some(OctaveMatPrompt::Replace { path, entries, clashes });
                        }
                    } else if !cancel && !response.should_close() {
                        self.octave_mat = Some(OctaveMatPrompt::Choose(choice));
                    }
                }
                OctaveMatPrompt::Replace { path, entries, clashes } => {
                    let mut cancel = false;
                    let mut replace = false;
                    let response = egui::Modal::new(egui::Id::new("octave_mat_replace")).show(ctx, |ui| {
                        ui.set_width(440.0);
                        ui.label(format!("Estas variáveis já estão no Workspace e serão substituídas: {}.", clashes.join(", ")));
                        ui.add_space(DIALOG_GAP);
                        ui.horizontal(|ui| {
                            cancel = ui.button("Cancelar").clicked();
                            replace = ui.button("Substituir").clicked();
                        });
                    });
                    if replace {
                        self.run_octave_mat_load(&path, &entries);
                    } else if !cancel && !response.should_close() {
                        self.octave_mat = Some(OctaveMatPrompt::Replace { path, entries, clashes });
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    #[test]
    fn mat_v7_save_and_load_quote_only_identifiers() {
        use super::{ensure_mat_extension, octave_mat_load_code, octave_mat_names, octave_mat_names_code, octave_mat_save_code};
        let path = Path::new("/tmp/ação dados.mat");
        let save = octave_mat_save_code(path, &["a".into(), "b_2".into()]).unwrap();
        assert!(save.starts_with("save(\"-v7\", char(["));
        assert!(save.contains(", 'a', 'b_2');"));
        let load = octave_mat_load_code(path, &[
            super::OctaveMatEntry { name: "a".into(), label: "double".into(), selected: true },
            super::OctaveMatEntry { name: "celula".into(), label: "cell".into(), selected: true },
            super::OctaveMatEntry { name: "esparsa".into(), label: "double esparsa".into(), selected: true },
        ]).unwrap();
        assert!(load.contains("assignin('base', 'a', getfield(load(char(["));
        assert!(load.contains("Não foi possível importar celula (cell)."));
        assert!(load.contains("Não foi possível importar esparsa (double esparsa)."));
        assert!(octave_mat_save_code(path, &["a';system('rm')".into()]).is_none());
        assert!(octave_mat_load_code(path, &[]).is_none());
        assert!(octave_mat_load_code(path, &[super::OctaveMatEntry { name: "a".into(), label: "cell');disp('x".into(), selected: true }]).is_none());
        let list = octave_mat_names_code(path);
        assert!(list.contains("whos(\"-file\", char(["));
        assert!(list.contains(".sparse"));
        let stdout = "lixo\n@@sci-ide:mat@@\nescalar\tdouble\t0\t0\nesparsa\tdouble\t1\t0\ncomplexo\tdouble\t0\t1\ncelula\tcell\t0\t0\nestrutura\tstruct\t0\t0\n1bad\tdouble\t0\t0\n@@sci-ide:mat-end@@\n";
        let (names, skipped) = octave_mat_names(stdout).unwrap();
        assert_eq!(
            names.iter().map(|entry| (entry.name.as_str(), entry.label.as_str())).collect::<Vec<_>>(),
            [("escalar", "double"), ("esparsa", "double esparsa"), ("complexo", "double complexa"), ("celula", "cell"), ("estrutura", "struct")]
        );
        assert_eq!(skipped, ["1bad\tdouble\t0\t0"]);
        assert!(octave_mat_names("sem marcador").is_err());
        assert_eq!(ensure_mat_extension(Path::new("workspace").to_path_buf()).extension().unwrap(), "mat");
        assert_eq!(ensure_mat_extension(Path::new("ja.MAT").to_path_buf()).extension().unwrap(), "MAT");
    }

    #[test]
    fn detects_current_and_legacy_mat_hdf5_headers() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sample.mat");
        std::fs::write(&path, b"MATLAB 7.3 MAT-file").unwrap();
        assert!(super::is_mat_v73(&path).unwrap());

        let mut legacy = b"MATLAB 7.0 MAT-file".to_vec();
        legacy.resize(512, 0);
        std::fs::write(&path, &legacy).unwrap();
        assert!(!super::is_mat_v73(&path).unwrap());
        legacy.extend_from_slice(b"\x89HDF\r\n\x1a\n");
        std::fs::write(&path, &legacy).unwrap();
        assert!(super::is_mat_v73(&path).unwrap());
    }

    #[test]
    fn octave_v7_roundtrip_keeps_the_six_types_and_reports_a_missing_one() {
        let dir = std::env::temp_dir().join(format!("matcraft-mat-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mat = dir.join("ação").join("tipos.mat");
        std::fs::create_dir_all(mat.parent().unwrap()).unwrap();
        let names = ["escalar", "matriz", "complexo", "esparsa", "estrutura", "celula"];
        let labels = ["double", "double", "double complexa", "double esparsa", "struct", "cell"];
        let owned: Vec<String> = names.iter().map(|name| (*name).to_string()).collect();
        let entries: Vec<super::OctaveMatEntry> = names.iter().zip(labels).map(|(name, label)| super::OctaveMatEntry {
            name: (*name).into(),
            label: (*label).into(),
            selected: true,
        }).collect();
        let save = super::octave_mat_save_code(&mat, &owned).unwrap();
        let load = super::octave_mat_load_code(&mat, &entries).unwrap();
        let missing = super::octave_mat_load_code(&mat, &[super::OctaveMatEntry { name: "ausente".into(), label: "double".into(), selected: true }]).unwrap();
        let script = format!(
            r#"escalar = 42;
matriz = [1 2; 3 NaN];
complexo = [1+2i, 3-4i];
esparsa = sparse([1 0 0; 0 0 5]);
estrutura = struct("n", 7, "t", "ação");
celula = {{1, "ação"; [1 2], 3+4i}};
{save}
clear escalar matriz complexo esparsa estrutura celula
{load}
printf("escalar %d\n", isequaln(escalar, 42));
printf("matriz %d\n", isequaln(matriz, [1 2; 3 NaN]));
printf("complexo %d\n", isequaln(complexo, [1+2i, 3-4i]));
printf("esparsa %d\n", issparse(esparsa) && isequaln(full(esparsa), [1 0 0; 0 0 5]));
printf("estrutura %d\n", isequaln(estrutura, struct("n", 7, "t", "ação")));
printf("celula %d\n", isequaln(celula, {{1, "ação"; [1 2], 3+4i}}));
ausente = 17;
{missing}
assert(ausente == 17);
"#
        );
        let file = dir.join("roundtrip.m");
        std::fs::write(&file, script).unwrap();
        let output = std::process::Command::new("octave-cli").arg("--quiet").arg(&file).output().expect("octave-cli");
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "stdout={stdout} stderr={stderr}");
        for kind in ["escalar 1", "matriz 1", "complexo 1", "esparsa 1", "estrutura 1", "celula 1"] {
            assert!(stdout.contains(kind), "{stdout}");
        }
        assert!(stderr.contains("Não foi possível importar ausente (double)."), "{stderr}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
