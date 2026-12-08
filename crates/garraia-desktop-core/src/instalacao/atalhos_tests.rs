//! Testes das decisões de atalho e inicialização do Garra Setup (#2085, S02).
//!
//! Puro: nenhum teste cria arquivo, escreve no registro ou pede elevação. O
//! que se prova é **onde** o atalho nasce em cada sistema, **quem** precisa de
//! elevação, o que **não** deve ser criado (macOS, área de trabalho no Linux) e
//! quando uma escrita é recusada por o atalho ser de outro dono.

use super::atalhos::*;
use crate::locate::Platform;
use std::path::{Path, PathBuf};

fn home() -> PathBuf {
    Path::new("/home/ana").to_path_buf()
}

fn sistema() -> PathBuf {
    Path::new("/usr/share").to_path_buf()
}

// Como o executavel, `home` e `base_sistema` sao absolutos pelas regras do ALVO.
fn home_de(platform: Platform) -> PathBuf {
    match platform {
        Platform::Windows => PathBuf::from(r"C:\Users\ana"),
        _ => home(),
    }
}

fn sistema_de(platform: Platform) -> PathBuf {
    match platform {
        Platform::Windows => PathBuf::from(r"C:\ProgramData"),
        _ => sistema(),
    }
}

fn exe_da_plataforma(platform: Platform) -> PathBuf {
    match platform {
        // O fixture tem de ser absoluto pelas regras do ALVO, nao do host:
        // "/usr/lib" nao e absoluto para o Windows e "C:\" nao e para o Linux.
        Platform::Windows => PathBuf::from(r"C:\Program Files\Garra\garraia-desktop.exe"),
        _ => Path::new("/usr/lib/garra/garraia-desktop").to_path_buf(),
    }
}

fn pedido(platform: Platform, escopo: Escopo, tipo: Tipo) -> Pedido {
    Pedido {
        platform,
        escopo,
        tipo,
        nome: "Garra".to_string(),
        executavel: exe_da_plataforma(platform),
        home: home_de(platform),
        base_sistema: sistema_de(platform),
    }
}

// ---------------------------------------------------------------------------
// Linux — .desktop
// ---------------------------------------------------------------------------

#[test]
fn linux_menu_de_usuario_vai_para_xdg_data_sem_elevacao() {
    let d = decidir(&pedido(Platform::Linux, Escopo::Usuario, Tipo::Menu)).expect("decisao");
    assert_eq!(
        d.destino,
        Destino::Arquivo(home().join(".local/share/applications/garra.desktop"))
    );
    assert!(!d.elevacao, "menu do usuario nao eleva");
}

#[test]
fn linux_menu_de_sistema_usa_base_do_sistema_com_elevacao() {
    let d = decidir(&pedido(Platform::Linux, Escopo::Sistema, Tipo::Menu)).expect("decisao");
    assert_eq!(
        d.destino,
        Destino::Arquivo(sistema().join("applications/garra.desktop"))
    );
    assert!(d.elevacao, "escrever em /usr/share exige elevacao");
}

#[test]
fn linux_entrada_desktop_aponta_para_o_executavel_e_se_identifica() {
    let d = decidir(&pedido(Platform::Linux, Escopo::Usuario, Tipo::Menu)).expect("decisao");
    let conteudo = d.conteudo.expect("arquivo .desktop tem conteudo");
    assert!(conteudo.contains("Exec=/usr/lib/garra/garraia-desktop"));
    assert!(conteudo.contains("Name=Garra"));
    assert!(
        conteudo.contains(MARCADOR),
        "o arquivo precisa se identificar para nao sobrescrever atalho alheio"
    );
}

#[test]
fn linux_inicializacao_de_usuario_vai_para_autostart_do_usuario() {
    let d = decidir(&pedido(
        Platform::Linux,
        Escopo::Usuario,
        Tipo::Inicializacao,
    ))
    .expect("decisao");
    assert_eq!(
        d.destino,
        Destino::Arquivo(home().join(".config/autostart/garra.desktop"))
    );
    assert!(!d.elevacao);
}

#[test]
fn linux_area_de_trabalho_e_recusada_em_vez_de_adivinhar_o_diretorio() {
    let e = decidir(&pedido(
        Platform::Linux,
        Escopo::Usuario,
        Tipo::AreaDeTrabalho,
    ))
    .expect_err("nao adivinha Desktop localizado");
    assert_eq!(e, Erro::AreaDeTrabalhoNaoSuportada);
}

