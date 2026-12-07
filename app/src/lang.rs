// SPDX-License-Identifier: AGPL-3.0-or-later
//! O que muda de uma linguagem para outra: prompt, extensão, palavras-chave e o código que a interface gera.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    Julia,
    Python,
    R,
    Matlab,
    Other,
}

impl Lang {
    /// A linguagem do código gerado para figuras (Show Code / Generate Function); sem kernel conhecido, Python.
    pub fn plot_lang(self) -> Lang {
        match self {
            Lang::Matlab | Lang::Other => Lang::Python,
            l => l,
        }
    }

    pub fn from_kernel_language(l: &str) -> Lang {
        match l.to_lowercase().as_str() {
            "julia" => Lang::Julia,
            "python" | "python3" => Lang::Python,
            "r" => Lang::R,
            // O kernel do Octave declara `octave`; um kernel de MATLAB declara `matlab`.
            // Ambos usam a mesma extensão `.m` e o mesmo esquema de seções.
            "octave" | "matlab" => Lang::Matlab,
            _ => Lang::Other,
        }
    }

    pub fn from_path(p: &str) -> Option<Lang> {
        let ext = p.rsplit_once('.').map(|(_, e)| e.to_lowercase())?;
        Some(match ext.as_str() {
            "jl" => Lang::Julia,
            "py" | "ipy" => Lang::Python,
            "r" => Lang::R,
            "m" => Lang::Matlab,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Lang::Julia => "Julia",
            Lang::Python => "Python",
            Lang::R => "R",
            Lang::Matlab => "MATLAB/Octave",
            Lang::Other => "Kernel",
        }
    }

    pub fn prompt(self) -> &'static str {
        match self {
            Lang::Julia => "julia>",
            Lang::Python => ">>>",
            Lang::R => ">",
            Lang::Matlab => "octave>",
            Lang::Other => "In:",
        }
    }

