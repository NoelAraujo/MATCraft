# Capturas antigo × novo

Estrutura:

```
docs/port/shots/
  <área>/
    old-<estado>.png     # app antigo, antes de qualquer mudança visual (tarefa P0.6)
    new-<estado>.png     # port, gerado pela tarefa
```

Regras (porting §6.4):

- Mesmo tamanho de janela e mesmo tema nos dois lados. Um `ui.resize` que não chega ao tamanho pedido invalida o par — confira que `width` e `height` da resposta são iguais.
- O estado é reproduzido por script (`docs/port/states/<área>.json`), nunca à mão.
- Formas, cores, bordas, glifos e partes batem; pixels exatos podem diferir. Nada sobrepõe nem corta o vizinho.
- Cada diferença tem decisão escrita no relatório da tarefa: antigo melhor, novo melhor, ou ambos precisam de trabalho.
- Capturas do app antigo são **imutáveis**: se um estado mudar, é um estado novo, com outro id.

As capturas antigas são produzidas uma única vez, na tarefa **P0.6**, antes de qualquer mudança visual. Depois disso o app antigo não é mais executável no mesmo commit — por isso a ordem do plano é rígida nesse ponto.
