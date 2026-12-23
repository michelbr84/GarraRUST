//! Pacotes gráficos Linux do Garra Setup (#2094, S11).
//!
//! A release publica `.deb`/AppImage do Desktop e um `.rpm` **da CLI**. O
//! Setup exige os três formatos gráficos, e o ponto que quebra uma instalação
//! não é empacotar: é deixar dois produtos disputando os mesmos arquivos, a
//! mesma porta e a mesma configuração. Este módulo responde, só com dados de
//! entrada, quem possui cada caminho, o que muda ao trocar de formato e o que
//! precisa existir no sistema antes de a interface dependente abrir.
//!
//! # Somente leitura
//!
//! Não executa `dpkg`, `rpm` nem lê arquivo: a lista de caminhos reivindicados
//! e as dependências observadas entram como dados. Quem consulta o sistema é a
//! casca.

/// Formato de pacote Linux endereçado pelo Setup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Alvo {
    Deb,
    Rpm,
    AppImage,
}

impl Alvo {
    /// Formatos exigidos pela entrega; o teste falha se algum sair da lista.
    pub const TODOS: [Alvo; 3] = [Alvo::Deb, Alvo::Rpm, Alvo::AppImage];
}

/// O que o pacote contém.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Formato {
    /// Binário de linha de comando (`garraia`).
    Cli,
    /// Aplicativo gráfico com o assistente do Setup.
    Desktop,
}

/// Um pacote só é "gráfico" quando empacota o Desktop.
///
/// O `.rpm` publicado hoje empacota a CLI; chamá-lo de Setup seria vender
/// outro produto com o mesmo nome.
pub fn pacote_grafico(_alvo: Alvo, formato: Formato) -> bool {
    formato == Formato::Desktop
}

/// Como o pacote se integra ao ambiente gráfico.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Integracao {
    /// Entrada de menu e ícone instalados pelo gerenciador.
    Automatica,
    /// Arquivo único: a UI precisa explicar onde ele está e como integrá-lo.
    Explicada,
}

pub fn integracao(alvo: Alvo) -> Integracao {
    match alvo {
        Alvo::Deb | Alvo::Rpm => Integracao::Automatica,
        Alvo::AppImage => Integracao::Explicada,
    }
}

/// Gerenciador que possui os arquivos instalados por este formato.
///
/// `None` significa "arquivo do usuário, sem gerenciador" — e nesse caso a
/// remoção/atualização é responsabilidade do usuário, não do pacote.
pub fn proprietario(alvo: Alvo) -> Option<&'static str> {
    match alvo {
        Alvo::Deb => Some("dpkg"),
        Alvo::Rpm => Some("rpm"),
        Alvo::AppImage => None,
    }
}

/// Veredito sobre os caminhos que o pacote gráfico quer ocupar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Conflito {
    /// Nenhum caminho pertence ao pacote de CLI.
    Nenhum,
    /// O caminho já é do pacote de CLI; instalar por cima é conflito.
    CaminhoDaCli { caminho: String },
    /// Caminho relativo ou com `.`/`..`: não dá para saber a quem pertence,
    /// então não dá para afirmar que está livre.
    CaminhoNaoNormalizado { caminho: String },
}

impl Conflito {
    /// A instalação deve ser recusada?
    pub fn deve_recusar(&self) -> bool {
        !matches!(self, Conflito::Nenhum)
    }
}

/// Caminhos que pertencem ao pacote de CLI e não podem ser tomados pelo
/// Setup: o binário, o alias `garra` instalado ao lado dele, e os diretórios
/// de biblioteca e de configuração.
const DA_CLI: [&[&str]; 4] = [
    &["usr", "bin", "garraia"],
    &["usr", "bin", "garra"],
    &["usr", "lib", "garraia"],
    &["etc", "garraia"],
];

/// Componentes de um caminho absoluto, ou `None` quando ele é relativo ou
/// contém `.`/`..`. Barra repetida não cria componente.
fn componentes(caminho: &str) -> Option<Vec<&str>> {
    let resto = caminho.strip_prefix('/')?;
    let partes: Vec<&str> = resto.split('/').filter(|c| !c.is_empty()).collect();
    if partes.iter().any(|c| *c == "." || *c == "..") {
        return None;
    }
    Some(partes)
}

