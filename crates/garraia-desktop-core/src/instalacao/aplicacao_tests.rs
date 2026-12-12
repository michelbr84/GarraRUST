//! Testes da aplicação do plano: o que roda, com qual privilégio, por origem
//! (#2085, S02).
//!
//! O critério que estes testes fixam é o de elevação: pedir senha de
//! administrador onde o formato não precisa (NSIS por usuário, AppImage, cópia
//! direta) ensina o usuário a digitar a senha sem ler, e prometer instalação
//! de usuário onde o gerenciador manda em `/usr` corrompe o dono dos arquivos.
//! Cada origem tem exatamente uma resposta, e pedir o escopo errado é recusa,
//! não degradação silenciosa.

use super::Origem;
use super::aplicacao::*;
use std::path::Path;

// Absoluto na plataforma em que o teste roda: no Windows `/tmp/...` nao tem
// unidade e `Path::is_absolute` o recusa, o que derrubaria todos os casos
// pelo motivo errado (`ArtefatoInvalido`) em vez de testar a origem.
#[cfg(not(windows))]
const ARTEFATO: &str = "/tmp/baixados/garraia_0.6.0_amd64.deb";
#[cfg(windows)]
const ARTEFATO: &str = r"C:\baixados\garraia_0.6.0_amd64.deb";

#[cfg(not(windows))]
const COM_ESPACO: &str = "/home/an a/Programas/Garra Setup/garraia.deb";
#[cfg(windows)]
const COM_ESPACO: &str = r"C:\Users\an a\Programas\Garra Setup\garraia.deb";

fn caminho() -> &'static Path {
    Path::new(ARTEFATO)
}

#[test]
fn deb_no_escopo_de_sistema_roda_dpkg_com_elevacao() {
    let acao = comando_de_instalacao(Origem::Deb, caminho(), Escopo::Sistema).expect("deb");
    match acao {
        Acao::Rodar {
            programa,
            argumentos,
            eleva,
        } => {
            assert_eq!(programa, "dpkg");
            assert_eq!(argumentos, vec!["-i", ARTEFATO]);
            assert!(eleva, "dpkg grava em /usr e precisa de elevacao");
        }
        outra => panic!("esperado Rodar, veio {outra:?}"),
    }
}

#[test]
fn deb_no_escopo_de_usuario_e_recusado_sem_mascarar() {
    let erro = comando_de_instalacao(Origem::Deb, caminho(), Escopo::Usuario)
        .expect_err("deb e por maquina: nao existe instalacao de usuario");
    assert!(
        matches!(erro, ErroAplicacao::EscopoSemSuporte { .. }),
        "{erro}"
    );
}

#[test]
fn rpm_no_escopo_de_sistema_roda_rpm_u_com_elevacao() {
    let acao = comando_de_instalacao(Origem::Rpm, caminho(), Escopo::Sistema).expect("rpm");
    match acao {
        Acao::Rodar {
            programa,
            argumentos,
            eleva,
        } => {
            assert_eq!(programa, "rpm");
            assert_eq!(argumentos, vec!["-U", ARTEFATO]);
            assert!(eleva);
        }
        outra => panic!("esperado Rodar, veio {outra:?}"),
    }
}

#[test]
fn msi_no_escopo_de_sistema_roda_msiexec_com_barra_de_progresso() {
    let acao = comando_de_instalacao(Origem::Msi, caminho(), Escopo::Sistema).expect("msi");
    match acao {
        Acao::Rodar {
            programa,
            argumentos,
            eleva,
        } => {
            assert_eq!(programa, "msiexec");
            assert_eq!(argumentos, vec!["/i", ARTEFATO, "/qb"]);
            assert!(eleva, "MSI por maquina escreve em Program Files");
        }
        outra => panic!("esperado Rodar, veio {outra:?}"),
    }
}

#[test]
fn nsis_por_usuario_roda_o_proprio_artefato_sem_elevacao() {
    let acao = comando_de_instalacao(Origem::Nsis, caminho(), Escopo::Usuario).expect("nsis");
    match acao {
        Acao::Rodar {
            programa,
            argumentos,
            eleva,
        } => {
            assert_eq!(
                programa, ARTEFATO,
                "o instalador NSIS e o proprio executavel"
            );
            assert_eq!(argumentos, vec!["/S"]);
            assert!(!eleva, "NSIS por usuario instala em %LOCALAPPDATA%");
        }
        outra => panic!("esperado Rodar, veio {outra:?}"),
    }
}

