# Suporte a arquivos MATLAB com GNU Octave

O primeiro marco é abrir um arquivo `.m` no MATCraft, executá-lo em uma sessão Octave e inspecionar seus resultados no Workspace. O aplicativo já descobre kernels Jupyter e tem adaptadores de Workspace para Julia, Python e R. A integração deve aproveitar esses caminhos.

## 1. Kernel Octave

- [X] Validar um kernel Jupyter para Octave com o cliente do MATCraft e registrar as versões suportadas do Octave e do kernel. Validado neste ambiente com GNU Octave 11.3.0, octave-kernel 1.1.1 e Jupyter Client 8.10.0. O kernel iniciou e resolveu um sistema linear de teste.
- [X] Reconhecer o Octave pelos metadados do kernelspec e oferecê-lo no seletor. Distinguir executável ausente, kernel ausente e falha de inicialização.
- [X] Documentar instalação, descoberta do kernel e requisitos para execução fora do sandbox quando aplicável. Veja [Instalação e descoberta do kernel](#instalação-e-descoberta-do-kernel).
- [X] Conectar execução, saída, erros, interrupção e reinício ao Command Window. Manter a mesma sessão para comandos do console e do editor.
- [X] Sincronizar a pasta de trabalho com o Files e conferir a resolução de funções auxiliares através do caminho de busca do Octave.

## Instalação e descoberta do kernel

No Linux, instale o GNU Octave pelo gerenciador de pacotes do sistema. Em um terminal do sistema, confira a instalação e instale o kernel Jupyter na conta do usuário.

```sh
octave --version
python -m pip install --user octave_kernel
jupyter kernelspec list
```

A lista deve mostrar `octave`. Se a instalação do pacote não registrar o kernel, execute `python -m octave_kernel install --user` com o mesmo Python. Se a distribuição impedir o uso de `pip --user`, crie um ambiente virtual, instale `octave_kernel` nele e execute o comando de registro com o Python desse ambiente. Se o registro usar apenas `python` no primeiro argumento de `argv`, ajuste esse argumento no `kernel.json` para o caminho absoluto do Python do ambiente virtual.

Abra o seletor **Kernel** no MATCraft e escolha **Octave**. No Linux, o aplicativo lê registros como `~/.local/share/jupyter/kernels/octave/kernel.json`. Para uma instalação em local personalizado, inicie o MATCraft com `JUPYTER_PATH` apontando para o diretório que contém a pasta `kernels`. O **Diagnóstico de kernels** lista os diretórios consultados.

Em instalações Flatpak que usam a integração com o sistema, instale o Octave e o pacote Python no sistema hospedeiro. O MATCraft precisa conseguir ler o diretório do kernelspec e iniciar processos no host via `flatpak-spawn --host`. O arquivo de conexão precisa ficar em um diretório gravável pelo aplicativo e acessível ao kernel. Confira também se o Python indicado no kernelspec consegue importar `octave_kernel` e encontrar o executável do Octave no host.

Para diagnosticar o kernel fora do aplicativo, execute `python -m octave_kernel.check` com o mesmo Python usado no kernelspec. Para conferir a execução pelo MATCraft, use `matcraft -lang octave -batch 'disp(6 * 7)'`. A saída esperada é `42`.

## 2. Editor e execução de arquivos

- [X] Associar `.m` à sintaxe MATLAB/Octave, integrar a extensão a New, Open e Save As e revisar realce, comentários, seções `%%` e recolhimento de blocos.
- [X] Encaminhar Run, Run Selection e Run Section para um kernel Octave. Quando ele estiver ausente, mostrar como habilitá-lo. Um arquivo `.m` (ou um script na linguagem MATLAB/Octave) usa o kernel Octave ativo, ou o primeiro disponível, e o inicia se estiver parado. Sem kernel utilizável, a Command Window e a janela «Habilitar o Octave» explicam a instalação do GNU Octave, o registro de `octave_kernel` e a escolha no menu Kernel. O mesmo texto aparece no Diagnóstico de kernels, e o menu Kernel oferece «Como habilitar o Octave…».
- [X] Executar scripts salvos com contexto de arquivo e definir o tratamento de alterações ainda não salvas. Para arquivos de função, preservar a resolução pelo nome do arquivo e indicar quando a função precisa ser chamada com argumentos. Um `.m` salvo e limpo roda com `addpath` da pasta e `source` do caminho (bytes, para espaços e acentos). Se houver alterações ou o arquivo ainda não tiver caminho, a janela oferece Salvar e executar, Executar sem salvar ou Cancelar. Arquivo de função é definido pelo `source` e resolvido pelo nome declarado; se ele não coincide com o arquivo, o aviso diz isso. Sem argumentos obrigatórios, chama `nome()`. Com argumentos, não chama e indica a assinatura. Classe só entra no caminho de busca.
- [X] Mostrar erros com arquivo e linha quando o kernel fornecer essa informação. Testar caminhos com espaços e caracteres acentuados. A Command Window reconhece `near line N, column C in file caminho.m` e `caminho.m at line N column C`, inclusive com espaços e acentos, e oferece abrir o arquivo nessa linha.

## 3. Workspace e gráficos

- [X] Implementar adaptadores Octave para os esquemas de Workspace e de fatias existentes. Exibir nome, classe e dimensões e oferecer prévias limitadas de escalares, vetores e matrizes. `kernels/octave/introspect.m` lista nome, classe, bytes, formato e tipo (escalar, vetor, matriz, tabela ou outro). `slice.m` devolve uma janela de escalares, vetores e matrizes numéricos, lógicos ou texto; NaN e Inf saem como texto. Texto com acentos é contado por caractere. Struct, cell e arrays com mais de duas dimensões aparecem na lista, sem prévia paginada. `paths.m` lista o caminho de busca.
- [X] Atualizar a lista após executar código, importar dados ou limpar variáveis. Conectar exclusão individual e limpeza do Workspace à sessão ativa. Depois de cada execução que não seja instalação de pacote de figura, a sessão ativa pede de novo a lista. Importar dados no Octave lê csv, tsv e txt com `dlmread` (o caminho vai em bytes). npy é recusado. Apagar a seleção manda `clear('nome')` só com identificadores; a limpeza do Workspace manda `clear`. Salvar o Workspace fica para a exportação `.mat`.
- [X] Encaminhar gráficos 2D e 3D do Octave para Figures. Começar pela exibição de imagens e avaliar edição interativa em uma etapa própria. `plot`, `surf` e os outros comandos do kernel devolvem `image/png`; a janela Figures abre essa imagem. A galeria PLOTS, no kernel Octave, manda o comando correspondente (`plot`, `surf`, `mesh`, …). `bar3` e o donut não existem nesta instalação e avisam isso. A imagem não entra no editor de eixos e linhas; essa edição fica para uma etapa própria. «Plot (janela Figures)» continua no renderizador interno.

## 4. Arquivos de dados MATLAB

- [X] Importar e exportar `.mat` v7 pelo Workspace, com seleção de variáveis e confirmação de sobrescrita. Save Workspace e Save Selection gravam `save("-v7", ...)`. Se o arquivo já existe, a janela pede para substituir. Import .mat… e Import Data leem os nomes com `whos("-file")`, deixam marcar quais entram, e pedem confirmação quando algum nome já está no Workspace. Nome que não é identificador é ignorado e avisado. A ida e volta de cada tipo fica no item seguinte.
- [X] Conferir a ida e volta de escalares, matrizes, números complexos, matrizes esparsas, estruturas e células. Informar quais tipos não puderam ser importados. No GNU Octave 11.3.0, `save("-v7")` e `load` devolvem iguais um escalar, uma matriz com NaN, um vetor complexo, uma matriz esparsa, uma struct com texto acentuado e uma cell. A janela mostra a classe; esparsa aparece como `double esparsa` e complexa como `double complexa`. Cada variável é lida sozinha. Se ela não voltar, o stderr diz `Não foi possível importar nome (tipo).` A variável anterior com esse nome só é substituída após uma leitura bem-sucedida. Um function handle não entra no `save -v7`.
- [X] Detectar MAT v7.3 e a variante HDF5 legada. O aplicativo avisa que a leitura depende do Octave e informa falhas por arquivo ou variável. A exportação usa v7.

## 5. Critérios de aceite

- [X] Abrir um `.m` no editor e executar o script com uma função auxiliar. O Command Window mostrou o resultado `[2; 3]`, que também apareceu no Workspace.
- [X] Executar uma seção e uma seleção em ações separadas, abrir o gráfico em Figures e verificar os diálogos MAT v7. O fluxo gravou `workspace.mat` e reimportou `x_aceite`.
- [X] Confirmar a recuperação após erro de sintaxe, interrupção e reinício. O Command Window aceitou outro comando após o erro. O cliente Jupyter do MATCraft interrompeu uma pausa de 60 s em cerca de 1,5 s e continuou executando comandos. O reinício trocou o processo e limpou o estado. Com um kernelspec Octave indisponível, a interface mostrou instruções de instalação ao tentar executar um `.m`.
- [X] Registrar a cobertura para GNU Octave 11.3.0 e octave-kernel 1.1.1. A leitura em HDF5 foi verificada com um vetor `double` de 1 × 9. A avaliação de toolboxes, Live Scripts (`.mlx`), App Designer (`.mlapp`), figuras MATLAB (`.fig`) e modelos Simulink fica fora deste aceite. [Amostra MAT do SciPy](https://github.com/scipy/scipy/blob/main/scipy/io/matlab/tests/data/testhdf5_7.4_GLNX86.mat)

## Referências

- [Manual do GNU Octave](https://docs.octave.org/)
- [Catálogo de pacotes do Octave](https://packages.octave.org/)
- [Documentação do kernel Jupyter para Octave](https://octave-kernel.readthedocs.io/en/latest/)
