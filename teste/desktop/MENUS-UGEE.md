# Menus UGEE — atualização incremental
Aplicar sobre UGEE-Bloco9-AGE-Ao-Vivo e UGEE-AGE-Correcao-Tela-Preta-GPU-CPU.
Feche UGEE, extraia diretamente na raiz (aceite substituições) e execute AUGEE.bat.

## Navegação
- Plataforma: A entra; X abre seleção de hardware agrupada à esquerda; Y abre menu principal; START abre acesso rápido; SELECT também abre hardware.
- Jogos: X abre opções da biblioteca em menu central, não os painéis de execução ou gamelist. Y abre menu principal. A sem menu executa; B sem menu retorna.
- Menu: ↑↓ move seleção, ←→ muda opções com valores, A aplica/abre, B retorna um nível. X/Y fecha. Mouse também funciona. Texto pode ser digitado com teclado; Enter aplica pesquisa. Não se inicia o jogo por pressionar A em uma linha comum.
- AGE: X > Opções do jogo (menu lateral direito) ou Emulador e gráficos > Perfil gráfico > esquerda/direita; escolha Evolução IA — AGE ao vivo. B retorna ao menu anterior, B fecha, A executa. GPU/CPU da atualização anterior não foi alterado.
- A seleção do perfil continua persistida por jogo. Preferências de som e modo de visualização ficam na sessão atual.
- Inicial/ordenação/coleções: altere com esquerda/direita, A aplica e fecha; B sem aplicar descarta. Inicial restringe pelo início do título (A–Z, # outras iniciais); "Todas" remove o filtro. Ordenação é aplicada no núcleo sobre todos os resultados, antes da paginação. Pesquisa textual limpa o filtro de inicial.
- O sorteio escolhe posição em toda a coleção filtrada e consulta a página necessária.

## Referências
Os sete prints anteriores foram consultados, incluindo dois exemplos de caixas técnicas indesejadas, rodapé de controle, opções da biblioteca, opções individuais, acesso rápido, menu principal e seleção por hardware. O menu tem identidade original UGEE; não replica literalmente a interface de referência. Os painéis antigos permanecem no DOM para compatibilidade interna dos comandos, porém ficam ocultos na navegação normal.
Não há implementação nova de netplay, sincronização de saves, scraping, edição de metadados, proteção de tela ou desligamento/reinicialização do computador. Em vez de controles fictícios, o menu contém recursos reais já suportados ou implementados nesta atualização. O acesso rápido tem atualizar biblioteca, trocar plataforma, áudio, configurações e retornar à seleção.

## Verificação
- TypeScript e Vite: build aprovado.
- 17 testes unitários de controle/sessão: aprovados.
- Integrações com JSDOM/Tauri simulado: 447 jogos/12 páginas, paginação, confirmação/cancelamento, controle físico simulado, X e Y menus, hardware, START rápido, mudança AGE, pesquisa, ordenação/filtro enviados ao IPC: aprovadas.
- Teste de compilação/execução Rust do novo handler de ordenação/inicial e teste visual nativo Windows não executados: ferramenta Cargo e binário Chromium não estavam presentes no ambiente. Os resultados existentes do AGE anterior permanecem válidos para aquela versão, mas não substituem validar esta alteração.
- CI existente executará os testes desktop atualizados; GitHub não foi publicado.
