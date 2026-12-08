use super::windows::*;
use std::path::PathBuf;

fn dir(s: &str) -> PathBuf {
    PathBuf::from(s)
}

fn por_usuario(d: &str) -> Instalacao {
    Instalacao {
        formato: Formato::Nsis,
        escopo: Escopo::PorUsuario,
        diretorio: dir(d),
        elevado: false,
        processo_em_uso: false,
    }
}

#[test]
fn instalacao_por_usuario_nao_pede_elevacao() {
    let i = por_usuario(r"C:\Users\Maria\AppData\Local\Garraia");
    let d = decidir(&i, None).expect("por usuario sem elevacao deve ser aceita");
    assert_eq!(
        d,
        Decisao::Instalar {
            escopo: Escopo::PorUsuario,
            requer_reboot: false
        }
    );
}

#[test]
fn instalacao_por_maquina_sem_elevacao_exige_elevacao() {
    let i = Instalacao {
        escopo: Escopo::PorMaquina,
        elevado: false,
        ..por_usuario(r"C:\Program Files\Garraia")
    };
    let d = decidir(&i, None).expect("decisao e sempre explicita");
    assert_eq!(
        d,
        Decisao::RequerElevacao {
            motivo: MotivoElevacao::PorMaquina
        }
    );
}

#[test]
fn instalacao_por_maquina_elevada_prossegue() {
    let i = Instalacao {
        formato: Formato::Msi,
        escopo: Escopo::PorMaquina,
        diretorio: dir(r"C:\Program Files\Garraia"),
        elevado: true,
        processo_em_uso: false,
    };
    let d = decidir(&i, None).expect("decisao e sempre explicita");
    assert_eq!(
        d,
        Decisao::Instalar {
            escopo: Escopo::PorMaquina,
            requer_reboot: false
        }
    );
}

#[test]
fn executavel_em_uso_agenda_reinicio_em_vez_de_falhar() {
    let i = Instalacao {
        processo_em_uso: true,
        elevado: true,
        ..por_usuario(r"C:\Users\Maria\AppData\Local\Garraia")
    };
    let d = decidir(&i, None).expect("decisao e sempre explicita");
    assert_eq!(
        d,
        Decisao::Instalar {
            escopo: Escopo::PorUsuario,
            requer_reboot: true
        }
    );
}

#[test]
fn caminho_relativo_e_recusado() {
    let i = por_usuario(r"Garraia\local");
    assert_eq!(decidir(&i, None), Err(ErroInstalacao::NaoAbsoluto));
}

#[test]
fn caminho_com_parent_e_recusado() {
    let i = por_usuario(r"C:\Users\Maria\..\Public\Garraia");
    assert_eq!(decidir(&i, None), Err(ErroInstalacao::NaoNormalizado));
}

#[test]
fn por_usuario_nao_pode_gravar_em_program_files() {
    let i = por_usuario(r"C:\Program Files\Garraia");
    assert_eq!(
        decidir(&i, None),
        Err(ErroInstalacao::DestinoDoSistema {
            motivo: MotivoElevacao::PorMaquina
        })
    );
}

#[test]
fn caminho_com_espacos_e_unicode_e_aceito() {
    let i = por_usuario(r"C:\Users\José\AppData\Local\Garráia Setup\bin");
    let d = decidir(&i, None).expect("espacos e unicode sao validos");
    assert_eq!(
        d,
        Decisao::Instalar {
            escopo: Escopo::PorUsuario,
            requer_reboot: false
        }
    );
}

#[test]
fn pulo_de_escopo_e_recusado_para_nao_misturar_destinos() {
    let i = Instalacao {
        formato: Formato::Msi,
        escopo: Escopo::PorMaquina,
        diretorio: dir(r"C:\Program Files\Garraia"),
        elevado: true,
        processo_em_uso: false,
    };
    let existente = InstalacaoExistente {
        escopo: Escopo::PorUsuario,
        diretorio: dir(r"C:\Users\Maria\AppData\Local\Garraia"),
    };
    assert_eq!(
        decidir(&i, Some(&existente)),
        Err(ErroInstalacao::EscopoDiferente {
            existente: Escopo::PorUsuario,
            pedido: Escopo::PorMaquina
        })
    );
}

#[test]
fn upgrade_no_mesmo_escopo_e_mesmo_diretorio_prossegue() {
    let i = Instalacao {
        formato: Formato::Msi,
        escopo: Escopo::PorMaquina,
        diretorio: dir(r"C:\Program Files\Garraia"),
        elevado: true,
        processo_em_uso: true,
    };
    let existente = InstalacaoExistente {
        escopo: Escopo::PorMaquina,
        diretorio: dir(r"C:\Program Files\Garraia"),
    };
    let d = decidir(&i, Some(&existente)).expect("upgrade valido");
    assert_eq!(
        d,
        Decisao::Instalar {
            escopo: Escopo::PorMaquina,
            requer_reboot: true
        }
    );
}

#[test]
fn upgrade_no_mesmo_escopo_com_instalacao_existente_prossegue() {
    let i = Instalacao {
        formato: Formato::Nsis,
        escopo: Escopo::PorUsuario,
        diretorio: dir(r"D:\Garraia"),
        elevado: false,
        processo_em_uso: false,
    };
    let existente = InstalacaoExistente {
        escopo: Escopo::PorUsuario,
        diretorio: dir(r"D:\Garraia"),
    };
    assert!(decidir(&i, Some(&existente)).is_ok());
}

#[test]
fn desinstalacao_preserva_dados_por_padrao() {
    let p = plano_remocao(false);
    assert!(p.remove_programa);
    assert!(p.remove_atalhos);
    assert!(!p.remove_dados);
}

#[test]
fn desinstalacao_so_apaga_dados_quando_pedido() {
    let p = plano_remocao(true);
    assert!(p.remove_dados);
    assert!(
        p.avisos.contains(&AvisoRemocao::DadosPerdidos),
        "apagar dados precisa vir com aviso explicito"
    );
}

#[test]
fn ambos_os_formatos_sao_aceitos_por_escopo_suportado() {
    assert!(formato_suporta_escopo(Formato::Msi, Escopo::PorMaquina));
    assert!(formato_suporta_escopo(Formato::Msi, Escopo::PorUsuario));
    assert!(formato_suporta_escopo(Formato::Nsis, Escopo::PorUsuario));
    assert!(formato_suporta_escopo(Formato::Nsis, Escopo::PorMaquina));
}
