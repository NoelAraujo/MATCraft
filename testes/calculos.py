"""Difusão e estatísticas para o exemplo de profiling."""


def difundir(campo, fontes, passos):
    tamanho = len(campo)
    atual = campo

    for passo in range(passos):
        proximo = [linha[:] for linha in atual]
        taxa = 0.16 + 0.025 * ((passo % 4) / 3.0)

        for y in range(1, tamanho - 1):
            for x in range(1, tamanho - 1):
                laplaciano = (
                    atual[y - 1][x]
                    + atual[y + 1][x]
                    + atual[y][x - 1]
                    + atual[y][x + 1]
                    - 4.0 * atual[y][x]
                )
                fonte_local = fontes[(x + 2 * y + passo) % len(fontes)][2]
                proximo[y][x] = atual[y][x] + taxa * laplaciano + 0.0008 * fonte_local

        atual = proximo

    return atual


def medir(campo):
    minimo = float("inf")
    maximo = float("-inf")
    soma = 0.0
    energia = 0.0
    quantidade = 0

    for linha in campo:
        for valor in linha:
            if valor < minimo:
                minimo = valor
            if valor > maximo:
                maximo = valor
            soma += valor
            energia += valor * valor
            quantidade += 1

    return {
        "minimo": minimo,
        "maximo": maximo,
        "media": soma / quantidade,
        "energia": energia,
    }
