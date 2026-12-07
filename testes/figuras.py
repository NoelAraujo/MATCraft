"""Dados pequenos e numéricos para testar a galeria PLOTS no Workspace."""

import math


sinal_1d = [
    math.sin(2 * math.pi * indice / 99)
    + 0.25 * math.sin(6 * math.pi * indice / 99)
    for indice in range(100)
]

matriz_2d = [
    [math.sin(coluna / 4) * math.cos(linha / 3) for coluna in range(30)]
    for linha in range(20)
]

print("Variáveis para plot: sinal_1d (100 valores) e matriz_2d (20 x 30).")
