# UGEE — AGE ao vivo: GPU automática, fallback CPU
Atualização de 30/12/2026, para a versão UGEE-Bloco9-AGE-Ao-Vivo (base LeonardoCorreia08/UGEE main df1ed2c).

## Instalar / jogar
1. Feche UGEE e RetroArch. Extraia este ZIP na raiz UGEE (ex.: D:\Github\UGEE), substituindo os arquivos correspondentes. Não crie outra pasta UGEE. Preserve ROMs, RetroArch e dados pessoais.
2. Abra AUGEE.bat. Selecione uma plataforma (A), um jogo, pressione X (opções), escolha **Evolução IA — AGE ao vivo** no seletor de perfil com as setas, depois B (voltar) e A (executar).
3. O UGEE prepara o pipeline gráfico e inicia o emulador. GPU é a primeira tentativa. Se houver erro gráfico ou o renderer identificado for software, o launcher tenta o filtro CPU nos cores de renderização por software suportados. Se não houver alternativa compatível, abre o jogo em Original. Original, Aprimorado HD, CRT Clássico e Evolução são os mesmos quatro perfis públicos; CPU é um backend interno, não um quinto perfil.
4. Para a ocorrência de tela preta no Atari/Stella, o AGE passa a selecionar OpenGL em vez de D3D11, apenas nessa sessão e apenas nesse perfil. O shader espacial de passe único elimina a textura de quadro anterior e a escala intermediária. Se a GPU estiver exibindo tela preta apesar de declarar inicialização válida, pressione F10 (junto da tecla de hotkey do RetroArch, caso configurada) para desativar o shader. Feche normalmente o emulador e teste CPU.
5. Para forçar CPU, abra PowerShell na raiz UGEE:
   ```powershell
   $env:UGEE_AGE_BACKEND = "cpu"
   .\AUGEE.bat
   ```
   Para voltar à seleção automática, feche a aplicação e faça:
   ```powershell
   Remove-Item Env:UGEE_AGE_BACKEND -ErrorAction SilentlyContinue
   .\AUGEE.bat
   ```
   A variável é apenas para diagnóstico (não há dependência de Python ou modelo).
6. Logs independentes: teste\userdata\graphics-profiles\<plataforma>. O sufixo evolution.log identifica GPU, evolution-cpu.log identifica CPU. Procure "UGEE AGE CPU" e "threads for softfilter" no segundo. O reconhecimento do shader/filtro é registrado ao retorno à biblioteca.

## Processamento
GPU: classificação local por cor/borda/contraste; suavização adaptativa de diagonais com preservação de regiões lisas. O shader não depende de histórico de quadros.
CPU: filtro nativo libretro SoftFilter API v2, RGB565 e XRGB8888, 2x para dimensões máximas até 1024x1024, bypass de escala acima disso. Usa somente CPU para a transformação de pixels; o emulador continua precisando de um driver de apresentação funcional. A DLL incluída é Windows x64, com fonte, cabeçalho da API, licença GPL-3.0-or-later e script de compilação. Para Linux, compile age_cpu.c como biblioteca compartilhada ugee_age_cpu.so e mantenha na mesma pasta do arquivo .filt.
O fallback é conservador: Stella, Stella2014, Nestopia, FCEUmm, QuickNES, Snes9x, Snes9x2005, Genesis Plus GX, PicoDrive, Gambatte, mGBA, VBA Next e Beetle PCE Fast. Cores que renderizam via hardware não recebem o filtro CPU.
Nenhuma alteração à ROM, ao core, ao áudio ou a configuração global RetroArch. A escolha de driver específica do Atari é isolada no appendconfig. É aprimoramento algorítmico em tempo real, ainda não uma IA neural generativa de sprites.

## Diagnóstico do log enviado
RetroArch 1.19.1, Stella, Intel HD Graphics 630 com D3D11 selecionado, XRGB8888, 320x274 PAL 50 Hz. O emulador informou compilação do shader anterior e ficou ativo cerca de 31 s. Não há erro explícito de compilação; o log não demonstra a causa exata da tela preta. O novo caminho evita a combinação observada e oferece fallback. A tela preta sem erro reconhecível não é automaticamente distinguível de uma cena escura legítima, portanto não matamos uma partida apenas por cor da imagem.

## Validação
- 9 testes Rust do runtime, inclusive seleção da GPU correta quando Microsoft Basic Render Driver aparece como alternativa, isolamento de perfis e política de fallback.
- Rust/Tauri cargo check --locked --target x86_64-pc-windows-gnu e build Vite: sucesso. A compilação cruzada não substitui teste de execução local Windows.
- Compilação GLSL 120/130 e Slang/SPIR-V, seis presets válidos.
- CPU C: testes de formatos, padding, paleta, bordas, dimensões e limites; benchmark sintético 320x274 com ~3,57 ms/frame nesta máquina (não mede o PC do usuário).
- RetroArch 1.20.0 em Linux/Mesa: 10 partidas sintéticas, em gl/glcore, quatro perfis e backend CPU em cada driver. Logs, capturas e comparações confirmaram alteração real da imagem e configuração global intacta. A CPU foi carregada como filtro nativo Linux; DLL Windows x64 compilada, execução Windows/Intel HD630 do usuário ainda não testada.
- CI atualizada para executar teste C do filtro além dos testes anteriores. A CI remota não foi executada nesta entrega.
- Evidências novas em teste/age/resultados-correcao-tela-preta/. Avisos ALSA/MIDI/sockets no ambiente isolado Linux não impediram as dez partidas.
