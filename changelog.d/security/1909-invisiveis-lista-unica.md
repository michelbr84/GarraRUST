- **O texto da placa serial filtra os mesmos invisiveis que o eco do git
  (#1909).** A lista de caracteres bidi e invisiveis passou para
  `garraia_common::invisivel`, usada pelo `garraia-agents` (nome de revisao,
  stderr do git, `Branch:`) e pelo adapter serial do `garraia-hardware`. O
  adapter ganha o que faltava nele: soft hyphen (`U+00AD`), separador de vogal
  mongol (`U+180E`) e o bloco de tags `U+E0000`-`U+E007F`, que carrega texto
  ASCII invisivel para o humano. A feature `hardware-serial` passa a depender
  do `garraia-common`, sem o `ssrf`: o `reqwest` continua fora dela, mas as
  deps nao opcionais do `garraia-common` (chrono, url, toml, uuid, metrics)
  entram para quem usa so essa feature fora do workspace. O CI passa a
  compilar e testar `--features hardware-serial`, que nenhum job cobria.
