- **Autorizacao por categoria de servidor MCP, com autorizacao transitiva para agentes (#2141).**
  Cada entrada do `mcp.json` ganha `kind`: `standard` (servidor MCP convencional — nenhum
  protocolo proprio da Garra e exigido; entram so as tools listadas em `allowed_tools`, as de
  escrita so se tambem estiverem em `write_tools`, e um programa local so com
  `trust_local_process: true`), `agent` (ponte para outro agente: `delegation_level` dentro do
  nivel da superficie e prova, com a chave da instalacao, de que aplica concessoes; toda
  chamada leva no `_meta` uma concessao selada e de uso unico) ou `execution` (como `agent`,
  so em superficie com sandbox verificado). **Quebra de comportamento:** uma entrada sem
  `kind` deixa de dar tools ao gateway (o `filesystem` de referencia dispensa); uma tool cuja
  descricao ou schema muda depois de autorizada sai ate o gateway reiniciar. O `garra_agent`
  aceita concessao (`_meta`, argumento `delegation` no MCP HTTP ou `GARRAIA_DELEGATION`) e o
  MCP HTTP ganha `gateway.mcp_http.agent_access_level` (padrao `consultation`). A CLI do
  operador (`garra mcp call`) nao muda.
