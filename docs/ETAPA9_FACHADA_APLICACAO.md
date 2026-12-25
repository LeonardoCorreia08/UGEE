# Etapa 9 — `ugee-core`: fachada da aplicação

## Objetivo

Disponibilizar uma API única para a futura aplicação desktop do UGEE, sem
duplicar regras dos módulos especializados e sem acoplar o núcleo à interface.

## Responsabilidades

- Abrir `es_systems.cfg` e `es_settings.cfg` por caminhos explícitos.
- Expor catálogos de plataformas e configurações já importados.
- Carregar `gamelist.xml` associando-o à chave estável da plataforma.
- Resolver referências de mídia com diretório-base e HOME explícitos.
- Delegar planejamento, preparação e gerenciamento de sessões ao orquestrador.

## Limites

- Não procura instalações automaticamente.
- Não presume diretórios do GPBOX.
- Não carrega bytes de imagem nem reproduz vídeos.
- Não cria interface gráfica.
- Não inicia nenhum processo ao abrir `UgeeCore`.
- Um emulador só é iniciado por `start_session`, chamado explicitamente.

## API principal

- `CorePaths`: caminhos dos arquivos de configuração.
- `UgeeCore::open`: carrega plataforma e configurações.
- `UgeeCore::load_game_catalog`: importa uma gamelist para a plataforma selecionada.
- `UgeeCore::resolve_media_catalog`: resolve referências de mídia.
- `UgeeCore::plan_launch`: delega validação e planejamento.
- `UgeeCore::prepare_launch`: monta executável e argumentos.
- `UgeeCore::start_session`: inicia processo de forma explícita.
- Métodos `poll`, `wait`, `terminate` e `forget`: gerenciam sessões.

## Testes

Os testes usam os fixtures sanitizados já existentes no workspace. Eles verificam
a inicialização conjunta dos catálogos, carga da gamelist, preparação de comando
e rejeição de chave de plataforma desconhecida.
