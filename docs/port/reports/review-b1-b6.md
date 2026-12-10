# Revisão de código B1–B6

Revisão estática das mudanças no dock e nos painéis, na `Table` do Workspace, na `List` do Command History e no canal de controle. Não foram executados builds nem testes.

## Achados

### P1 — Delete pode apagar variáveis com o foco fora do Workspace

**Arquivo:** [panels.rs](/home/noel/Documents/GITHUB-REPOS/MATCraft/app/src/app/panels.rs:764)

O tratamento consome `Delete` sempre que há seleção e o kernel está pronto, mas não verifica se o painel Workspace está ativo. A seleção fica guardada ao mudar de painel; assim, pressionar Delete com foco no editor ou em outro painel pode enviar `DeleteWorkspaceSelection` e apagar variáveis inesperadamente. O relatório B2 descreve o comportamento pretendido como “quando o painel tem foco”. Condicione o atalho a `active_pane == ActivePane::Docked(Panel::Workspace)` ou ao foco efetivo da tabela.

### P1 — Layouts salvos no formato anterior não são migrados

**Arquivos:** [types.rs](/home/noel/Documents/GITHUB-REPOS/MATCraft/app/src/app/types.rs:346), [app.rs](/home/noel/Documents/GITHUB-REPOS/MATCraft/app/src/app.rs:335)

`Saved` lê `workspace`, mas não tem campo legado `dock`; quando `workspace` está ausente, a inicialização usa `TwoColumn`. O `serde` ignora o campo antigo desconhecido, então posições e ordem dos painéis salvas por versões anteriores são perdidas na atualização. Isso contradiz a migração prevista na D31. Adicione a leitura do formato antigo e converta os painéis para o `Workspace`, preservando a ordem e usando `home()` para os demais.

### P2 — Marcas de tempo do histórico somem depois que novos comandos entram

**Arquivo:** [panels.rs](/home/noel/Documents/GITHUB-REPOS/MATCraft/app/src/app/panels.rs:865)

`insert_history_stamp` grava a marca no índice atual de `history.len()`, mas a renderização consulta somente a marca desse índice final. Quando um comando é acrescentado, a marca anterior fica num índice intermediário e deixa de ser desenhada; marcas antigas também não são intercaladas antes das linhas correspondentes, como descreve B3. Renderize as marcas nos índices percorridos ao montar a lista, incluindo a marca final.

### P2 — “Mover painel” não respeita a zona escolhida

**Arquivo:** [dock_ui.rs](/home/noel/Documents/GITHUB-REPOS/MATCraft/app/src/app/dock_ui.rs:86)

`place_panel` recebe `zone`, mas chama `set_visible` com âncora `None`; a zona não participa da operação. Painel oculto pode abrir numa borda diferente da pedida e painel já visível não muda de coluna. A D34 registra explicitamente essa limitação, portanto não é uma contradição silenciosa da decisão, mas o menu “Mover painel” continua oferecendo uma ação que não cumpre o rótulo. Implemente e capture o caminho de `Move` sem âncora, ou não ofereça zonas que a operação não consegue aplicar.

## O que está bem e deve ser preservado

- `Workspace<Panel>` é a fonte de verdade do layout; as leituras de zona vêm dele, e `place_panel` sem âncora evita o travamento observado em B6 (D34).
- O modelo mantém o console num split abaixo dos documentos e usa `Group::minimized` para o Workspace recolhido, conforme D27 e D28.
- A `Table` usa ids de variável estáveis e atualiza `var_selection` a partir dos eventos; a `List` usa índices estáveis para o histórico append-only.
- O clique sintético é inserido no `RawInput` antes do processamento do egui, e `engine.execute` enfileira o código para execução pelo kernel no próximo quadro.
- As diferenças assumidas — cores por tipo removidas da tabela e faixa de ícones mantida no app — estão registadas em B2/D33, não são regressões não documentadas.
