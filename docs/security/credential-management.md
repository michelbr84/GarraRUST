# Credenciais, identidades e chaves de assinatura

Como o Garra Rust separa quem desenvolve (agentes de IA e pessoas) de quem pode publicar,
onde ficam as chaves que assinam os aplicativos, como recupera-las e como desfazer cada
mudanca. Nenhum valor de credencial aparece aqui. Estado em 2026-12-09.

## 1. Identidades

| Identidade | Pode | Nao pode |
|---|---|---|
| Dono do repositorio (admin, 2FA) | tudo; cria tags; aprova o environment `release` | — |
| GitHub App dos agentes (`garrarust-dev-agents`) | ler o repositorio; criar branches e commits; issues e pull requests; ler checks, statuses e runs do Actions; atualizar a branch de um PR; habilitar auto-merge e mesclar quando os checks obrigatorios passam | administracao, rulesets, secrets, environments, deployments, colaboradores; arquivos de workflow (sem a permissao *Workflows*); re-executar, cancelar ou desligar workflows (Actions so leitura); criar tags (ruleset); aprovar o proprio PR |
| `GITHUB_TOKEN` dos workflows | o que cada workflow declara; padrao somente leitura | aprovar pull requests; criar tags |
| Conta de maquina com papel *write* (transitoria) | o papel *write* | criar tags |

**Emissor de tokens.** Os agentes nao recebem a chave privada da App. Um servico local
(`garra-tokend`), rodando como usuario de sistema proprio, guarda a chave num diretorio
que so ele le e entrega, por um socket Unix, tokens de **1 hora** para **um** repositorio,
com no maximo as permissoes de uma politica que pertence ao root. Ele identifica quem pede
pelo uid que o kernel informa (`SO_PEERCRED`), recusa uid, repositorio ou permissao fora da
politica e registra cada pedido num log de auditoria sem tokens. Fora do ar, os agentes
ficam sem acesso de escrita: nada volta para a credencial do dono.

## 2. Politica de merge e protecoes do repositorio

**Politica permanente do dono (decisao explicita, 2026-12-09), para todos os repositorios:**
desenvolvimento autonomo. PR obrigatorio, **zero aprovacoes humanas obrigatorias**, auto-merge
ligado, checks obrigatorios de CI, seguranca e testes, sem push direto, sem force push, sem exclusao
e sem bypass para os agentes. Todo PR autorizado recebe auto-merge e entra quando os checks
obrigatorios passam. Excecoes (aprovacao humana em um projeto, branch, arquivo ou operacao) so o
dono define. A ausencia de revisao humana obrigatoria e uma decisao consciente, nao um defeito.
**Merge nao e release:** chaves de assinatura, environment `release`, tags protegidas e publicacao
de instaladores mantem controles proprios.

| Item | `main` | `maint/**` |
|---|---|---|
| PR obrigatorio, sem push direto, force push ou exclusao, sem bypass | sim | sim |
| Aprovacoes humanas obrigatorias | 0 | 0 |
| Checks obrigatorios (todos so do GitHub Actions, `integration_id` 15368) | 16: formatacao, Clippy, testes (Linux, Windows; macOS pelo `macOS gate`), integracoes de auth e gateway, Security Gate, CodeQL (rust, actions, js/ts), gitleaks, cargo-deny, cargo-audit, fragmentos de changelog + politica dos secrets de assinatura | os mesmos 16 |
| Branch atualizada antes do merge | nao (modo *loose*; a fila de merge do GitHub exige organizacao) | sim (*strict*) |
| Auto-merge | ligado | ligado |
| Tags | todas so para admin | — |

Depois de cada merge, o push em `main` roda o CI completo; a trava de release le esse resultado, entao
nenhuma release sai de commit cujos checks nao passaram. Uma regressao em `main` vira issue, o PR
responsavel e avisado e a correcao ou reversao entra por PR, nunca por push direto.

**Disponibilidade de infraestrutura (decisao permanente do dono, 2026-12-09).** Falha real de codigo ou
de seguranca bloqueia; falta **comprovada** de runner do GitHub Actions (job cancelado que nunca rodou,
com a anotacao "not acquired by Runner") ganha ate 2 novas tentativas e depois vira observacao no PR, sem
bloquear indefinidamente. Resultado nao executado nunca aparece como aprovado. No macOS isso e o check
obrigatorio `macOS gate`, publicado por `.github/workflows/ci-infra-gate.yml` (codigo da branch padrao,
sem codigo de PR): `success`, `failure` ou `neutral` (nao validado). As novas tentativas usam o
`GITHUB_TOKEN` desse workflow; a App dos agentes continua sem escrita em Actions. Detalhes em
`docs/ci/disponibilidade-de-infraestrutura.md`.

**Protecao contra manipulacao de checks.** Num PR, os checks rodam a versao do workflow que o PR traz.
Por isso a App dos agentes **nao** tem a permissao *Workflows*: nenhum agente altera arquivo de
workflow; essas mudancas vem do lado do dono. A regra de ruleset *required workflows* (rodar o
workflow de uma ref fixa) exige organizacao.

