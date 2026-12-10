# Relatório de tarefa

Modelo. Um arquivo por tarefa: `docs/port/reports/<id>.md`. O agente escreve o **Plano** antes de editar e mantém o **Resume** atualizado a cada passo.

```markdown
# <id>: <título>

## Resume
- Passo: <brief | plan | write | prune | compare | tests | review | done>
- Feito: <o que está pronto, com commits>
- Próximo: <o comando ou ação exata>
- Bloqueio: <se houver>

## Plano
- Mecanismo: <componentes do framework e como cobrem a parte>
- Arquivos: <os que eu toco, e os que eu deleto>
- Deleções: <código antigo + testes, com motivo em uma linha cada>
- Comparação: <estados, de onde vêm as capturas antigas, onde salvo as novas>
- Checks: <comandos exatos>
- Riscos: <o que pode dar errado e o que faço então>

## Progresso
- <hora> <uma linha por passo>

## Deleções
- <arquivo/função/teste> — <motivo em uma linha>

## Diferenças do app antigo
- <estado>: <diferença> — <antigo melhor / novo melhor / ambos, e o alvo>

## Comparações
- `docs/port/shots/<área>/old-<estado>.png` × `new-<estado>.png`: <veredito>

## Aberto
- <pergunta para o lead, follow-up, lacuna encontrada>
```
