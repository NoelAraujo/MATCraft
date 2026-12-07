# SPDX-License-Identifier: AGPL-3.0-or-later
# Caminho de busca de pacotes do kernel Julia (`LOAD_PATH`), para o diálogo Set Path. Uma linha: marcador + JSON.
# Entradas simbólicas ("@", "@v#.#", "@stdlib") também aparecem: o diálogo as mostra, mas não as remove.
let
    jesc(s) = replace(replace(String(s), "\\" => "\\\\"), "\"" => "\\\"")
    println("@@sci-ide:paths@@[", join(("\"" * jesc(p) * "\"" for p in LOAD_PATH), ","), "]")
end
