//! Testes do pré-voo de instalação (#2085, S02).
//!
//! Tudo aqui é puro: as observações do sistema entram como dados
//! ([`Dicas`], contagens, listas), nunca como I/O. É o que permite provar a
//! classificação de origem nos três sistemas operacionais a partir de um CI
//! Linux.

use super::*;
use crate::locate::Platform;
use std::path::Path;

fn dicas() -> Dicas {
    Dicas::default()
}

// ---------------------------------------------------------------------------
// Origem do pacote
// ---------------------------------------------------------------------------

#[test]
fn dpkg_proprietario_classifica_como_deb() {
    let d = Dicas {
        dpkg_dono: true,
        ..dicas()
    };
    assert_eq!(
        classificar(Platform::Linux, Path::new("/usr/bin/garraia-desktop"), &d),
        Origem::Deb
    );
}

#[test]
fn rpm_proprietario_classifica_como_rpm() {
    let d = Dicas {
        rpm_dono: true,
        ..dicas()
    };
    assert_eq!(
        classificar(Platform::Linux, Path::new("/usr/bin/garraia-desktop"), &d),
        Origem::Rpm
    );
}

#[test]
fn dois_gerenciadores_reivindicando_o_mesmo_arquivo_e_evidencia_contraditoria() {
    // Fail-closed: dpkg e rpm não podem ser donos do mesmo caminho. Na dúvida
    // não se escolhe um gerenciador para "resolver" — devolve-se desconhecida
    // e a UI pede inspeção.
    let d = Dicas {
        dpkg_dono: true,
        rpm_dono: true,
        ..dicas()
    };
    assert_eq!(
        classificar(Platform::Linux, Path::new("/usr/bin/garraia-desktop"), &d),
        Origem::Desconhecida
    );
}

#[test]
fn appimage_vence_heuristica_de_caminho() {
    // Um AppImage pode estar em qualquer diretório, inclusive /usr/bin. O que
    // decide é a variável que o runtime do AppImage exporta.
    let d = Dicas {
        appimage_env: Some("/home/u/Downloads/Garra_0.6.0.AppImage".into()),
        ..dicas()
    };
    assert_eq!(
        classificar(Platform::Linux, Path::new("/usr/bin/garraia-desktop"), &d),
        Origem::AppImage
    );
}

#[test]
fn arquivo_em_usr_bin_sem_dono_de_pacote_e_instalacao_direta() {
    assert_eq!(
        classificar(
            Platform::Linux,
            Path::new("/usr/bin/garraia-desktop"),
            &dicas()
        ),
        Origem::InstalacaoDireta
    );
}

#[test]
fn macos_dentro_do_app_e_dmg() {
    let d = Dicas {
        dentro_de_app_macos: true,
        ..dicas()
    };
    assert_eq!(
        classificar(
            Platform::MacOs,
            Path::new("/Applications/garraia-desktop.app/Contents/MacOS/garraia-desktop"),
            &d
        ),
        Origem::Dmg
    );
}

#[test]
fn macos_fora_do_app_e_instalacao_direta() {
    let d = Dicas {
        dentro_de_app_macos: false,
        ..dicas()
    };
    assert_eq!(
        classificar(
            Platform::MacOs,
            Path::new("/usr/local/bin/garraia-desktop"),
            &d
        ),
        Origem::InstalacaoDireta
    );
}

#[test]
fn windows_msi_registrado_vence_o_caminho() {
    let d = Dicas {
        msi_registrado: true,
        ..dicas()
    };
    assert_eq!(
        classificar(
            Platform::Windows,
            Path::new("C:/Users/u/AppData/Local/Programs/garraia-desktop/garraia-desktop.exe"),
            &d
        ),
        Origem::Msi
    );
}

#[test]
fn windows_sem_msi_e_nsis() {
    assert_eq!(
        classificar(
            Platform::Windows,
            Path::new("C:/Users/u/AppData/Local/Programs/garraia-desktop/garraia-desktop.exe"),
            &dicas()
        ),
        Origem::Nsis
    );
}

