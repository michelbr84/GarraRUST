- **Consulta de pacotes instalados declarada no core (#2094, S11).** `comando_de_listagem`
  devolve o par programa/argumentos que alimenta `presentes_da_listagem` — `dpkg-query -W
  -f=${Package}\n` no apt e `rpm -qa --qf %{NAME}\n` no dnf — para a casca não inventar comando
  nem formato. O formato termina na escape de nova linha (sem ela a saída viria numa linha só e o
  parser leria um pacote inexistente) e gerenciador desconhecido devolve `None`, sem inventar
  `zypper`/`pacman`. Sonda `#[ignore]` executa a consulta no host real e reprova coleta vazia.