/// O caminho é um dos caminhos da CLI, ou está dentro de um deles?
///
/// A comparação é por componente: comparar só o começo do texto faria
/// `/usr/bin/garraia-setup` casar com `/usr/bin/garraia`, recusando o caminho
/// legítimo do produto novo.
fn eh_da_cli(partes: &[&str]) -> bool {
    DA_CLI.iter().any(|dono| partes.starts_with(dono))
}

/// Confere os caminhos pretendidos contra a propriedade do pacote de CLI.
///
/// O primeiro caminho recusado é relatado (a lista completa, quando houver,
/// fica para a UI mostrar o que remover — aqui basta saber que é recusado).
/// Os caminhos são os que o pacote declara, absolutos; um caminho que não dá
/// para julgar é recusado, não liberado.
pub fn conflitos(_alvo: Alvo, caminhos: &[&str]) -> Conflito {
    for caminho in caminhos {
        match componentes(caminho) {
            None => {
                return Conflito::CaminhoNaoNormalizado {
                    caminho: (*caminho).to_string(),
                };
            }
            Some(partes) if eh_da_cli(&partes) => {
                return Conflito::CaminhoDaCli {
                    caminho: (*caminho).to_string(),
                };
            }
            Some(_) => {}
        }
    }
    Conflito::Nenhum
}

/// Trocar de formato com instalação anterior exige remover a anterior.
pub fn requer_remocao_previa(atual: Option<Alvo>, novo: Alvo) -> bool {
    match atual {
        None => false,
        Some(atual) => atual != novo,
    }
}

/// Peso de uma dependência nativa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Classe {
    /// Sem ela, a janela não abre (ou o AppImage não executa).
    Obrigatoria,
    /// Sem ela, um recurso degrada; a instalação segue.
    Opcional,
}

/// Dependência nativa declarada por um formato.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dependencia {
    pub nome: &'static str,
    pub classe: Classe,
    pub motivo: &'static str,
}

impl Dependencia {
    /// A ausência desta dependência impede abrir a interface?
    pub fn ausente_bloqueia(&self) -> bool {
        self.classe == Classe::Obrigatoria
    }
}

/// Dependências nativas que o formato precisa declarar.
///
/// A baseline mínima é a do runtime do Tauri 2 no Linux: WebKitGTK e GTK. O
/// AppImage as carrega no próprio bundle, mas continua precisando de `fuse`
/// para ser executado como imagem — e sem FUSE o arquivo simplesmente não
/// roda, então a UI não pode prometer "basta dar dois cliques".
pub fn dependencias(alvo: Alvo) -> Vec<Dependencia> {
    match alvo {
        Alvo::Deb => vec![
            Dependencia {
                nome: "libwebkit2gtk-4.1-0",
                classe: Classe::Obrigatoria,
                motivo: "runtime do Tauri (webview) no Debian/Ubuntu",
            },
            Dependencia {
                nome: "libgtk-3-0",
                classe: Classe::Obrigatoria,
                motivo: "janela do assistente",
            },
            Dependencia {
                nome: "libayatana-appindicator3-1",
                classe: Classe::Opcional,
                motivo: "icone na bandeja",
            },
        ],
        Alvo::Rpm => vec![
            Dependencia {
                nome: "webkit2gtk4.1",
                classe: Classe::Obrigatoria,
                motivo: "runtime do Tauri (webview) no Fedora/RHEL",
            },
            Dependencia {
                nome: "gtk3",
                classe: Classe::Obrigatoria,
                motivo: "janela do assistente",
            },
            Dependencia {
                nome: "libappindicator-gtk3",
                classe: Classe::Opcional,
                motivo: "icone na bandeja",
            },
        ],
        Alvo::AppImage => vec![
            Dependencia {
                nome: "fuse",
                classe: Classe::Obrigatoria,
                motivo: "AppImage precisa de FUSE para montar o proprio bundle",
            },
            Dependencia {
                nome: "libwebkit2gtk-4.1-0",
                classe: Classe::Obrigatoria,
                motivo: "runtime do Tauri (webview) fora do bundle",
            },
            Dependencia {
                nome: "xdg-utils",
                classe: Classe::Opcional,
                motivo: "abrir o navegador no login do Garra Cloud",
            },
        ],
    }
}

