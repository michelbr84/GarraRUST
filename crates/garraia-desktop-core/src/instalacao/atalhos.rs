//! Atalho e inicialização automática do Garra Setup (#2085, S02).
//!
//! O plano ([`super::plano`]) inclui a etapa [`super::plano::Etapa::CriarAtalho`];
//! este módulo responde **onde** esse atalho nasce, **quem** precisa de
//! elevação e **quando** a escrita deve ser recusada porque o arquivo no
//! destino é de outro programa.
//!
//! # Regras
//!
//! 1. **O que o formato já entrega não se recria.** No macOS o `.app` é o
//!    atalho: criar `.lnk`/`.desktop` ali seria um artefato sem uso.
//! 2. **Não se adivinha diretório localizado.** A pasta "Área de Trabalho" tem
//!    nome traduzido e pode estar redirecionada (OneDrive, iCloud); o Setup não
//!    promete um caminho que não sabe resolver. A área de trabalho é recusada.
//! 3. **Elevação só no escopo do sistema.** Atalho e autostart de usuário
//!    escrevem em `$HOME`/`HKCU`; o escopo de sistema escreve em
//!    `/usr/share`, `/etc/xdg`, `/Library` ou `HKLM` e eleva.
//! 4. **Marcador de propriedade.** Todo arquivo de texto gerado leva
//!    [`MARCADOR`] (`.desktop` como chave, `.plist` como comentário XML),
//!    sempre **sozinho numa linha**. Sem essa linha, o destino é de outro dono
//!    e a escrita é recusada — nunca sobrescrever um atalho alheio que por
//!    acaso tem o mesmo nome, nem um que só cite a literal num valor. O que não
//!    é arquivo de texto (`.lnk`, valor `Run` do registro) não cabe em
//!    [`acao_de_escrita`]: ali a propriedade é do nome do valor/alvo, e quem
//!    compara é a casca.
//! 5. **Rótulo e caminho não escrevem estrutura.** Caractere de controle em
//!    qualquer dos dois é recusado, e cada formato escapa o que reserva
//!    (`Exec=` do `.desktop`, texto XML do `.plist`): um nome com quebra de
//!    linha não vira uma segunda chave `Exec=`.
//!
//! 6. **Inicialização se identifica.** A entrada de autostart passa
//!    [`ARGUMENTO_AUTOSTART`] nas três plataformas — o mesmo argumento que a
//!    casca já registra no plugin de autostart —, para o aplicativo distinguir
//!    login de abertura manual. A entrada de menu não passa.
//! 7. **Base absoluta.** `home` e `base_sistema` valem pela regra do alvo,
//!    como o executável: base relativa em escopo de sistema seria escrita
//!    elevada relativa ao diretório de trabalho da casca.
//!
//! Nada aqui cria arquivo, escreve no registro nem pede elevação: a decisão é
//! uma função pura e a casca executa. É o que permite testar as três
//! plataformas no CI de qualquer host.

use crate::locate::Platform;
use std::path::PathBuf;
use thiserror::Error;

/// Linha que identifica um arquivo gerado pelo Garra Setup.
pub const MARCADOR: &str = "X-Garra-Setup=1";

/// Argumento que a entrada de inicialização passa ao aplicativo.
pub const ARGUMENTO_AUTOSTART: &str = "--autostart";

/// Em nome de quem o atalho é criado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Escopo {
    /// Só o usuário atual (`$HOME`, `HKCU`).
    Usuario,
    /// Todos os usuários da máquina; exige elevação.
    Sistema,
}

/// Que tipo de entrada será criada.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tipo {
    /// Entrada no menu de aplicativos.
    Menu,
    /// Atalho na área de trabalho.
    AreaDeTrabalho,
    /// Entrada de inicialização automática com o login.
    Inicializacao,
}

/// Tudo o que a decisão precisa saber, já observado pela casca.
pub struct Pedido {
    pub platform: Platform,
    pub escopo: Escopo,
    pub tipo: Tipo,
    /// Rótulo exibido no menu.
    pub nome: String,
    /// Binário/aplicativo que o atalho abre.
    pub executavel: PathBuf,
    /// Diretório do usuário; a casca passa o real, o teste passa um fixture.
    pub home: PathBuf,
    /// Base de instalação do sistema (`/usr/share`, `ProgramData`).
    pub base_sistema: PathBuf,
}