#[test]
fn plataforma_sem_empacotamento_e_desconhecida() {
    assert_eq!(
        classificar(
            Platform::Other,
            Path::new("/usr/bin/garraia-desktop"),
            &dicas()
        ),
        Origem::Desconhecida
    );
}

#[test]
fn origem_nativa_e_a_que_tem_gerenciador() {
    for o in [Origem::Deb, Origem::Rpm, Origem::Msi, Origem::Nsis] {
        assert!(o.eh_nativa(), "{o:?} deveria ser nativa");
        assert!(o.gerenciador().is_some(), "{o:?} deveria ter gerenciador");
    }
    for o in [
        Origem::AppImage,
        Origem::Dmg,
        Origem::InstalacaoDireta,
        Origem::Desconhecida,
    ] {
        assert!(!o.eh_nativa(), "{o:?} nao deveria ser nativa");
        assert!(
            o.gerenciador().is_none(),
            "{o:?} nao deveria ter gerenciador"
        );
    }
}

// ---------------------------------------------------------------------------
// Estratégia de atualização
// ---------------------------------------------------------------------------

#[test]
fn deb_e_rpm_ficam_sob_o_gerenciador_e_o_updater_tauri_nao_sobrescreve() {
    for (origem, esperado) in [
        (Origem::Deb, Gerenciador::Apt),
        (Origem::Rpm, Gerenciador::Rpm),
        (Origem::Msi, Gerenciador::Msi),
        (Origem::Nsis, Gerenciador::Nsis),
    ] {
        let e = estrategia(Some(origem));
        assert_eq!(e, Estrategia::GerenciadorNativo(esperado), "{origem:?}");
        assert!(
            !e.updater_tauri_pode_sobrescrever(),
            "{origem:?}: updater Tauri nao pode tocar arquivo do gerenciador"
        );
    }
}

#[test]
fn appimage_e_atualizado_pelo_proprio_appimage() {
    let e = estrategia(Some(Origem::AppImage));
    assert_eq!(e, Estrategia::AppImageManual);
    assert!(!e.updater_tauri_pode_sobrescrever());
}

#[test]
fn dmg_e_instalacao_direta_usam_o_updater_tauri() {
    for origem in [Origem::Dmg, Origem::InstalacaoDireta] {
        let e = estrategia(Some(origem));
        assert_eq!(e, Estrategia::UpdaterTauri, "{origem:?}");
        assert!(e.updater_tauri_pode_sobrescrever(), "{origem:?}");
    }
}

#[test]
fn origem_desconhecida_nao_autoriza_updater() {
    // Fail-closed: sem saber quem é dono do arquivo, sobrescrever pode
    // corromper uma instalação administrada pelo sistema.
    let e = estrategia(Some(Origem::Desconhecida));
    assert_eq!(e, Estrategia::Indefinida);
    assert!(!e.updater_tauri_pode_sobrescrever());
}

#[test]
fn ausencia_de_instalacao_e_instalacao_nova() {
    assert_eq!(estrategia(None), Estrategia::NaoInstalado);
    assert!(!estrategia(None).updater_tauri_pode_sobrescrever());
}

// ---------------------------------------------------------------------------
// Mudança de formato
// ---------------------------------------------------------------------------

#[test]
fn mesma_origem_nao_e_troca_de_formato() {
    for o in [
        Origem::Deb,
        Origem::AppImage,
        Origem::Dmg,
        Origem::InstalacaoDireta,
    ] {
        let m = troca_de_formato(Some(o), o);
        assert!(!m.exige_remocao_previa(), "{o:?} para {o:?}");
    }
}

#[test]
fn trocar_de_gerenciador_exige_remocao_previa() {
    // deb -> rpm deixa os dois donos reivindicando /usr/bin/garraia-desktop.
    let m = troca_de_formato(Some(Origem::Deb), Origem::Rpm);
    assert!(m.exige_remocao_previa());
}

