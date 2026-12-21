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
fn presente(nome: &str, presentes: &[&str]) -> bool {
    let alvo = nome.trim().to_ascii_lowercase();
    presentes
        .iter()
        .any(|p| p.trim().to_ascii_lowercase() == alvo)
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
        if presente(dep.nome, presentes) {
            continue;
        }
        if dep.ausente_bloqueia() {
            faltando.push(dep.nome);
        } else {
            opcionais_faltando.push(dep.nome);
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

    let lista = faltando.join(" ");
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
