# UGEE — Ajuste dos perfis gráficos do Atari 2600

Esta etapa aplica os perfis no RetroArch + Stella, que é o caminho usado atualmente para executar as ROMs Atari 2600. O seletor altera somente `emuladores/atari2600/retroarch-atari2600.cfg`; não modifica `RetroArch/retroarch.cfg`.

## Perfis

| Perfil | Tratamento aplicado | Estado |
|---|---|---|
| **Original** | Sem shader, sem suavização e escala inteira para preservar o raster original. | Disponível |
| **Aprimorado HD** | Shader Sharp Bilinear do pacote Slang do RetroArch, com pré-escala nearest e interpolação controlada nas bordas. Preenche a área 4:3 sem o desfoque do bilinear comum. | Disponível |
| **CRT Clássico** | CRT EasyMode com máscara RGB e scanlines em intensidade baixa e gamma equilibrada para evitar mudanças exageradas na paleta. | Disponível |
| **Evolução** | Não usa shader genérico. Aguarda sprites, cenários e HUD remasterizados especificamente para cada jogo. | Preparação pendente de assets |

As imagens de referência enviadas servem como meta de qualidade da pixel art. Para Enduro, a referência de corrida orienta o futuro pacote Evolução: estrada em perspectiva, carros mais definidos, cenário com profundidade e HUD redesenhado, mantendo a leitura e a jogabilidade do original.

## Pré-requisito

O pacote `RetroArch.zip` deve estar extraído na raiz do UGEE, mantendo os shaders oficiais nestes caminhos:

```text
RetroArch\shaders\shaders_slang\pixel-art-scaling\shaders\sharp-bilinear.slang
RetroArch\shaders\shaders_slang\crt\shaders\crt-easymode.slang
```

Esses dois shaders foram confirmados no `RetroArch.zip` fornecido para esta tarefa. Os presets do UGEE apontam para eles relativamente à raiz, sem duplicar os arquivos de terceiros.

## Aplicar um perfil

Abra o PowerShell na raiz `D:\Github\UGEE` e execute um comando por vez:

```powershell
.\emuladores\atari2600\selecionar-perfil-grafico.ps1 -Perfil Original
.\emuladores\atari2600\selecionar-perfil-grafico.ps1 -Perfil AprimoradoHD
.\emuladores\atari2600\selecionar-perfil-grafico.ps1 -Perfil CRTClassico
.\emuladores\atari2600\selecionar-perfil-grafico.ps1 -Perfil Evolucao
```

Depois, feche a sessão do jogo e abra novamente a ROM pela interface do UGEE. O seletor cria `retroarch-atari2600.cfg.bak` na primeira execução e preserva as opções locais de áudio e tela cheia. Somente as cinco opções gráficas gerenciadas pelo seletor são substituídas.

## Comparação visual controlada

O script de comparação usa configurações temporárias e não salva alterações no RetroArch global. O padrão é **uma sessão: Enduro + Original**, para não iniciar várias sessões por engano.

```powershell
# Uma única sessão, padrão seguro
.\teste\atari2600\Executar-Comparacao-Visual.ps1

# Uma sessão específica
.\teste\atari2600\Executar-Comparacao-Visual.ps1 -Game Enduro -Profile AprimoradoHD
.\teste\atari2600\Executar-Comparacao-Visual.ps1 -Game Enduro -Profile CRTClassico

# Comparação completa, somente quando solicitada explicitamente
.\teste\atari2600\Executar-Comparacao-Visual.ps1 -Game All -Profile All
```

Quando cada sessão abrir, pressione **F8** para capturar a tela e depois **Esc** para fechar o RetroArch. O comparador resolve `screenshot_directory`, define o caminho absoluto na configuração temporária e copia a captura nova para `teste\atari2600\<jogo>\capturas\<perfil>`. Ele confere o SHA-256 da ROM antes de iniciar e não marca a sessão como aprovada sem captura e confirmação visual.

## Limites importantes

- Aprimorado HD melhora a apresentação e a escala; não inventa detalhes ausentes no frame original.
- CRT Clássico deve manter a paleta reconhecível. Se a captura ficar lavada, branca ou excessivamente escura, ela deve ser rejeitada.
- Evolução é o perfil destinado à remasterização de arte. Ainda exige extração/identificação dos sprites, criação de assets específicos e integração desses assets ao caminho de renderização do jogo. Não afirmar que está concluído enquanto isso não existir.
- Esta etapa não altera ROMs, não modifica o RetroArch global e não muda o núcleo Stella.