/// Onde a entrada deve ser criada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Destino {
    /// Arquivo a escrever (`.desktop`, `.plist` ou `.lnk`).
    Arquivo(PathBuf),
    /// Chave de registro do Windows; o valor vai em [`Decisao::conteudo`].
    ChaveRegistro(String),
    /// O formato já entrega o atalho; nada a criar.
    Nenhum,
}

/// Decisão pronta para a casca executar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decisao {
    pub destino: Destino,
    /// Escrever este passo exige privilégio elevado.
    pub elevacao: bool,
    /// Conteúdo textual do arquivo/valor. `None` quando o formato é binário
    /// (atalho `.lnk`) ou quando não há nada a criar.
    pub conteudo: Option<String>,
}

/// Por que não há decisão.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum Erro {
    /// Sem caminho absoluto o atalho apontaria para o diretório de trabalho.
    #[error("executavel do atalho precisa ser absoluto")]
    ExecutavelNaoAbsoluto,
    /// Rótulo vazio geraria uma entrada sem nome no menu.
    #[error("nome do atalho nao pode ser vazio")]
    NomeVazio,
    /// Diretório traduzido/redirecionado: não se adivinha.
    #[error("area de trabalho nao e suportada: diretorio localizado")]
    AreaDeTrabalhoNaoSuportada,
    /// Quebra de linha (ou outro controle) no rótulo ou no caminho abriria
    /// uma linha nova no `.desktop`/`.plist` — conteúdo vira estrutura.
    #[error("nome e executavel do atalho nao podem ter caractere de controle")]
    CaractereDeControle,
    /// `home`/`base_sistema` relativo ou vazio: o destino dependeria do
    /// diretório de trabalho de quem executa — com elevação, no escopo de
    /// sistema.
    #[error("diretorio base do atalho precisa ser absoluto")]
    BaseNaoAbsoluta,
    /// O valor `Run` do Windows cita o caminho; uma aspa fecharia a citação e
    /// o resto viraria argumento da linha executada no login.
    #[error("executavel do atalho nao pode ter aspas no Windows")]
    AspasNoExecutavel,
    /// Alvo sem aplicativo desktop empacotado.
    #[error("plataforma sem atalho de aplicativo")]
    PlataformaSemAtalho,
}

/// Se `p` é absoluto **pelas regras do alvo**, não do host.
///
/// [`decidir`] é pura e testada nas três plataformas em qualquer host: usar
/// `Path::is_absolute()` do host reprovava todo caminho POSIX no CI do Windows
/// e aceitava caminho de unidade num atalho Linux. O alvo manda.
fn absoluto_para(platform: Platform, p: &std::path::Path) -> bool {
    let s = p.to_string_lossy();
    match platform {
        Platform::Windows => {
            let b = s.as_bytes();
            let com_unidade = b.len() >= 3
                && b[0].is_ascii_alphabetic()
                && b[1] == b':'
                && (b[2] == b'\\' || b[2] == b'/');
            com_unidade || s.starts_with("\\\\")
        }
        Platform::Linux | Platform::MacOs | Platform::Other => s.starts_with('/'),
    }
}

