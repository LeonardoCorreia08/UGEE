# Perfis gráficos Atari 2600 no UGEE

O seletor fica no painel de preparação da execução e a seleção é salva por ROM.

- Original: desliga shaders e mantém escala integral.
- Aprimorado HD: ativa o preset Sharp Bilinear; não gera sprites e não altera a arte do jogo.
- CRT Clássico: ativa o preset CRT EasyMode com scanlines/máscara sutis; a arte e o jogo permanecem originais.
- Evolução IA: cria automaticamente os prompts, produz/valida os assets e instala/ativa o `.ugeehd`. A substituição dos sprites em tempo real depende da ponte de frames/telemetria do Stella, que ainda não integra o processo RetroArch externo.

Os overrides são escritos em `config/graphics-profiles/atari2600/<jogo>-<perfil>.cfg`. Os arquivos globais do RetroArch não são alterados.

Os pacotes `.ugeehd` e os assets do jogo ficam em `emuladores/atari2600/evolution/<jogo>/packages/`. Dados temporários e logs ficam em `%LOCALAPPDATA%\UGEE\remaster-jobs`, fora da raiz do projeto.
