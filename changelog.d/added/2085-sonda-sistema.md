- **Sondagem do sistema para o pré-voo (#2085).** `garraia-desktop-core::instalacao::sonda`
  obtém as observações que a classificação de origem consome, sem espalhar `Command` pela
  casca: só `dpkg`, `rpm` e `reg` são executados, com argumentos em vetor (sem shell), e
  cada código de saída tem um significado fixo — `0` pertence, `1` não pertence, qualquer
  outro ou processo morto por sinal é **indeterminado** e vira `ErroSonda`, nunca "não
  pertence". Um gerenciador ausente do host conta como "não pertence" (Debian não traz
  `rpm`); um gerenciador presente que falhou não. `$APPIMAGE` exportado vence os
  gerenciadores, e o bundle do macOS é reconhecido pelo componente inteiro `*.app`
  (`/x/Garra.app.d/...` não é bundle).
