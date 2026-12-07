# SPDX-License-Identifier: AGPL-3.0-or-later
# Bibliotecas de pacotes do kernel R (`.libPaths()`), para o diálogo Set Path. Uma linha: marcador + JSON.
local({
  esc <- function(s) {
    s <- gsub("\\", "\\\\", s, fixed = TRUE)
    gsub("\"", "\\\"", s, fixed = TRUE)
  }
  p <- .libPaths()
  cat("@@sci-ide:paths@@[", paste0("\"", esc(p), "\"", collapse = ","), "]\n", sep = "")
})
