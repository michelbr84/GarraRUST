- **Checklist para validar a v0.5.5 num Mac fisico (#2160).** A v0.5.5 sai para macOS sem teste de
  execucao na plataforma (faltaram runners macOS no GitHub Actions), por decisao do proprietario.
  `docs/qa/v0.5.5-validacao-macos.md` lista o que validar depois, com um agente ajudando:
  integridade, instalacao limpa, atualizacao da v0.5.4, Gatekeeper, interface, modelos, MCP, tool
  calling, sandbox, permissoes, correcoes de seguranca, estabilidade e desinstalacao.
