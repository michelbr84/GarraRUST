- **Credenciais legadas do `config.yml` migram todas de uma vez, no início do Setup.**
  Um `config.yml` de instalação antiga pode ter mais de uma chave de provedor
  (`llm.openrouter.api_key`, `llm.openai.api_key`). O novo passo de início enumera as entradas do
  bloco `llm:` do topo, migra cada chave para o cofre e só então reescreve o arquivo **uma vez**,
  de forma atômica, conferindo o texto relido. Qualquer recusa (cofre bloqueado, `api_key` ambígua,
  valor vazio ou formato fora da convenção) aborta antes da escrita: o arquivo continua byte a byte
  o original e nenhuma chave é removida do disco sem estar confirmada no cofre. A casca expõe
  `setup_credenciais_migrar_legado`, que lê exatamente o `config.yml` do runtime
  (`ConfigLoader::default_config_dir()`, o mesmo do sidecar) e devolve só provedores migrados —
  nenhum valor atravessa a IPC. Rodar de novo é seguro: a segunda passada devolve `SemLegado`.
