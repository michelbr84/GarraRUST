- **Preservação da configuração na atualização (#2085).** Novo módulo
  `garraia-desktop-core::instalacao::preservacao` é o portão entre "a troca de versão
  aconteceu" e "a atualização deu certo": a casca lê nome, prompt, idioma, credenciais
  (cofre incluído), canais, dados, modelos e permissões antes e depois de executar o plano
  e entrega os dois retratos ao verificador, junto com a lista do que a atualização pode
  mudar de propósito (`Item::TODOS` fixa os oito itens exigidos pela issue). Item que
  desaparece, muda sem autorização, ou aparece depois com carimbo em branco reprova a
  atualização — e todos os problemas são relatados de uma vez, não só o primeiro. O
  retrato reduz cada valor a um fingerprint SHA-256 na entrada (`Retrato::definir`) e o
  `Debug` dele lista só os itens observados: dá para provar igualdade sem expor prompt,
  token ou chave em log, mensagem de erro ou tela de diagnóstico.
