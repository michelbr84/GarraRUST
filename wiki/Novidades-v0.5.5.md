# Novidades da v0.5.5

> 🇺🇸 [English version](Whats-New-v0.5.5) · 📋 [Changelog completo](https://github.com/michelbr84/GarraRUST/blob/main/CHANGELOG.md) · 📦 [Download](https://github.com/michelbr84/GarraRUST/releases/tag/v0.5.5)

Versão v0.5.5, dezembro de 2026.

A v0.5.5 é uma **versão de segurança** sobre a v0.5.4. **Ela muda comportamentos
e pede uma migração curta** — veja "Como atualizar" abaixo e
[`docs/mcp-authorization.md`](https://github.com/michelbr84/GarraRUST/blob/main/docs/mcp-authorization.md).

## Quem deve atualizar

Todos. Em especial quem deu ao agente um shell no host por
`agent.bash_allowlist`, ou quem liga o gateway a outro agente por um servidor
MCP: na v0.5.4 e anteriores essas duas configurações deixavam um turno de
conversa alcançar mais da máquina do que o pretendido. Até atualizar, esvazie a
allowlist e remova as pontes para outros agentes.

## Isolamento obrigatório (#2140)

- `bash` e `run_tests` só são registrados quando `agent.sandbox` passa numa
  verificação **por efeito**: runtime de contêiner rootless, imagem já na
  máquina e um contêiner de sonda sem arquivo do host, sem mount além do
  diretório de trabalho, sem socket de engine, sem rede e sem capabilities.
  Qualquer falha deixa a ferramenta de fora. Não há fallback para o host, em
  nenhuma superfície: gateway e canais, `garra mcp-server`, ponte MCP HTTP e
  `garra chat`.
- `agent.bash_allowlist` não abre mais o host; só dispensa confirmação dentro do
  sandbox.
- `execution.profile = isolated-pod` é recusado em processo com grupo
  privilegiado ou socket de engine gravável. Docker rootful não é aceito como
  sandbox.

## Categorias de servidor MCP e autorização transitiva (#2141)

A Garra continua um cliente MCP comum. Cada entrada do `mcp.json` é classificada
pelo operador com `kind`:

- **`standard`** — servidores convencionais (busca, GitHub, calendário, banco,
  n8n). Nada específico da Garra é exigido do servidor. Só entram as
  ferramentas listadas em `allowed_tools`; as que escrevem também precisam estar
  em `write_tools`; um programa local precisa de `trust_local_process: true`,
  desligado por padrão, que significa aceitar que esse programa rode com os
  privilégios do seu usuário. Ferramenta cuja descrição ou esquema muda depois
  de autorizada sai.
- **`agent`** — ponte para outro agente: `delegation_level` declarado, prova com
  a chave da instalação de que aplica concessões, e uma concessão selada, de
  uso único, em cada chamada, que só pode reduzir o que a solicitação original
  tinha.
- **`execution`** — como `agent`, só onde existe sandbox verificado.

Entrada sem `kind` não entrega ferramentas ao gateway (o servidor de arquivos de
referência dispensa: o gateway confina os caminhos). A CLI do operador
(`garra mcp call`) não muda.

## Níveis de acesso (#2139)

`consultation` < `read_only` < `restricted_execution`, escolhidos pelo operador.
`consultation` é o padrão do `garra mcp-server` e da ponte MCP HTTP
(`gateway.mcp_http.agent_access_level`).

## Correções (#2138)

- O `garra_agent` não termina mais em timeout depois de o modelo já ter
  respondido uma resposta longa.
- Tool calls paralelas e intercaladas numa resposta em streaming rodam todas,
  cada uma com os seus argumentos.

## Como atualizar

1. Faça backup do binário, do `config.yml` e do `mcp.json`.
2. Instale a v0.5.5, rode `garra config check` e reinicie o gateway.
3. Leia o log de subida: ele diz se `bash` e `run_tests` foram registrados e por
   quê, e até que nível servidores MCP são aceitos.
4. Migre o que você usa:
   - shell: `agent.sandbox { mode: all, backend: podman, image: <imagem local> }`
     com Podman rootless;
   - servidores MCP: acrescente `kind` (e `allowed_tools`) a cada entrada;
   - MCP HTTP com `allow_agent`: defina `agent_access_level`.
5. Confira o download com o `SHA256SUMS` publicado.

**Rollback:** restaure o binário anterior e reinicie. O binário antigo ignora as
chaves novas, então a configuração não precisa de rollback — mas mantenha a
allowlist vazia e as pontes para outros agentes removidas enquanto estiver
nele.

**Termux:** o Android não tem runtime de contêiner, então o agente fica sem
ferramenta de shell nesta versão; arquivo, busca e web não mudam.

## Também nesta versão

Instalação e atualização assistidas (#2084, #2085, #2086, #2089) e as correções
listadas no [changelog](https://github.com/michelbr84/GarraRUST/blob/main/CHANGELOG.md).