#[test]
fn sair_do_gerenciador_para_appimage_tambem_exige_remocao() {
    // Sem remover o .deb o gerenciador continuaria reivindicando o caminho.
    assert!(troca_de_formato(Some(Origem::Deb), Origem::AppImage).exige_remocao_previa());
}

#[test]
fn entrar_em_gerenciador_vindo_de_instalacao_direta_exige_remocao() {
    assert!(troca_de_formato(Some(Origem::InstalacaoDireta), Origem::Deb).exige_remocao_previa());
}

#[test]
fn instalacao_nova_nunca_exige_remocao() {
    for o in [Origem::Deb, Origem::AppImage, Origem::InstalacaoDireta] {
        assert!(!troca_de_formato(None, o).exige_remocao_previa(), "{o:?}");
    }
}

#[test]
fn origem_desconhecida_nunca_promete_que_a_troca_e_segura() {
    // Não se sabe o que está instalado: a resposta honesta é exigir inspeção,
    // não declarar caminho livre.
    assert!(troca_de_formato(Some(Origem::Desconhecida), Origem::Deb).exige_remocao_previa());
    assert!(troca_de_formato(Some(Origem::Deb), Origem::Desconhecida).exige_remocao_previa());
}

// ---------------------------------------------------------------------------
// Arquitetura
// ---------------------------------------------------------------------------

#[test]
fn arquitetura_identica_e_exata() {
    for a in ["x86_64", "aarch64", "armv7"] {
        assert_eq!(arquitetura_compativel(a, a), Compatibilidade::Exata, "{a}");
    }
}

#[test]
fn aliases_conhecidos_sao_compativeis() {
    for (alvo, host) in [
        ("amd64", "x86_64"),
        ("x86_64", "amd64"),
        ("arm64", "aarch64"),
        ("aarch64", "arm64"),
        ("x64", "x86_64"),
    ] {
        assert_eq!(
            arquitetura_compativel(alvo, host),
            Compatibilidade::Alias,
            "{alvo} vs {host}"
        );
    }
}

#[test]
fn trinta_e_dois_bits_nao_e_confundido_com_sessenta_e_quatro() {
    // O erro clássico: tratar "x86" como prefixo de "x86_64". Um pacote de
    // 32 bits não roda num host só de 64 bits sem multilib, e um de 64 não
    // roda em host de 32.
    assert_eq!(
        arquitetura_compativel("x86", "x86_64"),
        Compatibilidade::Incompativel
    );
    assert_eq!(
        arquitetura_compativel("i686", "x86_64"),
        Compatibilidade::Incompativel
    );
    assert_eq!(
        arquitetura_compativel("x86_64", "x86"),
        Compatibilidade::Incompativel
    );
}

#[test]
fn arquiteturas_diferentes_sao_incompativeis() {
    assert_eq!(
        arquitetura_compativel("aarch64", "x86_64"),
        Compatibilidade::Incompativel
    );
    assert_eq!(
        arquitetura_compativel("arm", "arm64"),
        Compatibilidade::Incompativel
    );
}

#[test]
fn comparacao_ignora_caixa_e_espacos() {
    assert_eq!(
        arquitetura_compativel(" AMD64 ", "x86_64"),
        Compatibilidade::Alias
    );
}

// ---------------------------------------------------------------------------
// Verificações de pré-voo
// ---------------------------------------------------------------------------

#[test]
fn espaco_insuficiente_e_falha_obrigatoria() {
    let v = verificar_espaco(1_000, 999);
    assert_eq!(v.classe, Classe::Obrigatorio);
    assert!(v.bloqueia());
    assert!(matches!(v.situacao, Situacao::Falha(_)));
}

