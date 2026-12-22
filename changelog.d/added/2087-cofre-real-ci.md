- **A prova do chaveiro real do SO passa a rodar no CI (#2087).** O teste
  `integracao_chaveiro_real_ida_e_volta` do `garraia-desktop-core` grava,
  substitui, le e apaga um item no chaveiro de verdade, mas estava `#[ignore]`
  e nenhum job o executava -- a evidencia de cofre persistente existia so como
  comando manual. O novo job `cofre-real` roda o teste no Credential Manager
  (Windows) e no Keychain (macOS); Linux segue coberto por testes de unidade
  com transporte falso porque o runner nao tem sessao D-Bus com o Secret
  Service.
