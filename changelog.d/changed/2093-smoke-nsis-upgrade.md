- **O smoke NSIS passa a provar upgrade de uma release publicada (#2093).** O
  job `smoke-windows-nsis` so instalava o `.exe` do proprio PR numa maquina
  limpa; o `.msi` tinha o `update-windows` (0.4.9 -> 0.4.10) e o NSIS nao tinha
  nada. Agora ele instala o `-setup.exe` da v0.5.3, marca `~/.garraia/whatsapp`,
  instala o pacote do PR por cima e exige uma unica entrada de desinstalacao
  (coexistencia denunciada), versao registrada igual a do pacote novo, marcador
  intacto e `whatsapp self-test` com node privado depois do upgrade.
