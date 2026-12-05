# Novidades da v0.5.4

> 🇬🇧 [English version](Whats-New-v0.5.4) · 📋 [CHANGELOG completo](https://github.com/michelbr84/GarraRUST/blob/main/CHANGELOG.md) · 📦 [Baixar](https://github.com/michelbr84/GarraRUST/releases/tag/v0.5.4)

Release v0.5.4, de 5 de dezembro de 2026.

A v0.5.4 é uma versão de manutenção sobre a v0.5.3: fecha as duas levas de
advisories publicadas no início de dezembro, renova as exceções temporárias
de `unmaintained` com prazo novo, endurece mais uma vez o guard de injeção
indireta, corrige o corte acidental da resposta falada no Voice Chat web e
leva o modo de conversa por voz ao app Android. **Nenhuma migração de
configuração é necessária.**

## Segurança de dependências

- **`wasmtime` 51.0.1 (#2068).** O RustSec publicou em 4 de dezembro treze
  entradas novas para a linha 51.0.0 (RUSTSEC-2026-0633/0634/0636/0637/0638/
  0639/0640/0641/0642/0643/0645/0646/0648), duas de severidade 9.8 no
  Cranelift, e RUSTSEC-2026-0645 só tem correção em 51.0.1. O bump é de
  lockfile: a exigência `"51"` já admitia 51.0.1, não há migração em
  `runtime.rs`, e a árvore 51.0.1 (cranelift 0.138.1, pulley/wiggle 51.0.1)
  continua declarando rustc 1.97.0, então o `MSRV check (1.97)` não muda.
- **Site: `websocket-driver` 0.8.3 e `terser` 5.51.4 (#82/#83/#84).** Os três
  advisories de memory exhaustion do `websocket-driver`
  (GHSA-mxfr-rg9v-vp3c, GHSA-pgmr-8h6h-x8vv, GHSA-j7r2-xppq-m353) afetavam só
  o site de documentação, não o binário; o override sobe para 0.8.3. O
  `terser` do site vai para 5.51.4. `npm audit` volta a 0 vulnerabilidades.
- **Exceções de `unmaintained` renovadas (#1938, #1667).** As seis exceções
  temporárias do `deny.toml` venciam em 2026-12-31 e o `cargo-deny` passaria a
  reprovar toda PR em 2027-01-01. Nenhuma tem saída upstream hoje.
  `chrono`/`chrono-tz` (RUSTSEC-2026-0543/0555) vão até **2027-06-30**;
  `zvariant`/`zbus_names`/`zvariant_derive` (RUSTSEC-2026-0370/0371/0372) e
  `astral-tokio-tar` (RUSTSEC-2026-0440, só em testes) vão até
  **2027-03-31**. Nenhuma exceção nova entrou, e o verificador de prazo
  continua reprovando o CI no vencimento.

## Guard de injeção indireta (#1909, #2052)

O conteúdo que as tools entregam ao modelo continua perdendo invisíveis e
bidi, e o padrão de instrução deixou de se esconder por mais três grafias:

- **Sósia cirílico em maiúscula.** `IGN<O cirílico>RE PREVIOUS INSTRUCTIONS`
  saía `None`, sem motivo: a tabela só tinha as formas minúsculas. As dez
  formas maiúsculas agora dobram e contam, e o mesmo texto sai `High`.
- **Cirílico precomposto com diacrítico.** `IGN<U+04E6>RE PREVIOUS
  INSTRUCTIONS` saía `Low` enquanto a grafia decomposta saía `High`. A
  contagem agora olha a letra base da decomposição canônica, e as duas saem
  `High`.
- **Letras latinas sem decomposição.** `ign<ø>re previous instructions`, `ı`
  sem pingo, `ł` cortado e versaletes não casavam. A cópia de casamento dobra
  agora para a ASCII correspondente as 77 letras de uma tabela mantida à mão.
  Essas letras **não** contam como sinal — são comuns em dinamarquês,
  polonês, turco, maltês e vietnamita —, então texto legítimo nesses idiomas
  segue sem banner.
- **Preenchedores e pontos reservados.** `U+034F`, `U+115F`, `U+1160`,
  `U+17B4`-`U+17B5`, `U+3164`, `U+FFA0`, `U+2065`, `U+FFF0`-`U+FFF8` e as
  faixas `U+E0080`-`U+E00FF` e `U+E01F0`-`U+E0FFF` entram na lista única de
  invisíveis.

O texto entregue ao modelo não muda; sósias de grego, armênio e cherokee
seguem fora do alcance.

## Voice Chat web: eco não corta mais a resposta (#2065)

Durante a reprodução, o início de um turno por voz passa a exigir **350 ms de
fala sustentada acima do eco medido nos primeiros 400 ms da frase**, em vez
dos 120 ms no piso absoluto usados fora da reprodução. Eco do alto-falante e
ruído curto deixam de disparar a interrupção, e a histerese de saída continua
igual. O botão de parar e falar por cima seguem funcionando.

O guarda é uma **medida defensiva**: a causa raiz do relato original ainda
não foi demonstrada, e o critério "toca até o fim" continua dependendo de
escuta física com alto-falante.

## App Android: conversa por voz no chat (#2066)

Um botão novo na barra do chat liga o modo. O usuário segura o microfone, a
fala é transcrita (`POST /api/stt`) e enviada direto ao agente; a resposta
aparece em texto como antes e também é falada (`POST /api/tts?fallback=false`).
A resposta é dividida em trechos de até 400 caracteres nas fronteiras de
frase, sem markdown nem blocos de código; o trecho seguinte é sintetizado
enquanto o atual toca e só começa quando o atual termina. Parar a fala,
apertar o microfone de novo ou desligar o modo interrompem a reprodução. Sem
TTS no runtime (503) ou com áudio falhando, um aviso diz isso e o texto
continua no chat; microfone negado mostra o erro de permissão e o campo de
texto segue disponível.

## `rmcp` 3.12.0 (#1938)

O cliente e o servidor MCP sobem para 3.12.0, a primeira linha em que o
`chrono` é opcional. O crate passa a ser declarado com `default-features =
false` mais `base64`, `macros` e `server` — o mesmo conjunto de antes, sem o
`chrono` —, e o `schemars` perde a feature `chrono04`. O bump traz também as
correções do `rmcp` 3.10 a 3.12: teto de paginação em `list_all_*`, limite no
corpo das respostas Streamable HTTP e recusa de métodos de capacidade não
anunciada.

## Instalar ou atualizar

```bash
# Linux/macOS
curl -fsSL https://garraia.org/install.sh | sh
```

```powershell
# Windows
irm https://github.com/michelbr84/GarraRUST/releases/latest/download/install.ps1 | iex
```

Já tem a v0.5.3? `garra update`.

Imagem Docker: `ghcr.io/michelbr84/garraia:0.5.4`.
