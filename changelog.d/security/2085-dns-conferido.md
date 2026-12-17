- **O download do Setup confere o endereço que vai conectar, não o texto da URL (#2085).**
  O gate antigo olhava só o host escrito na URL: um nome que resolvia para `169.254.169.254`
  (metadados da nuvem) ou `127.0.0.1` passava, e o cliente resolvia o nome de novo no
  `connect` — janela de rebinding entre a conferência e o socket. Agora o host é resolvido
  uma vez via `garraia_common::ssrf`, o conjunto inteiro de endereços é recusado se qualquer
  um for loopback/LAN/link-local/CGNAT, e o cliente nasce preso a esses endereços
  (`resolve_to_addrs`). Redirect também é seguido à mão: cada salto é conferido e ganha seu
  próprio cliente preso, em vez de o reqwest resolver o host do salto por conta própria.
  Origem no loopback (teste local) continua restrita ao loopback.