#[test]
fn espaco_exatamente_igual_ao_necessario_nao_bloqueia() {
    // Limite inclusivo: o critério é "cabe", não "cabe com folga".
    let v = verificar_espaco(1_000, 1_000);
    assert!(!v.bloqueia());
    assert_eq!(v.situacao, Situacao::Ok);
}

#[test]
fn arquitetura_incompativel_bloqueia() {
    let v = verificar_arquitetura("aarch64", "x86_64");
    assert_eq!(v.classe, Classe::Obrigatorio);
    assert!(v.bloqueia());
}

#[test]
fn arquitetura_com_alias_nao_bloqueia_mas_avisa() {
    let v = verificar_arquitetura("amd64", "x86_64");
    assert!(!v.bloqueia());
    assert!(matches!(v.situacao, Situacao::Alerta(_)));
}

#[test]
fn porta_ocupada_e_alerta_opcional_e_nomeia_as_portas() {
    let v = verificar_portas(&[3888, 3889], &[3889]);
    assert_eq!(v.classe, Classe::Opcional);
    assert!(!v.bloqueia(), "porta ocupada nao impede instalar");
    match v.situacao {
        Situacao::Alerta(msg) => assert!(msg.contains("3889") && !msg.contains("3888")),
        outro => panic!("esperava alerta, veio {outro:?}"),
    }
}

#[test]
fn nenhuma_porta_ocupada_e_ok() {
    let v = verificar_portas(&[3888], &[]);
    assert_eq!(v.situacao, Situacao::Ok);
    assert!(!v.bloqueia());
}

#[test]
fn processo_em_execucao_bloqueia_troca_de_binario() {
    let v = verificar_processo(true);
    assert_eq!(v.classe, Classe::Obrigatorio);
    assert!(v.bloqueia());
    assert!(!verificar_processo(false).bloqueia());
}

#[test]
fn pre_voo_so_prossegue_sem_falha_obrigatoria() {
    let pre = PreVoo::new(vec![
        verificar_espaco(1_000, 5_000),
        verificar_portas(&[3888], &[3888]), // alerta opcional
        verificar_arquitetura("x86_64", "x86_64"),
    ]);
    assert!(pre.pode_prosseguir());
    assert!(pre.bloqueios().is_empty());
}

#[test]
fn pre_voo_com_falha_obrigatoria_nao_prossegue_e_lista_o_bloqueio() {
    let pre = PreVoo::new(vec![
        verificar_espaco(10_000, 1_000),
        verificar_processo(true),
    ]);
    assert!(!pre.pode_prosseguir());
    let nomes: Vec<&str> = pre.bloqueios().iter().map(|v| v.nome).collect();
    assert_eq!(nomes, vec!["espaco_em_disco", "processo_em_execucao"]);
}

#[test]
fn alerta_opcional_nao_entra_nos_bloqueios() {
    let pre = PreVoo::new(vec![verificar_portas(&[3888], &[3888])]);
    assert!(pre.pode_prosseguir());
    assert!(pre.bloqueios().is_empty());
}

#[test]
fn permissao_de_escrita_sem_elevacao_bloqueia() {
    let v = verificar_permissao(false, false);
    assert_eq!(v.classe, Classe::Obrigatorio);
    assert!(v.bloqueia(), "sem escrita e sem elevacao nao ha caminho");
    assert_eq!(v.nome, "permissao_de_escrita");
}

#[test]
fn destino_de_sistema_que_pede_elevacao_so_alerta() {
    let v = verificar_permissao(false, true);
    assert_eq!(v.classe, Classe::Obrigatorio);
    assert!(!v.bloqueia(), "elevacao no passo resolve; alerta informa");
    match v.situacao {
        Situacao::Alerta(msg) => assert!(msg.contains("elevacao")),
        outro => panic!("esperava alerta, veio {outro:?}"),
    }
}

#[test]
fn destino_escrevivel_e_ok_sem_alerta() {
    let v = verificar_permissao(true, false);
    assert_eq!(v.situacao, Situacao::Ok);
    assert!(!v.bloqueia());
}

