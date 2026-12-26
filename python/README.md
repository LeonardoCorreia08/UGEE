# UGEE AI — Python + PyTorch

Pacote de IA gráfica do Bloco 6. O processo Python permanece separado do loop Rust/wgpu e conversa com `ugee-ai` por JSON Lines em stdin/stdout. O stdout é reservado ao protocolo; diagnósticos e erros são enviados para stderr.

## Ambiente

- Python 3.11 ou superior recomendado para a versão estável atual do PyTorch.
- NumPy e Pillow são dependências do pipeline de imagem.
- PyTorch é opcional para operações tradicionais, mas obrigatório para inferência neural e treinamento.

No PowerShell, a partir da raiz do UGEE:

```powershell
.\python\install-ai-cuda-pascal.ps1
```

Para a GTX 1050 Ti (Pascal), o instalador fixa PyTorch 2.14.0 com CUDA 12.6: é a última versão com wheel pré-compilado para Pascal. O diagnóstico precisa confirmar `cuda_available: true`; a presença do adaptador no wgpu/Vulkan não comprova CUDA no PyTorch. PyTorch 2.15 e posteriores não oferecem mais wheel CUDA pré-compilado para Pascal, então não atualize esse runtime sem reavaliar a compatibilidade.

Para computadores sem GPU compatível ou com GPU não suportada pelo runtime PyTorch, instale a versão CPU:

```powershell
.\python\install-ai-cpu.ps1
```

O parâmetro `device=auto` prefere GPU compatível e muda para CPU quando nenhum acelerador funcional é detectado. Para forçar CPU mesmo em um computador com GPU, use `--device cpu` no treinamento ou `device: "cpu"` na operação enviada pelo Rust.

## Diagnóstico e modelos

```powershell
.\.venv-ai\Scripts\python.exe -m ugee_ai.cli diagnostics
.\.venv-ai\Scripts\python.exe -m ugee_ai.cli models
```

O registro inicial `models/registry.json` está vazio de propósito. Não incluí pesos pré-treinados de terceiros nem declarei um modelo aleatório como modelo treinado. Treine o ESPCN do UGEE ou registre um checkpoint compatível.

## Treinar um modelo

O conjunto de dados deve conter ao menos duas imagens RGB/RGBA de boa qualidade, em subpastas ou diretamente na pasta. As imagens são tratadas como alvos HR e as amostras LR são geradas por redução bicúbica.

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

## Operações disponíveis

- `upscale`: 2x/4x com modelo registrado ou baseline explícito bicubic/Lanczos/nearest.
- `reconstruct_texture`: upscaling/restauração e ajuste de nitidez.
- `enhance`: contraste, cor, nitidez e redução leve de ruído.
- `preserve_pixel_art`: força vizinho mais próximo para preservar a grade de pixels; não é uma inferência neural.
- Inferência neural em tiles, com halo, para controlar memória de GPU.
- Seleção automática de aceleradores PyTorch compatíveis (CUDA/NVIDIA, XPU/Intel e MPS/Apple, conforme o build instalado).
- CPU como caminho completo: computadores sem GPU podem executar inferência neural e treinamento com o wheel CPU do PyTorch.
- Fallback CPU quando nenhum acelerador é encontrado ou quando sua inicialização falha, com justificativa registrada.
- Cache LRU em memória para frames repetidos.

## Testes

```powershell
$env:PYTHONPATH = (Resolve-Path .\python).Path
python -m unittest discover -s .\python\tests -v
```
