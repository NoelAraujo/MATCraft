# SPDX-License-Identifier: AGPL-3.0-or-later
# Introspecção do Workspace (ADR-005) para R. Esquema: kernels/schema.json.
# O host envia ESTE arquivo inteiro num execute_request normal com store_history=false e lê a linha marcada.
# Tudo dentro de local(): nada vaza para o ambiente global do usuário. Sem pacotes (o JSON é escrito à mão).
local({
  esc <- function(s) {
    s <- gsub("[[:cntrl:]]", " ", s)
    s <- gsub("\\", "\\\\", s, fixed = TRUE)
    gsub("\"", "\\\"", s, fixed = TRUE)
  }
  oneline <- function(s) {
    s <- trimws(gsub("[[:space:]]+", " ", s))
    if (nchar(s) > 120) paste0(substr(s, 1, 117), "...") else s
  }
  env <- globalenv()
  items <- character(0)
  for (n in sort(ls(env))) {
    v <- get(n, envir = env)
    if (is.function(v)) next
    tname <- class(v)[1]
    shape <- NULL
    if (is.null(v)) {
      kind <- "other"
    } else if (is.data.frame(v)) {
      kind <- "table"; shape <- dim(v)
    } else if (is.array(v)) {
      kind <- if (length(dim(v)) == 1) "vector" else "matrix"; shape <- dim(v)
    } else if (is.atomic(v)) {
      if (length(v) == 1) { kind <- "scalar" } else { kind <- "vector"; shape <- length(v) }
    } else {
      kind <- "other"
      if (is.list(v) || is.environment(v)) shape <- length(v)
    }
    bytes <- tryCatch(as.numeric(object.size(v)), error = function(e) 0)
    summary <- tryCatch(
      oneline(paste(utils::capture.output(utils::str(v, give.attr = FALSE, vec.len = 3, list.len = 3, nchar.max = 40)), collapse = " ")),
      error = function(e) paste0("<", tname, ">"))
    shape_json <- if (is.null(shape)) "null" else paste0("[", paste(as.integer(shape), collapse = ","), "]")
    items <- c(items, sprintf("{\"name\":\"%s\",\"type\":\"%s\",\"size_bytes\":%.0f,\"summary\":\"%s\",\"shape\":%s,\"kind\":\"%s\"}",
                              esc(n), esc(tname), bytes, esc(summary), shape_json, kind))
  }
  cat("@@sci-ide:workspace@@{\"schema\":1,\"language\":\"r\",\"variables\":[", paste(items, collapse = ","), "]}\n", sep = "")
})