#[test]
fn rede_inacessivel_alerta_opcional_e_nomeia_a_consequencia() {
    let v = verificar_rede(false);
    assert_eq!(v.classe, Classe::Opcional);
    assert!(!v.bloqueia(), "artefato local dispensa a origem publica");
    match v.situacao {
        Situacao::Alerta(msg) => assert!(msg.contains("download")),
        outro => panic!("esperava alerta, veio {outro:?}"),
    }
    assert_eq!(verificar_rede(true).situacao, Situacao::Ok);
}

// ---------------------------------------------------------------------------
// Rodada completa de pré-voo a partir dos fatos observados (#2085 S02)
// ---------------------------------------------------------------------------

/// Fatos de um host saudável: espaço de sobra, arquitetura exata, nada em uso.
fn fatos_saudaveis() -> Fatos {
    Fatos {
        necessario: 1_000,
        disponivel: 5_000,
        alvo: "x86_64".to_owned(),
        host: "x86_64".to_owned(),
        portas: vec![3888],
        ocupadas: Vec::new(),
        processo_ativo: false,
        escrevivel: true,
        elevacao_possivel: false,
        origem_alcancavel: true,
    }
}

#[test]
fn rodada_completa_nao_omite_verificacao_e_mantem_a_ordem() {
    // A tela decide o que oferecer a partir da lista: uma rodada que pula uma
    // verificação escondida é indistinguível de "nada a informar" e o usuário
    // instala sem saber do bloqueio. A ordem também é contrato — bloqueios
    // primeiro é o que a tela mostra antes dos avisos.
    let pre = PreVoo::de_fatos(fatos_saudaveis());
    let nomes: Vec<&str> = pre.verificacoes().iter().map(|v| v.nome).collect();
    assert_eq!(
        nomes,
        vec![
            "espaco_em_disco",
            "arquitetura",
            "portas",
            "processo_em_execucao",
            "permissao_de_escrita",
            "rede",
        ]
    );
    assert!(pre.pode_prosseguir());
}

#[test]
fn rodada_com_fatos_hostis_bloqueia_e_nomeia_so_as_falhas_obrigatorias() {
    let fatos = Fatos {
        necessario: 10_000,
        disponivel: 1_000,
        alvo: "aarch64".to_owned(),
        host: "x86_64".to_owned(),
        portas: vec![3888],
        ocupadas: vec![3888], // alerta opcional, não bloqueia
        processo_ativo: true,
        escrevivel: false,
        elevacao_possivel: false,
        origem_alcancavel: false, // alerta opcional
    };
    let pre = PreVoo::de_fatos(fatos);
    assert!(!pre.pode_prosseguir());
    let nomes: Vec<&str> = pre.bloqueios().iter().map(|v| v.nome).collect();
    assert_eq!(
        nomes,
        vec![
            "espaco_em_disco",
            "arquitetura",
            "processo_em_execucao",
            "permissao_de_escrita",
        ]
    );
    // Os avisos opcionais continuam na rodada: a tela mostra os dois lados.
    let alertas: Vec<&str> = pre
        .verificacoes()
        .iter()
        .filter(|v| matches!(v.situacao, Situacao::Alerta(_)))
        .map(|v| v.nome)
        .collect();
    assert_eq!(alertas, vec!["portas", "rede"]);
}

#[test]
fn elevacao_possivel_nao_vira_bloqueio_na_rodada() {
    // O pedido de elevação acontece no passo da instalação, não no pré-voo:
    // a rodada só informa. Convertê-la em bloqueio impediria instalar em
    // /usr/local/bin a partir do próprio Setup.
    let mut fatos = fatos_saudaveis();
    fatos.escrevivel = false;
    fatos.elevacao_possivel = true;
    let pre = PreVoo::de_fatos(fatos);
    assert!(pre.pode_prosseguir());
    assert!(pre.bloqueios().is_empty());
}
