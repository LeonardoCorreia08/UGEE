# UGEE — correção de tela preta/azul nos perfis HD e CRT

Aplicar sobre **UGEE-Correcao-Tela-Cheia-Precarregamento.zip** e as atualizações anteriores, na raiz do repositório oficial LeonardoCorreia08/UGEE. Feche RetroArch e UGEE antes de extrair; preserve ROMs, saves, emuladores e configurações globais. Abra AUGEE.bat.

## Alterações
- HD e CRT têm agora shaders independentes de passe único, sem histórico de quadros, sem seleção de modo dinâmica e sem framebuffer intermediário forçado. GLSL 120 e Slang. Geometria ausente/inválida utiliza a textura original em vez de calcular coordenadas inválidas.
- HD suaviza bordas de pixels; CRT aplica scanlines e máscara RGB leve. Nenhum dos filtros cria assets novos.
- Para cores conhecidos de renderização por software (incluindo Stella e Snes9x), HD/CRT com D3D11 utilizam OpenGL na sessão, evitando a combinação de driver observada no problema anterior de Stella. Cores com renderização de hardware conservam seu backend. O arquivo de configuração principal explícito (-c/--config) é respeitado.
- Ao detectar uma falha gráfica inicial, incluindo carregamento do shader padrão em vez do solicitado, o launcher tenta OpenGL de compatibilidade mantendo o efeito em cores de software, se ainda não tentou esse caminho. Se não funcionar, inicia Original e registra o motivo. Não usa cor da tela para encerrar um jogo. Não altera o arquivo retroarch.cfg global.
- F10 alterna o shader também em HD/CRT (se houver hotkey de habilitação configurada no RetroArch, pressione-a junto). Alguns drivers podem reportar sucesso e ainda exibir a tela preta/azul; essa situação não é detectável pelo log isoladamente.
- Os quatro perfis públicos permanecem os mesmos; pré-carregamento, fullscreen, controle e AGE CPU mantidos. O retry OpenGL não é um novo perfil público.

## Teste no Windows
1. Selecione o mesmo jogo que abre normalmente em Original. Pressione X, selecione Aprimorado HD, B, A e observe o vídeo.
2. Feche o RetroArch, repita em CRT Clássico. Não precisa alterar o driver global.
3. Se a tela preta/azul persistir, teste F10. Envie o log da sessão (incluindo o arquivo -gl-retry.log se houver) da pasta teste\userdata\graphics-profiles\<plataforma>.
   Para listar os 8 arquivos mais recentes no PowerShell na raiz UGEE:
   ```powershell
   Get-ChildItem .\teste\userdata\graphics-profiles -Recurse -Filter *.log | Sort-Object LastWriteTime -Descending | Select-Object -First 8 FullName,LastWriteTime
   ```
   Informe também plataforma, jogo e se F10 recuperou a imagem. Não é necessário enviar ROM.

## Validação desta entrega
- 14 testes Rust do runtime gráfico, 2 de pré-carregamento, teste C do filtro CPU e compilação GLSL/Slang/SPIR-V (8 estágios por formato): aprovados.
- OpenGL/Mesa: shaders HD e CRT de produção realmente renderizados, teste de textura com padding, imagem multicolorida, efeito distinto e bypass para geometria inválida.
- RetroArch 1.20.0 em Linux/Mesa, gl: cinco sessões reais com core sintético; efeitos distintos comprovados por comparação de capturas. Nenhuma ROM comercial utilizada.
- Tentativa glcore no ambiente headless atual: RetroArch carregou shader padrão em vez do preset solicitado. Xvfb não conseguiu abrir socket nesta execução; não se confirmou a causa nem houve teste positivo glcore. Esse retorno ao shader padrão agora é reconhecido como falha de carregamento para permitir retry. Slang compila, mas a execução física em D3D11/Windows ainda precisa ser testada. O código Tauri completo não foi recompilado para Windows nesta entrega.
- A CI inclui o novo teste de imagem. Não houve publicação ou execução remota da CI.
