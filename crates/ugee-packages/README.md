# ugee-packages

Crate responsável pelo catálogo, empacotamento, instalação e resolução de recursos gráficos HD do UGEE.

## Formato `.ugeehd`

O formato binário versionado `UGEEHD01` contém:

1. Assinatura e versão do contêiner.
2. Manifesto JSON com jogo, plataforma, versão, dependências e catálogo de assets.
3. Entradas independentes comprimidas em gzip.
4. Tamanho original e SHA-256 de cada asset.

A compressão é por asset, permitindo verificar cada recurso durante a importação. O leitor rejeita caminhos absolutos, `..`, barras invertidas, entradas duplicadas, manifesto inconsistente, dados excedentes e conteúdo acima dos limites definidos.

## Fluxo de trabalho

1. `scan_asset_directory` cataloga os recursos, classifica por extensão e calcula tamanho e SHA-256 sem modificar os arquivos de origem.
2. `build_package` cria o arquivo `.ugeehd`; os arquivos originais são lidos e permanecem intactos.
3. `validate_archive` verifica manifesto, descompressão, tamanho e SHA-256.
4. `PackageManager::install_archive` importa para `packages/<package-id>/<version>` depois de verificar dependências.
5. `PackageManager::activate` associa uma versão ao perfil `<game-id>/<platform-id>`.
6. `resolve_asset` procura a substituição HD pela prioridade do perfil e retorna o caminho original se nenhum asset HD válido estiver disponível.
7. `rollback` restaura o snapshot anterior do perfil sem apagar as versões instaladas.
8. `clear_history` remove snapshots antigos; só então versões que não estão ativas podem ser desinstaladas.

## Integração com os blocos anteriores

- Bloco 3: `game_id` e `platform_id` vinculam os pacotes à identidade do jogo e da plataforma.
- Bloco 5: o resolvedor fornece o caminho do asset para o loader de texturas do renderer/wgpu.
- Bloco 6: arquivos já convertidos ou reconstruídos pela IA entram como `AssetInput`; este crate não tenta decodificar/reprocessar imagem.

As dimensões podem ser informadas pelo produtor do asset. O scanner básico infere o tipo pelo sufixo do arquivo e deixa as dimensões como `None`, sem adivinhar metadados de imagem. Ele normaliza metadados/caminhos, mas não converte pixels, não reamostra imagens e não troca o formato binário do asset.

## CLI

```powershell
cargo run -p ugee-packages --bin ugee-hd -- catalog .\assets meu-jogo saturn .\catalogo.json
cargo run -p ugee-packages --bin ugee-hd -- pack .\assets .\packs\meu-jogo.ugeehd pacote-hd 1.0.0 meu-jogo saturn
cargo run -p ugee-packages --bin ugee-hd -- validate .\packs\meu-jogo.ugeehd
cargo run -p ugee-packages --bin ugee-hd -- install .\packs\meu-jogo.ugeehd D:\UGEE\userdata
cargo run -p ugee-packages --bin ugee-hd -- list D:\UGEE\userdata
cargo run -p ugee-packages --bin ugee-hd -- check-installed D:\UGEE\userdata pacote-hd 1.0.0
```

A criação de pacotes ocorre pela API `build_package`, para que a aplicação possa preencher manifesto e lista de assets com metadados provenientes do catálogo e do pipeline de IA.
