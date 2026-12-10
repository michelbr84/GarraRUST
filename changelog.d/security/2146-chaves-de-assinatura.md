- **As chaves de assinatura so chegam ao job de release aprovado (#2146).** A chave do updater
  do desktop e a keystore Android passam a ser secrets do environment `release` (tag `v*`,
  aprovacao do dono, sem bypass de administrador) e so o step que assina as recebe, depois da
  trava de release. Os builds de PR do desktop assinam com uma chave descartavel gerada no
  runner e o CI do mobile usa a keystore de debug. Os jobs que assinam usam actions fixadas
  por SHA, nenhum cache e `tauri-cli` 2.13.0 fixo; a release recusa assinatura de updater que
  nao confere com a chave publica dos apps instalados e o APK que nao
  vier assinado pelo certificado da v0.5.4. `scripts/release/check_signing_secrets.py`
  reprova no CI o workflow que levar um secret de assinatura a outro job.
