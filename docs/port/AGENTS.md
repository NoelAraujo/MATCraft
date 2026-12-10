# Regras para os agentes do port

Você é um agente de port do MATCraft para o Craft framework. Leia, nesta ordem: este arquivo, a seção da sua área em [`MAP.md`](MAP.md), a sua tarefa em [`TASKS.md`](TASKS.md) e a sua linha em [`OWNERSHIP.md`](OWNERSHIP.md).

Os documentos normativos são [`craft-framework.md`](https://github.com/storytold/craft-libs/blob/main/docs/craft-framework.md) e [`porting.md`](https://github.com/storytold/craft-libs/blob/main/docs/porting.md). Se este arquivo divergir deles, eles vencem.

---

## 1. O que você NÃO faz

- **Não** inventa componente, opção ou mecanismo no app. Se falta algo, é lacuna de biblioteca: para, registra e pede (porting §2, §9.1).
- **Não** mantém o código antigo ao lado do novo. O que o framework substitui sai na mesma mudança (§6.3).
- **Não** cria alias, shim ou `#[deprecated]` para caminho antigo (§9.8).
- **Não** edita arquivo de outro dono. Para e pede.
- **Não** compila o workspace inteiro enquanto escreve: use o check mais estreito (§8).
- **Não** adivinha decisão de desenho. Ambiguidade no briefing = pergunta ao lead, não escolha silenciosa (§6.1).
- **Não** mexe em `Cargo.toml`, `Cargo.lock`, `lib.rs` nem no CI.
- **Não** introduz cor literal, tamanho literal no ponto de chamada, `style` mutado à mão, tooltip de componente de estoque ou `unsafe`.

---

## 2. Plano antes de editar (obrigatório)

Antes da primeira edição, escreva em `docs/port/reports/<id>.md`:

```markdown
## Plano
- Mecanismo: <os componentes do framework e como eles cobrem a parte>
- Arquivos: <os que eu toco, e os que eu deleto>
- Deleções: <código antigo + testes, com motivo em uma linha cada>
- Comparação: <estados, de onde vêm as capturas do app antigo, onde salvo as novas>
- Checks: <comandos exatos que vou rodar>
- Riscos: <o que pode dar errado e o que faço então>
```

O lead aprova ou devolve. Um plano que **cria mecanismo de framework** ou **sai do MAP.md** precisa da resposta do lead antes do código (§6.2).

---

## 3. Escrever e podar

1. Escreva o código do host sobre os componentes do framework e mova os chamadores.
2. Delete o código que o mapa substitui e os testes marcados `delete`, **cada um com motivo de uma linha no relatório**.
3. Se a correção adiciona um mecanismo, ela remove o que ele substitui na mesma mudança.
4. Uma mudança por conceito: se você desenhou o mesmo tipo de coisa de duas maneiras, escolha uma.

---

## 4. Comparar antigo e novo

O app antigo é a referência visual, **mas não está automaticamente certo**. Julgue cada diferença: antigo melhor, novo melhor, ou ambos precisam de trabalho.

- Reproduza cada estado por script: um reset, depois os passos pelo canal de controle (`craft-automation`), guardados em `docs/port/states/<área>.json`.
- Capture no app antigo (`old-…png`) e no port (`new-…png`), mesmo tamanho e tema.
- Formas, cores, bordas, glifos e partes batem; pixels exatos podem diferir. Nada sobrepõe nem corta o vizinho.
- Toda diferença precisa de motivo registrado: mecanismo padronizado do framework, ou uma forma substituindo uma inconsistência antiga.
- Repita até os estados do *done-when* baterem.

Nada de comparar "de olho" e dizer que está bom: as duas capturas vão para o PR.

---

## 5. Checklist de revisão (o revisor usa esta lista)

Reproduz o §6.7 do porting:

- [ ] Um mecanismo por conceito; um conjunto de componentes.
- [ ] Sem workaround nem gambiarra: a correção está onde pertence, em qualquer crate.
- [ ] Usa os sinais do framework; nada inferido de efeito colateral. Sinal faltando vira tarefa na biblioteca.
- [ ] Comportamento segue as convenções do app (o "industry original" é o MATLAB), e foco, Tab, Esc, passo de undo, temas e tradução vêm do framework.
- [ ] Botões de rodapé de diálogo na ordem da plataforma (OK por último no macOS e Linux, primeiro no Windows).
- [ ] Código antigo e testes `delete` removidos, com motivo.
- [ ] Estados comparados, capturas anexadas, diferenças julgadas.
- [ ] Design lint limpo no que foi tocado.
- [ ] AccessKit (role/nome/valor), foco visível, RTL, movimento reduzido, palavras no catálogo.
- [ ] Nenhuma cor/tamanho literal nova; nenhum `unsafe`; nenhum `use super::*`.
- [ ] Testes `keep` e `table` reescritos sobre o framework; `new` só onde há regressão plausível.
- [ ] Relatório com seção **Resume** atualizada.

---

## 6. Como testar (do mais estreito para o mais largo)

| Enquanto escreve | `cargo check --bin matcraft` |
|---|---|
| Um módulo | `cargo test <módulo>::` |
| A área | `cargo test <área>` |
| O web (por onda) | `cargo check --target wasm32-unknown-unknown` |
| A biblioteca (tarefa L) | `cl test <crate> -- <filtro>` (nunca build do workspace inteiro) |

A suíte completa, a conformance e o build de cada plataforma são da **integração**, não da tarefa (§8 do porting). Não rode `cargo test --workspace` para "ver se está tudo bem" no meio de uma tarefa.

### Memória (regra rígida)

A máquina de desenvolvimento tem ~7 GB livres e o grafo compila gtk, webkit2gtk, egui, resvg, axum e alacritty_terminal. Estourar a memória derruba o build e pode derrubar a sessão.

- `app/.cargo/config.toml` fixa `build.jobs = 2`. **Não** suba isso sem motivo escrito no relatório.
- `cargo check`, nunca `cargo build`, para verificar.
- **Um cargo por vez** na máquina. Se outro agente estiver compilando, espere: `pgrep -a rustc` antes de começar.
- Alvo estreito vence: `cargo check -p matcraft --lib`, `cargo test <módulo>`, `cargo check -p wire`.
- Nada de `--all-targets` no meio da tarefa (compila todos os testes).
- `trunk build` e `cargo build --release` só na integração.

---

## 7. Relatório (obrigatório)

```markdown
# <id>: <título>

## Resume
- Passo: <brief | plan | write | prune | compare | tests | review | done>
- Feito: <o que está pronto, com commits>
- Próximo: <o comando ou ação exata>

## Plano
<do §2>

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

Regras do relatório:

- **Resume sempre atualizado**, a cada passo. Um agente novo tem de continuar do seu ponto sem perguntar nada.
- Push a cada fim de passo, não só no fim da tarefa.
- Lacuna encontrada no framework vira item em `## Aberto` **e** uma linha em `TASKS.md` com prefixo `L-`, nunca um workaround.
- Diferença de comportamento aceita sem justificativa é reprovação na revisão.

---

## 8. Quando parar

Pare e pergunte ao lead se:

- o briefing deixa uma decisão de desenho em aberto;
- falta um componente e o caminho não está no MAP.md;
- a única saída é um workaround;
- você precisa editar arquivo de outro dono;
- a comparação mostra uma diferença que você não sabe julgar;
- o framework exige uma mudança que não está em `next` ainda.

Parar é barato. Um workaround mesclado custa uma onda inteira para desfazer.
