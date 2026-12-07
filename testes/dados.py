"""Geração de fontes e campo inicial para o exemplo de profiling."""

import math


def criar_fontes(tamanho, quantidade=7):
    fontes = []

    for indice in range(quantidade):
        centro_x = 0.12 + 0.76 * ((indice * 37) % quantidade) / max(quantidade - 1, 1)
        centro_y = 0.15 + 0.70 * ((indice * 19 + 3) % quantidade) / max(quantidade - 1, 1)
        intensidade = 0.7 + 0.15 * (indice % 4)
        largura = 0.055 + 0.012 * (indice % 3)
        fontes.append((centro_x, centro_y, intensidade, largura))

    return fontes


def criar_campo(tamanho, fontes):
    campo = [[20.0 for _ in range(tamanho)] for _ in range(tamanho)]
    denominador = tamanho - 1

    for y in range(1, tamanho - 1):
        coordenada_y = y / denominador

        for x in range(1, tamanho - 1):
            coordenada_x = x / denominador
            incremento = 0.0

            for centro_x, centro_y, intensidade, largura in fontes:
                dx = coordenada_x - centro_x
                dy = coordenada_y - centro_y
                distancia = dx * dx + dy * dy
                incremento += intensidade * math.exp(-distancia / (2.0 * largura * largura))

            campo[y][x] += incremento

    return campo
