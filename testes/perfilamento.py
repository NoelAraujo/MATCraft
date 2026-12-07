"""Script principal para experimentar o profiler do MATCraft."""

from pathlib import Path
import sys


raiz = Path.cwd()
if not (raiz / "testes").is_dir() and (raiz.parent / "testes").is_dir():
    raiz = raiz.parent

if str(raiz) not in sys.path:
    sys.path.insert(0, str(raiz))

from testes.calculos import difundir, medir
from testes.dados import criar_campo, criar_fontes


 TAMANHO = 84
PASSOS = 8

fontes = criar_fontes(TAMANHO, quantidade=7)
campo = criar_campo(TAMANHO, fontes)
campo_final = difundir(campo, fontes, PASSOS)
estatisticas = medir(campo_final)

print(f"Grade: {TAMANHO} x {TAMANHO}")
print(f"Iterações: {PASSOS}")
print(f"Mínimo: {estatisticas['minimo']:.5f}")
print(f"Máximo: {estatisticas['maximo']:.5f}")
print(f"Média: {estatisticas['media']:.5f}")
print(f"Energia: {estatisticas['energia']:.5f}")
