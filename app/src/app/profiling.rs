// SPDX-License-Identifier: AGPL-3.0-or-later
//! Run and Time: coleta comum de medições de linha dos kernels suportados.

use super::*;
use crate::lang::quote_for;
use base64::Engine as _;
#[path = "profiling_view.rs"]
mod view;
use std::sync::Arc;
use view::ProfileView;

#[derive(Default)]
pub(super) struct ProfilerWindowState {
    view: ProfileView,
    events: Vec<ProfilerEvent>,
}

enum ProfilerEvent {
    Close,
    RunTimed,
    BenchmarkSelection,
    OpenLine(String, usize),
}

const PROFILE_SCRIPT_FILE: &str = "<script>";

/// Respiro de 8 pt entre o cabeçalho e o gráfico do benchmark (desenho da janela).
const BENCHMARK_GAP: f32 = 8.0;

#[derive(Clone)]
pub(super) struct ProfileRequest {
    token: String,
    source: String,
    script_uid: u64,
    script_name: String,
    lang: Lang,
}

#[derive(Clone)]
pub(super) struct ProfileLine {
    pub file: String,
    pub line: usize,
    pub samples: u64,
    pub self_ns: u64,
    pub total_ns: u64,
}

#[derive(Clone)]
pub(super) struct ProfileReport {
    pub script_uid: u64,
    pub script_name: String,
    pub source: String,
    pub external_sources: std::collections::BTreeMap<String, String>,
    pub lang: Lang,
    pub elapsed_ns: u64,
    compile_ns: Option<u64>,
    benchmark: Option<BenchmarkSummary>,
    pub lines: Vec<ProfileLine>,
    blocks: Vec<ProfileBlock>,
    details: view::ProfileDetails,
    pub method: &'static str,
}

#[derive(Clone)]
struct ProfileBlock {
    line: usize,
    count: u64,
    elapsed_ns: u64,
}

#[derive(Clone)]
struct BenchmarkSummary {
    median_ns: f64,
    minimum_ns: f64,
    samples: u64,
    bytes: u64,
    allocations: u64,
}

impl BenchmarkSummary {
    fn parse(mut fields: std::str::Split<'_, char>) -> Option<Self> {
        let median_ns: f64 = fields.next()?.parse().ok()?;
        let minimum_ns: f64 = fields.next()?.parse().ok()?;
        let samples = fields.next()?.parse().ok()?;
        let bytes = fields.next()?.parse().ok()?;
        let allocations = fields.next()?.parse().ok()?;
        (median_ns.is_finite() && minimum_ns.is_finite() && minimum_ns >= 0.0 && median_ns >= minimum_ns && samples > 0)
            .then_some(Self { median_ns, minimum_ns, samples, bytes, allocations })
    }
}

pub(super) struct ProfileCapture {
    request: ProfileRequest,
    buffer: String,
    payload: String,
    capturing: bool,
    complete: bool,
}

impl ProfileRequest {
    pub(super) fn new(token: String, script: &Script) -> Self {
        Self {
            token,
            source: script.text.clone(),
            script_uid: script.uid,
            script_name: script.name.clone(),
            lang: script.lang,
        }
    }

    fn begin_marker(&self) -> String {
        format!("__MATCRAFT_PROFILE_BEGIN_{}__", self.token)
    }

    fn end_marker(&self) -> String {
        format!("__MATCRAFT_PROFILE_END_{}__", self.token)
    }

    fn method(&self) -> &'static str {
        match self.lang {
            Lang::Python => "Python: instrumentação por linha em arquivos .py da pasta de trabalho (sys.settrace; inclui overhead do tracer).",
            Lang::Julia => "Julia: amostragem do Profile stdlib; tempos estimados a partir dos samples.",
            Lang::R => "R: Rprof com line.profiling; amostragem de CPU, intervalo de 10 ms.",
            Lang::Matlab | Lang::Other => "Método de profiling indisponível.",
        }
    }

    fn parse(&self, payload: &str) -> Result<ProfileReport, String> {
        let mut elapsed_ns = None;
        let mut compile_ns = None;
        let mut benchmark = None;
        let mut lines = Vec::new();
        let mut blocks = Vec::new();
        let mut external_sources = std::collections::BTreeMap::new();
        let mut details = view::ProfileDetails::default();
        for line in payload.lines().map(str::trim).filter(|line| !line.is_empty()) {
            let mut fields = line.split('\t');
            match fields.next() {
                Some("META") => {
                    let elapsed = fields.next().and_then(|v| v.parse::<u64>().ok());
                    if elapsed.is_none() || fields.next().is_none() {
                        return Err("Metadados de profiling inválidos.".into());
                    }
                    elapsed_ns = elapsed;
                }
                Some("ERROR") => return Err(fields.collect::<Vec<_>>().join("\t")),
                Some("COMPILE") => compile_ns = fields.next().and_then(|v| v.parse().ok()),
                Some("SAMPLE_BUFFER_FULL") => details.sample_buffer_full = true,
                Some("STACK") => details.add_stack(fields, false)?,
                Some("PYSTACK") => details.add_stack(fields, true)?,
                Some("SOURCE") => {
                    let file = decode_profile_text(fields.next().ok_or("Caminho de fonte ausente.")?)?;
                    let source = decode_profile_text(fields.next().ok_or("Conteúdo de fonte ausente.")?)?;
                    if !file.is_empty() && file != PROFILE_SCRIPT_FILE {
                        external_sources.insert(file, source);
                    }
                }
                Some("BLOCK") => {
                    let mut numbers = fields.map(str::parse);
                    let (Some(Ok(line)), Some(Ok(count)), Some(Ok(elapsed_ns))) =
                        (numbers.next(), numbers.next(), numbers.next())
                    else { return Err("Medição de bloco inválida.".into()); };
                    let line = usize::try_from(line).ok().filter(|line| *line > 0)
                        .ok_or("Linha de bloco inválida.")?;
                    blocks.push(ProfileBlock { line, count, elapsed_ns });
                }
                Some("BENCHMARK") => {
                    benchmark = Some(BenchmarkSummary::parse(fields).ok_or("Medições de benchmark inválidas.")?);
                }
                Some("LINE") => {
                    let values = fields
                        .take(4)
                        .map(str::parse::<u64>)
                        .collect::<Result<Vec<_>, _>>()
                        .map_err(|_| "Medição de linha inválida.".to_string())?;
                    if values.len() != 4 || values[0] == 0 {
                        return Err("Medição de linha incompleta.".into());
                    }
                    lines.push(ProfileLine {
                        file: PROFILE_SCRIPT_FILE.into(),
                        line: values[0] as usize,
                        samples: values[1],
                        self_ns: values[2],
                        total_ns: values[3],
                    });
                }
                Some("PYLINE") => {
                    let file = decode_profile_text(fields.next().ok_or("Caminho da linha ausente.")?)?;
                    let values = fields.take(4).map(str::parse::<u64>).collect::<Result<Vec<_>, _>>()
                        .map_err(|_| "Medição de linha Python inválida.".to_string())?;
                    if values.len() != 4 || values[0] == 0 {
                        return Err("Medição de linha Python incompleta.".into());
                    }
                    lines.push(ProfileLine {
                        file,
                        line: values[0] as usize,
                        samples: values[1],
                        self_ns: values[2],
                        total_ns: values[3],
                    });
                }
                _ => {}
            }
        }
        if elapsed_ns.is_none() && benchmark.is_none() {
            return Err("O kernel não retornou o resumo do profiler.".into());
        }
        lines.sort_by(|left, right| (&left.file, left.line).cmp(&(&right.file, right.line)));
        Ok(ProfileReport {
            script_uid: self.script_uid,
            script_name: self.script_name.clone(),
            source: self.source.clone(),
            external_sources,
            lang: self.lang,
            elapsed_ns: elapsed_ns.unwrap_or_default(),
            compile_ns,
            benchmark,
            lines,
            blocks,
            details,
            method: self.method(),
        })
    }
}