    pub fn ext(self) -> &'static str {
        match self {
            Lang::Julia => "jl",
            Lang::Python => "py",
            Lang::R => "R",
            Lang::Matlab => "m",
            Lang::Other => "txt",
        }
    }

    pub fn file_label(self) -> &'static str {
        match self {
            Lang::Julia => "Julia source file",
            Lang::Python => "Python source file",
            Lang::R => "R source file",
            Lang::Matlab => "MATLAB/Octave source file",
            Lang::Other => "Plain text",
        }
    }

    pub fn color(self) -> egui::Color32 {
        match self {
            Lang::Julia => egui::Color32::from_rgb(0x95, 0x58, 0xb2),
            Lang::Python => egui::Color32::from_rgb(0x37, 0x76, 0xab),
            Lang::R => egui::Color32::from_rgb(0x20, 0x65, 0xb8),
            Lang::Matlab => egui::Color32::from_rgb(0xb0, 0x57, 0x24),
            Lang::Other => egui::Color32::GRAY,
        }
    }

    pub fn comment(self) -> &'static str {
        if self == Lang::Matlab { "%" } else { "#" }
    }

    pub fn keywords(self) -> &'static [&'static str] {
        match self {
            Lang::Julia => &[
                "using", "import", "function", "end", "return", "if", "else", "elseif", "for", "in", "while", "struct", "mutable", "module",
                "begin", "let", "do", "try", "catch", "finally", "const", "global", "local", "true", "false", "nothing", "macro", "break", "continue",
            ],
            Lang::Python => &[
                "import", "from", "def", "return", "if", "else", "elif", "for", "in", "while", "class", "with", "as", "None", "True", "False",
                "try", "except", "finally", "lambda", "yield", "pass", "break", "continue", "and", "or", "not", "is", "global", "raise",
            ],
            Lang::R => &["library", "function", "return", "if", "else", "for", "in", "while", "repeat", "TRUE", "FALSE", "NULL", "NA", "Inf", "NaN", "next", "break"],
            Lang::Matlab => crate::editor::MATLAB_KEYWORDS,
            Lang::Other => &[],
        }
    }

    /// Uma linha que inicia uma seção (como o `%%` do MATLAB).
    pub fn is_section_break(self, line: &str) -> bool {
        let t = line.trim_start();
        if self == Lang::Matlab { return t.starts_with("%%"); }
        t.starts_with("##") || t.starts_with("# %%") || t.starts_with("#%%") || t.starts_with("%%")
    }

    pub fn section_break(self) -> &'static str {
        match self {
            Lang::Python => "# %%",
            Lang::Matlab => "%%",
            _ => "##",
        }
    }

    /// Código que muda a pasta de trabalho do kernel.
    pub fn cd(self, dir: &str) -> Option<String> {
        let q = quote_for(self, dir);
        Some(match self {
            Lang::Julia => format!("cd({q})"),
            Lang::Python => format!("import os as __os; __os.chdir({q}); del __os"),
            Lang::R => format!("setwd({q})"),
            Lang::Matlab | Lang::Other => return None,
        })
    }

    /// Código que roda um arquivo inteiro.
    pub fn run_file(self, path: &str) -> Option<String> {
        let q = quote_for(self, path);
        Some(match self {
            Lang::Julia => format!("include({q})"),
            Lang::Python => format!("exec(compile(open({q}).read(), {q}, 'exec'))"),
            Lang::R => format!("source({q}, echo = FALSE, print.eval = TRUE)"),
            Lang::Matlab | Lang::Other => return None,
        })
    }

    pub fn clear_workspace(self) -> Option<&'static str> {
        Some(match self {
            Lang::Python => "%reset -f",
            Lang::R => "rm(list = ls())",
            Lang::Julia => "for __n in names(Main; all = false)\n    __n in (:Base, :Core, :Main, :ans) && continue\n    isdefined(Main, __n) && !isconst(Main, __n) && Core.eval(Main, :($(__n) = nothing))\nend",
            Lang::Matlab | Lang::Other => return None,
        })
    }

    /// Código de um gráfico rápido (aba PLOTS) da variável `v`.
    pub fn plot_code(self, kind: PlotKind, v: &str) -> Option<String> {
        use PlotKind::*;
        Some(match self {
            Lang::Python => {
                let body = match kind {
                    Line => format!("__plt.plot({v})"),
                    Bar => format!("__y = __np.ravel(__np.asarray({v})); __plt.bar(range(len(__y)), __y)"),
                    Scatter => format!("__y = __np.ravel(__np.asarray({v})); __plt.scatter(range(len(__y)), __y, s=12)"),
                    Histogram => format!("__plt.hist(__np.ravel(__np.asarray({v})), bins='auto')"),
                    Area => format!("__y = __np.ravel(__np.asarray({v})); __plt.fill_between(range(len(__y)), __y, alpha=0.6)"),
                    Pie => format!("__plt.pie(__np.abs(__np.ravel(__np.asarray({v}))))"),
                    Heatmap => format!("__plt.imshow(__np.atleast_2d(__np.asarray({v})), aspect='auto', cmap='viridis'); __plt.colorbar()"),
                    Contour => format!("__plt.contourf(__np.atleast_2d(__np.asarray({v})), cmap='viridis'); __plt.colorbar()"),
                    Surf => format!("__Z = __np.atleast_2d(__np.asarray({v})); __ax = __plt.gcf().add_subplot(projection='3d'); __X, __Y = __np.meshgrid(range(__Z.shape[1]), range(__Z.shape[0])); __ax.plot_surface(__X, __Y, __Z, cmap='viridis')"),
                };
                format!("import matplotlib.pyplot as __plt, numpy as __np\n__plt.figure()\n{body}\n__plt.title('{v}')\n__plt.show()")
            }
            Lang::Julia => {
                let (f, a) = match kind {
                    Line => ("plot", format!("{v}")),
                    Bar => ("bar", format!("vec({v})")),
                    Scatter => ("scatter", format!("vec({v})")),
                    Histogram => ("histogram", format!("vec({v})")),
                    Area => ("plot", format!("vec({v}); fillrange = 0, fillalpha = 0.5")),
                    Pie => ("pie", format!("abs.(vec({v}))")),
                    Heatmap => ("heatmap", format!("{v}")),
                    Contour => ("contourf", format!("{v}")),
                    Surf => ("surface", format!("{v}")),
                };
                let sep = if a.contains(';') { "," } else { ";" };
                format!("using Plots\ndisplay(\"image/png\", {f}({a}{sep} title = \"{v}\", legend = false))")
            }
            Lang::R => match kind {
                Line => format!("plot({v}, type = 'l', main = '{v}')"),
                Bar => format!("barplot(as.vector({v}), main = '{v}')"),
                Scatter => format!("plot(as.vector({v}), main = '{v}')"),
                Histogram => format!("hist(as.vector({v}), main = '{v}')"),
                Area => format!("plot(as.vector({v}), type = 'h', main = '{v}')"),
                Pie => format!("pie(abs(as.vector({v})), main = '{v}')"),
                Heatmap => format!("image(as.matrix({v}), main = '{v}')"),
                Contour => format!("filled.contour(as.matrix({v}), main = '{v}')"),
                Surf => format!("persp(as.matrix({v}), theta = 30, phi = 30, col = 'lightblue', main = '{v}')"),
            },
            Lang::Matlab | Lang::Other => return None,
        })
    }

    /// Código de importação de um arquivo de dados para a variável `name`.
    pub fn import_code(self, path: &str, name: &str) -> Option<String> {
        let q = quote_for(self, path);
        let lower = path.to_lowercase();
        let csv = lower.ends_with(".csv") || lower.ends_with(".tsv") || lower.ends_with(".txt");
        Some(match self {
            Lang::Python if csv => format!("import pandas as pd\n{name} = pd.read_csv({q}, sep=None, engine='python')\n{name}.head()"),
            Lang::Python => format!("import numpy as np\n{name} = np.load({q})"),
            Lang::Julia => format!("using DelimitedFiles\n{name} = readdlm({q}, ',')"),
            Lang::R => format!("{name} <- read.csv({q})\nhead({name})"),
            Lang::Matlab | Lang::Other => return None,
        })
    }

    pub fn template(self, kind: &str) -> Option<&'static str> {
        Some(match (self, kind) {
            (Lang::Python, "Function") => "def my_function(value):\n    return value\n",
            (Lang::Julia, "Function") => "function my_function(value)\n    return value\nend\n",
            (Lang::R, "Function") => "my_function <- function(value) {\n  value\n}\n",
            (Lang::Python, "Live Script") => "# %% First section\nvalue = 1\n\n# %% Next section\nprint(value)\n",
            (Lang::Julia, "Live Script") => "# %% First section\nvalue = 1\n\n# %% Next section\nprintln(value)\n",
            (Lang::R, "Live Script") => "# %% First section\nvalue <- 1\n\n# %% Next section\nprint(value)\n",
            (Lang::Python, "Live Function") => "# %% Live function\ndef my_live_function(value):\n    \"\"\"Run this function and the example below to test it.\"\"\"\n    return value\n\n# %% Example\nprint(my_live_function(1))\n",
            (Lang::Julia, "Live Function") => "# %% Live function\nfunction my_live_function(value)\n    return value\nend\n\n# %% Example\nprintln(my_live_function(1))\n",
            (Lang::R, "Live Function") => "# %% Live function\nmy_live_function <- function(value) {\n  value\n}\n\n# %% Example\nprint(my_live_function(1))\n",
            (Lang::Python, "Class") => "class MyClass:\n    def __init__(self, value):\n        self.value = value\n",
            (Lang::Julia, "Class") => "struct MyType{T}\n    value::T\nend\n",
            (Lang::R, "Class") => "methods::setClass(\"MyClass\", slots = c(value = \"numeric\"))\n",
            (Lang::Python, "Test Class") => "import unittest\n\nclass MyTests(unittest.TestCase):\n    def test_example(self):\n        self.assertEqual(1 + 1, 2)\n\nunittest.main(argv=[''], exit=False)\n",
            (Lang::Julia, "Test Class") => "using Test\n\n@testset \"Example\" begin\n    @test 1 + 1 == 2\nend\n",
            (Lang::R, "Test Class") => "stopifnot(1 + 1 == 2)\n",
            _ => return None,
        })
    }

    pub fn package_command(self, name: &str, install: bool) -> Option<String> {
        if !name.starts_with(|ch: char| ch.is_ascii_alphanumeric())
            || !name.chars().all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.'))
        {
            return None;
        }
        let name = quote_for(self, name);
        match (self, install) {
            (Lang::Python, true) => Some(format!("__import__('subprocess').run([__import__('sys').executable, '-m', 'pip', 'install', {name}], check=True);")),
            (Lang::Python, false) => Some(format!("__import__('subprocess').run([__import__('sys').executable, '-m', 'pip', 'uninstall', '-y', {name}], check=True);")),
            (Lang::Julia, true) => Some(format!("import Pkg\nPkg.add({name})")),
            (Lang::Julia, false) => Some(format!("import Pkg\nPkg.rm({name})")),
            (Lang::R, true) => Some(format!("utils::install.packages({name}, repos = 'https://cloud.r-project.org')")),
            (Lang::R, false) => Some(format!("utils::remove.packages({name})")),
            (Lang::Matlab | Lang::Other, _) => None,
        }
    }

    pub fn sample_script(self) -> &'static str {
        match self {
            Lang::Julia => "## Exemplo: sinal amortecido\nt = range(0, 10, length = 500)\ny = exp.(-0.3 .* t) .* sin.(2pi .* t)\nA = randn(4, 4)\n\n## Resultado\nprintln(\"pico = \", maximum(y))\n",
            Lang::Python => "# %% Exemplo: sinal amortecido\nimport numpy as np\nt = np.linspace(0, 10, 500)\ny = np.exp(-0.3 * t) * np.sin(2 * np.pi * t)\nA = np.random.randn(4, 4)\n\n# %% Resultado\nprint('pico =', y.max())\n",
            Lang::R => "## Exemplo: sinal amortecido\nt <- seq(0, 10, length.out = 500)\ny <- exp(-0.3 * t) * sin(2 * pi * t)\nA <- matrix(rnorm(16), 4, 4)\n\n## Resultado\ncat('pico =', max(y), '\\n')\n",
            Lang::Matlab | Lang::Other => "",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PlotKind {
    Line,
    Bar,
    Scatter,
    Histogram,
    Area,
    Pie,
    Heatmap,
    Contour,
    Surf,
}

/// Texto entre aspas duplas, seguro para Julia, Python e R.
pub fn quote_for(lang: Lang, s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '\\' => o.push_str("\\\\"),
            '"' => o.push_str("\\\""),
            '$' if lang == Lang::Julia => o.push_str("\\$"),
            '\n' => o.push_str("\\n"),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kernel_language_maps_octave_and_matlab_to_the_m_extension() {
        assert_eq!(Lang::from_kernel_language("octave"), Lang::Matlab);
        assert_eq!(Lang::from_kernel_language("MATLAB"), Lang::Matlab);
        assert_eq!(Lang::from_kernel_language("octave").ext(), "m");
        assert_eq!(Lang::from_kernel_language("julia"), Lang::Julia);
        assert_eq!(Lang::from_kernel_language("python"), Lang::Python);
        assert_eq!(Lang::from_kernel_language("r"), Lang::R);
        assert_eq!(Lang::from_kernel_language("scilab"), Lang::Other);
    }
}
