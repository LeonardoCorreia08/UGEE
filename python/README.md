# UGEE AI — Python + PyTorch

Pacote de IA gráfica do Bloco 6. O processo Python permanece separado do loop Rust/wgpu e conversa com `ugee-ai` por JSON Lines em stdin/stdout. O stdout é reservado ao protocolo; diagnósticos e erros são enviados para stderr.

## Ambiente

- Python 3.11 ou superior.
- NumPy e Pillow são dependências do pipeline de imagem e sprites.
- PyTorch é opcional para operações tradicionais, mas obrigatório para inferência neural e treinamento.

No PowerShell, a partir da raiz do UGEE:

```powershell
.\python\install-ai-cuda-pascal.ps1
```

Para a GTX 1050 Ti (Pascal), siga a versão de PyTorch/CUDA fixada pelo instalador do repositório; não atualize o runtime sem reavaliar compatibilidade de GPU e driver.

Para computadores sem GPU compatível ou com GPU não suportada pelo runtime PyTorch, instale a versão CPU:

```powershell
.\python\install-ai-cpu.ps1
```

O parâmetro `device=auto` prefere GPU compatível e muda para CPU quando nenhum acelerador funcional é detectado.

## Diagnóstico e modelos

```powershell
.\.venv-ai\Scripts\python.exe -m ugee_ai.cli diagnostics
.\.venv-ai\Scripts\python.exe -m ugee_ai.cli models
```

O registro inicial `models/registry.json` está vazio de propósito. Não incluí pesos pré-treinados de terceiros nem declarei um modelo aleatório como modelo treinado. Treine o ESPCN do UGEE ou registre um checkpoint compatível.

## Treinar um modelo

O conjunto de dados deve conter ao menos duas imagens RGB/RGBA de boa qualidade. As imagens são tratadas como alvos HR e as amostras LR são geradas por redução bicúbica.

```powershell
.\.venv-ai\Scripts\python.exe -m ugee_ai.cli train-sr `
  --dataset "D:\Datasets\UGEE_Textures" `
  --model-id "ugee-espcn-x2" `
  --scale 2 `
  --epochs 20 `
  --patch-size 32 `
  --batch-size 4 `
  --device auto
```

Fine-tuning de um modelo já registrado:

```powershell
.\.venv-ai\Scripts\python.exe -m ugee_ai.cli train-sr `
  --dataset "D:\Datasets\UGEE_Textures" `
  --model-id "ugee-espcn-x2-finetuned" `
  --initial-model-id "ugee-espcn-x2" `
  --scale 2 `
  --epochs 8
```

Os checkpoints armazenam `state_dict`, estado do otimizador e metadados reproduzíveis. O carregamento usa `torch.load(..., weights_only=True)` e exige que o modelo esteja registrado em `models/registry.json`.

## Treinar um modelo específico para pixel art

O comando abaixo marca o checkpoint treinado como `content_type=pixel_art`, para que o perfil Aprimorado HD só o selecione em sprites de pixel art e na escala compatível:

```powershell
.\.venv-ai\Scripts\python.exe -m ugee_ai.cli train-pixel-sr `
  --dataset ".\trabalho\enduro\dataset-hd" `
  --model-id "ugee-enduro-pixel-x2" `
  --scale 2 `
  --epochs 20 `
  --patch-size 32 `
  --batch-size 4 `
  --device auto `
  --package-root .\python `
  --game-scope "enduro-atari2600"
```

Esse modelo aprende a reconstruir imagens de alta resolução a partir de versões reduzidas bicúbicas. Ele não cria personagens ou cenários inéditos; a seleção pelo perfil depende de checkpoint existente, carregável e registrado.

## Ferramentas de sprites — Blocos 5 e 6

O CLI `sprite` prepara imagens, recorta elementos, divide animações, remasteriza sprites, monta atlas e valida o manifesto consumido pelo renderer Rust/wgpu.

```powershell
$env:PYTHONPATH = (Resolve-Path .\python).Path

# Inspecionar uma captura ou sprite
python -m ugee_ai.cli sprite inspect .\entrada\sprite.png

# Remover fundo conectado às bordas por cor-chave
python -m ugee_ai.cli sprite remove-bg .\entrada\sprite.png .\trabalho\sprite.png --color '#00ff00' --tolerance 12

# Extrair objetos que estejam separados por transparência
python -m ugee_ai.cli sprite extract .\entrada\spritesheet.png .\trabalho\sprites --alpha-threshold 8 --min-area 4 --padding 1

# Cortar uma animação em frames regulares
python -m ugee_ai.cli sprite slice .\entrada\animacao.png .\trabalho\frames --frame-width 16 --frame-height 16 --animation-name run

# Aplicar Aprimorado HD 2x; nearest é o fallback seguro quando não há modelo pixel_art
python -m ugee_ai.cli sprite remaster .\trabalho\sprites .\trabalho\sprites-hd --scale 2 --device auto --package-root .\python

# Criar um sprite novo com primitivas (retângulo, elipse, polígono, linha)
python -m ugee_ai.cli sprite compose .\receitas\sprite-recipe.json .\trabalho\sprites\hero.png

# Criar atlas e manifesto compatível com o renderer
python -m ugee_ai.cli sprite atlas .\trabalho\sprites-hd .\trabalho\pacote --max-width 2048 --padding 2 --pivot-x 0.5 --pivot-y 1.0

# Validar manifesto, PNG, hash, limites, pivôs e sobreposição
python -m ugee_ai.cli sprite validate .\trabalho\pacote\metadata\sprite-atlas.json --package-root .\trabalho\pacote

# Comparar referência e resultado (métricas apenas de triagem)
python -m ugee_ai.cli sprite compare .\entrada\original.png .\trabalho\sprites-hd\original.png
```

Consulte [`../docs/BLOCO5_6_FERRAMENTAS_REMASTERIZACAO.md`](../docs/BLOCO5_6_FERRAMENTAS_REMASTERIZACAO.md) para o fluxo completo e a integração com o empacotador `.ugeehd` do Bloco 7.

## Operações do worker

- `upscale`: 2x/4x com modelo registrado ou baseline explícito bicubic/Lanczos/nearest.
- `reconstruct_texture`: upscaling/restauração e ajuste de nitidez.
- `enhance`: contraste, cor, nitidez e redução leve de ruído.
- `preserve_pixel_art`: força vizinho mais próximo para preservar a grade de pixels; não é inferência neural.
- Inferência neural em tiles, com halo, para controlar memória de GPU.
- Cache LRU em memória para frames repetidos.

## Testes

```powershell
$env:PYTHONPATH = (Resolve-Path .\python).Path
python -m unittest discover -s .\teste\python -v
```
