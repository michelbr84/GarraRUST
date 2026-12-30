- **Passo de upgrade do MSI no CI deixa de pendurar sem log (#2093).** A espera por
  `msiexec` no job `Update/Uninstall Windows` do `desktop.yml` usava `WaitForExit(ms)` do
  .NET, que nao retorna enquanto netos do Windows Installer seguram os handles da console:
  o job 162832130682 (run 52620092554) morreu no teto de 45 min do passo sem despejar
  `i1.log`/`i2.log`. Agora o passo observa `HasExited` com `Stopwatch` (heartbeat de 30 s e
  teto proprio de 900 s por msiexec), limita o download da v0.4.9 a 300 s e tem teto de
  60 min (job 120), acima da soma dos tetos internos, para que quem estoure primeiro seja
  o teto que imprime o log.