#[test]
fn nsis_no_escopo_de_sistema_tambem_funciona_e_continua_sem_elevacao_explicita() {
    // O NSIS por maquina eleva a si mesmo (UAC) quando precisa; aqui o pedido
    // de elevacao antecipado nao e nosso, para nao duplicar o prompt do UAC.
    let acao = comando_de_instalacao(Origem::Nsis, caminho(), Escopo::Sistema).expect("nsis");
    match acao {
        Acao::Rodar { eleva, .. } => assert!(!eleva),
        outra => panic!("esperado Rodar, veio {outra:?}"),
    }
}

#[test]
fn appimage_e_copia_executavel_e_nao_pede_elevacao() {
    let acao =
        comando_de_instalacao(Origem::AppImage, caminho(), Escopo::Usuario).expect("appimage");
    assert_eq!(acao, Acao::Copiar { executavel: true });
    assert!(!acao.eleva());
}

#[test]
fn appimage_no_escopo_de_sistema_e_recusado() {
    let erro = comando_de_instalacao(Origem::AppImage, caminho(), Escopo::Sistema)
        .expect_err("appimage nao instala em /usr");
    assert!(
        matches!(erro, ErroAplicacao::EscopoSemSuporte { .. }),
        "{erro}"
    );
}

#[test]
fn dmg_monta_a_imagem_sem_elevacao() {
    let acao = comando_de_instalacao(Origem::Dmg, caminho(), Escopo::Sistema).expect("dmg");
    match acao {
        Acao::Montar {
            programa,
            argumentos,
        } => {
            assert_eq!(programa, "hdiutil");
            assert_eq!(
                argumentos,
                vec!["attach", ARTEFATO, "-nobrowse", "-noautoopen"]
            );
            assert!(
                !Acao::Montar {
                    programa,
                    argumentos
                }
                .eleva(),
                "montar o DMG nao pede senha"
            );
        }
        outra => panic!("esperado Montar, veio {outra:?}"),
    }
}

#[test]
fn instalacao_direta_e_copia_executavel() {
    let acao = comando_de_instalacao(Origem::InstalacaoDireta, caminho(), Escopo::Usuario)
        .expect("direta");
    assert_eq!(acao, Acao::Copiar { executavel: true });
}

#[test]
fn origem_desconhecida_nao_vira_comando() {
    let erro = comando_de_instalacao(Origem::Desconhecida, caminho(), Escopo::Usuario)
        .expect_err("sem origem nao ha como escolher procedimento");
    assert!(matches!(erro, ErroAplicacao::OrigemDesconhecida), "{erro}");
}

#[test]
fn artefato_vazio_ou_relativo_e_recusado_antes_de_qualquer_decisao() {
    for ruim in [Path::new(""), Path::new("garraia.deb"), Path::new("/")] {
        let erro = comando_de_instalacao(Origem::Deb, ruim, Escopo::Sistema)
            .expect_err("artefato invalido precisa parar aqui");
        assert!(
            matches!(erro, ErroAplicacao::ArtefatoInvalido { .. }),
            "{erro:?}"
        );
    }
}

#[test]
fn espacos_e_unicode_no_caminho_nao_separam_argumentos() {
    // A casca executa argv, nao uma linha de shell: o caminho e um elemento so.
    let com_espaco = Path::new(COM_ESPACO);
    let acao = comando_de_instalacao(Origem::Deb, com_espaco, Escopo::Sistema).expect("deb");
    match acao {
        Acao::Rodar { argumentos, .. } => {
            assert_eq!(argumentos.len(), 2);
            assert_eq!(argumentos[1], COM_ESPACO);
        }
        outra => panic!("esperado Rodar, veio {outra:?}"),
    }
}

#[test]
fn somente_o_passo_que_precisa_pede_elevacao() {
    // Varredura: entre todas as combinacoes que existem, nenhuma de escopo de
    // usuario eleva, e as nativas por maquina elevam.
    let origens = [
        Origem::Deb,
        Origem::Rpm,
        Origem::Msi,
        Origem::Nsis,
        Origem::AppImage,
        Origem::Dmg,
        Origem::InstalacaoDireta,
    ];
    for origem in origens {
        for escopo in [Escopo::Usuario, Escopo::Sistema] {
            if let Ok(acao) = comando_de_instalacao(origem, caminho(), escopo) {
                if escopo == Escopo::Usuario {
                    assert!(
                        !acao.eleva(),
                        "{origem:?} em escopo de usuario pediu elevacao"
                    );
                }
                if origem == Origem::Deb || origem == Origem::Rpm || origem == Origem::Msi {
                    assert!(acao.eleva(), "{origem:?} por maquina precisa elevar");
                }
            }
        }
    }
}
