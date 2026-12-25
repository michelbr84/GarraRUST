- **O corte 0.6.0 passa a MEDIR a assinatura de cada pacote antes do manifesto (#2096).**
  O gerador do manifesto copia `verificada`/`tipo`/`notarizacao` de
  `release-setup/assinaturas-<versao>.json` e o portão reprova qualquer pacote sem prova — mas
  nenhum passo do `release.yml` produzia esse arquivo: o corte abortava com "assinatura nao
  verificada" para todos os pacotes, sem dizer a causa. O passo novo *Verificar assinaturas do
  Setup* roda `scripts/release/setup_assinaturas.py`: Authenticode via `osslsigncode verify`
  (exige `Succeeded`) no `.exe`/`.msi`, ticket de notarizacao via `stapler validate` no `.dmg`
  (medido no job macOS e entregue como relatorio da plataforma, aceito so quando o `sha256`
  declarado e o do pacote encenado); formato sem verificacao no
  repositorio (`.deb`, `.rpm`, `.AppImage`) e recusado nomeando o formato. O script nunca publica arquivo parcial nem marca verificado o que nao mediu
  (contrato 0/1/2, como o extrator do `.rpm`). A evidencia fisica continua pendente de
  certificados Authenticode/Apple (dono): sem eles o passo recusa e a 0.6.0 nao publica.
