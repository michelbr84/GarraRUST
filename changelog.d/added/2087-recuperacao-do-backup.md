- **Recuperar a credencial a partir da cópia protegida (#2087, S04-z).** A credencial guardada no
  chaveiro já tinha uma cópia de segurança verificada (`credenciais_backup`), mas nada a promovia
  de volta: perdida a credencial, a tela pedia o segredo de novo mesmo com a cópia confirmada ao
  lado. O passo de início que migra as chaves do `config.yml` legado passa a deixar **cópia
  confirmada** de cada credencial antes de apagar a linha antiga — se a cópia falhar, o arquivo
  legado fica intacto e a linha segue sendo a única fonte do segredo. A tela de credenciais
  oferece **restaurar do backup** quando o principal sumiu e a cópia existe, nunca sobre
  credencial viva ou vencida, e a recuperação reusa a promoção do S04-g (confirmação por
  releitura), sem devolver o valor a interface nenhuma.