/// Decide onde criar a entrada.
pub fn decidir(p: &Pedido) -> Result<Decisao, Erro> {
    if p.nome.trim().is_empty() {
        return Err(Erro::NomeVazio);
    }
    if !absoluto_para(p.platform, &p.executavel) {
        return Err(Erro::ExecutavelNaoAbsoluto);
    }
    let elevacao = p.escopo == Escopo::Sistema;
    let exe = p.executavel.display().to_string();
    if p.nome.chars().chain(exe.chars()).any(char::is_control) {
        return Err(Erro::CaractereDeControle);
    }
    if p.platform == Platform::Windows && exe.contains('"') {
        return Err(Erro::AspasNoExecutavel);
    }
    // Só a base que a decisão realmente usa é exigida.
    let base = |dir: &PathBuf| -> Result<PathBuf, Erro> {
        if absoluto_para(p.platform, dir) {
            Ok(dir.clone())
        } else {
            Err(Erro::BaseNaoAbsoluta)
        }
    };

    match (p.platform, p.tipo) {
        (Platform::Other, _) => Err(Erro::PlataformaSemAtalho),

        // macOS: o bundle é o atalho; só a inicialização cria arquivo.
        (Platform::MacOs, Tipo::Menu) => Ok(Decisao {
            destino: Destino::Nenhum,
            elevacao: false,
            conteudo: None,
        }),
        (Platform::MacOs, Tipo::Inicializacao) => {
            let (caminho, elevacao) = match p.escopo {
                Escopo::Usuario => (base(&p.home)?.join("Library/LaunchAgents"), false),
                Escopo::Sistema => (PathBuf::from("/Library/LaunchDaemons"), true),
            };
            Ok(Decisao {
                destino: Destino::Arquivo(caminho.join("org.garra.setup.plist")),
                elevacao,
                conteudo: Some(plist(&exe, &[ARGUMENTO_AUTOSTART])),
            })
        }
        // Sem área de trabalho própria: o `.app` já é o item arrastável.
        (Platform::MacOs, Tipo::AreaDeTrabalho) => Ok(Decisao {
            destino: Destino::Nenhum,
            elevacao: false,
            conteudo: None,
        }),

        // Linux: .desktop em XDG (usuário) ou base do sistema.
        (Platform::Linux, Tipo::Menu) => {
            let dir = match p.escopo {
                Escopo::Usuario => base(&p.home)?.join(".local/share/applications"),
                Escopo::Sistema => base(&p.base_sistema)?.join("applications"),
            };
            Ok(Decisao {
                destino: Destino::Arquivo(dir.join(nome_arquivo(&p.nome, "desktop"))),
                elevacao,
                conteudo: Some(desktop(&p.nome, &exe, &[])),
            })
        }
        (Platform::Linux, Tipo::Inicializacao) => {
            let caminho = match p.escopo {
                Escopo::Usuario => base(&p.home)?
                    .join(".config/autostart")
                    .join(nome_arquivo(&p.nome, "desktop")),
                Escopo::Sistema => {
                    PathBuf::from("/etc/xdg/autostart").join(nome_arquivo(&p.nome, "desktop"))
                }
            };
            Ok(Decisao {
                destino: Destino::Arquivo(caminho),
                elevacao,
                conteudo: Some(desktop(&p.nome, &exe, &[ARGUMENTO_AUTOSTART])),
            })
        }
        (Platform::Linux, Tipo::AreaDeTrabalho) => Err(Erro::AreaDeTrabalhoNaoSuportada),

        // Windows: .lnk no Menu Iniciar; Run no registro para autostart.
        (Platform::Windows, Tipo::Menu) => {
            let dir = match p.escopo {
                Escopo::Usuario => {
                    base(&p.home)?.join("AppData/Roaming/Microsoft/Windows/Start Menu/Programs")
                }
                Escopo::Sistema => {
                    base(&p.base_sistema)?.join("Microsoft/Windows/Start Menu/Programs")
                }
            };
            Ok(Decisao {
                // .lnk é binário: a casca cria o link (COM), o marcador fica no
                // nome do alvo gravado, não em texto comparável aqui.
                destino: Destino::Arquivo(dir.join(nome_arquivo(&p.nome, "lnk"))),
                elevacao,
                conteudo: None,
            })
        }
        (Platform::Windows, Tipo::Inicializacao) => {
            let raiz = match p.escopo {
                Escopo::Usuario => "HKCU",
                Escopo::Sistema => "HKLM",
            };
            Ok(Decisao {
                destino: Destino::ChaveRegistro(format!(
                    r"{raiz}\Software\Microsoft\Windows\CurrentVersion\Run"
                )),
                elevacao,
                conteudo: Some(format!("\"{exe}\" {ARGUMENTO_AUTOSTART}")),
            })
        }
        (Platform::Windows, Tipo::AreaDeTrabalho) => Err(Erro::AreaDeTrabalhoNaoSuportada),
    }
}

/// O que fazer com o que já existe no destino.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Acao {
    /// Nada no destino: criar.
    Criar,
    /// Conteúdo nosso e diferente: reescrever.
    Atualizar,
    /// Conteúdo idêntico: não tocar (idempotência).
    Nada,
    /// Destino de outro dono: recusar em vez de sobrescrever.
    Recusar(Conflito),
}

/// Motivo da recusa de escrita.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Conflito {
    /// O arquivo existe mas não traz [`MARCADOR`].
    SemMarcador,
}

/// Compara o conteúdo existente com o novo e decide a escrita.
///
/// A comparação é textual e exata: só um arquivo **com** a linha do marcador
/// é considerado nosso (ver [`tem_marcador`]). Um arquivo nosso porém inválido (sem `Exec`, truncado)
/// continua nosso e é reescrito — o marcador é a prova de propriedade, não de
/// integridade.
pub fn acao_de_escrita(existente: Option<&str>, novo: &str) -> Acao {
    match existente {
        None => Acao::Criar,
        Some(atual) if atual == novo => Acao::Nada,
        Some(atual) if tem_marcador(atual) => Acao::Atualizar,
        Some(_) => Acao::Recusar(Conflito::SemMarcador),
    }
}