**A trava de release** (`verify-release-commit`) so aceita, para cada check obrigatorio, o
check run do app fixado na regra; commit status e check run de outro app nao contam nem
substituem uma reprovacao. Ver [`../releasing.md`](../releasing.md).

## 3. Chaves de assinatura

| Chave | Onde | Quem recebe |
|---|---|---|
| Chave do updater do desktop (minisign; id `7D6D5962482883E7`) | secret do environment `release` | so o step que assina, em run de tag `v*`, depois da trava e da aprovacao do dono |
| Keystore Android de upload (certificado SHA-256 `4fdb7d4b…a56a`) + senha e alias | secrets do environment `release` | idem |

O environment `release` exige o dono como revisor, aceita so tags `v*` e nao deixa admin
contornar a aprovacao. Antes de publicar, a release confere a assinatura de cada artefato do
updater com a chave publica dos apps instalados e o certificado do APK; outra chave reprova e
nada sai. Copias dessas chaves no nivel do repositorio (legiveis por qualquer workflow de
branch) sao removidas depois que uma release assinada com as copias do environment confirmar
que elas funcionam.

**Nunca gere chaves novas para substituir estas.** Os apps desktop instalados so aceitam
atualizacao assinada pela chave atual, e o Android so atualiza por cima com o mesmo
certificado. Trocar exige rotacao planejada (secao 5).

## 4. Backup offline

As chaves, a senha e o alias da keystore, as chaves publicas, as impressoes digitais e um
manifesto de integridade ficam num arquivo cifrado com `age` (senha + scrypt,
ChaCha20-Poly1305 autenticado), numa midia removivel guardada desconectada pelo dono. A senha
de recuperacao foi definida pelo dono numa janela local e nao e guardada junto do backup nem em
lugar nenhum da maquina de desenvolvimento.

Verificacao feita ao criar: o arquivo cifrado relido direto do dispositivo (sem cache) confere
com o checksum; a senha foi digitada de novo numa janela separada; o arquivo foi decifrado so em
memoria e cada chave restaurada e identica a original.

## 5. Recuperacao e rotacao

**Recuperar os secrets do environment** (perda, exclusao acidental):
1. Numa maquina confiavel, sem agentes rodando com o usuario do dono: conferir o checksum do
   arquivo cifrado, decifrar com `age -d`, conferir `MANIFEST.sha256`.
2. Recadastrar os cinco secrets no environment `release` (Settings -> Environments -> `release`)
   com os mesmos nomes; o `RECOVERY.md` dentro do backup diz qual arquivo vai em qual secret.
3. Apagar os arquivos decifrados. A proxima release confirma: chave errada reprova antes de
   publicar.

**Rotacao** (so com evidencia de comprometimento ou decisao do dono):
- Updater: uma release assinada com a chave atual cujo `tauri.conf.json` ja traz a chave publica
  nova; so depois que os usuarios atualizarem, o secret passa a ser a chave nova.
- Android: linhagem do APK Signature Scheme v3 (`apksigner rotate`, depois assinar com
  `--lineage`), feita com a keystore atual.

## 6. Pull requests abertos com a conta do dono

Com zero aprovacoes obrigatorias, eles mesclam normalmente quando os checks passam. A migracao dos
agentes para a App continua gradual (nova escrita no GitHub com a App), sem refazer PRs so por
causa de autoria.

## 7. Rollback

| Mudanca | Como desfazer |
|---|---|
| Regras do repositorio | cada aplicacao grava o estado anterior dos rulesets; reaplicar esse estado |
| Emissor de tokens | `uninstall-tokend.sh` (mantem a chave da App, a menos de `--purge`); suspender ou excluir a instalacao da App em Settings -> GitHub Apps |
| Secrets no environment | recadastrar a partir do backup (secao 5) |
| Separacao de usuarios Linux | cada fase reativa o servico anterior do usuario do dono |

## 8. Separacao de usuarios Linux

Enquanto os agentes rodam com o usuario do sistema do dono, eles alcancam o login
administrativo do GitHub, o navegador e os arquivos do dono: as protecoes acima valem para a
App e para contas sem admin, nao para um agente que use a credencial do dono. A arquitetura
alvo: usuario proprio para o emissor de tokens (feito), para os agentes de desenvolvimento,
para Hera/Hermes, para os modelos locais e para o Hefesto; workspaces em disco com permissoes
reais; nenhum agente no grupo `docker`, com acesso ao display do dono ou as chaves; migracao um
componente por vez, com rollback.

## 9. Reaproveitar em outro repositorio

1. Instalar a mesma App no repositorio ("Only select repositories") e acrescenta-lo a politica
   do emissor.
2. `CODEOWNERS` com o dono como dono padrao.
3. Rulesets da politica: PR obrigatorio com zero aprovacoes, checks obrigatorios detectados (os que
   rodam em PR e em push) fixados ao GitHub Actions, sem force push, exclusao ou bypass; auto-merge
   ligado. Repositorio privado no plano Free nao tem rulesets.
4. Se publica algo assinado: chaves so em environment `release` (dono revisor, sem bypass de
   admin, so tags `v*`), trava de release e `check_signing_secrets.py` copiados deste repositorio,
   actions fixadas por SHA, backup offline cifrado.
