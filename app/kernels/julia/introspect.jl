# SPDX-License-Identifier: AGPL-3.0-or-later
# Introspecção do Workspace (ADR-005) para Julia. Esquema: kernels/schema.json.
# O host envia ESTE arquivo inteiro num execute_request normal com store_history=false e lê a linha marcada.
# Tudo dentro de `let`: nada vaza para o Main do usuário. Sem pacotes (o JSON é escrito à mão).
let
    jesc(s::AbstractString) = begin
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
    oneline(s) = (s = join(split(s), " "); length(s) <= 120 ? s : first(s, 117) * "...")

    internal = Set([:ans, :In, :Out, :IJulia, :Main, :Base, :Core, :InteractiveUtils])
    items = String[]
    for name in sort!(names(Main; all = true, imported = false))
        s = String(name)
        (startswith(s, "_") || startswith(s, "#") || name in internal || startswith(s, "IJulia")) && continue
        isdefined(Main, name) || continue
        v = try getfield(Main, name) catch; continue end
        (v isa Module || v isa Function || v isa Type) && continue

        T = typeof(v)
        tname = string(T)
        istable = occursin("DataFrame", tname)
        shape = nothing
        kind = "other"
        if v isa Union{Number,AbstractString,AbstractChar,Symbol,Nothing}
            kind = "scalar"
            v isa AbstractString && length(v) > 1 && (shape = [length(v)])
        elseif istable
            kind = "table"
            shape = try collect(size(v)) catch; nothing end
        elseif v isa AbstractArray
            shape = collect(size(v))
            kind = ndims(v) == 0 ? "scalar" : ndims(v) == 1 ? "vector" : "matrix"
            ndims(v) == 0 && (shape = nothing)
        elseif v isa Union{Tuple,AbstractDict,AbstractSet}
            shape = [length(v)]
        end
        bytes = try Int(Base.summarysize(v)) catch; 0 end
        summary = try
            oneline(sprint(io -> show(IOContext(io, :limit => true, :compact => true), v)))
        catch
            "<" * tname * ">"
        end
        shape_json = shape === nothing ? "null" : "[" * join(shape, ",") * "]"
        push!(items, "{\"name\":\"" * jesc(s) * "\",\"type\":\"" * jesc(tname) * "\",\"size_bytes\":" * string(bytes) *
                     ",\"summary\":\"" * jesc(summary) * "\",\"shape\":" * shape_json * ",\"kind\":\"" * kind * "\"}")
    end
    println("@@sci-ide:workspace@@{\"schema\":1,\"language\":\"julia\",\"variables\":[", join(items, ","), "]}")
end
