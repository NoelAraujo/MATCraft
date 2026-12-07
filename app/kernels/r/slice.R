# SPDX-License-Identifier: AGPL-3.0-or-later
# Fatia paginada de uma variável (matriz, vetor ou data.frame) para o Variable Viewer (ADR-005). Esquema: kernels/slice-schema.json.
# O host troca @@NAME@@, @@R0@@, @@RN@@, @@C0@@ e @@CN@@. Uma linha de saída: marcador + JSON. Tudo dentro de local(); sem pacotes.
local({
  name <- "@@NAME@@"; r0 <- @@R0@@; rn <- @@RN@@; c0 <- @@C0@@; cn <- @@CN@@
  esc <- function(s) {
    s <- gsub("[[:cntrl:]]", " ", s)
    s <- gsub("\\", "\\\\", s, fixed = TRUE)
    gsub("\"", "\\\"", s, fixed = TRUE)
  }
  cell <- function(x) {
    if (length(x) != 1) x <- paste(format(x), collapse = " ")
    if (is.atomic(x) && is.na(x) && !(is.numeric(x) && is.nan(x))) return("null")
    if (is.numeric(x)) {
      if (is.nan(x)) return("\"NaN\"")
      if (is.infinite(x)) return(if (x > 0) "\"Inf\"" else "\"-Inf\"")
      if (is.integer(x)) return(as.character(x))
      return(sprintf("%.15g", x))
    }
    if (is.logical(x)) return(if (x) "true" else "false")
    s <- as.character(x)
    if (nchar(s) > 200) s <- paste0(substr(s, 1, 197), "...")
    paste0("\"", esc(s), "\"")
  }
  if (!exists(name, envir = globalenv(), inherits = FALSE)) stop("variável não encontrada: ", name)
  v <- get(name, envir = globalenv())
  labels <- NULL; colnames_ <- NULL
  if (is.data.frame(v)) {
    kind <- "table"; n <- nrow(v); m <- ncol(v)
    getc <- function(i, j) v[[j]][i]
    colnames_ <- names(v)
    types <- vapply(v, function(col) class(col)[1], "")
    if (.row_names_info(v) > 0) labels <- row.names(v)
  } else if (is.matrix(v)) {
    kind <- "matrix"; n <- nrow(v); m <- ncol(v)
    getc <- function(i, j) v[i, j]
    colnames_ <- colnames(v)
    types <- rep(typeof(v), m)
    labels <- rownames(v)
  } else if (is.atomic(v) && length(dim(v)) <= 1) {
    kind <- "vector"; n <- length(v); m <- 1L
    getc <- function(i, j) v[i]
  } else stop("tipo sem visualizador: ", class(v)[1])
  ir <- if (r0 < n) (r0 + 1):min(r0 + rn, n) else integer(0)
  jr <- if (c0 < m) (c0 + 1):min(c0 + cn, m) else integer(0)
  cols <- if (!is.null(colnames_)) paste0("{\"name\":\"", esc(colnames_[jr]), "\",\"type\":\"", esc(types[jr]), "\"}", collapse = ",") else ""
  # janela vazia: sem linhas (paste0 com vetor vazio ainda devolveria "[]")
  rows <- if (length(ir) == 0) "" else paste0("[", vapply(ir, function(i) paste(vapply(jr, function(j) cell(getc(i, j)), ""), collapse = ","), ""), "]", collapse = ",")
  lab <- if (is.null(labels)) "null" else paste0("[", paste0("\"", esc(labels[ir]), "\"", collapse = ","), "]")
  cat("@@sci-ide:slice@@{\"schema\":1,\"name\":\"", esc(name), "\",\"kind\":\"", kind, "\",\"shape\":[", n, ",", m,
      "],\"row_offset\":", r0, ",\"col_offset\":", c0, ",\"columns\":[", cols, "],\"row_labels\":", lab, ",\"rows\":[", rows, "]}\n", sep = "")
})
