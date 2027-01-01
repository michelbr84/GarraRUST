- **Smoke e launch do desktop Windows deixam de esperar com `WaitForExit(ms)` (#2093).** Os
  jobs `smoke-windows`, `smoke-windows-nsis` (instalação limpa, upgrade NSIS e upgrade a partir
  do v0.5.6) e `desktop-launch-windows` observavam `msiexec`/instalador com o overload com prazo
  do .NET, que não retorna enquanto netos do Windows Installer seguram os handles da console: o
  job 148641976435 ficou ~38 min pendurado em `WaitForExit(600000)` e morreu no teto do job sem
  despejar log. Agora a espera é um laço de `HasExited` com `Stopwatch`, heartbeat de 30 s,
  `Kill($true)` no estouro e despejo do log — o mesmo padrão que a #2450 aplicou ao passo de
  upgrade do MSI.