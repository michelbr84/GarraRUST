- **`bash` e `run_tests` so existem com isolamento verificado; a allowlist nao abre mais o host (#2140).**
  Em todas as superficies (gateway e canais, `garra mcp-server`, MCP HTTP, `garra chat`) as
  duas tools so sao registradas quando `agent.sandbox` passa numa verificacao por efeito:
  runtime `docker`/`podman` rootless, imagem ja na maquina e um container de sonda sem arquivo
  do host, sem mount alem do diretorio de trabalho, sem socket de engine e sem rede. Qualquer
  falha deixa a tool fora, sem fallback para o host. **Quebra de comportamento:**
  `agent.bash_allowlist` sozinha deixa de ligar o `bash` no host (o modo allowlist-only da
  0.5.4); `execution.profile = isolated-pod` e recusado em processo com grupo privilegiado
  (`docker`, `lxd`...) ou socket de engine gravavel; o `garra chat` sem sandbox nao tem shell;
  Docker rootful nao e aceito como sandbox.
