# Atari 2600 — perfil de tela cheia e áudio no UGEE

## Objetivo

O UGEE inicia o RetroArch compartilhado da raiz em tela cheia e aplica um perfil local do Atari 2600 para manter o áudio habilitado e sem mudo. As preferências globais do RetroArch não devem ser substituídas por este perfil.

## Estrutura esperada

```text
UGEE/
├── RetroArch/
│   └── retroarch.exe
├── emuladores/
│   └── atari2600/
│       ├── stella_libretro.dll
│       ├── retroarch-atari2600.cfg
│       ├── retroarch.rs
│       └── validar-ambiente.ps1
└── roms/
    └── atari2600/
```

O núcleo Stella é procurado primeiro em `emuladores/atari2600/`. Por compatibilidade com o teste já feito, `RetroArch/cores/` continua sendo aceito como caminho alternativo.

## Configurações aplicadas

- `-f`: inicia o RetroArch em tela cheia.
- `video_fullscreen = "true"`: mantém tela cheia no perfil Atari.
- `video_windowed_fullscreen = "true"`: usa o modo tela cheia sem bordas.
- `audio_enable = "true"`: habilita áudio.
- `audio_mute_enable = "false"` e `audio_mixer_mute_enable = "false"`: desativam o mudo principal e do mixer.
- `audio_volume = 0.0` e `audio_mixer_volume = 0.0`: volume em 0 dB (nível normal, sem ganho ou atenuação).
- `config_save_on_exit = "false"`: evita gravar este perfil sobre as preferências globais.

O arquivo é carregado por `--appendconfig` e não substitui `RetroArch/retroarch.cfg`.

## Diagnóstico

Na raiz do projeto: 

```powershell
.\emuladores\atari2600\validar-ambiente.ps1 -RomPath '.\roms\atari2600\Enduro (1983) (Activision-Dactar) (PAL-M) [!].a26'
```

Para iniciar o teste: 

```powershell
.\emuladores\atari2600\validar-ambiente.ps1 -RomPath '.\roms\atari2600\Enduro (1983) (Activision-Dactar) (PAL-M) [!].a26' -Launch
```

O teste direto verifica RetroArch + Stella + ROM. Depois, abra a mesma ROM pela interface do UGEE.

## Validação do código

```powershell
cargo fmt --manifest-path desktop/src-tauri/Cargo.toml
cargo check --manifest-path desktop/src-tauri/Cargo.toml --all-targets
cargo test --manifest-path desktop/src-tauri/Cargo.toml
```

## Limite atual

Esta etapa ainda usa RetroArch e Stella para executar o jogo. O runtime Atari 2600 nativo do UGEE continua sendo uma etapa futura.
