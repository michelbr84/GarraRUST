- **O smoke do `.rpm` exercita o upgrade de versao (#2094).** O criterio da S11 pede
  instalacao, upgrade, recuperacao e remocao, mas o script de CI no Fedora so provava
  instalar num sistema limpo, substituir o pacote da CLI e remover. Agora ele monta
  uma versao anterior do proprio `.rpm` com `rpmrebuild`, instala, atualiza para a
  versao real e exige sidecar, launcher e o dado em `~/.garraia` intactos antes,
  durante e depois. A `Version` do RPM nao aceita `-`: a versao anterior e `0.0.1`.