/// A arquitetura é anunciada como suportada hoje?
///
/// Só x86_64 tem build e teste próprios. Anunciar `aarch64` antes disso
/// promete um pacote que não existe para o usuário.
pub fn arquitetura_anunciada(arch: &str) -> bool {
    matches!(
        arch.trim().to_ascii_lowercase().as_str(),
        "x86_64" | "amd64" | "x64"
    )
}

/// Gerenciador de pacotes da máquina, lido pela casca (ex.: `/etc/os-release`).
///
/// O módulo não adivinha a distro: um `.deb` instalado à mão num Fedora não
/// transforma o `apt` em gerenciador do sistema. `Desconhecido` é o estado
/// honesto quando a leitura falhou — e nesse caso sobra só a alternativa que
/// não depende de gerenciador.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gerenciador {
    Apt,
    Dnf,
    Desconhecido,
}

/// Veredito do preparo de dependências nativas, ANTES de a interface abrir.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Preparo {
    /// Nenhuma obrigatória falta; opcionais ausentes só degradam recurso.
    Completo {
        opcionais_faltando: Vec<&'static str>,
    },
    /// Falta obrigatória: a UI não abre e mostra ao usuário o que resolver.
    /// `comando` é texto para o usuário rodar — a UI nunca executa `sudo`.
    Bloqueado {
        faltando: Vec<&'static str>,
        comando: String,
        alternativa: Option<&'static str>,
    },
}

/// Compara nome de pacote ignorando caixa e espaço em volta.
///
/// O casamento é exato depois da normalização: `libgtk-3-dev` não é
/// `libgtk-3-0`, e liberar a abertura por prefixo deixaria o usuário com uma
/// janela que não abre.
///
/// Única variante aceita: o sufixo `t64` da transição de `time_t` de 64 bits do
/// Debian 13/Ubuntu 24.04. `libgtk-3-0t64` declara `Provides: libgtk-3-0`, mas a
/// listagem do `dpkg-query` só traz o nome real.
fn presente(nome: &str, presentes: &[&str]) -> bool {
    let alvo = nome.trim().to_ascii_lowercase();
    presentes.iter().any(|p| {
        let p = p.trim().to_ascii_lowercase();
        p == alvo || p.strip_suffix("t64") == Some(alvo.as_str())
    })
}

