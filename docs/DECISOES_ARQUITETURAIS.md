# Decisões arquiteturais — núcleo UGEE

## 1. Separação de responsabilidades

O núcleo Rust mantém dados e regras de domínio. O frontend consome modelos normalizados e decide como apresentá-los.

O Ghidra é uma ferramenta externa usada para investigar os executáveis GPBOX. Não é dependência do UGEE.

O GPBOX/EmulationStation fornece referências de formato e comportamento. O UGEE terá implementação própria.

## 2. Identidade de plataforma

O `es_systems.cfg` contém 124 registros. O ID `msx2+` aparece três vezes, associado a caminhos e metadados diferentes.

O catálogo preserva uma lista ordenada de registros. `id` é um identificador lógico e não necessariamente único.

## 3. Caminhos e comandos

Caminhos com marcadores do EmulationStation/GPBOX e comandos com `%HOME%`, `%SYSTEM%`, `%EMULATOR%`, `%CORE%` e `%ROM%` são armazenados literalmente.

O importador não expande variáveis, resolve caminhos, concatena comandos nem executa processos.

## 4. Configurações em três níveis

O `es_settings.cfg` usa três grupos:
- global: nomes que não começam com um ID de sistema conhecido;
- plataforma: `system.propriedade`;
- jogo: `system["arquivo"].propriedade`.

A classificação de plataforma utiliza os IDs conhecidos do `PlatformCatalog`. Chaves não reconhecidas ficam no escopo global, sem descarte.

## 5. Credenciais

Valores associados a nomes contendo `password`, `pass`, `token`, `secret`, `apikey`, `credential` ou `ScreenScraperUser` são descartados durante a importação.

O catálogo armazena apenas `configured: true/false` e o nome da configuração, nunca o segredo original.

## 6. Métricas do arquivo de configurações fornecido

Classificando contra o `es_systems.cfg` fornecido:
- 303 entradas;
- 73 configurações globais;
- 111 configurações por plataforma;
- 119 configurações por jogo;
- 2 valores de credenciais descartados (`ScreenScraperPass` e `ScreenScraperUser`); 1 ID de plataforma ausente (`killer`) preservado nos overrides de jogos.

Essas contagens são entradas de configuração, não número de jogos únicos.

## 7. Próximas etapas

1. Validar os importadores no Windows.
2. Definir o modelo de biblioteca a partir de um `gamelist.xml` real.
3. Definir catálogo e resolução de mídia.
4. Definir modelo de tema/layout com coordenadas normalizadas e camadas.
5. Implementar serviço de lançamento usando executável e argumentos separados, sem shell por padrão.


## 8. Biblioteca de jogos (`ugee-library`)

O importador de `gamelist.xml` preserva:
- entradas `<game>` e `<folder>`;
- ordem original;
- caminho de ROM/pasta;
- nome, descrição, avaliação, data, desenvolvedor, publicador, gênero e jogadores;
- favorito, oculto, infantil, playcount, lastplayed e hash;
- referências de mídia como image, thumbnail, video, marquee, fanart, manual, map, titleshot, cartridge, boxback, wheel e extensões comuns de forks;
- metadados desconhecidos em `extra_metadata`.

Os caminhos de ROM e mídia permanecem exatamente como no XML. O parser não verifica existência no disco nem resolve os formatos `./`, `~/` ou absolutos. O futuro `ugee-media` fará a resolução, com base explícita no diretório do sistema e no diretório home.

O ZIP `gamelist.zip` fornecido nesta conversa continha layouts XML de tema, não uma gamelist de jogos. Por isso, os testes do importador usam um fixture sintético rotulado `gamelist.sample.xml`, inspirado no formato documentado do EmulationStation. Não se afirma que os títulos desse fixture existam na instalação GPBOX.

Entradas duplicadas e caminhos repetidos são preservados; o catálogo apenas reporta caminhos duplicados nas estatísticas.


## 9. Resolver de mídia (`ugee-media`)

`ugee-media` recebe um `GameCatalog` e um diretório-base. O diretório que contém `gamelist.xml` é a base padrão para referências relativas, podendo ser substituído explicitamente.

O resolver:
- preserva a referência original;
- reconhece caminho relativo, absoluto do SO, drive absoluto Windows, UNC e home-relative;
- expande `~/` usando HOME/USERPROFILE;
- classifica destino como arquivo, diretório, ausente, inacessível ou outro;
- produz catálogo de referências resolvidas e estatísticas por tipo.

O resolver não:
- carrega bytes de imagem/vídeo;
- decodifica thumbnails;
- inicia reprodução;
- canonicaliza ou remove `..`;
- verifica URLs ou faz downloads;
- executa ROMs.

No comando CLI, `--base` permite ajustar a pasta-base caso a instalação organize a gamelist e mídias em diretórios diferentes.


## Planejamento de execução

O plano de execução é um artefato de dados, não uma chamada de processo.
`ugee-launch` valida a associação entre plataforma, jogo, emulador e núcleo,
seleciona o template de comando e identifica placeholders que podem ser
resolvidos com o catálogo atual. Placeholders de ambiente e desconhecidos
permanecem pendentes. A execução real e a construção segura de argumentos
serão responsabilidades separadas.


## 10. Runtime de lançamento (`ugee-runtime`)

O plano (`ugee-launch`) e a execução são responsabilidades separadas.
`ugee-runtime` transforma o template em `program` e `args` independentes,
aplicando placeholders depois da tokenização. Caminhos com espaços não são
divididos em novos argumentos. Valores de runtime são fornecidos explicitamente
e não são obtidos automaticamente do ambiente.

A API `LaunchRuntime::spawn` usa `std::process::Command` com argumentos
separados, sem shell por padrão. A preparação (`prepare`) nunca cria processos.
A interface deve chamar `spawn` somente após uma ação explícita do usuário.


## 11. Gerenciamento de sessões (`ugee-session`)

`ugee-session` é responsável pelo ciclo de vida do processo iniciado pelo
`ugee-runtime`. O módulo mantém o handle `Child`, atribui um ID de sessão e
expõe snapshots serializáveis para a interface consumidora.

O estado é atualizado por consulta não bloqueante (`try_wait`), espera
bloqueante (`wait`) ou encerramento explícito (`terminate`). Sessões concluídas
podem ser removidas com `forget`; sessões ativas não podem ser removidas sem
antes terminar.

O núcleo não decide quando abrir ou fechar um jogo. A aplicação deve exigir
uma ação explícita do usuário. O encerramento atual é forçado e atua apenas
sobre o processo monitorado; gerenciamento de árvore de processos e mecanismos
de encerramento gracioso ficam para uma evolução específica.


## 12. Orquestração da aplicação (`ugee-orchestrator`)

`ugee-orchestrator` é a camada de aplicação que coordena os serviços anteriores.
Não absorve nem duplica parsers, regras de catálogo, planejamento, tokenização
de comandos ou gerenciamento nativo de processos.

O `LaunchCoordinator`:
- seleciona uma plataforma por chave estável, preservando IDs duplicados;
- seleciona uma entrada pelo índice original do catálogo, preservando caminhos repetidos;
- confere se o `GameCatalog` pertence à plataforma selecionada;
- delega plano para `ugee-launch`;
- delega preparação para `ugee-runtime`;
- delega execução e acompanhamento para `ugee-session`.

O método `start_session` é o único ponto de entrada do coordenador que cria
um processo. A camada de interface deve chamá-lo somente depois de uma ação
explícita de iniciar jogo. Nenhum processo é iniciado durante a seleção,
montagem do plano ou preparação dos argumentos.
