# Credenciais, identidades e chaves de assinatura

Como o Garra Rust separa quem desenvolve (agentes de IA e pessoas) de quem pode publicar,
onde ficam as chaves que assinam os aplicativos, como recupera-las e como desfazer cada
mudanca. Nenhum valor de credencial aparece aqui. Estado em 2026-12-09.

## 1. Identidades

| Identidade | Pode | Nao pode |
|---|---|---|
| Dono do repositorio (admin, 2FA) | tudo; e o unico *code owner* (`.github/CODEOWNERS`); cria tags; aprova o environment `release` | — |
| GitHub App dos agentes (`garrarust-dev-agents`) | ler o repositorio; criar branches e commits; issues e pull requests; ler checks, statuses e runs do Actions | administracao, rulesets, secrets, environments, deployments, colaboradores; arquivos de workflow (sem a permissao *Workflows*); re-executar, cancelar ou desligar workflows (Actions so leitura); criar tags (ruleset); aprovar o proprio PR |
| `GITHUB_TOKEN` dos workflows | o que cada workflow declara; padrao somente leitura | aprovar pull requests; criar tags |
| Conta de maquina com papel *write* (transitoria) | o papel *write* | criar tags; a aprovacao dela nao satisfaz a revisao de *code owner* |

**Emissor de tokens.** Os agentes nao recebem a chave privada da App. Um servico local
(`garra-tokend`), rodando como usuario de sistema proprio, guarda a chave num diretorio
que so ele le e entrega, por um socket Unix, tokens de **1 hora** para **um** repositorio,
com no maximo as permissoes de uma politica que pertence ao root. Ele identifica quem pede
pelo uid que o kernel informa (`SO_PEERCRED`), recusa uid, repositorio ou permissao fora da
politica e registra cada pedido num log de auditoria sem tokens. Fora do ar, os agentes
ficam sem acesso de escrita: nada volta para a credencial do dono.

## 2. Protecoes do repositorio

| Fase | O que | Estado |
|---|---|---|
| 1 | Checks obrigatorios de `main` e `maint/**` so contam se produzidos pelo GitHub Actions (`integration_id` 15368); **todas** as tags (nao so `v*`) so podem ser criadas, movidas ou apagadas pelo papel de admin; nenhum bypass nos rulesets de branch | aplicada em 2026-12-09 |
| 2 | Uma aprovacao de *code owner* (o dono) em `main` e `maint/**`; aprovacao descartada a cada push; o ultimo push aprovado por quem nao o fez | depois da transicao dos PRs abertos (secao 6) |
| 3 | Releases imutaveis | depois da v0.5.5 e da mudanca que publica prereleases como rascunho antes de enviar os assets |

**O que a fase 1 nao resolve.** Num PR, os checks rodam a versao do workflow que o proprio PR
traz: um PR que altere `ci.yml` produz checks "verdes" vindos do GitHub Actions. Quem impede
que isso chegue a `main` e a revisao obrigatoria do dono (fase 2), que ve o diff do workflow. A
regra de ruleset *required workflows* (rodar o workflow de uma ref fixa) nao esta disponivel
para repositorios de conta pessoal (a API recusa).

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

## 6. Transicao dos pull requests abertos (antes da fase 2)

PRs abertos com a conta do dono nao podem ser aprovados pelo dono depois da fase 2. Nenhum e
"aprovado" por atalho: o dono mescla os PRs de seguranca depois de revisa-los, com as regras
atuais; os demais sao refeitos pela App na proxima atualizacao de cada um (fecha o PR antigo,
atualiza a branch com um commit normal, abre um PR novo da mesma branch com "Substitui #N";
commits, comentarios e o PR antigo continuam no historico). A fase 2 so e aplicada quando nao
restar PR aberto da conta do dono.

## 7. Rollback

| Mudanca | Como desfazer |
|---|---|
| Fases das protecoes | cada aplicacao grava o estado anterior dos rulesets; reaplicar esse estado |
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
3. Rulesets: PR e checks obrigatorios fixados ao GitHub Actions nas branches de release; todas
   as tags so para admin; fase 2 depois da transicao dos PRs daquele repositorio.
4. Se publica algo assinado: chaves so em environment `release` (dono revisor, sem bypass de
   admin, so tags `v*`), trava de release e `check_signing_secrets.py` copiados deste repositorio,
   actions fixadas por SHA, backup offline cifrado.
