- **Executor do sistema executa o passo de instalação sem shell e sem elevação (#2085).** O
  Setup ganha a implementação real do executor que liga a ação decidida ao processo do host:
  argv vai literal (`Command` sem shell, então espaço, acento ou `;` continuam um único
  argumento), programa ausente ou saída não zero viram erro de execução, e a cópia cria a base
  do destino quando ela ainda não existe e liga o bit de execução só quando a ação pede — a
  primeira instalação limpa não falha por diretório ausente nem deixa artefato não executável.
