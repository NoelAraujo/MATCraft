# SPDX-License-Identifier: AGPL-3.0-or-later
# Fatia paginada de uma variável (matriz, vetor ou DataFrame) para o Variable Viewer (ADR-005). Esquema: kernels/slice-schema.json.
# O host substitui o nome e os valores numéricos marcados antes da execução.
# Uma linha de saída: marcador + JSON. Tudo dentro de `let`; sem pacotes.
let
    name = Symbol("@@NAME@@")
    r0 = 0 #=@@R0@@=#
    rn = 0 #=@@RN@@=#
    c0 = 0 #=@@C0@@=#
    cn = 0 #=@@CN@@=#
    jesc(s) = begin
        io = IOBuffer()
        for c in s
            if c == '"'
                print(io, "\\\"")
            elseif c == '\\'
                print(io, "\\\\")
            elseif c == '\n'
                print(io, "\\n")
            elseif c < ' '
                print(io, "\\u", lpad(string(UInt16(c), base = 16), 4, '0'))
            else
                print(io, c)
            end
        end
        String(take!(io))
    end
    cell(x) =
        (x === nothing || x === missing) ? "null" :
        x isa Bool ? string(x) :
        x isa Integer ? ((x > 2^53 || x < -2^53) ? "\"" * string(x) * "\"" : string(x)) :
        x isa AbstractFloat ? (isnan(x) ? "\"NaN\"" : isinf(x) ? (x > 0 ? "\"Inf\"" : "\"-Inf\"") : string(Float64(x))) :
        "\"" * jesc(let s = string(x); length(s) <= 200 ? s : first(s, 197) * "..." end) * "\""

    isdefined(Main, name) || error("variável não encontrada: ", name)
    v = getfield(Main, name)
    istable = occursin("DataFrame", string(typeof(v)))
    if istable
        kind = "table"; n, m = size(v)
    elseif v isa AbstractMatrix
        kind = "matrix"; n, m = size(v)
    elseif v isa AbstractVector
        kind = "vector"; n = length(v); m = 1
    else
        error("tipo sem visualizador: ", typeof(v))
    end
    ir = (r0 + 1):min(r0 + rn, n)
    jr = (c0 + 1):min(c0 + cn, m)
    get(i, j) = istable || kind == "matrix" ? v[i, j] : v[i]
    cols = istable ?
        join(("{\"name\":\"" * jesc(c) * "\",\"type\":\"" * jesc(string(eltype(v[:, j]))) * "\"}" for (j, c) in zip(jr, names(v)[jr])), ",") : ""
    rows = join(("[" * join((cell(get(i, j)) for j in jr), ",") * "]" for i in ir), ",")
    println("@@sci-ide:slice@@{\"schema\":1,\"name\":\"", jesc(String(name)), "\",\"kind\":\"", kind, "\",\"shape\":[", n, ",", m,
            "],\"row_offset\":", r0, ",\"col_offset\":", c0, ",\"columns\":[", cols, "],\"row_labels\":null,\"rows\":[", rows, "]}")
end
