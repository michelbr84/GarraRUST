- **O smoke do `.exe` NSIS parava de esperar quando os arquivos sumiam, mas a entrada de
  desinstalacao do Windows e apagada depois deles.** No run 51230783870 o diretorio inteiro
  ja nao existia 2 s apos `uninstall.exe /S` e a chave
  `...\Software\Microsoft\Windows\CurrentVersion\Uninstall\garraia-desktop` ainda estava no
  registro, reprovando como "entrada orfa". O laco de espera limitado agora tambem aguarda a
  entrada sumir (HKCU + HKLM, teto de 180 s) e imprime quanto tempo levou; se ela nao sumir,
  a mensagem diz que foi o produto, nao o CI. Nenhuma assercao de aceite foi afrouxada.
