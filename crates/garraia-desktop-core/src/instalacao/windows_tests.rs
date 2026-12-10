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
        diretorios_sistema: Vec::new(),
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
        diretorios_sistema: Vec::new(),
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
        diretorios_sistema: Vec::new(),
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
        diretorios_sistema: Vec::new(),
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
        diretorios_sistema: Vec::new(),
        elevado: false,
        processo_em_uso: false,
    };
    let existente = InstalacaoExistente {
        escopo: Escopo::PorUsuario,
        diretorio: dir(r"D:\Garraia"),
    };
    assert_eq!(
        decidir(&i, Some(&existente)),
        Ok(Decisao::Instalar {
            escopo: Escopo::PorUsuario,
            requer_reboot: false
        })
    );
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

const DESTINO_DO_SISTEMA: Result<Decisao, ErroInstalacao> = Err(ErroInstalacao::DestinoDoSistema {
    motivo: MotivoElevacao::PorMaquina,
});

const ACEITO: Result<Decisao, ErroInstalacao> = Ok(Decisao::Instalar {
    escopo: Escopo::PorUsuario,
    requer_reboot: false,
});

#[test]
fn por_usuario_e_recusado_em_toda_grafia_de_diretorio_do_sistema() {
    for caminho in [
        r"C:\Program Files",
        r"C:\Program Files\Garraia",
        r"c:\program files\garraia",
        r"C:/Program Files/Garraia",
        r"C:\Program Files (x86)\Garraia",
        r"C:\ProgramData\Garraia",
        r"C:\Windows\Garraia",
        r"C:\Program Files (Arm)\Garraia",
        // Windows fora de C:.
        r"D:\Program Files\Garraia",
        r"D:\ProgramData\Garraia",
        // Prefixos de dispositivo.
        r"\\?\C:\Program Files\Garraia",
        r"\\.\C:\Program Files\Garraia",
        // Separador repetido.
        r"C:\\Program Files\Garraia",
        r"C:\Program Files\\Garraia",
        // Nome curto 8.3.
        r"C:\PROGRA~1\Garraia",
        r"C:\progra~2\Garraia",
        // O Windows ignora ponto e espaco no fim do nome.
        r"C:\Program Files.\Garraia",
        r"C:\Program Files \Garraia",
        // Compartilhamento administrativo e o mesmo disco por outro nome.
        r"\\localhost\C$\Program Files\Garraia",
        r"\\?\UNC\localhost\C$\Program Files\Garraia",
        r"\\127.0.0.1\d$\ProgramData\Garraia",
        // Juncao NT para %ProgramData%.
        r"C:\Users\All Users\Garraia",
        // Letra que o NTFS sobe para ASCII.
        "C:\\Program F\u{131}les\\Garraia",
    ] {
        assert_eq!(
            decidir(&por_usuario(caminho), None),
            DESTINO_DO_SISTEMA,
            "{caminho} e diretorio do sistema"
        );
    }
}

#[test]
fn vizinho_de_nome_parecido_nao_e_diretorio_do_sistema() {
    for caminho in [
        r"C:\ProgramData2\Garraia",
        r"C:\Program Files Extra\Garraia",
        r"C:\Programas\Garraia",
        r"C:\Users\Maria\Program Files\Garraia",
        r"C:\Users\j.silva\AppData\Local\Programs\Garraia\v1.0",
        r"\\?\C:\Users\Maria\AppData\Local\Garraia",
        r"\\servidor\share\Garraia",
        r"\\?\UNC\servidor\share\Garraia",
        // Nome que so comeca como o 8.3, sem digito depois do til.
        r"C:\Progra~dores\Garraia",
        r"\\servidor\c$x\Garraia",
    ] {
        assert_eq!(
            decidir(&por_usuario(caminho), None),
            ACEITO,
            "{caminho} nao e diretorio do sistema"
        );
    }
}

