# Etapa 15 — `ugee-sync`: proposta de atualização da gamelist

## Objetivo

Transformar o plano da etapa 14 em uma proposta de `gamelist.xml`, sem
sobrescrever a biblioteca original e sem decidir silenciosamente conflitos.

## Regras de mesclagem

- Jogos correspondentes mantêm o registro existente completo: nome, descrição,
  favoritos, contagem de partidas, datas, hash, referências de mídia e
  metadados adicionais.
- Jogos encontrados pelo scanner e ausentes da gamelist são acrescentados ao
  final, na ordem do scanner. A entrada inicial recebe o caminho e o nome
  derivados do arquivo.
- Jogos da gamelist não encontrados no scanner são mantidos por padrão.
- `--drop-missing` é uma opção explícita para omitir esses jogos somente na
  proposta gerada.
- Entradas do tipo pasta são mantidas na posição original.
- Qualquer conflito de caminho bloqueia a geração. O UGEE não escolhe
  automaticamente qual duplicata descartar.
- Se a varredura registrou erros de leitura, `--drop-missing` é bloqueado. No
  modo padrão, os ausentes são mantidos e um aviso é exibido.
- O plano é recalculado e validado antes de usar seus índices; planos
  desatualizados ou alterados são rejeitados.

## XML gerado

`serialize_gamelist_xml` gera XML UTF-8 no formato `gameList`, com os campos
conhecidos pelo domínio e metadados extras importados. Caracteres reservados
são escapados. A ordem dos elementos é normalizada para uma sequência estável.

A proposta preserva os dados reconhecidos pelo modelo do UGEE, mas não preserva
formatação original, comentários XML, atributos de raiz ou elementos que o
importador não tenha armazenado. Revise a proposta antes de usá-la.

## Segurança

O comando `draft` exige um destino novo. Ele se recusa a gravar se o arquivo de
saída já existir; não há opção de sobrescrita. O `gamelist.xml` original nunca
é alterado. A API de geração retorna um catálogo em memória e não executa
operações de disco.

## Uso no PowerShell

Primeiro, gere/atualize o JSON do scanner:

```powershell
cargo run -p ugee-inspect -- scan `
  "D:\Github\UGEE\config\es_systems.cfg" `
  --platform saturn `
  --root "D:\Github\UGEE\fixtures\saturn" `
  --json ".\saturn.scan.json"
```

Depois gere uma proposta separada:

```powershell
cargo run -p ugee-inspect -- draft `
  "D:\Github\UGEE\fixtures\saturn\gamelist.xml" `
  ".\saturn.scan.json" `
  --output ".\gamelist.proposta.xml" `
  --json ".\saturn.draft.json"
```

O comportamento padrão mantém jogos ausentes. Para omiti-los somente da
proposta:

```powershell
cargo run -p ugee-inspect -- draft `
  "D:\Github\UGEE\fixtures\saturn\gamelist.xml" `
  ".\saturn.scan.json" `
  --output ".\gamelist.proposta-sem-ausentes.xml" `
  --drop-missing
```

Se o destino já existir, escolha outro nome. Para validar o XML gerado, rode
o comando `games` apontando para a proposta e informe a plataforma e o arquivo
de sistemas, como de costume.
