# UGEE — Universal Game Engine

Workspace modular Rust com subsistemas de análise/recompilação, renderer wgpu/WGSL, IA Python/PyTorch, gerenciamento de pacotes HD e interface desktop Tauri 2.

## Validar o projeto completo

```powershell
.\teste\validacao\blocos\validar_bloco8.ps1
```

A validação verifica o workspace Rust, o frontend TypeScript/Vite, o backend Rust/Tauri e a suíte Python/PyTorch. Para uma instalação limpa das dependências npm, acrescente `-CleanDesktopDependencies`.

Para executar diagnósticos reais de GPU e renderização offscreen:

```powershell
.\teste\validacao\blocos\validar_bloco8.ps1 -RunHardwareSmoke
```

Para compilar também os instaladores MSI e NSIS do desktop (requer WiX Toolset e NSIS no Windows):

```powershell
.\teste\validacao\blocos\validar_bloco8.ps1 -BuildDesktopBundle
```

## Gerar distribuição Windows com desktop

Mantenha alinhadas as versões em `Cargo.toml`, `desktop/src-tauri/Cargo.toml` e `desktop/src-tauri/tauri.conf.json`. Depois execute:

```powershell
.\scripts\Build-UGEE-Release.ps1 -Version 0.1.0 -BuildDesktop
```

O release gera um ZIP de ferramentas/runtime com manifesto e SHA-256 e inclui os instaladores nativos Tauri em `desktop-bundles\msi` e `desktop-bundles\nsis`. A interface gráfica é instalada pelo MSI/NSIS com `Install-UGEE-Desktop.ps1`; as ferramentas e runtime são instalados separadamente por `Install-UGEE.ps1`.

## Instalar e atualizar

```powershell
.\Install-UGEE.ps1 -AiRuntime CPU
.\Install-UGEE-Desktop.ps1
```

Para atualizar o runtime usando um ZIP e checksum confiável:

```powershell
.\Update-UGEE.ps1 -SourcePath .\UGEE-0.1.1-X64.zip -ExpectedSha256 <SHA256_DO_ZIP> -UpdateDesktop
```

Para rollback do runtime e reinstalação da versão desktop guardada no backup:

```powershell
.\Update-UGEE.ps1 -Rollback -UpdateDesktop
```

## CPU e GPU

GPU compatível é utilizada como acelerador quando disponível. CPU continua sendo fallback funcional obrigatório para operações compatíveis. O diagnóstico wgpu e o diagnóstico PyTorch são independentes: encontrar GPU no renderer não significa, por si só, que CUDA esteja disponível no PyTorch.

## Distribuição

O workflow `.github/workflows/ci.yml` valida o workspace, a IA e o aplicativo desktop. O workflow `.github/workflows/release.yml` gera o release Windows com ZIP, MSI, NSIS e checksums ao publicar uma tag `v*`.
