- **Prova real do chaveiro Linux no CI (#2087, S04).** O teste `integracao_chaveiro_real_ida_e_volta` e
  `#[ignore]` e so rodava em Windows e macOS: o backend Linux (Secret Service por D-Bus) ficava fora
  porque o runner nao tem sessao grafica. Novo job `cofre-real-linux` chama
  `scripts/ci/cofre-real-linux.sh`, que abre um `dbus-run-session` privado com `XDG_DATA_HOME` e
  `XDG_RUNTIME_DIR` temporarios e um `gnome-keyring-daemon` descartavel — nada do chaveiro de quem roda
  e tocado. O script reprova quando o teste nao executa, e o job entra no agregado `regression-watch`.