/// Se o texto traz o marcador **como linha inteira**, nas duas formas que este
/// módulo grava: a chave do `.desktop` e o comentário XML do `.plist`.
///
/// Substring não serve: um arquivo de outro programa com
/// `Comment=X-Garra-Setup=1`, ou que cite a literal em prosa, seria tomado por
/// nosso e sobrescrito.
fn tem_marcador(texto: &str) -> bool {
    texto.lines().map(str::trim).any(|linha| {
        linha == MARCADOR
            || linha
                .strip_prefix("<!--")
                .and_then(|l| l.strip_suffix("-->"))
                .is_some_and(|l| l.trim() == MARCADOR)
    })
}

/// Nome de arquivo derivado do rótulo, sem depender de transliteração.
fn nome_arquivo(nome: &str, extensao: &str) -> String {
    let mut limpo = String::with_capacity(nome.len());
    for c in nome.trim().chars() {
        if c.is_ascii_alphanumeric() {
            limpo.push(c.to_ascii_lowercase());
        } else if !limpo.ends_with('-') {
            limpo.push('-');
        }
    }
    let limpo = limpo.trim_matches('-');
    let base = if limpo.is_empty() { "garra" } else { limpo };
    format!("{base}.{extensao}")
}

/// Caminho como argumento de `Exec=`, pela Desktop Entry Specification:
/// argumento com caractere reservado vai entre aspas duplas, e dentro delas
/// `"`, `` ` ``, `$` e `\` levam barra invertida; `%` literal é sempre `%%`
/// (sozinho ele é código de campo, `%f`/`%u`).
///
/// Esta é só a camada de argumento; [`valor_desktop`] aplica por cima o
/// escape de valor do arquivo, e é a soma das duas que dá o `\\$` da
/// especificação.
fn exec_desktop(exe: &str) -> String {
    const RESERVADOS: &str = " \t\"'\\><~|&;$*?#()`";
    let precisa_de_aspas = exe.chars().any(|c| RESERVADOS.contains(c));
    let mut saida = String::with_capacity(exe.len() + 2);
    if precisa_de_aspas {
        saida.push('"');
    }
    for c in exe.chars() {
        match c {
            '%' => saida.push_str("%%"),
            '"' | '`' | '$' | '\\' if precisa_de_aspas => {
                saida.push('\\');
                saida.push(c);
            }
            _ => saida.push(c),
        }
    }
    if precisa_de_aspas {
        saida.push('"');
    }
    saida
}

/// Valor do tipo `string` de um `.desktop`: a barra invertida é o escape do
/// arquivo e é lida **antes** da regra de aspas do `Exec=`. Uma barra só
/// diante de `$`, `` ` `` ou `"` é sequência inválida, e o GLib descarta a
/// entrada inteira.
fn valor_desktop(s: &str) -> String {
    s.replace('\\', "\\\\")
}

/// Texto seguro dentro de um elemento XML.
fn texto_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// `argumentos` são constantes deste módulo, nunca entrada: cada um passa
/// pelo mesmo escape de argumento do executável e entra separado por espaço,
/// fora das aspas do caminho.
fn desktop(nome: &str, exe: &str, argumentos: &[&str]) -> String {
    let mut exec = exec_desktop(exe);
    for argumento in argumentos {
        exec.push(' ');
        exec.push_str(&exec_desktop(argumento));
    }
    format!(
        "[Desktop Entry]\nType=Application\nName={}\nExec={}\nTerminal=false\n{MARCADOR}\n",
        valor_desktop(nome),
        valor_desktop(&exec)
    )
}

fn plist(exe: &str, argumentos: &[&str]) -> String {
    let mut exe = texto_xml(exe);
    for argumento in argumentos {
        exe.push_str("</string><string>");
        exe.push_str(&texto_xml(argumento));
    }
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<!-- {MARCADOR} -->
<plist version="1.0">
<dict>
  <key>Label</key><string>org.garra.setup</string>
  <key>ProgramArguments</key>
  <array><string>{exe}</string></array>
  <key>RunAtLoad</key><true/>
</dict>
</plist>
"#
    )
}
