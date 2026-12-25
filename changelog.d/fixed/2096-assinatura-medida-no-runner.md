- **O corte 0.6.0 mede a assinatura no runner que publica.** O passo de
  assinaturas restaura o laudo da plataforma (o `stapler` só existe no macOS)
  do mesmo ref de evidências usado pelos relatórios e instala o `osslsigncode`
  no runner da release para medir o Authenticode de `.exe`/`.msi`. Sem laudo,
  o pacote continua sendo recusado — nunca marcado verificado por semelhança.
