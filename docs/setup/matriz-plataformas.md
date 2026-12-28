# Matriz de plataformas — Garra Setup (v0.6.0)

Publicada por [`#2084`](https://github.com/michelbr84/GarraRUST/issues/2084) (S01) **antes** dos PRs de
distribuição (S10–S12), como o critério exige: toda promessa de pacote tem de caber numa linha desta
tabela com o artefato e o teste correspondentes.

Cada linha traz **três estados possíveis**:

- **publicado** — o artefato sai numa release estável hoje e o nome do arquivo está em `docs/installation.md`.
- **testado** — existe job de CI que instala/atualiza esse artefato e falha alto quando quebra.
- **pendente** — ainda não existe artefato ou teste; é trabalho das issues S10–S12, não promessa desta matriz.

Este documento descreve o estado da `main`; é verificado por `scripts/setup/check_plataformas.py`, que
confere os nomes de job/artefato citados aqui contra os workflows reais.

## CLI (`garraia`, binário)

| SO | Arquitetura | Artefatos | Estado | Evidência |
| --- | --- | --- | --- | --- |
| Linux (glibc) | x86_64 | `garraia-linux-x86_64`, `.deb`, `.rpm`, `.AppImage` | publicado | `release.yml` jobs `build-linux-x86_64` e `package-linux` |
| Linux (glibc) | aarch64 | `garraia-linux-aarch64`, `.deb`, `.rpm` | publicado (best-effort) | `build-linux-arm64`; `package-linux` empacota `aarch64` só se o binário saiu |
| Windows | x86_64 | `garraia-windows-x86_64.exe`, instalador NSIS/MSI | publicado | `build-windows-x86_64`, `build-windows-installer` |
| Windows | aarch64 | `garraia-windows-aarch64.exe` | publicado (best-effort) | `build-windows-aarch64` |
| macOS | aarch64 (Apple Silicon) | `garraia-macos-aarch64` | publicado | `release.yml` job `build-macos-arm64` (artefato `garraia-macos-aarch64`) |
| macOS | x86_64 (Intel) | `garraia-macos-x86_64` | publicado | `release.yml` job `build-macos-x86_64` (cross-compilado em runner atual; `macos-13` aposentado) |
| Android (Termux) | aarch64 | `garraia-android-aarch64` | publicado | `build-android` (bionic, API 21+) |

## Desktop (`garraia-desktop` + sidecar `garraia`)

| SO | Arquitetura | Artefatos | Estado | Evidência |
| --- | --- | --- | --- | --- |
| Windows | x86_64 | `.msi` (WiX, `pt-BR`) + `.exe` NSIS | publicado, instalação/upgrade testados | `desktop.yml` `Build MSI + NSIS (windows-latest)`; `Update/Uninstall Windows (MSI v0.4.9 -> 0.4.10)` |
| Linux | x86_64 | `.deb` + `.AppImage` | publicado, smoke real | `Build Linux .deb + .rpm + AppImage (ubuntu-22.04)`; `Smoke Linux`, `Smoke real do AppImage do desktop`; o `.deb` publicado passa pela mesma instalação real no `release.yml` (`smoke-deb-dpkg-release`, Ubuntu 22.04/24.04), que bloqueia a publicação se falhar |
| Linux | x86_64 | `.rpm` | **instalado via `dnf` e aberto pelo `.desktop` numa sessão Xvfb (Fedora 44/45, container); execução numa máquina rpm real com sessão gráfica de pessoa pendente (S11/#2094)** | `Build Linux .deb + .rpm + AppImage (ubuntu-22.04)` gera o `.rpm` e confere o conteúdo (`rpm -qlp`); `Smoke Linux` extrai o payload (`scripts/ci/extract-rpm-payload.sh`) e roda `garraia whatsapp self-test` a partir da árvore extraída; `Smoke RPM (dnf instala, troca a CLI e remove, fedora 44/45)` instala num container limpo e, como usuário comum em Xvfb privado, confere que `/usr/share/applications/garraia-desktop.desktop` pertence ao pacote (`rpm -qf`), abre o app pelo `Exec=` e exige `/api/health` com a versão do pacote — sem deixar processo vivo ao fechar (PR #2381, head `4051e6e5`, jobs `pass`); o mesmo script roda no `release.yml` (`smoke-rpm-dnf-release`) sobre o artefato `garraia-desktop-linux` que é publicado, troca o `.rpm` da CLI publicado e confere que `~/.garraia` sobrevive, e falha bloqueia a publicação; instalação real anterior: `.rpm` do head `ed8570b9` em `fedora:41` limpo, `dnf install` rc 0 com o `Requires` (`libgtk-3`, `libwebkit2gtk-4.1`, `libayatana-appindicator3`) resolvido, 1889 arquivos, `ldd /usr/bin/garraia-desktop` sem `not found` e `whatsapp self-test` ok; falta a janela numa máquina rpm real com pessoa |
| macOS | aarch64 (Apple Silicon) | `garraia-desktop-macos-aarch64.dmg` | publicado, smoke real (a `v0.5.4` subiu o nome cru do bundler `garraia-desktop_0.5.4_aarch64.dmg`; nome estável a partir do próximo corte) | `build-macos-bundles` (`Build macOS .dmg (macos-latest)`); `smoke-macos` |
| macOS | x86_64 (Intel) | `garraia-desktop-macos-x86_64.dmg` | publicado (best-effort: o DMG Intel **não** consta nos assets da `v0.5.5`, corte da `maint/v0.5`, e o `release.yml` avisa “ships without the Intel desktop app” quando o job não entrega); instalação/upgrade em Mac físico **declarada fora de escopo pelo dono (22/12/2026)** — ver [evidência de CI que substitui o teste físico em macOS](#evidência-de-ci-que-substitui-o-teste-físico-em-macos) (S12/#2095) | `Build macOS Intel .dmg (macos-15-intel)` (`build-macos-intel-bundles`) gera `garraia-desktop-macos-x86_64.dmg` (82.398.943 bytes no head `316b0edd`), `Smoke macOS Intel` (`smoke-macos-intel`) monta o DMG em runner Intel, copia o `.app` para caminho **com espaço**, exige sidecar + `node` privado + `bridge-whatsapp/node_modules` e roda `whatsapp self-test --json` sem Node global (self_test=ok, node_origin=privado, node v24.22.1) |
| Windows | aarch64 | `.msi`/NSIS | **fora da promessa** | issue #2084: só entra quando houver artefato e teste próprio |
| Linux | aarch64 | `.deb`/`.AppImage`/`.rpm` | **fora da promessa** | idem |

## Dependências nativas por formato

O que precisa existir no sistema **antes** de a janela do assistente abrir. A tabela vem de
`crates/garraia-desktop-core/src/instalacao/pacotes_linux.rs` (`dependencias`), e a decisão do
que bloqueia fica no mesmo módulo (`preparo`), coberta por testes em qualquer host.

| Formato | Obrigatória (sem ela a janela não abre) | Opcional (degrada recurso) |
| --- | --- | --- |
| `.deb` | `libwebkit2gtk-4.1-0`, `libgtk-3-0` | `libayatana-appindicator3-1` (ícone na bandeja) |
| `.rpm` | `webkit2gtk4.1`, `gtk3` | `libappindicator-gtk3` (ícone na bandeja) |
| `.AppImage` | `fuse`, `libwebkit2gtk-4.1-0` | `xdg-utils` (abrir o navegador no login Cloud) |

Regras da decisão (`preparo`), todas com teste:

- Nome de pacote é comparado **exato** depois de normalizar caixa e espaço — `libgtk-3-dev` ou
  `libwebkit2gtk-4.1-0+extra` **não** contam como o runtime instalado.
- A ordem do relatório é a ordem da declaração, então duas leituras do mesmo sistema produzem o
  mesmo texto.
- Falta de obrigatória **bloqueia** a abertura e devolve um comando para o usuário rodar; a UI
  exibe o texto e **nunca executa `sudo`** (critério S02/#2085 mantém a elevação fora da UI).
- O gerenciador é dado de entrada (`Gerenciador`), lido da distro pela casca: `.deb` com `apt-get`,
  `.rpm` com `dnf`. Gerenciador desconhecido devolve texto neutro em vez de assumir uma distro.
  A tradução de `/etc/os-release` (campos `ID`/`ID_LIKE`) em `Gerenciador` e da listagem do
  gerenciador em nomes presentes já está no módulo (`gerenciador_do_os_release`,
  `presentes_da_listagem`, `preparo_do_sistema`), junto do par programa/argumentos da consulta
  (`comando_de_listagem`, com o formato de uma linha por pacote — `Desconhecido` não tem comando,
  então a casca não inventa `zypper`/`pacman`).
- A leitura do sistema (`instalacao::pacotes_sonda`) junta as duas entradas e devolve **medido**
  só quando mediu: `/etc/os-release` ilegível ou fora das famílias anunciadas, comando que não
  rodou/saiu diferente de zero/estourou o prazo de 10 s, ou listagem em branco viram
  `NaoMedido` com motivo próprio (`GerenciadorNaoIdentificado`, `ListagemFalhou`, `ListagemVazia`).
  Nenhum desses estados vira "faltam pacotes": mandar instalar o que já está instalado é pior que
  dizer que a leitura não concluiu. O programa e os argumentos vêm de `comando_de_listagem`, sem
  shell, sem interpolação de texto e sem `sudo`; sonda `#[ignore]` executa a consulta no host real
  e reprova coleta vazia.
- `.AppImage` sem FUSE não exige `sudo`: a alternativa `--appimage-extract-and-run`
  (`APPIMAGE_EXTRACT_AND_RUN=1`) abre o assistente sem montar o bundle. FUSE só bloqueia quando
  não há essa saída — e a UI precisa dizer as duas coisas.
  O comando sugerido nunca inclui `fuse`: no Ubuntu 24.04 `fuse3` declara `Breaks: fuse`, e
  `apt-get install -y fuse` removeria `fuse3`, `gvfs-fuse` e `xdg-desktop-portal`.

O comando IPC `setup_pacotes_preparo` já expõe a leitura à casca do Desktop, e a tela do Setup
tem o bloco **Dependências do pacote** (`ui/setup.html`, `ui/setup.js`): ela pede o formato ao
plano (`formato_pacote`, derivado do asset resolvido — DMG/MSI/NSIS/binário não têm preparo e
aparecem como "não se aplica") e desenha a vista `completo`/`bloqueado`/`nao_medido`. A tela
mostra o comando como texto e **não executa** nada: instalar pacote do sistema continua sendo
decisão da pessoa, no terminal. O teste `tests/setup-deps-pacotes.spec.ts` prova que
`nao_medido` não vira lista nem comando mesmo com payload preenchido, e que nenhum comando de
execução é chamado no clique.

## Pisos de sistema (versão mínima)


| Plataforma | Piso | Origem |
| --- | --- | --- |
| Linux | glibc ≥ 2.35 (Ubuntu 22.04+, Debian 12+) | `install.sh` `MIN_GLIBC="2.35"`; runners `ubuntu-22.04` — o binário linka contra o que existe no runner |
| Windows | Windows 10 1803+ com WebView2 | Tauri 2 usa WebView2 (evergreen); o app não embute motor próprio |
| macOS | macOS 13.5 (Ventura) | **Medido** em 24/12/2026 no DMG da release `garraia-desktop_0.5.5_aarch64.dmg` (sha256 conferido): o `Info.plist` desse artefato declara `LSMinimumSystemVersion = 10.13` — default do Tauri, não o piso real — enquanto o Node **v24.22.1** embutido em `Contents/Resources/node/bin/node` tem `LC_BUILD_VERSION` `minos 13.5.0` (o binário do app tem `minos 11.0.0`); o `BUILDING.md` do Node 24 confirma macOS ≥ 13.5 e binários compilados com `-mmacosx-version-min=13.5`. Desde este PR o bundle declara `bundle.macOS.minimumSystemVersion = "13.5"` (o instalador recusa macOS anterior em vez de abrir um app cujo sidecar não carrega) e o `check_plataformas.py` reprova quando esta linha e o bundle divergem (S12/#2095) |
| Android (Termux) | API 21+ (bionic) | `install.sh` baixa `garraia-android-aarch64` |

## Limites dos empacotadores

- **MSI/NSIS**: o diretório de programa é fixo do gerenciador (`Program Files`); o Setup não promete
  escolha arbitrária ali. Dados/configuração e modelos continuam escolhíveis.
- **`.deb`/`.rpm`**: caminhos fixos (`/usr/bin`, `/usr/lib/garraia-desktop`); o arquivo pertence ao dpkg/rpm.
  O updater Tauri **não** deve sobrescrever esses arquivos — atualização de pacote nativo passa pelo
  gerenciador (critério S02/#2085).
- **AppImage**: árvore autossuficiente; config/dados vivem fora do AppImage, então trocar a versão não
  perde configuração.
- **DMG**: `.app` sem `Installer`; instalação é copiar para `/Applications`. Sem notarização, o Gatekeeper
  pede confirmação manual — assinatura/notarização é decisão do dono e não faz parte da matriz.
- **Runner macOS**: `macos-latest` é arm64 (build/smoke Apple Silicon). O DMG Intel sai de
  `macos-15-intel` (`build-macos-intel-bundles`/`smoke-macos-intel`) — `macos-13`, o runner Intel
  anterior, foi aposentado pelo GitHub. O build Intel leva ~78–86 min; o teto de 120 min do job é
  margem para variação de runner, não para falha de código.
- **ARM64 desktop** (Windows e Linux): anunciado nos binários CLI, **não** no Desktop. A promessa do Setup
  segue o artefato, nunca a arquitetura do binário de CLI.

## Evidência de CI que substitui o teste físico em macOS

O dono decidiu em 22/12/2026 **não executar teste em Mac físico**. Para a v0.6.0 a promessa
macOS se apoia nestes jobs, e só neles (S12/#2095):

- `build-macos-bundles` (`macos-latest`, arm64) produz `garraia-desktop-macos-aarch64.dmg`;
  `build-macos-intel-bundles` (`macos-15-intel`) produz `garraia-desktop-macos-x86_64.dmg`.
- `smoke-macos` e `smoke-macos-intel` montam o DMG (`hdiutil attach`), copiam o `.app` para caminho
  com espaço, exigem sidecar, `node` privado, `bridge-whatsapp/node_modules` e
  `THIRD_PARTY_NOTICES.txt`, e rodam `whatsapp self-test --json` com `PATH` sem Node global,
  reprovando se `self_test != "ok"`, `node_origin != "privado"` ou faltar `baileys`/`pino`/`sharp`.
- `update-macos` (arm64, a partir do DMG publicado da v0.4.9) e `update-macos-intel` (x86_64, a
  partir do DMG 0.5.4 construído pelo CI, porque nenhuma release publicou DMG Intel até a v0.5.6)
  trocam o `.app` em `/Applications` pelo do run e exigem versão nova, `node` privado, config e
  sessão preservadas e recusa de DMG corrompido.
- Os dois smokes rodam em runner macOS real (não emulador), nas duas arquiteturas, no mesmo SHA
  dos artefatos que conferem.

O que esse conjunto **não** prova, e por isso não conta como cumprido:

- primeira abertura pelo Gatekeeper e o diálogo de app baixado — os workflows não têm assinatura
  Developer ID nem notarização hoje; sem elas o aceite macOS de S12/#2095 segue aberto e a
  credencial Apple é ação do dono;
- as etapas S03–S09 do assistente (idioma, provedores, canais, conversa ponta a ponta) numa
  máquina macOS;
- atualização a partir de uma release **publicada** no Intel (a origem do CI é um build de PR), o
  updater do próprio app, reboot e desinstalação em máquina real.

O risco residual dessa substituição entra, por SHA, no aceite do GO da tag — não nesta matriz e
não antecipa a aprovação do environment `release`.

## O que esta matriz não afirma

- Não promete instalação testada em máquina física de terceiro: os jobs provam instalação/atualização em
  runners do GitHub. A validação física dos testadores do dono continua sendo passo separado do S13/#2096.
- Não promete `.rpm` de desktop nem DMG Intel antes das issues S11/S12 correspondentes.
- Não declara suporte oficial de autenticação além do que a S06/#2089 entregar (Claude por API no plano atual).
