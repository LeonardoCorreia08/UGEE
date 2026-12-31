# UGEE — tela cheia e pré-carregamento

## Instalação
Feche UGEE e RetroArch. Extraia o ZIP na raiz do repositório oficial LeonardoCorreia08/UGEE, mantendo os caminhos e substituindo apenas os arquivos incluídos. Preserve ROMs, configurações, saves e dependências locais. Inicie AUGEE.bat.

## Comportamento
- Todos os lançamentos pelo RetroArch recebem a opção de tela cheia; a configuração temporária da sessão ativa também o fullscreen. Os quatro perfis permanecem disponíveis. A proporção original é preservada (barras laterais podem existir).
- A seleção do jogo prepara o plano antecipadamente e aquece o cache de leitura do sistema (até 64 MiB entre executável, core e ROM). Seleções rápidas são agrupadas e o trabalho antigo é cancelado entre blocos de leitura. O botão A não espera a conclusão desse trabalho; se não houver plano válido, usa o caminho normal.
- Não há execução especulativa de emulador ou ROM. O tempo de inicialização do RetroArch, core, driver e shaders ainda depende do computador. Não confunda cache de arquivos com uma instância de RetroArch já inicializada.

## Teste manual
1. Abra plataforma e navegue à vontade. Selecione um jogo e pressione A imediatamente. Repita após deixar o jogo selecionado por algum tempo.
2. Confirme tela cheia em SNES e nas demais plataformas com cores instalados. Saia do RetroArch e confira que volta ao mesmo jogo no UGEE.
3. Pressione X e alterne entre os perfis gráficos. Confirme com A e teste a execução.
4. No terminal de desenvolvimento, procure a linha `UGEE launch: preload=... backend=... prepare_ms=... spawn_ms=...`. `preload=true` significa que foi reaproveitado um plano preparado. `prepare_ms` e `spawn_ms` registram etapas do lançamento; não medem o primeiro frame do jogo.
5. Compare os tempos em execuções frias e aquecidas usando a mesma ROM, core e perfil. Não há meta de milissegundos garantida sem medir em hardware real.

## AGE
Esta atualização mantém a integração AGE já existente; não introduz geração semântica de novos cenários ou sprites. O refinamento por shader/filtro é diferente de reconstrução visual baseada em reconhecimento de objetos. O motor semântico precisaria trabalhar com assets originais/autorizados e preservar a lógica do emulador.

## Validação
Build web, 17 testes unitários JS, dois testes de integração UI, 10 testes Rust do runtime gráfico, 2 testes Rust de pré-carregamento e cargo check para Windows GNU concluídos. A execução física do RetroArch no Windows, controle e tempos até o primeiro frame precisam de verificação local. O cargo check não realiza link final nem execução.
