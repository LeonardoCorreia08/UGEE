# UGEE — correção de navegação A/B e paginação

## Instalação
Feche o UGEE e o RetroArch. Extraia o ZIP na raiz D:\Github\UGEE autorizando a substituição dos arquivos de interface. Use sobre a versão que recebeu o pacote UGEE-Correcoes-Execucao-Controles.zip. Este pacote não altera Rust, emuladores, ROMs, gamelists, configurações de emulador ou perfis gráficos. Execute AUGEE.bat normalmente.

## Correções
- Durante a passagem entre páginas, os jogos da página anterior continuam visíveis até o resultado chegar; movimentos adicionais não provocam a abertura automática do painel de pesquisa.
- O carrossel descarta a mensagem de lista vazia quando existem jogos. São mantidos a quantidade de ROMs e o índice de seleção.
- Uma confirmação A durante uma página pendente espera a seleção correta; B cancela essa confirmação, inclusive se o resultado chegar mais tarde.
- A, B, X, Y do teclado e do controle utilizam a mesma navegação. Enter confirma e Esc cancela. As quatro setas percorrem plataformas e jogos.
- A abre a plataforma e executa o jogo; B fecha o menu/painel de opções/pesquisa ou volta às plataformas. X abre as opções; Y abre o menu. A pesquisa só abre ao escolher Procurar jogo no menu.
- Os controles padrão complementam perfis incompletos. Não é necessário aguardar os metadados da mídia.
- Em Configurações > Controles, Mapear A/B/X/Y permite definir os botões físicos se o controle USB não segue a Gamepad API padrão. O ajuste é local por dispositivo; não altera o input_profiles.json.
- Não foi alterado o mecanismo de sessão da correção anterior (suspensão de vídeo, ausência de PID e retorno à biblioteca).

## Se o controle não responder
1. Teste o teclado: A ou Enter abre a plataforma; B ou Esc volta.
2. Pressione Y, escolha Configurações e localize Controles.
3. Clique Mapear A, solte os botões e aperte o botão físico A. Depois repita com Mapear B. Se necessário faça também X e Y.
4. Volte à biblioteca. Se o navegador/WebView não reconhecer nenhum dispositivo, confira se o Windows reconhece o controle.

## Verificação
- Compilação TypeScript/Vite concluída.
- 17 testes unitários de navegação, mapeamento e sessão aprovados.
- Teste anterior de sessão/áudio/PID/duplo clique passou novamente com a interface atual.
- Teste de integração com 447 jogos em 12 páginas: atravessar limite entre as páginas, repetir setas e roda do mouse durante leitura, A pendente, cancelar com B, retorno para plataforma, opções e pesquisa deliberada, calibração USB simulada, controle/teclado/botões da interface, sem mensagem vazia residual.
- Os testes de integração executam o bundle compilado com DOM, IPC Tauri e controle simulados, não o hardware do usuário. Teste físico no Windows ainda necessário.

## Repetir testes
Na raiz do UGEE:
```powershell
node --experimental-strip-types --test teste/desktop/game-session.test.mjs teste/desktop/navigation.test.mjs
cd desktop
npm run build
npm install --no-save --package-lock=false jsdom@26.1.0
cd ..
node teste/desktop/game-session-ui.test.mjs
node teste/desktop/navigation-ui.test.mjs
```
O jsdom é opcional para os testes de interface; a execução normal do UGEE não precisa dele.