#[test]
fn diretorio_do_sistema_observado_pela_casca_e_recusado() {
    let i = Instalacao {
        diretorios_sistema: vec![dir(r"E:\Aplicativos"), dir(r"\\srv\apps\sistema")],
        ..por_usuario(r"e:\aplicativos\Garraia")
    };
    assert_eq!(decidir(&i, None), DESTINO_DO_SISTEMA);

    let unc = Instalacao {
        diretorio: dir(r"\\SRV\apps\sistema\Garraia"),
        ..i.clone()
    };
    assert_eq!(decidir(&unc, None), DESTINO_DO_SISTEMA);

    // Mesmo nome em outra unidade, ou vizinho de nome mais longo, passa.
    for caminho in [r"F:\Aplicativos\Garraia", r"E:\Aplicativos2\Garraia"] {
        let fora = Instalacao {
            diretorio: dir(caminho),
            ..i.clone()
        };
        assert_eq!(decidir(&fora, None), ACEITO, "{caminho}");
    }
}

#[test]
fn diretorio_observado_invalido_nao_recusa_nem_libera_nada() {
    let i = Instalacao {
        diretorios_sistema: vec![dir("relativo"), dir(r"C:\"), dir("")],
        ..por_usuario(r"C:\Users\Maria\AppData\Local\Garraia")
    };
    assert_eq!(decidir(&i, None), ACEITO);
}

#[test]
fn componente_ponto_e_recusado_como_nao_normalizado() {
    for caminho in [
        r"C:\.\Program Files\Garraia",
        r"C:\Users\Maria\.\Garraia",
        r"C:\Users\..\Program Files\Garraia",
        r"C:\Users\ . \Garraia",
        r"C:\Program Files::$INDEX_ALLOCATION\Garraia",
        r"C:\Users\Maria\Garraia:fluxo",
    ] {
        assert_eq!(
            decidir(&por_usuario(caminho), None),
            Err(ErroInstalacao::NaoNormalizado),
            "{caminho}"
        );
    }
}

#[test]
fn caminho_sem_raiz_do_windows_nao_e_absoluto() {
    for caminho in [
        r"C:Garraia",
        r"\Garraia",
        r"..\Garraia",
        r"\\",
        r"\\servidor",
        r"\\?\Garraia",
        r"\\?\UNC\servidor",
        "/usr/local/garraia",
        "",
    ] {
        assert_eq!(
            decidir(&por_usuario(caminho), None),
            Err(ErroInstalacao::NaoAbsoluto),
            "{caminho:?}"
        );
    }
}

#[test]
fn por_maquina_em_diretorio_do_sistema_segue_pela_elevacao() {
    let i = Instalacao {
        escopo: Escopo::PorMaquina,
        ..por_usuario(r"D:\Program Files\Garraia")
    };
    assert_eq!(
        decidir(&i, None),
        Ok(Decisao::RequerElevacao {
            motivo: MotivoElevacao::PorMaquina
        })
    );
}

fn por_maquina_elevada(d: &str) -> Instalacao {
    Instalacao {
        formato: Formato::Msi,
        escopo: Escopo::PorMaquina,
        elevado: true,
        ..por_usuario(d)
    }
}

#[test]
fn por_maquina_e_recusado_em_destino_gravavel_pelo_usuario() {
    for caminho in [
        r"C:\Users\Maria\AppData\Local\Garraia",
        r"C:\Users\Public\Garraia",
        r"\\servidor\share\Garraia",
        r"\\?\UNC\servidor\share\Garraia",
        r"\\outro-host\C$\Program Files\Garraia",
    ] {
        assert_eq!(
            decidir(&por_maquina_elevada(caminho), None),
            Err(ErroInstalacao::DestinoGravavelPeloUsuario),
            "{caminho} e gravavel sem elevacao"
        );
    }
}

#[test]
fn por_maquina_na_juncao_de_programdata_prossegue() {
    assert_eq!(
        decidir(&por_maquina_elevada(r"C:\Users\All Users\Garraia"), None),
        Ok(Decisao::Instalar {
            escopo: Escopo::PorMaquina,
            requer_reboot: false
        })
    );
}
