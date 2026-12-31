# UGEE — Correção da execução de jogos
## Instalação
1. Encerre o UGEE e qualquer janela de RetroArch aberta.
2. Faça backup de desktop/src/main.ts, desktop/src-tauri/src/lib.rs e desktop/src-tauri/Cargo.lock se houver alterações locais.
3. Extraia o ZIP diretamente na raiz D:\Github\UGEE, permitindo substituir os arquivos indicados. Não crie uma pasta intermediária.
4. Abra AUGEE.bat normalmente. Não é necessário reinstalar RetroArch, apagar ROMs ou alterar gamelists.
5. Se usar Atari 2600, mantenha o arquivo original emuladores/atari2600/retroarch-atari2600.cfg.

## O que mudou
- O botão A, Enter e o botão de execução convergem para uma única solicitação. A depende da ROM selecionada, não da chegada da capa/vídeo.
- O controle padrão funciona enquanto o perfil personalizado ainda está carregando. Pressionar e segurar A não repete a execução.
- O vídeo é silenciado, pausado e descarregado antes do IPC. Respostas antigas de mídia são descartadas.
- O Rust impede dois processos de jogo simultâneos, oculta a janela principal antes de iniciar o emulador e monitora o processo nativamente. Ao fechar o emulador ou falhar o spawn, a mesma biblioteca é restaurada.
- O PID permanece no modelo interno para diagnóstico, mas não é exibido ao jogador.
- O adaptador Atari/Stella volta a participar da execução direta, preservando configurações específicas do Atari. A função obsoleta de placeholders foi removida.
- A seleção de core é validada, e a pasta da plataforma é uma alternativa para encontrar DLLs.
- A seleção dos quatro perfis gráficos continua existente. O pipeline de remasterização ativo anteriormente não foi substituído. Não há novas ROMs, imagens de jogos, executáveis ou alterações em configs locais.
- O Cargo.lock desktop foi sincronizado com a dependência serde_json já declarada pelo ugee-renderer no repositório oficial. Nenhuma versão externa foi alterada.

## Validação realizada
Base: LeonardoCorreia08/UGEE main df1ed2cd3250f4ee7be4ad094673140b3efb3c5a + fontes do pacote UGEE-Leonardo-Correcoes.zip anteriormente entregue.
- npm run build: TypeScript e Vite concluíram.
- 8 testes unitários TypeScript de bloqueio, controles, áudio e corrida de encerramento: todos aprovados.
- 1 teste de integração do bundle real em DOM simulado, usando IPC e joystick simulados: aprovado.
- cargo check --locked --target x86_64-pc-windows-gnu: concluído sem avisos de código Rust. É uma verificação cruzada de tipos e compilação até metadata, não um instalador Windows nem um teste físico de RetroArch.
- cargo test --locked -p ugee-session: 8 testes de processos aprovados em Linux.
A verificação gráfica e de controles físicos com RetroArch real ainda deve ser feita no Windows do usuário.

## Teste manual no Windows
1. Escolha uma plataforma, entre na lista e selecione um jogo.
2. Pressione A uma vez, com o vídeo tocando ou ainda carregando. A deve iniciar diretamente o jogo.
3. Pressione A duas vezes rapidamente: apenas uma instância de RetroArch deve executar.
4. Confirme que a biblioteca some e não há som da prévia nem mensagem com PID.
5. Feche o RetroArch: a biblioteca deve voltar à seleção anterior e o vídeo deve recomeçar.
6. Pressione A novamente depois de soltar o botão: o jogo deve abrir novamente.
7. Se um jogo falhar, verifique se a biblioteca permanece ou retorna visível, mostrando o erro.

## Repetir testes
Na raiz:
```powershell
node --experimental-strip-types --test teste/desktop/game-session.test.mjs
cargo test --locked -p ugee-session
cd desktop
npm run build
cd ..
cargo check --locked --manifest-path desktop/src-tauri/Cargo.toml
```
Para o teste de integração opcional com DOM simulado (não altera o package-lock):
```powershell
cd desktop
npm install --no-save --package-lock=false jsdom@26.1.0
npm run build
cd ..
node teste/desktop/game-session-ui.test.mjs
```