impl ProfileCapture {
    pub(super) fn new(request: ProfileRequest) -> Self {
        Self { request, buffer: String::new(), payload: String::new(), capturing: false, complete: false }
    }

    pub(super) fn consume(&mut self, text: &str) -> String {
        if self.complete {
            return text.to_string();
        }
        self.buffer.push_str(text);
        let begin = self.request.begin_marker();
        let end = self.request.end_marker();
        let mut visible = String::new();
        loop {
            if self.capturing {
                if let Some(position) = self.buffer.find(&end) {
                    self.payload.push_str(&self.buffer[..position]);
                    self.buffer.drain(..position + end.len());
                    if self.buffer.starts_with("\r\n") {
                        self.buffer.drain(..2);
                    } else if self.buffer.starts_with('\n') {
                        self.buffer.drain(..1);
                    }
                    self.capturing = false;
                    self.complete = true;
                    visible.push_str(&self.buffer);
                    self.buffer.clear();
                    break;
                }
                let split = self.buffer.len() - suffix_prefix_len(&self.buffer, &end);
                self.payload.push_str(&self.buffer[..split]);
                self.buffer.drain(..split);
                break;
            }
            if let Some(position) = self.buffer.find(&begin) {
                visible.push_str(&self.buffer[..position]);
                self.buffer.drain(..position + begin.len());
                self.capturing = true;
                continue;
            }
            let keep = suffix_prefix_len(&self.buffer, &begin);
            let split = self.buffer.len() - keep;
            let mut safe_split = split;
            while !self.buffer.is_char_boundary(safe_split) {
                safe_split -= 1;
            }
            visible.push_str(&self.buffer[..safe_split]);
            self.buffer.drain(..safe_split);
            break;
        }
        visible
    }

    pub(super) fn finish(self) -> (String, Result<ProfileReport, String>) {
        let visible = if self.capturing { String::new() } else { self.buffer };
        let report = if self.complete {
            self.request.parse(&self.payload)
        } else {
            Err("A execução terminou sem completar a coleta do profiler.".into())
        };
        (visible, report)
    }
}

fn suffix_prefix_len(buffer: &str, marker: &str) -> usize {
    (1..=buffer.len().min(marker.len().saturating_sub(1)))
        .rev()
        .find(|&len| buffer.is_char_boundary(buffer.len() - len) && buffer.as_bytes()[buffer.len() - len..] == marker.as_bytes()[..len])
        .unwrap_or(0)
}

pub(super) fn timed_code(lang: Lang, source: &str, token: &str) -> Option<String> {
    timed_code_with_roots(lang, source, token, &[std::path::PathBuf::from(".")])
}

pub(super) fn timed_code_with_roots(lang: Lang, source: &str, token: &str, roots: &[std::path::PathBuf]) -> Option<String> {
    let template = match lang {
        Lang::Python => PYTHON_PROFILE,
        Lang::Julia => JULIA_PROFILE,
        Lang::R => R_PROFILE,
        Lang::Matlab | Lang::Other => return None,
    };
    let roots = roots.iter().map(|root| quote_for(lang, &root.to_string_lossy())).collect::<Vec<_>>().join(", ");
    Some(render_timing_code(template, lang, source, token)
        .replace("@@ROOTS@@", &format!("[{roots}]")))
}

fn decode_profile_text(encoded: &str) -> Result<String, String> {
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(encoded)
        .map_err(|_| "Texto de profiling Python inválido.".to_string())?;
    String::from_utf8(bytes).map_err(|_| "Texto de profiling Python não está em UTF-8.".into())
}

