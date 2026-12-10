# Arquivos de estado

Um arquivo por área, no formato do §6.4 do porting. É a entrada do `xtask screens` (tarefa P0.5) e a definição do que a tarefa P0.6 captura no app **antigo**.

```
{ "size": { "width": 1440, "height": 880 }, "theme": "matcraft",
  "states": [ { "id": "default", "title": "Padrão", "steps": [] } ] }
```

| Campo | Regra |
|---|---|
| `size` | Enviado como `ui.resize` antes de cada estado. Os dois apps têm de terminar no mesmo tamanho; se a resposta do port não bater, o par é inválido |
| `theme` | Enviado como `ui.set {theme}` antes de cada estado. O app antigo não tem temas: a tarefa P0.5 registra `ui.set` como no-op quando o tema ainda não existe, e o valor congelado é registrado no relatório do P0.6 |
| `id` | Estável e imutável. Mudou o estado? É um id novo |
| `title` | Texto para a revisão humana |
| `steps` | Um pedido cada, na ordem, pelo canal de controle |

Métodos (a tabela do app; o `craft-automation` fornece os transportes):

| Método | Para quê |
|---|---|
| `ui.resize` | `{width, height}` |
| `ui.set` | `{theme?, tool?, panels?, size?}` — o que o app declarar |
| `ui.click` / `ui.key` / `ui.drag` / `ui.focus` | entrada sintética por `id` ou `label` da árvore de acesso, ou por ponto |
| `ui.dialog.open` | abre um diálogo do app por `kind` |
| `ui.screenshot` | `{path?, region?}` — `path` relativo à pasta que o app deixa a automação escrever |
| `engine.execute` | `{code}` — código no kernel ativo (usado para os estados de figuras e console) |

Regras:

- Um estado que deixa um diálogo aberto termina com o `ui.dialog.cancel` dele antes do próximo.
- O estado começa do zero: `ui.set` com um reset (`{}` ou `{"reset": true}`, conforme a tabela do app) é o primeiro passo quando o anterior mexeu em estado persistido.
- Nada de espera fixa: `ui.screenshot` espera a animação assentar.
- Estado que depende de kernel só entra na captura se houver kernel instalado; os outros são marcados `"needs": "kernel"` e o `xtask` os pula com aviso.

Arquivos previstos: `chrome.json` (A), `painels.json` (B), `dialogs.json` (C), `editor.json` (D), `console.json` (E), `figures.json` (F), `services.json` (G).

A tarefa **P0.6** preenche cada arquivo a partir da coluna "Estados" do [`INVENTORY.md`](../INVENTORY.md) e captura o app antigo. Depois disso as capturas antigas são imutáveis: um estado novo precisa de um id novo.