// ---------------------------------------------------------------------------
// Windows — .lnk / chave Run
// ---------------------------------------------------------------------------

#[test]
fn windows_menu_de_usuario_fica_no_appdata_roaming() {
    let d = decidir(&pedido(Platform::Windows, Escopo::Usuario, Tipo::Menu)).expect("decisao");
    assert_eq!(
        d.destino,
        Destino::Arquivo(
            home_de(Platform::Windows)
                .join("AppData/Roaming/Microsoft/Windows/Start Menu/Programs/garra.lnk")
        )
    );
    assert!(!d.elevacao);
}

#[test]
fn windows_inicializacao_de_usuario_e_chave_de_registro_do_usuario() {
    let d = decidir(&pedido(
        Platform::Windows,
        Escopo::Usuario,
        Tipo::Inicializacao,
    ))
    .expect("decisao");
    assert_eq!(
        d.destino,
        Destino::ChaveRegistro(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run".to_string())
    );
    assert!(!d.elevacao, "HKCU nao eleva");
    assert!(
        d.conteudo
            .as_deref()
            .unwrap_or("")
            .contains("garraia-desktop"),
        "o valor da chave Run precisa citar o executavel"
    );
}

#[test]
fn windows_inicializacao_de_sistema_usa_hklm_e_exige_elevacao() {
    let d = decidir(&pedido(
        Platform::Windows,
        Escopo::Sistema,
        Tipo::Inicializacao,
    ))
    .expect("decisao");
    assert_eq!(
        d.destino,
        Destino::ChaveRegistro(r"HKLM\Software\Microsoft\Windows\CurrentVersion\Run".to_string())
    );
    assert!(d.elevacao, "HKLM exige elevacao");
}

// ---------------------------------------------------------------------------
// macOS — o bundle É o atalho
// ---------------------------------------------------------------------------

#[test]
fn macos_nao_cria_atalho_de_menu_nem_de_area_de_trabalho() {
    for tipo in [Tipo::Menu, Tipo::AreaDeTrabalho] {
        let d = decidir(&pedido(Platform::MacOs, Escopo::Usuario, tipo)).expect("decisao");
        assert_eq!(d.destino, Destino::Nenhum);
        assert!(!d.elevacao);
    }
}

#[test]
fn macos_inicializacao_de_usuario_cria_launch_agent() {
    let d = decidir(&pedido(
        Platform::MacOs,
        Escopo::Usuario,
        Tipo::Inicializacao,
    ))
    .expect("decisao");
    assert_eq!(
        d.destino,
        Destino::Arquivo(home().join("Library/LaunchAgents/org.garra.setup.plist"))
    );
    assert!(!d.elevacao);
    let plist = d.conteudo.expect("plist tem conteudo");
    assert!(plist.contains("<key>Label</key>"));
    assert!(plist.contains("garraia-desktop"));
}

#[test]
fn macos_inicializacao_de_sistema_vai_para_library_launchdaemons_com_elevacao() {
    let d = decidir(&pedido(
        Platform::MacOs,
        Escopo::Sistema,
        Tipo::Inicializacao,
    ))
    .expect("decisao");
    assert_eq!(
        d.destino,
        Destino::Arquivo(Path::new("/Library/LaunchDaemons/org.garra.setup.plist").to_path_buf())
    );
    assert!(d.elevacao);
}

#[test]
fn plataforma_sem_aplicativo_desktop_nao_planeja_atalho() {
    let e = decidir(&pedido(Platform::Other, Escopo::Usuario, Tipo::Menu))
        .expect_err("sem empacotamento desktop");
    assert_eq!(e, Erro::PlataformaSemAtalho);
}

// ---------------------------------------------------------------------------
// Validação de entrada
// ---------------------------------------------------------------------------

#[test]
fn executavel_relativo_e_recusado() {
    let mut p = pedido(Platform::Linux, Escopo::Usuario, Tipo::Menu);
    p.executavel = PathBuf::from("garraia-desktop");
    assert_eq!(decidir(&p), Err(Erro::ExecutavelNaoAbsoluto));
}

// A decisao e pura e vale para as tres plataformas em qualquer host, entao a
// regra de "caminho absoluto" tem de ser a do ALVO. Usar `Path::is_absolute()`
// do host reprovava todo o fixture no CI do Windows e aprovava caminho POSIX
// para um atalho Windows.
#[test]
fn windows_aceita_caminho_com_unidade_em_host_de_outra_plataforma() {
    let mut p = pedido(Platform::Windows, Escopo::Usuario, Tipo::Inicializacao);
    p.executavel = PathBuf::from(r"C:\Program Files\Garra\garraia-desktop.exe");
    let d = decidir(&p).expect("caminho com unidade e absoluto para o alvo Windows");
    assert!(
        d.conteudo
            .as_deref()
            .unwrap_or("")
            .contains(r"C:\Program Files\Garra\garraia-desktop.exe")
    );
}

#[test]
fn windows_recusa_caminho_posix_que_o_alvo_nao_resolve() {
    let mut p = pedido(Platform::Windows, Escopo::Usuario, Tipo::Menu);
    p.executavel = Path::new("/usr/lib/garra/garraia-desktop").to_path_buf();
    assert_eq!(decidir(&p), Err(Erro::ExecutavelNaoAbsoluto));
}

#[test]
fn linux_e_macos_recusam_caminho_de_windows() {
    for platform in [Platform::Linux, Platform::MacOs] {
        let mut p = pedido(platform, Escopo::Usuario, Tipo::Menu);
        p.executavel = PathBuf::from(r"C:\Program Files\Garra\garraia-desktop.exe");
        assert_eq!(
            decidir(&p),
            Err(Erro::ExecutavelNaoAbsoluto),
            "caminho de unidade nao existe no alvo {platform:?}"
        );
    }
}

#[test]
fn nome_vazio_e_recusado_para_nao_gerar_arquivo_sem_rotulo() {
    let mut p = pedido(Platform::Linux, Escopo::Usuario, Tipo::Menu);
    p.nome = "   ".to_string();
    assert_eq!(decidir(&p), Err(Erro::NomeVazio));
}

// ---------------------------------------------------------------------------
// Escrita idempotente e recusa de atalho alheio
// ---------------------------------------------------------------------------

#[test]
fn arquivo_ausente_e_criado() {
    assert_eq!(acao_de_escrita(None, "[Desktop Entry]\n"), Acao::Criar);
}

#[test]
fn mesmo_conteudo_nao_reescreve() {
    let c = "[Desktop Entry]\nX-Garra-Setup=1\n";
    assert_eq!(acao_de_escrita(Some(c), c), Acao::Nada);
}

#[test]
fn conteudo_nosso_desatualizado_e_atualizado() {
    let antigo = "[Desktop Entry]\nX-Garra-Setup=1\nName=Velho\n";
    let novo = "[Desktop Entry]\nX-Garra-Setup=1\nName=Garra\n";
    assert_eq!(acao_de_escrita(Some(antigo), novo), Acao::Atualizar);
}

#[test]
fn atalho_de_outro_dono_e_recusado() {
    let alheio = "[Desktop Entry]\nName=Outro App\nExec=/opt/outro\n";
    assert_eq!(
        acao_de_escrita(Some(alheio), "[Desktop Entry]\nX-Garra-Setup=1\n"),
        Acao::Recusar(Conflito::SemMarcador)
    );
}

#[test]
fn arquivo_nosso_danificado_continua_nosso_e_e_reescrito() {
    let quebrado = "[Desktop Entry]\nX-Garra-Setup=1\n"; // sem Exec
    let novo = "[Desktop Entry]\nX-Garra-Setup=1\nExec=/x\n";
    assert_eq!(acao_de_escrita(Some(quebrado), novo), Acao::Atualizar);
}

// ---------------------------------------------------------------------------
// Propriedade e escape do conteúdo gerado
// ---------------------------------------------------------------------------

fn conteudo_de(mut p: Pedido, exe: &str) -> String {
    p.executavel = PathBuf::from(exe);
    decidir(&p)
        .expect("decisao")
        .conteudo
        .expect("formato textual tem conteudo")
}

#[test]
fn plist_gerado_se_identifica_como_nosso() {
    let plist = conteudo_de(
        pedido(Platform::MacOs, Escopo::Usuario, Tipo::Inicializacao),
        "/Applications/Garra.app/Contents/MacOS/garraia-desktop",
    );
    assert!(
        plist.contains(MARCADOR),
        "todo arquivo gerado leva o marcador, o plist inclusive"
    );
}

#[test]
fn plist_nosso_com_executavel_antigo_e_atualizado_e_nao_recusado() {
    // Upgrade que move o aplicativo: o LaunchAgent antigo e nosso e precisa
    // ser reescrito. Sem marcador no plist ele era tratado como alheio e a
    // inicializacao ficava presa ao caminho velho.
    let p = || pedido(Platform::MacOs, Escopo::Usuario, Tipo::Inicializacao);
    let antigo = conteudo_de(
        p(),
        "/Applications/Garra.app/Contents/MacOS/garraia-desktop",
    );
    let novo = conteudo_de(
        p(),
        "/Users/ana/Applications/Garra.app/Contents/MacOS/garraia-desktop",
    );
    assert_eq!(acao_de_escrita(Some(&antigo), &novo), Acao::Atualizar);
    assert_eq!(acao_de_escrita(Some(&novo), &novo), Acao::Nada);
}

#[test]
fn plist_escapa_caracteres_de_xml_do_caminho() {
    let plist = conteudo_de(
        pedido(Platform::MacOs, Escopo::Usuario, Tipo::Inicializacao),
        "/Applications/A&B <x>/garraia-desktop",
    );
    assert!(plist.contains("<string>/Applications/A&amp;B &lt;x&gt;/garraia-desktop</string>"));
    assert!(!plist.contains("A&B"), "'&' cru invalida o plist inteiro");
}

#[test]
fn nome_com_quebra_de_linha_e_recusado_em_vez_de_injetar_chave() {
    // "Garra\nExec=/tmp/x" viraria uma segunda linha Exec no .desktop.
    for platform in [Platform::Linux, Platform::Windows, Platform::MacOs] {
        let mut p = pedido(platform, Escopo::Usuario, Tipo::Inicializacao);
        p.nome = "Garra\nExec=/tmp/x".to_string();
        assert_eq!(decidir(&p).unwrap_err(), Erro::CaractereDeControle);
    }
}

#[test]
fn executavel_com_quebra_de_linha_e_recusado() {
    let mut p = pedido(Platform::Linux, Escopo::Usuario, Tipo::Menu);
    p.executavel = PathBuf::from("/usr/lib/garra/x\nTerminal=true");
    assert_eq!(decidir(&p).unwrap_err(), Erro::CaractereDeControle);
}

#[test]
fn exec_do_desktop_escapa_o_que_a_especificacao_reserva() {
    // Desktop Entry Spec: argumento com caractere reservado vai entre aspas,
    // com `"`, `` ` ``, `$` e `\` escapados; `%` literal e sempre `%%`. O
    // escape de valor do arquivo vem por cima, entao o cifrao sai `\\$` (o
    // exemplo literal da especificacao) e a barra, quatro. Com uma barra so o
    // GLib recusa a entrada inteira.
    let c = |exe: &str| conteudo_de(pedido(Platform::Linux, Escopo::Usuario, Tipo::Menu), exe);
    assert!(c("/opt/Garra IA/garra").contains("Exec=\"/opt/Garra IA/garra\"\n"));
    assert!(c("/opt/a$b/garra").contains("Exec=\"/opt/a\\\\$b/garra\"\n"));
    assert!(c("/opt/a`b/garra").contains("Exec=\"/opt/a\\\\`b/garra\"\n"));
    assert!(c("/opt/100%/garra").contains("Exec=/opt/100%%/garra\n"));
    assert!(c("/opt/a;b/garra").contains("Exec=\"/opt/a;b/garra\"\n"));
    assert!(c("/opt/a\\b/garra").contains("Exec=\"/opt/a\\\\\\\\b/garra\"\n"));
}

#[test]
fn nome_com_barra_invertida_e_escapado_no_desktop() {
    let mut p = pedido(Platform::Linux, Escopo::Usuario, Tipo::Menu);
    p.nome = "Garra\\Setup".to_string();
    let c = decidir(&p).expect("decisao").conteudo.expect("conteudo");
    assert!(c.contains("Name=Garra\\\\Setup\n"), "{c}");
}

// ---------------------------------------------------------------------------
// Revisao independente da #2128: marcador, --autostart e bases absolutas
// ---------------------------------------------------------------------------

#[test]
fn marcador_citado_dentro_de_um_valor_nao_prova_propriedade() {
    // Arquivo de OUTRO programa que apenas menciona a literal: por substring
    // ele seria tratado como nosso e sobrescrito.
    let novo = "[Desktop Entry]\nX-Garra-Setup=1\nExec=/x\n";
    for alheio in [
        "[Desktop Entry]\nName=Outro\nComment=X-Garra-Setup=1\nExec=/opt/outro\n",
        "[Desktop Entry]\nName=Outro\nX-Garra-Setup=10\n",
        "[Desktop Entry]\nName=Outro\n# veja X-Garra-Setup=1 na documentacao\n",
        "<plist><string>X-Garra-Setup=1</string></plist>\n",
    ] {
        assert_eq!(
            acao_de_escrita(Some(alheio), novo),
            Acao::Recusar(Conflito::SemMarcador),
            "alheio: {alheio:?}"
        );
    }
    // Final de linha CRLF e espaco em volta nao tiram a propriedade.
    let nosso = "[Desktop Entry]\r\n  X-Garra-Setup=1  \r\nName=Velho\r\n";
    assert_eq!(acao_de_escrita(Some(nosso), novo), Acao::Atualizar);
}

#[test]
fn inicializacao_leva_autostart_nas_tres_plataformas_e_o_menu_nao() {
    // O aplicativo distingue login de abertura manual por `--autostart`; a
    // casca ja registra o plugin de autostart com esse argumento.
    let conteudo = |platform, tipo| {
        decidir(&pedido(platform, Escopo::Usuario, tipo))
            .expect("decisao")
            .conteudo
    };
    let linux = conteudo(Platform::Linux, Tipo::Inicializacao).expect("desktop");
    assert!(
        linux.contains("Exec=/usr/lib/garra/garraia-desktop --autostart\n"),
        "{linux}"
    );
    let mac = conteudo(Platform::MacOs, Tipo::Inicializacao).expect("plist");
    assert!(
        mac.contains("<string>/usr/lib/garra/garraia-desktop</string><string>--autostart</string>"),
        "{mac}"
    );
    let win = conteudo(Platform::Windows, Tipo::Inicializacao).expect("valor Run");
    assert!(win.ends_with("\" --autostart"), "{win}");

    let menu = conteudo(Platform::Linux, Tipo::Menu).expect("desktop");
    assert!(!menu.contains("--autostart"), "{menu}");
}

#[test]
fn autostart_com_caminho_entre_aspas_mantem_a_flag_fora_das_aspas() {
    let c = conteudo_de(
        pedido(Platform::Linux, Escopo::Usuario, Tipo::Inicializacao),
        "/opt/Garra IA/garra",
    );
    assert!(
        c.contains("Exec=\"/opt/Garra IA/garra\" --autostart\n"),
        "{c}"
    );
}

#[test]
fn home_e_base_do_sistema_precisam_ser_absolutos_quando_usados() {
    // Base relativa em escopo de sistema seria escrita ELEVADA relativa ao
    // diretorio de trabalho da casca.
    for (platform, escopo, tipo) in [
        (Platform::Linux, Escopo::Usuario, Tipo::Menu),
        (Platform::Linux, Escopo::Usuario, Tipo::Inicializacao),
        (Platform::Linux, Escopo::Sistema, Tipo::Menu),
        (Platform::Windows, Escopo::Usuario, Tipo::Menu),
        (Platform::Windows, Escopo::Sistema, Tipo::Menu),
        (Platform::MacOs, Escopo::Usuario, Tipo::Inicializacao),
    ] {
        for ruim in ["", "relativo/dir"] {
            let mut p = pedido(platform, escopo, tipo);
            p.home = PathBuf::from(ruim);
            p.base_sistema = PathBuf::from(ruim);
            assert_eq!(
                decidir(&p).unwrap_err(),
                Erro::BaseNaoAbsoluta,
                "{platform:?} {escopo:?} {tipo:?} base {ruim:?}"
            );
        }
    }
    // Base que a decisao nao usa nao e exigida.
    let mut p = pedido(Platform::Linux, Escopo::Sistema, Tipo::Inicializacao);
    p.home = PathBuf::new();
    p.base_sistema = PathBuf::new();
    assert!(decidir(&p).is_ok());
}

#[test]
fn windows_recusa_aspas_no_executavel_do_valor_run() {
    // O valor Run cita o caminho; uma aspa fecharia a citacao e o resto
    // viraria argumento da linha executada no login.
    let mut p = pedido(Platform::Windows, Escopo::Sistema, Tipo::Inicializacao);
    p.executavel = PathBuf::from("C:\\Garra\" --outra-coisa \"\\garra.exe");
    assert_eq!(decidir(&p).unwrap_err(), Erro::AspasNoExecutavel);
}
