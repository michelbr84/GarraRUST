# Novidades da v0.5.6

> 🇺🇸 [English version](Whats-New-v0.5.6) · 📋 [Changelog completo](https://github.com/michelbr84/GarraRUST/blob/main/CHANGELOG.md) · 📦 [Download](https://github.com/michelbr84/GarraRUST/releases/tag/v0.5.6)

Versão v0.5.6, dezembro de 2026.

A v0.5.6 é uma **versão de manutenção e segurança** construída sobre a v0.5.5:
ela traz só o que está abaixo, sem o trabalho ainda não lançado da `main`.
**Não há mudança de comportamento nem migração** — atualize e reinicie.

## Quem deve atualizar

Todos. A atualização é preventiva: a exploração prática dos três advisories na
Garra não foi medida.

## Segurança: `wasmtime` 51.0.2

O runtime de plugins WebAssembly sai do `wasmtime` 51.0.1 para o 51.0.2, que
fecha três advisories do RustSec publicados depois da v0.5.5:

- **RUSTSEC-2026-0691** — uma entrada Wasm aninhada em fibra async ganhava um
  limite de pilha novo, e o guest podia abortar o host.
- **RUSTSEC-2026-0692** — o Winch desalinhava o ponteiro de pilha nativo em
  `table.copy`, `table.fill` e `table.init`. A Garra compila plugins com
  Cranelift; o Winch não é compilado no binário.
- **RUSTSEC-2026-0693** — o GC em outra thread perdia raízes da pilha Wasm e
  corrompia o heap GC, levando a panic do host.

A mudança é só de versão de dependência: nenhuma configuração muda.

## Correções e release

- O `latest.json` do atualizador volta a carregar as notas da release (#2075);
  na v0.5.5 o campo `notes` saiu vazio.
- A trava de release passa a ter critérios próprios por plataforma: uma falha
  real de macOS no commit recusa a release; falta comprovada de runner publica
  com observação nas notas.

## Pacotes

Os mesmos da v0.5.5: CLI, desktop, app Android e instaladores para Linux,
Windows e macOS. Os artefatos macOS saem do mesmo commit aprovado e passam
pelos jobs macOS do CI e pelas verificações de integridade da release; esta
versão **não teve teste de execução em um Mac físico**.

## Como atualizar

1. Faça backup do binário e do `config.yml`.
2. Instale a v0.5.6 e reinicie o gateway (`garra update` ou o instalador da
   sua plataforma).
3. Confira o download com o `SHA256SUMS` publicado.

**Rollback:** restaure o binário anterior e reinicie. A configuração não muda
entre a v0.5.5 e a v0.5.6.
