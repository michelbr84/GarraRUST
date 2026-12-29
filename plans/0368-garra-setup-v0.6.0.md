# Plan 0368 — Garra Setup completo, alvo v0.6.0

- **Data:** 2026-12-06 (America/New_York).
- **Estado:** planejamento de produto e entrega; implementação pendente.
- **Solicitação:** assistente visual para instalar ou atualizar Garra, configurar idioma, destino, inteligência local/online/Cloud, nome, prompt e canal, testar a conversa e concluir.
- **Issue principal:** [#2083](https://github.com/michelbr84/GarraRUST/issues/2083).
- **Snapshot auditado:** [`ea735edd0336e544e75db2b35c7b48e51003a6a0`](https://github.com/michelbr84/GarraRUST/commit/ea735edd0336e544e75db2b35c7b48e51003a6a0).
- **Versão-alvo:** v0.6.0, condicionada aos critérios deste plano; sem data de lançamento prometida.

## 1. Resultado para o usuário

Uma pessoa baixa o pacote adequado, abre o Garra Setup e termina com o assistente instalado ou atualizado, configurado e respondendo pelo canal escolhido. Não precisa abrir terminal, compilar Rust, instalar ferramentas de desenvolvimento nem editar arquivos de configuração.

A interface conduz a decisões simples, mostra o progresso de ações reais e permite voltar ou retomar uma instalação interrompida. Autorizações e gestos gráficos nativos necessários continuam existindo: abrir o pacote, autorizar uma elevação, instalar o aplicativo pelo DMG e permitir execução do AppImage quando aplicável.

O Setup é a experiência de instalação/configuração do Desktop existente. Seu modo de diagnóstico e recuperação deve abrir mesmo com o gateway ausente ou quebrado. A casca gráfica não depende de um runtime saudável para instalar ou reparar esse runtime.

### Escolha de versão

A v0.5.3 é a última release publicada encontrada na auditoria. O bump da v0.5.4 já está na main; seu corte é rastreado em [#2074](https://github.com/michelbr84/GarraRUST/issues/2074). Esse trabalho continua independente.

A mudança de experiência merece o alvo **v0.6.0**. Correções e componentes preparatórios podem entrar em 0.5.x, incluindo uma eventual v0.5.5, sem afirmar que o Setup completo está entregue. A v1.0 exige uma decisão mais ampla de maturidade e compromissos do GarraIA; o instalador, sozinho, não define essa decisão.

## 2. Relação com os planos e o código atuais

Este plano evolui o [plan 0363](0363-desktop-whatsapp-sem-terminal.md) e passa a reger a entrega Garra Setup v0.6.0. Preserva os ADRs e as funcionalidades já integradas. Para esta entrega, amplia os limites, a matriz e os critérios de release da proposta inicial de onboarding WhatsApp: quatro idiomas, Local/Online/Garra Cloud, Telegram e chat do app, armazenamento protegido de credenciais, RPM gráfico, assinatura/notarização e comprovação de conversa ponta a ponta.

O plan 0363 permanece como registro histórico; seus diagnósticos refletem o snapshot de 2026-09-25, e não a main auditada aqui. A [#1181](https://github.com/michelbr84/GarraRUST/issues/1181) foi encerrada por migração de tracking, com M0/M1 concluídos e M2–M7 transferidos ao roadmap. O Setup reutiliza essa arquitetura sem absorver todas as abas do Control Center.

### Inventário de reutilização

| Área | Base existente no snapshot | Trabalho restante do Setup |
| --- | --- | --- |
| Interface | [onboarding.html](../crates/garraia-desktop/ui/onboarding.html), [onboarding.js](../crates/garraia-desktop/ui/onboarding.js) | Jornada completa, idiomas e retomada |
| Estado/configuração | [desktop-core/onboarding.rs](../crates/garraia-desktop-core/src/onboarding.rs), [config/loader.rs](../crates/garraia-config/src/loader.rs), [wizard/config_writer.rs](../crates/garraia-cli/src/wizard/config_writer.rs) | Contrato compartilhado, checkpoints e preservação de escolhas |
| Proteção de instalações | [config_alheia.rs](../crates/garraia-desktop-core/src/config_alheia.rs) e gateway.lock | Seleção de destino e atualização sem gravar na instância alheia |
| Provedor Desktop | [provedor.rs](../crates/garraia-desktop-core/src/provedor.rs): OpenRouter/Ollama, teste por ask e health | Demais provedores, catálogo e prova de resposta no canal |
| Hardware/modelos | [env_detect.rs](../crates/garraia-cli/src/wizard/env_detect.rs), [local_stack.rs](../crates/garraia-cli/src/wizard/local_stack.rs) | RAM/VRAM/disco/contexto, CPU/AMD/Apple e instalação por SO |
| ChatGPT | [openai_codex](../crates/garraia-agents/src/openai_codex/mod.rs), [chatgpt_handler.rs](../crates/garraia-gateway/src/chatgpt_handler.rs) | Integrar o login oficial existente ao assistente |
| Credenciais | [credentials.rs](../crates/garraia-security/src/credentials.rs), [provider_keys.rs](../crates/garraia-config/src/provider_keys.rs) | Armazenamento/desbloqueio adequado a cada SO e reboot |
| Canais | QR e acesso WhatsApp no Desktop; Telegram no wizard CLI | Picker uniforme, formulário Telegram, teste correlacionado |
| Distribuição | Scripts Desktop e [release.yml](../.github/workflows/release.yml) | RPM gráfico, cobertura da matriz e gate obrigatório |

A detecção atual de stack local usa presença de NVIDIA; isso não dimensiona a capacidade de um modelo. A persona do Desktop tem PT-BR/EN e texto orientado ao WhatsApp; faltam ES/FR e prompt livre consistente.

No fluxo atual, `onboarding_aplicar_modo()` pode persistir `concluido: true` antes do restart e do teste final. O teste de provedor/health não comprova que uma resposta voltou ao WhatsApp. Esses comportamentos motivam os critérios de estado e validação da v0.6.0.

### Decisão arquitetural

Preservar [ADR 0007](../docs/adr/0007-desktop-frontend.md) e [ADR 0021](../docs/adr/0021-garraia-desktop-control-center.md): Tauri como casca, HTML/JavaScript atual e lógica Rust reutilizável/testável em desktop-core/config/runtime. Não se impõe React nem um segundo instalador/updater/OAuth. Um crate adicional só se justifica por uma fronteira de responsabilidades demonstrada; decisão estrutural irreversível exige ADR.

Extrair validações e operações da CLI para contratos reutilizáveis. Automatizar teclas de um wizard interativo não serve como API. IPC deve expor comandos estreitos e tipados, manter os controles de origem/SSRF/autorização existentes e não oferecer shell arbitrário à webview.

## 3. Jornada de primeira instalação

| Ordem | Tela | Resultado necessário |
| --- | --- | --- |
| 1 | Idioma | EN, PT-BR, ES ou FR; detecção inicial e troca manual |
| 2 | Instalação/destino | Nova ou atualização; programa, dados e modelos distinguidos |
| 3 | Preparação | Requisitos verificados, mudanças explicadas e dependências preparadas |
| 4 | Inteligência | Local, Online ou Garra Cloud escolhido e validado |
| 5 | Identidade | Nome Garra por padrão e prompt de sistema opcional |
| 6 | Canal | Telegram, WhatsApp, chat do app ou adaptador realmente suportado |
| 7 | Configurar canal | Token do bot, QR ou credencial correspondente e acesso autorizado |
| 8 | Testar conversa | Mensagem recebida, modelo respondendo e resposta no chat correto |
| 9 | Conclusão | Resumo verificável, abrir chat e ações para pendências |

Nome e prompt podem ocupar a mesma tela, mantendo os dois campos pedidos. Idioma da interface e idioma de resposta são preferências distintas. Em instalação nova, prompt em branco utiliza o comportamento padrão do runtime. Em atualização, valores existentes são preservados; limpar/restaurar o padrão é uma ação explícita.

A pasta do programa depende do empacotador. Deb/rpm não prometem deslocar livremente os arquivos que o gerenciador administra. Dados/configuração e modelos grandes têm escolhas próprias, sujeitas a permissões e espaço.

### Atualização e recuperação

A atualização detecta versão, origem do pacote e configuração, mostra mudanças relevantes, preserva escolhas e executa somente as etapas necessárias. Não refaz toda a configuração nem repete downloads de modelos válidos.

Operações precisam de locks, identidade da instalação de destino, backups protegidos, checkpoints atômicos e retomada idempotente. Em falha, recuperar a instalação anterior ou orientar a correção sem declarar sucesso. Rollback inclui compatibilidade de configuração/banco/bridge; restaurar somente o executável antigo não garante recuperação.

O gerenciador nativo mantém a propriedade dos seus arquivos. O updater Tauri não deve sobrescrever deb/rpm. Manter `install.sh`/`install.ps1` em paridade e publicar os assets crus e seus checksums com os nomes que os clientes existentes já consomem.

## 4. Inteligência e autenticação

### Local

O botão **Verificar meu computador** inspeciona CPU, arquitetura, RAM disponível, GPU/backend, VRAM ou memória unificada, disco e runtime. Falha de detecção é desconhecida, não incapacidade presumida.

A recomendação considera pesos/quantização, contexto, KV cache e margem do sistema. Explica por que um modelo é recomendado ou tem limitações, informa download/espaço e permite alternativa compatível. Não promete desempenho exato a partir de uma estimativa.

Ollama constitui o primeiro caminho completo, reaproveitando runtime/modelos existentes. Instalação e inicialização precisam de adaptadores de SO; os scripts Unix atuais não provam suporte Windows/macOS. O modelo só fica validado depois de baixar, carregar e responder. CPU sem GPU continua sendo opção quando comportar o modelo; outras famílias de GPU dependem de suporte demonstrado.

### Online

| Opção | Contrato de entrega |
| --- | --- |
| Continuar com ChatGPT | Integrar openai-codex existente; navegador oficial, conta/modelos elegíveis e resposta completa |
| OpenAI por API | Credencial própria, seleção de modelo e chamada real |
| Claude por API | Provedor Anthropic existente |
| OpenRouter | Chave API ou conexão oficial PKCE, catálogo e modelo escolhido |
| Login Claude por assinatura | Condicionado a método oficialmente permitido; não disponível como integração genérica do Garra |

As [orientações OpenAI para open source/local](https://developers.openai.com/siwc/token-sharing-open-source) permitem solicitar uso elegível do plano por Sign in with ChatGPT. O Garra já tem base própria desse fluxo; a UI deve reaproveitá-la. Uso em serviço pago/remotamente hospedado tem condições próprias e não herda automaticamente a autorização local.

A [documentação Anthropic](https://code.claude.com/docs/en/legal-and-compliance#authentication-and-credential-use) orienta aplicativos terceiros a usar API/provedor autorizado e restringe login Claude.ai/tokens de assinatura para suas próprias chamadas. Portanto, Claude por API é o caminho desta entrega; login indisponível não se torna requisito impossível. Instalar o binário oficial Claude Code é outro escopo.

O [OAuth PKCE OpenRouter](https://openrouter.ai/docs/guides/overview/auth/oauth) entrega chave vinculada à conta do usuário e suporta callback local. Isso permite conexão pelo navegador sem exigir backend Garra Cloud para o modo local.

Fontes verificadas em 2026-12-06; revalidar no PR de integração. Autenticação, autorização do modelo e inferência são estados separados. Confirmar resposta completa do modelo escolhido, sem fallback oculto. Mostrar qual modalidade/cota/faturamento está sendo usada e nunca trocar silenciosamente para API paga.

### Garra Cloud

O botão abre **https://garra.cloud** no navegador. O serviço precisa fornecer contrato público de conexão: retorno seguro de autorização, identificação de conta/instância, catálogo permitido, renovação, teste e logout. Abrir o site ou concluir login web não valida a integração.

O contrato deve definir onde executa cada canal no modo remoto; o Setup evita instalar componentes locais dispensáveis ou criar duas sessões da mesma conta por acidente. Cancelamento, indisponibilidade, autorização expirada e conta sem acesso mantêm estados próprios.

O GarraRUST implementa cliente/contrato/testes. Infraestrutura, faturamento, operação comercial e dados de usuários de teste permanecem no projeto privado responsável. Este plano não modifica o Cloud.

**Cloud é obrigatório para a promessa de Setup completo.** Durante desenvolvimento, a UI pode indicar disponibilidade/beta; link ou mock não fecha [#2090](https://github.com/michelbr84/GarraRUST/issues/2090). Se a dependência não estiver pronta, registrar bloqueio. Reduzir a promessa requer decisão explícita do dono.

> **Decisão do dono, 2026-12-29:** o Garra Cloud sai da promessa da v0.6.0, porque o serviço ainda não publica o login. A [#2090](https://github.com/michelbr84/GarraRUST/issues/2090) segue aberta.

## 5. Credenciais, permissões e continuidade

O armazenamento deve integrar a proteção disponível em cada SO, mantendo o resolvedor do runtime. API keys, tokens e sessão WhatsApp não devem depender de `.env` ou variável configurada manualmente pelo usuário.

A UI aceita entrada transitória de segredos e mostra QR efêmero, descartando esses valores após uso/cancelamento. Consultas posteriores retornam estado e metadados não sensíveis, nunca o segredo persistido. Logs, checkpoint, relatório, URL, argv e localStorage ficam sem esses valores.

Validar o contexto de inicialização: um cofre desbloqueado na sessão do usuário pode não estar disponível a um serviço antes do login. Definir escopo usuário/sistema, oferecer desbloqueio gráfico quando necessário e testar restart/reboot. Não cair silenciosamente para armazenamento em claro.

A migração de instalação existente preserva credencial válida até validar a nova persistência. Backup deve proteger também segredos e permitir recuperação compatível. A operação elevada do instalador não concede execução irrestrita ao agente; nome/prompt não alteram os gates de autorização.

## 6. Canais, testes e estados de conclusão

Telegram recebe token de bot em formulário próprio, valida a identidade do bot e orienta o usuário a iniciar a conversa e vincular o chat autorizado. WhatsApp reutiliza QR, renovação/expiração, sessão, escolha próprio/dedicado e política de acesso. Canais extras só aparecem como configuráveis com adaptador real.

O teste final precisa observar a sequência: mensagem identificável entra pelo canal selecionado, o Garra usa o provedor/modelo configurado, a resposta termina e retorna ao chat correto. A interface registra entrega quando o protocolo permitir; confirmação visual guiada do usuário cobre o que não for observável automaticamente. Não inventar recibo de leitura.

| Estado exibido | Condição |
| --- | --- |
| Pronto para usar | Todos os componentes necessários escolhidos foram validados |
| Configuração incompleta | Instalação presente, mas modelo/canal escolhido ainda pendente |
| Precisa de correção | Um requisito obrigatório falhou |
| Não configurado | Componente opcional deliberadamente pulado |

Um canal externo pode ser pulado e o chat do app usado sozinho. Canal externo escolhido e falhando não aparece como pronto. Mudança de configuração, conta, modelo, prompt, destino ou canal invalida a evidência afetada.

A regressão **QR lido sem resposta**, relatada anteriormente e ligada a [#1700](https://github.com/michelbr84/GarraRUST/issues/1700), é obrigatória. Preservar também as regressões [#1813](https://github.com/michelbr84/GarraRUST/issues/1813), [#1814](https://github.com/michelbr84/GarraRUST/issues/1814) e [#1824](https://github.com/michelbr84/GarraRUST/issues/1824).

## 7. Matriz de distribuição

| Sistema | Arquitetura inicial obrigatória | Formatos gráficos | Validação própria |
| --- | --- | --- | --- |
| Windows | x86_64 | .exe NSIS e .msi | Máquina limpa, WebView2, assinatura de código, upgrade/reboot |
| Linux | x86_64 | .AppImage, .deb e .rpm | Famílias de distribuição declaradas, GTK/WebKit/FUSE, propriedade dos pacotes |
| macOS | Apple Silicon e Intel | .dmg por arquitetura ou universal validado | Primeira abertura, Developer ID, notarização/stapling, sidecars, update |

S01 fixa versões mínimas suportadas com evidência antes do anúncio. Windows/Linux ARM64 Desktop só amplia a promessa após artefato e teste; os binários CLI existentes continuam preservados.

A v0.5.3 já possui diversos formatos Desktop. O RPM existente da CLI não satisfaz RPM gráfico. A existência de DMG ou de assinatura do updater não prova assinatura de código/notarização do sistema operacional.

Credenciais de assinatura são dependências externas registradas. A engenharia prepara os jobs; o aceite exige assinatura verificada no artefato. Assinar por si só não garante ausência universal de avisos SmartScreen. Desativar proteções do SO não é solução de distribuição.

## 8. Issues e dependências

Todos os itens começam pendentes. Dependências para iniciar permitem paralelismo; dependências de conclusão impedem encerrar um pacote antes de provar sua jornada completa.

| Etapa | Issue | Entrega | Para iniciar | Para concluir integração |
| --- | --- | --- | --- | --- |
| S01 | [#2084](https://github.com/michelbr84/GarraRUST/issues/2084) | contrato compartilhado, estados e retomada do Garra Setup | — | — |
| S02 | [#2085](https://github.com/michelbr84/GarraRUST/issues/2085) | preparar o sistema, instalar e atualizar com recuperação | S01 [#2084](https://github.com/michelbr84/GarraRUST/issues/2084) | — |
| S03 | [#2086](https://github.com/michelbr84/GarraRUST/issues/2086) | assistente EN/PT/ES/FR, nome e prompt opcional | S01 [#2084](https://github.com/michelbr84/GarraRUST/issues/2084), S02 [#2085](https://github.com/michelbr84/GarraRUST/issues/2085) | — |
| S04 | [#2087](https://github.com/michelbr84/GarraRUST/issues/2087) | credenciais protegidas e persistentes após reinício | S01 [#2084](https://github.com/michelbr84/GarraRUST/issues/2084), S02 [#2085](https://github.com/michelbr84/GarraRUST/issues/2085) | — |
| S05 | [#2088](https://github.com/michelbr84/GarraRUST/issues/2088) | avaliar hardware e instalar modelos locais adequados | S01 [#2084](https://github.com/michelbr84/GarraRUST/issues/2084), S02 [#2085](https://github.com/michelbr84/GarraRUST/issues/2085), S04 [#2087](https://github.com/michelbr84/GarraRUST/issues/2087) | — |
| S06 | [#2089](https://github.com/michelbr84/GarraRUST/issues/2089) | ChatGPT, APIs OpenAI/Claude e OpenRouter com teste real | S01 [#2084](https://github.com/michelbr84/GarraRUST/issues/2084), S04 [#2087](https://github.com/michelbr84/GarraRUST/issues/2087) | — |
| S07 | [#2090](https://github.com/michelbr84/GarraRUST/issues/2090) | conectar ao Garra Cloud por login no navegador | S01 [#2084](https://github.com/michelbr84/GarraRUST/issues/2084), S04 [#2087](https://github.com/michelbr84/GarraRUST/issues/2087) | — |
| S08 | [#2091](https://github.com/michelbr84/GarraRUST/issues/2091) | configurar Telegram e WhatsApp sem terminal | S01 [#2084](https://github.com/michelbr84/GarraRUST/issues/2084), S04 [#2087](https://github.com/michelbr84/GarraRUST/issues/2087) | S05 [#2088](https://github.com/michelbr84/GarraRUST/issues/2088), S06 [#2089](https://github.com/michelbr84/GarraRUST/issues/2089), S07 [#2090](https://github.com/michelbr84/GarraRUST/issues/2090) |
| S09 | [#2092](https://github.com/michelbr84/GarraRUST/issues/2092) | validar conversa ponta a ponta antes de concluir | S02 [#2085](https://github.com/michelbr84/GarraRUST/issues/2085), S03 [#2086](https://github.com/michelbr84/GarraRUST/issues/2086), S04 [#2087](https://github.com/michelbr84/GarraRUST/issues/2087), S05 [#2088](https://github.com/michelbr84/GarraRUST/issues/2088), S06 [#2089](https://github.com/michelbr84/GarraRUST/issues/2089), S07 [#2090](https://github.com/michelbr84/GarraRUST/issues/2090), S08 [#2091](https://github.com/michelbr84/GarraRUST/issues/2091) | — |
| S10 | [#2093](https://github.com/michelbr84/GarraRUST/issues/2093) | instaladores Windows .exe e .msi completos | S01 [#2084](https://github.com/michelbr84/GarraRUST/issues/2084), S02 [#2085](https://github.com/michelbr84/GarraRUST/issues/2085), S04 [#2087](https://github.com/michelbr84/GarraRUST/issues/2087) | S03 [#2086](https://github.com/michelbr84/GarraRUST/issues/2086), S05 [#2088](https://github.com/michelbr84/GarraRUST/issues/2088), S06 [#2089](https://github.com/michelbr84/GarraRUST/issues/2089), S07 [#2090](https://github.com/michelbr84/GarraRUST/issues/2090), S08 [#2091](https://github.com/michelbr84/GarraRUST/issues/2091), S09 [#2092](https://github.com/michelbr84/GarraRUST/issues/2092) |
| S11 | [#2094](https://github.com/michelbr84/GarraRUST/issues/2094) | pacotes gráficos Linux .AppImage, .deb e .rpm | S01 [#2084](https://github.com/michelbr84/GarraRUST/issues/2084), S02 [#2085](https://github.com/michelbr84/GarraRUST/issues/2085), S04 [#2087](https://github.com/michelbr84/GarraRUST/issues/2087) | S03 [#2086](https://github.com/michelbr84/GarraRUST/issues/2086), S05 [#2088](https://github.com/michelbr84/GarraRUST/issues/2088), S06 [#2089](https://github.com/michelbr84/GarraRUST/issues/2089), S07 [#2090](https://github.com/michelbr84/GarraRUST/issues/2090), S08 [#2091](https://github.com/michelbr84/GarraRUST/issues/2091), S09 [#2092](https://github.com/michelbr84/GarraRUST/issues/2092) |
| S12 | [#2095](https://github.com/michelbr84/GarraRUST/issues/2095) | DMG macOS Intel e Apple Silicon com instalação validada | S01 [#2084](https://github.com/michelbr84/GarraRUST/issues/2084), S02 [#2085](https://github.com/michelbr84/GarraRUST/issues/2085), S04 [#2087](https://github.com/michelbr84/GarraRUST/issues/2087) | S03 [#2086](https://github.com/michelbr84/GarraRUST/issues/2086), S05 [#2088](https://github.com/michelbr84/GarraRUST/issues/2088), S06 [#2089](https://github.com/michelbr84/GarraRUST/issues/2089), S07 [#2090](https://github.com/michelbr84/GarraRUST/issues/2090), S08 [#2091](https://github.com/michelbr84/GarraRUST/issues/2091), S09 [#2092](https://github.com/michelbr84/GarraRUST/issues/2092) |
| S13 | [#2096](https://github.com/michelbr84/GarraRUST/issues/2096) | gate verificável para lançar Garra Setup completo na v0.6.0 | S01 [#2084](https://github.com/michelbr84/GarraRUST/issues/2084), S02 [#2085](https://github.com/michelbr84/GarraRUST/issues/2085), S03 [#2086](https://github.com/michelbr84/GarraRUST/issues/2086), S04 [#2087](https://github.com/michelbr84/GarraRUST/issues/2087), S05 [#2088](https://github.com/michelbr84/GarraRUST/issues/2088), S06 [#2089](https://github.com/michelbr84/GarraRUST/issues/2089), S07 [#2090](https://github.com/michelbr84/GarraRUST/issues/2090), S08 [#2091](https://github.com/michelbr84/GarraRUST/issues/2091), S09 [#2092](https://github.com/michelbr84/GarraRUST/issues/2092), S10 [#2093](https://github.com/michelbr84/GarraRUST/issues/2093), S11 [#2094](https://github.com/michelbr84/GarraRUST/issues/2094), S12 [#2095](https://github.com/michelbr84/GarraRUST/issues/2095) | — |

### Sequência de execução

1. **Fundação:** S01 define contrato, estados, matriz e proteção da instalação; S02 implementa preparação/instalação/atualização.
2. **Experiência e persistência:** S03 e S04; embalagem de S10–S12 pode avançar com contratos estabilizados.
3. **Inteligência e canais:** S05/S06/S07 e S08 em paralelo conforme suas dependências.
4. **Aceite integrado:** S09 e validação dos artefatos S10–S12.
5. **Release:** S13 aplica o gate, prepara o candidato e conclui publicação/verificação.

Cada issue contém arquivos reaproveitáveis e critérios detalhados. Antes de implementar, atualizar leitura da main/PRs ativos, confirmar o delta e evitar duplicatas. PRs pequenos fecham apenas o item cuja evidência esteja completa. O PR deste plano usa **Refs #2083**, sem fechar o épico ou as features.

## 9. Critério de lançamento verificável

O [workflow atual](../.github/workflows/release.yml) trata parte do Desktop como best-effort. Isso não satisfaz a promessa de v0.6.0. [#2096](https://github.com/michelbr84/GarraRUST/issues/2096) implementa um gate baseado na versão/contrato, não no título da release ou em uma flag opcional. Manifesto ausente não pode liberar a v0.6.0; a série 0.5.x continua com seu processo independente.

O gate exige:

- PRs obrigatórios integrados e evidência válida para o SHA completo do candidato.
- Artefatos de cada formato/arquitetura prometidos, hashes dos pacotes realmente testados, assinaturas e metadados íntegros.
- Instalação/upgrade/inicialização em cada alvo; cobertura funcional de idiomas, modalidades e canais, com combinações de maior risco justificadas.
- Restart/reboot, cancelamento/retomada, recuperação e preservação de dados/credenciais. (**Decisão do dono, 2026-12-29:** o reboot real do SO sai do critério da v0.6.0 e segue na [#2087](https://github.com/michelbr84/GarraRUST/issues/2087).)
- Comunicação real pelos caminhos anunciados; fixtures da UI não substituem integração externa.
- Ausência de P0/P1 bloqueante do Setup na matriz; erros de API, checks pulados e evidência antiga não equivalem a aprovação.
- Documentação, changelog e download coerentes; infraestrutura privada e segredos excluídos das evidências.

Não exigir produto cartesiano redundante de toda versão/idioma/provedor/canal, mas também não omitir um caminho anunciado sob a alegação genérica de cobertura.

Separar build/staging da promoção. O `workflow_dispatch` atual de release publica e não deve ser usado como dry-run. Um RC não move o canal estável; as diferenças entre RC e estável devem ser verificadas nos artefatos efetivamente promovidos. Mudança de pacote/hash invalida os testes afetados.

Preservar [docs/releasing.md](../docs/releasing.md): gates existentes e GO aplicável ao SHA candidato. A publicação ocorre após o aceite, seguida de verificação de Release/assets/latest.json/endpoints e instalação do que está sendo servido. O épico só fecha depois disso. **Este PR de planejamento não implementa o gate nem publica release.**

As correções [#2075/#2076](https://github.com/michelbr84/GarraRUST/pull/2076) e [#2078/#2079](https://github.com/michelbr84/GarraRUST/pull/2079) devem ser reaproveitadas quando integradas.

## 10. Tracking e limites

Por solicitação do dono, as issues executáveis deste programa ficam ligadas a este plano, ao [ROADMAP](../ROADMAP.md) e ao [TODO](../TODO.md). A convenção de não utilizar milestones GitHub é mantida. A label `roadmap` identifica trabalho planejado; rotina de higiene não deve fechar uma feature apenas para zerar contagens.

Fora desta entrega: implementar todas as abas M2–M7 do Control Center, voz, marketplace, multiagentes, automação residencial e infraestrutura/comercial do Cloud. O Setup pode evoluir depois sem diluir este aceite.

O site **garraia.org vive em outro repositório**, conforme [CLAUDE.md](../CLAUDE.md); coordenar sua atualização e publicação como dependência de distribuição. Alterar `website/` aqui não prova mudança do site em produção.

### Validação deste plano

Auditoria de código, releases, issues e PRs no snapshot identificado; conferência dos caminhos de reutilização; revisão independente de produto e técnica; grafo de dependências sem ciclos; documentação oficial de autenticação verificada. Este trabalho é especificação: não executou instaladores nem validou uma futura v0.6.0.