/// Nome da dependência no gerenciador da máquina.
///
/// O `.deb` e o `.rpm` já declaram os nomes da própria família. O AppImage roda
/// nas duas e declara os do Debian: no `dnf` o WebKit tem outro nome.
fn nome_no_gerenciador(alvo: Alvo, nome: &'static str, gerenciador: Gerenciador) -> &'static str {
    match (alvo, gerenciador, nome) {
        (Alvo::AppImage, Gerenciador::Dnf, "libwebkit2gtk-4.1-0") => "webkit2gtk4.1",
        _ => nome,
    }
}

/// A dependência está instalada, com o nome próprio ou com um que a substitui?
///
/// O runtime do AppImage carrega `libfuse.so.2`: no Ubuntu 22.04+ ela vem de
/// `libfuse2` (`libfuse2t64` no 24.04) e no Fedora de `fuse-libs`, sem o pacote
/// `fuse`.
fn satisfeita(nome: &str, presentes: &[&str]) -> bool {
    presente(nome, presentes)
        || (nome == "fuse"
            && ["libfuse2", "fuse-libs"]
                .iter()
                .any(|lib| presente(lib, presentes)))
}

/// Monta o preparo: o que falta, o comando do gerenciador e a alternativa.
///
/// A ordem do relatório é a ordem da declaração em [`dependencias`], para o
/// texto não mudar entre duas leituras do mesmo sistema.
pub fn preparo(alvo: Alvo, presentes: &[&str], gerenciador: Gerenciador) -> Preparo {
    let deps = dependencias(alvo);
    let mut faltando = Vec::new();
    let mut opcionais_faltando = Vec::new();
    for dep in &deps {
        let nome = nome_no_gerenciador(alvo, dep.nome, gerenciador);
        if satisfeita(nome, presentes) {
            continue;
        }
        if dep.ausente_bloqueia() {
            faltando.push(nome);
        } else {
            opcionais_faltando.push(nome);
        }
    }

    if faltando.is_empty() {
        return Preparo::Completo { opcionais_faltando };
    }

    // AppImage sem FUSE não precisa de gerenciador: o runtime extrai o bundle
    // e roda. É a alternativa que mantém a promessa "abrir o assistente"
    // sem exigir `sudo` em distro que o usuário talvez nem tenha.
    let sem_fuse = alvo == Alvo::AppImage && faltando.contains(&"fuse");
    let sem_webkit = faltando
        .iter()
        .any(|n| n.to_ascii_lowercase().contains("webkit"));
    if sem_fuse && !sem_webkit {
        return Preparo::Bloqueado {
            faltando,
            comando: "APPIMAGE_EXTRACT_AND_RUN=1 ./garraia-desktop-linux-x86_64.AppImage"
                .to_string(),
            alternativa: Some("--appimage-extract-and-run"),
        };
    }

    // `fuse` nunca entra no comando: no Ubuntu 24.04 `fuse3` declara
    // `Breaks: fuse`, e instalar o antigo com `-y` remove `fuse3`, `gvfs-fuse` e
    // `xdg-desktop-portal`. A alternativa por extracao so aparece quando falta
    // apenas o FUSE: com o WebKit ausente ela abriria um assistente que falha.
    let lista = faltando
        .iter()
        .copied()
        .filter(|n| *n != "fuse")
        .collect::<Vec<_>>()
        .join(" ");
    let comando = match gerenciador {
        Gerenciador::Apt => format!("sudo apt-get install -y {lista}"),
        Gerenciador::Dnf => format!("sudo dnf install -y {lista}"),
        Gerenciador::Desconhecido => format!(
            "instale {lista} com o gerenciador da sua distribuicao \
             (Debian/Ubuntu: apt-get; Fedora/RHEL: dnf)"
        ),
    };
    Preparo::Bloqueado {
        faltando,
        comando,
        alternativa: None,
    }
}

/// Famílias cujo gerenciador é o `apt` (Debian e derivados).
const FAMILIA_APT: [&str; 8] = [
    "debian",
    "ubuntu",
    "linuxmint",
    "pop",
    "elementary",
    "zorin",
    "kali",
    "raspbian",
];

/// Famílias cujo gerenciador é o `dnf` (Fedora/RHEL e derivados).
///
/// Só entram as que **de fato** usam `dnf`. `centos` antigo, `opensuse`/`suse`
/// (zypper) e `amzn` (yum/dnf dependendo da versão) ficam de fora de propósito:
/// um comando errado é pior que o texto neutro, porque o usuário o copia.
const FAMILIA_DNF: [&str; 6] = ["fedora", "rhel", "centos", "rocky", "almalinux", "ol"];

/// Lê `ID`/`ID_LIKE` de um `/etc/os-release` e devolve o gerenciador.
///
/// O módulo não adivinha a distro: distro fora das famílias conhecidas, texto
/// vazio ou arquivo ilegível devolvem [`Gerenciador::Desconhecido`]. `ID` manda;
/// `ID_LIKE` só é consultado quando o `ID` não está em nenhuma família (é o
/// caso de derivados como Mint e Rocky).
pub fn gerenciador_do_os_release(texto: &str) -> Gerenciador {
    let mut id = String::new();
    let mut id_like = String::new();
    for linha in texto.lines() {
        let Some((chave, valor)) = linha.split_once('=') else {
            continue;
        };
        let valor = valor.trim().trim_matches('"').trim_matches('\'').trim();
        match chave.trim() {
            "ID" => id = valor.to_ascii_lowercase(),
            "ID_LIKE" => id_like = valor.to_ascii_lowercase(),
            _ => {}
        }
    }

    let classificar = |nome: &str| {
        if FAMILIA_APT.contains(&nome) {
            Some(Gerenciador::Apt)
        } else if FAMILIA_DNF.contains(&nome) {
            Some(Gerenciador::Dnf)
        } else {
            None
        }
    };

    if let Some(g) = classificar(id.as_str()) {
        return g;
    }
    // `ID_LIKE` pode listar mais de uma família ("ubuntu debian"); a primeira
    // reconhecida decide, na ordem em que o arquivo declara.
    for token in id_like.split_whitespace() {
        if let Some(g) = classificar(token) {
            return g;
        }
    }
    Gerenciador::Desconhecido
}

/// Converte a listagem do gerenciador em nomes de pacote presentes.
///
/// A fonte é uma saída **de um nome por linha, sem versão** — é o que a casca
/// obtém com `dpkg-query -W -f='${Package}\t${db:Status-Status}\n'` (só entra o
/// `installed`) ou `rpm -qa --qf '%{NAME}\n'`. Linha vazia é descartada e
/// repetição é removida preservando a ordem; nada é
/// inferido de linhas com versão colada (`nome-1.2.3`), porque [`presente`]
/// compara exato e liberar a abertura por prefixo abriria uma janela quebrada.
pub fn presentes_da_listagem(saida: &str) -> Vec<String> {
    let mut vistos: Vec<String> = Vec::new();
    for linha in saida.lines() {
        // Formato com status (`nome<TAB>status`, o do dpkg-query): só conta o
        // pacote em `installed`. Sem isso, uma entrada `config-files` — pacote
        // removido com resto de configuração, comum depois de um upgrade —
        // aparecia como instalada e liberava a abertura com o app quebrado.
        let (nome, status) = match linha.split_once('\t') {
            Some((nome, status)) => (nome.trim(), Some(status.trim())),
            None => (linha.trim(), None),
        };
        if nome.is_empty() {
            continue;
        }
        if status.is_some_and(|s| s != "installed") {
            continue;
        }
        if !vistos.iter().any(|v| v == nome) {
            vistos.push(nome.to_string());
        }
    }
    vistos
}

/// Preparo completo a partir das duas leituras do sistema.
///
/// Junta o que a casca consegue ler sem privilégio — conteúdo de
/// `/etc/os-release` e a listagem do gerenciador — na decisão de [`preparo`].
/// Continua sem executar nada: a UI mostra o comando, o usuário decide.
pub fn preparo_do_sistema(alvo: Alvo, os_release: &str, listagem: &str) -> Preparo {
    let gerenciador = gerenciador_do_os_release(os_release);
    let presentes = presentes_da_listagem(listagem);
    let refs: Vec<&str> = presentes.iter().map(String::as_str).collect();
    preparo(alvo, &refs, gerenciador)
}

/// Programa e argumentos que listam os pacotes instalados, um nome por linha.
///
/// O par viaja junto com o parser ([`presentes_da_listagem`]) porque é ele que
/// depende do formato: a casca só executa o que está aqui. O formato termina na
/// escape de nova linha — sem ela o gerenciador devolveria tudo numa linha só e
/// o parser leria um nome que não existe.
///
/// `Desconhecido` devolve `None`: não há comando declarado, e a casca não pode
/// inventar um (`zypper`/`pacman` não são anunciados nesta entrega).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ComandoDeListagem {
    pub programa: &'static str,
    pub argumentos: &'static [&'static str],
}

pub fn comando_de_listagem(gerenciador: Gerenciador) -> Option<ComandoDeListagem> {
    match gerenciador {
        Gerenciador::Apt => Some(ComandoDeListagem {
            programa: "dpkg-query",
            // `-W` sozinho lista toda entrada do status do dpkg, inclusive
            // `config-files` (pacote removido). O status viaja junto e
            // [`presentes_da_listagem`] descarta o que não está instalado.
            argumentos: &["-W", "-f=${Package}\\t${db:Status-Status}\\n"],
        }),
        Gerenciador::Dnf => Some(ComandoDeListagem {
            programa: "rpm",
            argumentos: &["-qa", "--qf", "%{NAME}\\n"],
        }),
        Gerenciador::Desconhecido => None,
    }
}
