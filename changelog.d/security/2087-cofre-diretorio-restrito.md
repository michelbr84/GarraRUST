- **O diretório do cofre próprio de credenciais também fica restrito ao dono (#2087).** O arquivo
  já era `0600`, mas o diretório que o contém podia estar gravável por outro usuário local: ele
  renomearia o cofre e poria outro no lugar para colher a senha digitada. Antes de abrir, o
  diretório do dono é restringido a `0700` e reconferido — grupo/outros legíveis (`0755` de uma
  umask `022`) também são apertados, não só os graváveis; se a restrição não pegar (ou o caminho
  existente não for diretório, em qualquer plataforma), o desbloqueio é recusado com o código estável
  `diretorio_invalido` e nada é escrito — nunca abre em silêncio com ACL larga.