fn render_timing_code(template: &str, lang: Lang, source: &str, token: &str) -> String {
    template
        .replace("@@TOKEN@@", token)
        .replace("@@BEGIN@@", &quote_for(lang, &format!("__MATCRAFT_PROFILE_BEGIN_{token}__")))
        .replace("@@END@@", &quote_for(lang, &format!("__MATCRAFT_PROFILE_END_{token}__")))
        .replace("@@SOURCE@@", &quote_for(lang, source))
}

const PYTHON_PROFILE: &str = r#"
def __matcraft_profile_@@TOKEN@@():
    import base64 as _sd_base64
    import linecache as _sd_linecache
    import os as _sd_os
    import sys as _sd_sys
    import time as _sd_time
    _sd_source = @@SOURCE@@
    _sd_roots = tuple(_sd_os.path.realpath(root) for root in @@ROOTS@@)
    _sd_filename = "<matcraft-profile-@@TOKEN@@>"
    _sd_main_file = "<script>"
    _sd_begin = @@BEGIN@@
    _sd_end = @@END@@
    _sd_lines = {}
    _sd_states = {}
    _sd_stacks = {}
    _sd_file_sources = {}

    def _sd_encode(value):
        return _sd_base64.urlsafe_b64encode(value.encode("utf-8")).decode("ascii").rstrip("=")

    def _sd_file(frame):
        filename = frame.f_code.co_filename
        if filename == _sd_filename:
            return _sd_main_file
        if not filename or filename.startswith("<"):
            return None
        path = _sd_os.path.realpath(filename)
        try:
            if not any(_sd_os.path.commonpath((root, path)) == root for root in _sd_roots):
                return None
        except ValueError:
            return None
        if not path.lower().endswith(".py"):
            return None
        _sd_file_sources.setdefault(path, "".join(_sd_linecache.getlines(path)))
        return path

    def _sd_finish_self(state, now):
        if state["self_start"] is None:
            return
        duration = now - state["self_start"]
        _sd_lines[(state["file"], state["line"])][1] += duration
        key = state["ancestors"] + ((state["file"], state["line"], state["name"]),)
        count, elapsed = _sd_stacks.get(key, (0, 0))
        _sd_stacks[key] = count + 1, elapsed + duration

    def _sd_finish_line(state, now):
        line = state["line"]
        if line is None:
            return
        stats = _sd_lines.setdefault((state["file"], line), [0, 0, 0])
        stats[2] += now - state["line_start"]
        _sd_finish_self(state, now)

    def _sd_trace(frame, event, arg):
        now = _sd_time.perf_counter_ns()
        key = id(frame)
        state = _sd_states.get(key)
        if event == "call":
            parent = frame.f_back
            parent_state = _sd_states.get(id(parent)) if parent is not None else None
            ancestors = ()
            if parent_state is not None:
                ancestors = parent_state["ancestors"]
                if parent_state["line"] is not None:
                    ancestors += ((parent_state["file"], parent_state["line"], parent_state["name"]),)
                    _sd_finish_self(parent_state, now)
                    parent_state["self_start"] = None
            source_file = _sd_file(frame)
            name = getattr(frame.f_code, "co_qualname", frame.f_code.co_name)
            name = str(name).replace("\t", " ").replace("\n", " ").replace("\r", " ")
            _sd_states[key] = {"line": None, "line_start": now, "self_start": None, "tracked": source_file is not None,
                               "file": source_file, "name": name, "ancestors": ancestors}
            frame.f_trace_lines = source_file is not None
            return _sd_trace
        if state is None:
            return _sd_trace
        if event == "line" and state["tracked"]:
            _sd_finish_line(state, now)
            line = frame.f_lineno
            state["line"] = line
            state["line_start"] = now
            state["self_start"] = now
            _sd_lines.setdefault((state["file"], line), [0, 0, 0])[0] += 1
        elif event == "return":
            if state["tracked"]:
                _sd_finish_line(state, now)
            _sd_states.pop(key, None)
            parent = frame.f_back
            parent_state = _sd_states.get(id(parent)) if parent is not None else None
            if parent_state is not None and parent_state["line"] is not None:
                parent_state["self_start"] = now
        return _sd_trace

    _sd_start = _sd_time.perf_counter_ns()
    _sd_previous_trace = _sd_sys.gettrace()
    try:
        _sd_sys.settrace(_sd_trace)
        exec(compile(_sd_source, _sd_filename, "exec"), globals(), globals())
    finally:
        _sd_sys.settrace(_sd_previous_trace)
        _sd_elapsed = _sd_time.perf_counter_ns() - _sd_start
        print("\n" + _sd_begin)
        print("META\t{}\t0".format(_sd_elapsed))
        for _sd_path, _sd_text in _sd_file_sources.items():
            print("SOURCE\t{}\t{}".format(_sd_encode(_sd_path), _sd_encode(_sd_text)))
        for (_sd_path, _sd_line), (_sd_hits, _sd_self, _sd_total) in sorted(_sd_lines.items()):
            print("PYLINE\t{}\t{}\t{}\t{}\t{}".format(
                _sd_encode(_sd_path), _sd_line, _sd_hits, _sd_self, _sd_total))
        for _sd_path, (count, elapsed) in _sd_stacks.items():
            print("PYSTACK", count, elapsed, elapsed,
                  *(f"{_sd_encode(file)}:{line}:{name}" for file, line, name in _sd_path), sep="\t")
        print(_sd_end)

try:
    __matcraft_profile_@@TOKEN@@()
finally:
    globals().pop("__matcraft_profile_@@TOKEN@@", None)
"#;

