- **Sondas reais de pacotes do sistema passam a rodar no CI (#2094).** As duas
  sondas de host do preparo Linux (`listagem_real_do_host_alimenta_o_preparo` e
  `sonda_real_le_pacotes_deste_host`) eram `#[ignore]` e nenhum workflow as
  executava: o par programa/argumentos de `dpkg-query`/`rpm -qa` só era
  exercitado por dublês. O job `pacotes-reais` roda as duas no Apt dos runners
  Ubuntu 22.04 e 24.04, por nome de teste (sem arrastar a sonda de chaveiro), e
  um teste novo em `scripts/ci/tests` reprova o CI se o job sumir, perder o
  `--ignored` de um passo ou trocar o runner por um sem gerenciador declarado.
  O lado dnf/RPM continua coberto por testes unitários e pela validação local em
  Fedora; o job não afirma dnf executado.
