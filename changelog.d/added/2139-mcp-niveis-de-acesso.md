- **O servidor MCP ganha niveis de acesso, com consulta como padrao (#2139).**
  `GARRAIA_MCP_ACCESS_LEVEL` = `consultation` | `read_only` | `restricted_execution`.
  Em `read_only` o `garra_agent` so registra `file_read`; valor desconhecido cai em
  `consultation`. Com o nivel declarado, `GARRAIA_MCP_ALLOWED_DIRS` e obrigatorio e
  raiz ampla (`/`, `/tmp`, um volume, o home, diretorio-ponto do home) e recusada.
  Sem a variavel, `GARRAIA_MCP_ENABLE_TOOLS` segue valendo como antes. O `.mcp.json`
  do repositorio deixa de ligar o agente completo.