const JULIA_PROFILE: &str = r#"
using Profile
let __sd_source = @@SOURCE@@,
    __sd_filename = "<matcraft-profile-@@TOKEN@@>",
    __sd_begin = @@BEGIN@@,
    __sd_end = @@END@@
    __sd_old_length = try length(Profile.fetch()) catch; 0 end
    # Locate the expressions that include_string will evaluate. Its mapexpr hook
    # marks each boundary and returns the original expression unchanged.
    __sd_locations = Int[]
    __sd_ast = Meta.parseall(__sd_source; filename=__sd_filename)
    if Meta.isexpr(__sd_ast, :toplevel)
        __sd_line = 1
        for entry in __sd_ast.args
            if entry isa LineNumberNode
                __sd_line = Int(entry.line)
            else
                push!(__sd_locations, __sd_line)
            end
        end
    end
    __sd_blocks = Dict{Int, Tuple{Int, UInt64}}()
    __sd_index = 0
    __sd_block_start = UInt64(0)
    function __sd_finish_block(now)
        if 1 <= __sd_index <= length(__sd_locations)
            line = __sd_locations[__sd_index]
            count, elapsed = get(__sd_blocks, line, (0, UInt64(0)))
            __sd_blocks[line] = (count + 1, elapsed + now - __sd_block_start)
        end
    end
    function __sd_boundary(expr)
        __sd_finish_block(time_ns())
        __sd_index += 1
        __sd_block_start = time_ns()
        return expr
    end
    __sd_start = time_ns()
    __sd_timing = nothing
    try
        __sd_timing = Base.@timed Profile.@profile try
            Base.include_string(__sd_boundary, Main, __sd_source, __sd_filename)
        finally
            __sd_finish_block(time_ns())
        end
    finally
        __sd_elapsed = isnothing(__sd_timing) ? time_ns() - __sd_start : round(UInt64, __sd_timing.time * 1e9)
        try
            # The first @profile initializes the sampling interval.
            __sd_interval = ccall(:jl_profile_delay_nsec, UInt64, ())
            __sd_all = Profile.fetch()
            __sd_data = __sd_old_length < length(__sd_all) ? __sd_all[__sd_old_length + 1:end] : UInt64[]
            # Native unwinder warnings are unrelated to the user's script.
            __sd_dict = redirect_stderr(devnull) do
                Profile.getdict(__sd_data)
            end
            __sd_rows = Dict{Int, Vector{Int}}()
            __sd_stacks = Dict{Tuple, Tuple{Int, Int}}()
            if !isempty(__sd_data)
                __sd_flat, __sd_flat_dict = Profile.flatten(__sd_data, __sd_dict)
                __sd_frames, __sd_total, __sd_self, _, _, _ = Profile.parse_flat(
                    Base.StackTraces.StackFrame,
                    __sd_flat,
                    __sd_flat_dict,
                    true,
                    Profile.get_thread_ids(__sd_flat),
                    Profile.get_task_ids(__sd_flat),
                )
                for __sd_i in eachindex(__sd_frames)
                    __sd_frame = __sd_frames[__sd_i]
                    if endswith(string(__sd_frame.file), __sd_filename) && __sd_frame.line > 0
                        __sd_row = get!(__sd_rows, __sd_frame.line, [0, 0])
                        __sd_row[1] += __sd_total[__sd_i]
                        __sd_row[2] += __sd_self[__sd_i]
                    end
                end
                __sd_i = length(__sd_flat)
                __sd_path = Tuple{Int, String}[]
                __sd_in_script(frame) = frame.line > 0 && endswith(string(frame.file), __sd_filename)
                __sd_leaf_in_script = false
                while __sd_i >= 0
                    if __sd_i == 0 || Profile.is_block_end(__sd_flat, __sd_i)
                        if !isempty(__sd_path)
                            __sd_key = Tuple(__sd_path)
                            __sd_hits, __sd_own = get(__sd_stacks, __sd_key, (0, 0))
                            __sd_stacks[__sd_key] = (__sd_hits + 1, __sd_own + __sd_leaf_in_script)
                            empty!(__sd_path)
                        end
                        __sd_i -= Profile.nmeta + 2
                        __sd_leaf_in_script = false
                        continue
                    end
                    __sd_frame = get(__sd_flat_dict, __sd_flat[__sd_i], nothing)
                    __sd_leaf_in_script = !isnothing(__sd_frame) && __sd_in_script(__sd_frame)
                    if __sd_leaf_in_script
                        __sd_name = replace(string(__sd_frame.func), '\t' => ' ', '\n' => ' ', '\r' => ' ')
                        push!(__sd_path, (__sd_frame.line, __sd_name))
                    end
                    __sd_i -= 1
                end
            end
            println("\n", __sd_begin)
            println("META\t", __sd_elapsed, "\t", __sd_interval)
            if isdefined(Profile, :is_buffer_full) && Profile.is_buffer_full()
                println("SAMPLE_BUFFER_FULL")
            end
            if hasproperty(__sd_timing, :compile_time)
                println("COMPILE\t", round(UInt64, __sd_timing.compile_time * 1e9))
            end
            for (line, (count, elapsed)) in __sd_blocks
                println("BLOCK\t", line, "\t", count, "\t", elapsed)
            end
            for __sd_line in sort!(collect(keys(__sd_rows)))
                __sd_total, __sd_self = __sd_rows[__sd_line]
                println("LINE\t", __sd_line, "\t", __sd_total, "\t", __sd_self * __sd_interval, "\t", __sd_total * __sd_interval)
            end
            for (path, (hits, own)) in __sd_stacks
                println("STACK\t", hits, "\t", hits * __sd_interval, "\t", own * __sd_interval,
                    "\t", join((string(line, ":", name) for (line, name) in path), '\t'))
            end
            println(__sd_end)
        catch __sd_profile_error
            println(stderr, "MATCraft profiler: ", replace(sprint(showerror, __sd_profile_error), '\n' => ' '))
            println("\n", __sd_begin)
            println("ERROR\t", replace(sprint(showerror, __sd_profile_error), '\n' => ' '))
            println(__sd_end)
        end
    end
