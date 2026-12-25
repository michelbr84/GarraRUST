- **A excecao do `proc-macro-error2` (RUSTSEC-2026-0173, so `unmaintained`)
  passa a ter prazo cobrado pelo CI (#1667).** O vencimento de 2026-12-31 vivia
  num comentario que nenhum verificador lia; agora esta no `reason` do
  `deny.toml` e vale ate 2027-03-31. O `validator_derive` 0.20.1 tirou um dos
  dois caminhos que traziam a crate; resta o `teloxide`, que ainda depende dela
  pelo `aquamarine`, sem versao nova.
