- **`garra chatgpt login` abre a URL inteira no Windows.** O navegador era
  aberto com `cmd /C start`, e o `cmd` trata `&` como separador de comando: a
  URL de autorizacao OAuth chegava cortada no primeiro parametro da consulta e
  o restante era executado como comando. A abertura passa a usar
  `rundll32 url.dll,FileProtocolHandler`, que recebe a URL como argumento,
  sem shell no caminho.