end
"#;

const JULIA_BENCHMARK: &str = r#"
let __sd_source = @@SOURCE@@, __sd_begin = @@BEGIN@@, __sd_end = @@END@@
    try
        isnothing(Base.find_package("BenchmarkTools")) &&
            error("BenchmarkTools não está instalado no ambiente Julia ativo. No console, execute: import Pkg; Pkg.add(\"BenchmarkTools\")")
        __sd_module = Core.eval(Main, quote
            import BenchmarkTools
            BenchmarkTools
        end)
        __sd_expression = Meta.parse("begin\n" * __sd_source * "\nend")
        __sd_benchmark = Expr(:macrocall, GlobalRef(__sd_module, Symbol("@benchmark")),
            LineNumberNode(1, Symbol("<matcraft-benchmark>")), __sd_expression, :(seconds=0.5), :(samples=1000))
        __sd_summary = Core.eval(Main, quote
            let trial = $__sd_benchmark
                fastest = Base.minimum(trial)
                typical = BenchmarkTools.median(trial)
                (typical.time, fastest.time, length(trial), typical.memory, typical.allocs)
            end
        end)
        println("\n", __sd_begin, "\nBENCHMARK\t", join(__sd_summary, '\t'), "\n", __sd_end)
    catch __sd_error
        __sd_error isa InterruptException && rethrow()
        println("\n", __sd_begin, "\nERROR\t", replace(sprint(showerror, __sd_error), '\n' => ' '), "\n", __sd_end)
    end
end
"#;

const R_PROFILE: &str = r#"
local({
  .sd_source <- @@SOURCE@@
  .sd_begin <- @@BEGIN@@
  .sd_end <- @@END@@
  .sd_profile_file <- tempfile()
  .sd_connection <- textConnection(.sd_source, open = "r", local = TRUE)
  .sd_started <- FALSE
  .sd_error <- NULL
  .sd_start <- proc.time()[["elapsed"]]
  tryCatch({
    utils::Rprof(.sd_profile_file, interval = 0.01, line.profiling = TRUE)
    .sd_started <- TRUE
    source(.sd_connection, local = .GlobalEnv, echo = FALSE, print.eval = TRUE, keep.source = TRUE)
  }, error = function(e) {
    .sd_error <<- e
  }, finally = {
    if (.sd_started) utils::Rprof(NULL)
  })
  .sd_elapsed <- as.numeric((proc.time()[["elapsed"]] - .sd_start) * 1e9)
  close(.sd_connection)
  .sd_summary_error <- NULL
  .sd_summary <- tryCatch(utils::summaryRprof(.sd_profile_file, lines = "show"), error = function(e) {
    .sd_summary_error <<- e
    NULL
  })
  .sd_interval <- if (is.null(.sd_summary)) 0.01 else as.numeric(.sd_summary$sample.interval)
  cat("\n", .sd_begin, "\n", sep = "")
  if (!.sd_started) {
    cat("ERROR\tRprof could not be started\n")
  } else if (!is.null(.sd_summary_error)) {
    cat("ERROR\t", gsub("[\r\n]+", " ", conditionMessage(.sd_summary_error)), "\n", sep = "")
  } else {
    cat("META\t", format(round(.sd_elapsed), scientific = FALSE), "\t",
        format(round(.sd_interval * 1e9), scientific = FALSE), "\n", sep = "")
  }
  if (.sd_started && is.null(.sd_summary_error) && !is.null(.sd_summary$by.line) && nrow(.sd_summary$by.line) > 0) {
    .sd_rows <- .sd_summary$by.line
    .sd_numbers <- suppressWarnings(as.integer(sub("^.*#", "", rownames(.sd_rows))))
    for (.sd_i in seq_len(nrow(.sd_rows))) {
      if (!is.na(.sd_numbers[.sd_i])) {
        .sd_self <- as.numeric(.sd_rows$self.time[.sd_i])
        .sd_total <- as.numeric(.sd_rows$total.time[.sd_i])
        .sd_samples <- as.integer(round(.sd_total / .sd_interval))
        cat("LINE\t", .sd_numbers[.sd_i], "\t", .sd_samples, "\t",
            format(round(.sd_self * 1e9), scientific = FALSE), "\t",
            format(round(.sd_total * 1e9), scientific = FALSE), "\n", sep = "")
      }
    }
  }
  cat(.sd_end, "\n", sep = "")
  unlink(.sd_profile_file)
  if (!is.null(.sd_error)) stop(.sd_error)
})
"#;

impl MATCraft {
    pub(super) fn can_run_timed(&self) -> bool {
        !self.profile_running && self.cur_script().is_some_and(|i| self.scripts[i].lang != Lang::Other)
    }

    pub(super) fn can_benchmark_selection(&self) -> bool {
        !self.profile_running && self.cur_script().is_some_and(|i| {
            let script = &self.scripts[i];
            script.lang == Lang::Julia && script.sel.0 != script.sel.1
        })
    }

