# SPDX-License-Identifier: AGPL-3.0-or-later
# Caminho de busca de módulos do kernel Python (`sys.path`), para o diálogo Set Path. Uma linha: marcador + JSON.
# Sem criar nomes no espaço do usuário (só expressões).
print('@@sci-ide:paths@@' + __import__('json').dumps([__import__('os').path.abspath(p) for p in __import__('sys').path if isinstance(p, str)]))
