- **Agentes de desenvolvimento com identidade propria, sem poder sobre as barreiras (#2146).** Os
  agentes passam a escrever no GitHub com uma GitHub App sem administracao, secrets, environments,
  arquivos de workflow nem controle do Actions, com tokens de 1 hora emitidos por um servico local
  que guarda a chave da App; todas as tags passam a ser so de admin; as chaves de assinatura tem
  copia offline cifrada com o dono. Modelo, recuperacao e rollback em
  `docs/security/credential-management.md`.
  Politica permanente do dono: PR e checks obrigatorios (agora tambem CodeQL, gitleaks,
  cargo-deny, cargo-audit) com zero aprovacoes humanas e auto-merge.