    pub(super) fn run_timing(&mut self, benchmark: bool) {
        if self.profile_running || (benchmark && !self.can_benchmark_selection()) {
            return;
        }
        let Some(i) = self.cur_script() else { return };
        let script = &self.scripts[i];
        let lang = script.lang;
        let Some(kernel) = self.kernel_for(lang) else {
            self.toast("Nenhum kernel compatível com o script.".into());
            return;
        };
        self.profile_counter += 1;
        // No wasm não há processos: `platform::process_id` devolve um número por página.
        let token = format!("{}_{}", crate::platform::process_id(), self.profile_counter);
        let mut request = ProfileRequest::new(token.clone(), script);
        let (code, label) = if benchmark {
            request.source = self.selection_text(i).0;
            if request.source.trim().is_empty() {
                self.toast("Selecione um trecho de código Julia para medir.".into());
                return;
            }
            (render_timing_code(JULIA_BENCHMARK, lang, &request.source, &token), "% Benchmark Selection")
        } else {
            let mut roots = vec![self.cwd.clone()];
            if let Some(parent) = script.path.as_deref().and_then(std::path::Path::parent) {
                let parent = parent.to_path_buf();
                if !roots.contains(&parent) {
                    roots.push(parent);
                }
            }
            let Some(code) = (if lang == Lang::Python {
                timed_code_with_roots(lang, &request.source, &token, &roots)
            } else {
                timed_code(lang, &request.source, &token)
            }) else {
                self.toast(format!("Profiling não está disponível para {}.", lang.name()));
                return;
            };
            (code, "% Run and Time")
        };
        if self.active.as_deref() != Some(&kernel) {
            self.select_kernel(&kernel);
        }
        self.profile_view = Default::default();
        self.profile_report = None;
        self.profile_error = None;
        self.profile_running = true;
        self.profiler_open = true;
        self.run_profiled_in(&kernel, &code, Some(label.into()), request);
    }

    pub(super) fn profiler_window(&mut self, ctx: &egui::Context) {
        if !self.profiler_open {
            return;
        }
        let events = std::mem::take(&mut self.profile_view.lock().unwrap().events);
        for event in events {
            match event {
                ProfilerEvent::Close => self.profiler_open = false,
                ProfilerEvent::RunTimed => self.actions.push(Action::RunTimed),
                ProfilerEvent::BenchmarkSelection => self.actions.push(Action::BenchmarkSelection),
                ProfilerEvent::OpenLine(file, line) => {
                    self.goto_profile_line(&file, line);
                    ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Focus);
                }
            }
        }
        if !self.profiler_open {
            return;
        }
        let report = self.profile_report.clone();
        let running = self.profile_running;
        let error = self.profile_error.clone();
        let can_benchmark = self.can_benchmark_selection();
        let can_run = report.as_ref().is_some_and(|report| {
            self.cur_script().is_some_and(|i| self.scripts[i].uid == report.script_uid)
        });
        let title = if report.as_ref().is_some_and(|report| report.benchmark.is_some()) {
            "Benchmark Selection"
        } else {
            "Profiler"
        };
        let viewport = egui::ViewportId::from_hash_of("matcraft-profiler");
        let builder = egui::ViewportBuilder::default()
            .with_title(title)
            .with_decorations(true)
            .with_inner_size([1000.0, 660.0])
            .with_min_inner_size([500.0, 350.0]);
        let snapshot = (report.as_ref().map(|report| Arc::as_ptr(report) as usize),
            running, error.clone(), can_benchmark, can_run);
        let snapshot_id = egui::Id::new("profiler-repaint-state");
        let changed = ctx.data_mut(|data| {
            let previous = data.get_temp(snapshot_id);
            let changed = previous.as_ref() != Some(&snapshot);
            if changed {
                data.insert_temp(snapshot_id, snapshot);
            }
            changed
        });
        let state = Arc::clone(&self.profile_view);
        ctx.show_viewport_deferred(viewport, builder, move |ctx, class| {
            let mut state = state.lock().unwrap();
            let embedded = class == egui::ViewportClass::EmbeddedWindow;
            let mut open = embedded || !ctx.input(|input| input.viewport().close_requested());
            if open {
                let mut contents = |ui: &mut egui::Ui| {
                    Self::profiler_contents(ui, &mut state, report.as_deref(),
                        running, error.as_deref(), can_benchmark, can_run);
                };
                if embedded {
                    egui::Window::new(title).open(&mut open).default_size([920.0, 620.0])
                        .show(ctx, contents);
                } else {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::central_panel(&ctx.global_style()).fill(view::report_surface(ctx)))
                        .show(ctx, &mut contents);
                }
            }
            if !open {
                state.events.push(ProfilerEvent::Close);
            }
            if !state.events.is_empty() {
                ctx.request_repaint_of(egui::ViewportId::ROOT);
            }
        });
        if changed {
            ctx.request_repaint_of(viewport);
        }
    }

    fn profiler_contents(
        ui: &mut egui::Ui, state: &mut ProfilerWindowState, report: Option<&ProfileReport>,
        running: bool, error: Option<&str>, can_benchmark: bool, can_run: bool,
    ) {
        if running {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Executando e coletando medições…");
            });
        }
        if let Some(error) = error {
            ui.colored_label(RED, error);
        }
        let Some(report) = report else {
            if error.is_none() && !running {
                ui.label("Use Run and Time para gerar um relatório.");
            }
            return;
        };
        if let Some(benchmark) = &report.benchmark {
            view::report_band(ui, "Benchmark Selection", report, &report.script_name);
            ui.add_space(BENCHMARK_GAP);
            ui.label(RichText::new(format!("BenchmarkTools · {} amostras · {} alocações · {} bytes por execução",
                benchmark.samples, benchmark.allocations, benchmark.bytes)).color(crate::theme::muted()));
            view::benchmark_chart(ui, benchmark);
            ui.separator();
            if ui.add_enabled(can_run, egui::Button::new("Executar script uma vez e medir por linha"))
                .on_hover_text("Executa o script inteiro uma vez e abre o relatório por linha.")
                .on_disabled_hover_text("Abra no editor o script deste benchmark.")
                .clicked()
            {
                state.events.push(ProfilerEvent::RunTimed);
            }
            return;
        }
        let (selected_line, benchmark_selection, run_timed) =
            state.view.show(ui, report, can_benchmark, can_run);
        if benchmark_selection {
            state.events.push(ProfilerEvent::BenchmarkSelection);
        }
        if run_timed {
            state.events.push(ProfilerEvent::RunTimed);
        }
        if let Some((file, line)) = selected_line {
            state.events.push(ProfilerEvent::OpenLine(file, line));
        }
    }

    fn goto_profile_line(&mut self, file: &str, line: usize) {
        let Some(report) = self.profile_report.as_ref() else { return };
        let script_uid = if file == PROFILE_SCRIPT_FILE {
            report.script_uid
        } else {
            let path = std::path::PathBuf::from(file);
            let canonical = path.canonicalize().ok();
            let open_index = self.scripts.iter().position(|script| {
                script.path.as_ref().is_some_and(|open_path| {
                    open_path == &path || canonical.as_ref().is_some_and(|path| open_path.canonicalize().ok().as_ref() == Some(path))
                })
            });
            if open_index.is_none() {
                self.open_file(path.clone());
            }
            let Some(index) = self.scripts.iter().position(|script| {
                script.path.as_ref().is_some_and(|open_path| {
                    open_path == &path || canonical.as_ref().is_some_and(|path| open_path.canonicalize().ok().as_ref() == Some(path))
                })
            }) else {
                self.toast(format!("Não foi possível abrir o arquivo medido: {file}"));
                return;
            };
            self.scripts[index].uid
        };
        let Some(index) = self.scripts.iter().position(|script| script.uid == script_uid) else {
            self.toast("O script do relatório não está mais aberto.".into());
            return;
        };
        let (uid, cursor) = {
            let script = &mut self.scripts[index];
            let cursor = editor::line_start_char(&script.text, line.saturating_sub(1));
            script.sel = (cursor, cursor);
            (script.uid, cursor)
        };
        self.doc = Doc::Script(index);
        set_cursor(&self.bridge_ctx(), uid, cursor, cursor);
    }
}

fn format_benchmark_time(ns: f64) -> String {
    if ns >= 1e9 {
        format!("{:.3} s", ns / 1e9)
    } else if ns >= 1e6 {
        format!("{:.3} ms", ns / 1e6)
    } else if ns >= 1e3 {
        format!("{:.3} µs", ns / 1e3)
    } else {
        format!("{ns:.2} ns")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    #[test]
    fn capture_reads_benchmark_summary_without_a_profile_sample() {
        let script = Script {
            uid: 1,
            path: None,
            name: "test.jl".into(),
            text: "sum($x)".into(),
            lang: Lang::Julia,
            dirty: false,
            sel: (0, 7),
        };
        let request = ProfileRequest::new("benchmark_test".into(), &script);
        let (begin, end) = (request.begin_marker(), request.end_marker());
        let mut capture = ProfileCapture::new(request);
        assert!(capture.consume(&format!("{begin}\nBENCHMARK\t12.75\t10.5\t100\t64\t1\n{end}\n")).is_empty());
        let summary = capture.finish().1.unwrap().benchmark.unwrap();
        assert_eq!((summary.median_ns, summary.minimum_ns), (12.75, 10.5));
        assert_eq!((summary.samples, summary.bytes, summary.allocations), (100, 64, 1));
    }

    #[test]
    fn capture_hides_protocol_and_preserves_surrounding_output() {
        let script = Script {
            uid: 3,
            path: None,
            name: "test.py".into(),
            text: "x = 1".into(),
            lang: Lang::Python,
            dirty: false,
            sel: (0, 0),
        };
        let request = ProfileRequest::new("test_token".into(), &script);
        let begin = request.begin_marker();
        let end = request.end_marker();
        let mut capture = ProfileCapture::new(request);
        let first = capture.consume(&format!("user output\n{begin}\nMETA\t500\t0\n"));
        let second = capture.consume(&format!("LINE\t1\t2\t100\t200\n{end}\n"));
        assert_eq!(first, "user output\n");
        assert!(second.is_empty());
        let (remaining, report) = capture.finish();
        assert!(remaining.is_empty());
        let report = report.unwrap();
        assert_eq!(report.elapsed_ns, 500);
        assert_eq!(report.lines.len(), 1);
        assert_eq!(report.lines[0].line, 1);
        assert_eq!(report.lines[0].samples, 2);
        assert_eq!(report.lines[0].total_ns, 200);
    }

    #[test]
    fn capture_handles_protocol_marker_split_between_stream_chunks() {
        let script = Script {
            uid: 1,
            path: None,
            name: "test.jl".into(),
            text: "x = 1".into(),
            lang: Lang::Julia,
            dirty: false,
            sel: (0, 0),
        };
        let request = ProfileRequest::new("split".into(), &script);
        let begin = request.begin_marker();
        let end = request.end_marker();
        let split = begin.len() / 2;
        let mut capture = ProfileCapture::new(request);
        assert_eq!(capture.consume(&format!("ok\n{}", &begin[..split])), "ok\n");
        let end_split = end.len() / 2;
        assert!(capture.consume(&format!("{}\nMETA\t1\t1000000\nLINE\t1\t1\t1000000\t1000000\n{}", &begin[split..], &end[..end_split])).is_empty());
        assert_eq!(capture.consume(&format!("{}\noutput after report\n", &end[end_split..])), "output after report\n");
        let (_, report) = capture.finish();
        assert_eq!(report.unwrap().lines[0].line, 1);
    }

    #[test]
    fn profiler_errors_are_reported_instead_of_an_empty_success() {
        let script = Script {
            uid: 1,
            path: None,
            name: "test.R".into(),
            text: "x <- 1".into(),
            lang: Lang::R,
            dirty: false,
            sel: (0, 0),
        };
        let request = ProfileRequest::new("error_case".into(), &script);
        let (begin, end) = (request.begin_marker(), request.end_marker());
        let mut capture = ProfileCapture::new(request);
        capture.consume(&format!("{begin}\nERROR\tRprof is unavailable\n{end}\n"));
        let (_, result) = capture.finish();
        assert!(result.err().unwrap().contains("Rprof is unavailable"));
    }

    #[test]
    fn timed_code_uses_a_native_line_profiler_for_each_kernel() {
        for (lang, expected) in [
            (Lang::Python, "sys.settrace"),
            (Lang::Julia, "Profile.@profile"),
            (Lang::R, "line.profiling = TRUE"),
        ] {
            let code = timed_code(lang, "value = 1", "test_1").unwrap();
            assert!(code.contains(expected));
            assert!(code.contains("__MATCRAFT_PROFILE_BEGIN_test_1__"));
            assert!(code.contains("value = 1"));
        }
        assert!(timed_code(Lang::Other, "x", "test").is_none());
    }

    fn run_profiled(lang: Lang, source: &str, program: &str, args: &[&str]) -> Option<ProfileReport> {
        let script = Script {
            uid: 2,
            path: None,
            name: format!("profile.{}", lang.ext()),
            text: source.into(),
            lang,
            dirty: false,
            sel: (0, 0),
        };
        let request = ProfileRequest::new("runtime_test".into(), &script);
        let code = timed_code(lang, source, "runtime_test").unwrap();
        let output = match Command::new(program).args(args).arg(code).output() {
            Ok(output) => output,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return None,
            Err(error) => panic!("could not launch {program}: {error}"),
        };
        assert!(
            output.status.success(),
            "{program} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        if lang == Lang::Julia {
            assert!(
                !String::from_utf8_lossy(&output.stderr).contains("address range table"),
                "Julia profiler emitted a symbolizer warning: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
        let mut capture = ProfileCapture::new(request);
        let visible = capture.consume(&String::from_utf8_lossy(&output.stdout));
        assert!(!visible.contains("__MATCRAFT_PROFILE_"));
        let (_, report) = capture.finish();
        let report = report.unwrap_or_else(|error| panic!("{program} returned invalid profile data: {error}"));
        if report.lines.is_empty() {
            panic!("{program} returned no source rows. stdout: {}", String::from_utf8_lossy(&output.stdout));
        }
        Some(report)
    }

    fn run_profiled_failure(lang: Lang, source: &str, program: &str, args: &[&str]) -> Option<ProfileReport> {
        let script = Script {
            uid: 4,
            path: None,
            name: format!("failure.{}", lang.ext()),
            text: source.into(),
            lang,
            dirty: false,
            sel: (0, 0),
        };
        let request = ProfileRequest::new("failure_test".into(), &script);
        let code = timed_code(lang, source, "failure_test").unwrap();
        let output = match Command::new(program).args(args).arg(code).output() {
            Ok(output) => output,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return None,
            Err(error) => panic!("could not launch {program}: {error}"),
        };
        assert!(!output.status.success(), "{program} unexpectedly accepted the failing script");
        let mut capture = ProfileCapture::new(request);
        let visible = capture.consume(&String::from_utf8_lossy(&output.stdout));
        assert!(!visible.contains("__MATCRAFT_PROFILE_"));
        let (_, report) = capture.finish();
        Some(report.unwrap_or_else(|error| panic!("{program} lost its profile report after script failure: {error}")))
    }

    #[test]
    fn installed_kernels_return_source_line_measurements() {
        let cases = [
            (
                Lang::Python,
                "x = 0\nfor i in range(1000):\n    x += i\n",
                "python3",
                vec!["-c"],
                3,
            ),
            (
                Lang::Julia,
                "function __profile_test()\n    deadline = time_ns() + 250_000_000\n    while time_ns() < deadline; end\nend\n__profile_test()\n",
                "julia",
                vec!["--startup-file=no", "-e"],
                3,
            ),
            (
                Lang::R,
                "x <- 0\nfor (i in seq_len(8000000)) {\n  x <- x + sqrt(i)\n}\n",
                "Rscript",
                vec!["--vanilla", "-e"],
                3,
            ),
        ];
        for (lang, source, program, args, expected_line) in cases {
            if let Some(report) = run_profiled(lang, source, program, &args) {
                if matches!(lang, Lang::Python | Lang::Julia) {
                    assert!(!report.details.is_empty(), "{} returned no call stacks", lang.name());
                }
                if lang == Lang::Julia {
                    assert_eq!(report.blocks.len(), 2);
                    for line in [1, 5] {
                        assert!(report.blocks.iter().any(|block| block.line == line && block.count == 1 && block.elapsed_ns > 0));
                    }
                }
                assert!(report.lines.iter().all(|line| line.line <= source.lines().count()));
                assert!(report.lines.iter().any(|line| line.line == expected_line && line.total_ns > 0), "{} returned no measured time for source line {expected_line}", lang.name());
            }
        }
    }

    #[test]
    fn script_errors_still_finish_the_profile_report() {
        for (lang, source, program, args) in [
            (Lang::Python, "raise RuntimeError('profile test')", "python3", vec!["-c"]),
            (Lang::Julia, "error(\"profile test\")", "julia", vec!["--startup-file=no", "-e"]),
            (Lang::R, "stop(\"profile test\")", "Rscript", vec!["--vanilla", "-e"]),
        ] {
            let _ = run_profiled_failure(lang, source, program, &args);
        }
    }
}
