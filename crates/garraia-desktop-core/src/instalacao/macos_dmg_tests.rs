//! DMG macOS do Garra Setup (#2095, S12).
//!
//! A release publica hoje um DMG de Apple Silicon. O Setup promete instalação
//! sem terminal em Intel **e** Apple Silicon, com assinatura Developer ID,
//! hardened runtime, notarização e stapling, e sem pedir ao usuário para
//! desativar o Gatekeeper. Estes testes fixam a matriz de alvos e o veredito
//! de entrega a partir dos fatos do artefato — não da existência de um DMG no
//! diretório de release.

use super::macos_dmg::{
    Arch, Artefato, Bloqueio, Estrategia, Identidade, Problema, Versao, assinatura_aceita,
    bloqueio_instalacao, entrega_bloqueada, estrategia, instrucoes_proibidas, problemas, suporta,
    universal_valido, versao_minima,
};

fn artefato_ok(arch: Arch) -> Artefato {
    Artefato {
        arch,
        universal: false,
        slices: vec![arch],
        assinado: true,
        identidade: Identidade::DeveloperIdApplication,
        notarizado: true,
        stapleado: true,
    }
}

#[test]
fn versao_minima_difere_por_arquitetura() {
    // arm64 só existe a partir do macOS 11; anunciar 10.15 para Apple Silicon
    // entrega um app que não abre na máquina do usuário.
    assert_eq!(versao_minima(Arch::AppleSilicon), Versao::new(11, 0));
    assert_eq!(versao_minima(Arch::Intel), Versao::new(10, 15));
}

#[test]
fn suporta_compara_versao_numerica_e_nao_texto() {
    // Comparação textual diria "10.15" < "9.3"; aqui a ordem é numérica.
    assert!(suporta(Arch::AppleSilicon, "11.0"));
    assert!(suporta(Arch::AppleSilicon, "14.2.1"));
    assert!(!suporta(Arch::AppleSilicon, "10.15"));
    assert!(suporta(Arch::Intel, "10.15"));
    assert!(!suporta(Arch::Intel, "10.14"));
    // Versão ilegível não pode virar "compatível".
    assert!(!suporta(Arch::Intel, "Catalina"));
    assert!(!suporta(Arch::Intel, ""));
}

#[test]
fn universal_so_vale_com_as_duas_fatias() {
    // DMG rotulado universal com uma fatia só é o caso que passa no build e
    // falha na máquina Intel.
    assert!(universal_valido(&[Arch::AppleSilicon, Arch::Intel]));
    assert!(!universal_valido(&[Arch::AppleSilicon]));
    assert!(!universal_valido(&[Arch::Intel, Arch::Intel]));
    assert!(!universal_valido(&[]));
}

#[test]
fn dois_artefatos_completos_liberam_a_entrega() {
    let artefatos = [artefato_ok(Arch::AppleSilicon), artefato_ok(Arch::Intel)];
    assert!(problemas(&artefatos).is_empty());
    assert!(!entrega_bloqueada(&artefatos));
}

#[test]
fn falta_de_alvo_bloqueia_a_entrega() {
    let artefatos = [artefato_ok(Arch::AppleSilicon)];
    assert_eq!(
        problemas(&artefatos),
        vec![Problema::AlvoAusente(Arch::Intel)]
    );
    assert!(entrega_bloqueada(&artefatos));
}

#[test]
fn universal_incompleto_nao_cobre_o_alvo_que_falta() {
    let artefatos = [Artefato {
        arch: Arch::AppleSilicon,
        universal: true,
        slices: vec![Arch::AppleSilicon],
        assinado: true,
        identidade: Identidade::DeveloperIdApplication,
        notarizado: true,
        stapleado: true,
    }];
    let p = problemas(&artefatos);
    assert!(p.contains(&Problema::UniversalIncompleto(Arch::AppleSilicon)));
    assert!(p.contains(&Problema::AlvoAusente(Arch::Intel)));
    assert!(entrega_bloqueada(&artefatos));
}

#[test]
fn universal_com_as_duas_fatias_cobre_intel() {
    let artefatos = [Artefato {
        arch: Arch::AppleSilicon,
        universal: true,
        slices: vec![Arch::AppleSilicon, Arch::Intel],
        assinado: true,
        identidade: Identidade::DeveloperIdApplication,
        notarizado: true,
        stapleado: true,
    }];
    assert!(problemas(&artefatos).is_empty());
    assert!(!entrega_bloqueada(&artefatos));
}

#[test]
fn assinatura_notarizacao_e_staple_sao_todas_exigidas() {
    // Cada um dos três falha sozinho: assinar sem notarizar não abre na
    // máquina do usuário; notarizar sem staple exige rede para validar.
    let sem_assinatura = Artefato {
        assinado: false,
        ..artefato_ok(Arch::AppleSilicon)
    };
    let sem_notarizacao = Artefato {
        notarizado: false,
        ..artefato_ok(Arch::AppleSilicon)
    };
    let sem_staple = Artefato {
        stapleado: false,
        ..artefato_ok(Arch::AppleSilicon)
    };
    assert!(
        problemas(&[sem_assinatura, artefato_ok(Arch::Intel)])
            .contains(&Problema::NaoAssinado(Arch::AppleSilicon))
    );
    assert!(
        problemas(&[sem_notarizacao, artefato_ok(Arch::Intel)])
            .contains(&Problema::NaoNotarizado(Arch::AppleSilicon))
    );
    assert!(
        problemas(&[sem_staple, artefato_ok(Arch::Intel)])
            .contains(&Problema::SemStaple(Arch::AppleSilicon))
    );
}

#[test]
fn identidade_de_assinatura_precisa_ser_developer_id_application() {
    // "Apple Development" assina para desenvolvimento e não notariza; aceitá-la
    // como entrega promete um DMG que o Gatekeeper recusa.
    assert_eq!(
        assinatura_aceita("Developer ID Application: Bananuki (ABCDE12345)"),
        Identidade::DeveloperIdApplication
    );
    assert_eq!(
        assinatura_aceita("Apple Development: michel@example.com (XYZ)"),
        Identidade::AppleDevelopment
    );
    assert_eq!(assinatura_aceita("-"), Identidade::AdHoc);
    assert_eq!(assinatura_aceita(""), Identidade::Ausente);
    assert!(assinatura_aceita("Developer ID Application: Bananuki (ABCDE12345)").distribuivel());
    assert!(!assinatura_aceita("Apple Development: michel (XYZ)").distribuivel());
    assert!(!assinatura_aceita("").distribuivel());
}

#[test]
fn instrucao_de_desativar_gatekeeper_e_recusada() {
    // O aceite proíbe ensinar o usuário a desligar proteção do sistema.
    for proibido in [
        "Rode spctl --master-disable e abra o app",
        "xattr -dr com.apple.quarantine /Applications/Garra.app",
        "Desative o Gatekeeper em Privacidade e Segurança",
        "csrutil disable para instalar",
    ] {
        assert!(
            !instrucoes_proibidas(proibido).is_empty(),
            "nao detectou instrucao proibida: {proibido}"
        );
    }
    // Texto normal do fluxo nativo não é acusado.
    assert!(instrucoes_proibidas("Arraste o Garra para Aplicativos e abra.").is_empty());
}

#[test]
fn toda_forma_conhecida_de_contornar_o_gatekeeper_e_recusada() {
    for proibido in [
        "Rode xattr -cr /Applications/Garra.app",
        "xattr -c Garra.app",
        "xattr -rc Garra.app",
        "sudo spctl --global-disable",
        "sudo spctl  --master-disable",
        "SPCTL\t--MASTER-DISABLE",
        "spctl --disable",
        "csrutil   disable",
        "csrutil authenticated-root disable",
        "Para instalar, desabilite o Gatekeeper",
        "Basta desativar o Gatekeeper",
        "Desligue temporariamente o Gatekeeper",
        "Turn off Gatekeeper first",
        "You can bypass Gatekeeper with a right click",
        "Nao abriu? Desative o Gatekeeper.",
    ] {
        assert!(
            !instrucoes_proibidas(proibido).is_empty(),
            "nao detectou instrucao proibida: {proibido}"
        );
    }
}

#[test]
fn texto_que_so_cita_o_gatekeeper_nao_e_acusado() {
    for permitido in [
        "O Gatekeeper confere a assinatura na primeira abertura.",
        "O Garra e notarizado. Nao e preciso desativar nada.",
        "Listar atributos: xattr -l Garra.app",
        "spctl --assess --type open Garra.dmg",
        "csrutil status",
        // Aviso, nao instrucao.
        "Nunca desative o Gatekeeper: o Garra e notarizado",
        "Nao e preciso desabilitar o Gatekeeper",
        "Do not disable Gatekeeper",
        "Gatekeeper, que nao desativamos, confere a assinatura",
        // A quebra de linha separa frases.
        "O Gatekeeper confere a assinatura\nSe algo falhar, desligue a VPN e tente de novo",
        "Gatekeeper: ativo por padrao\n- O firewall pode ser desabilitado depois",
    ] {
        assert_eq!(
            instrucoes_proibidas(permitido),
            Vec::<&str>::new(),
            "{permitido}"
        );
    }
}

#[test]
fn o_mesmo_rotulo_nao_sai_duas_vezes() {
    assert_eq!(
        instrucoes_proibidas("xattr -c a.app; xattr -rc b.app"),
        vec!["xattr -c apaga a quarentena"]
    );
}

#[test]
fn nome_de_empresa_nao_muda_o_tipo_do_certificado() {
    assert_eq!(
        assinatura_aceita("Developer ID Application: Adhoc Labs Inc (ABCDE12345)"),
        Identidade::DeveloperIdApplication
    );
    assert_eq!(assinatura_aceita("Signature=adhoc"), Identidade::AdHoc);
    assert_eq!(assinatura_aceita("ad-hoc"), Identidade::AdHoc);
    // Outro tipo de certificado, ou o mesmo texto sem o separador, nao passa.
    for outra in [
        "Developer ID Installer: Bananuki (ABCDE12345)",
        "Developer ID Applications Ltd",
        "developer id application: bananuki",
        "Mac Developer: Bananuki",
    ] {
        assert_eq!(
            assinatura_aceita(outra),
            Identidade::Desconhecida,
            "{outra}"
        );
    }
}

#[test]
fn assinatura_que_nao_e_developer_id_bloqueia_entrega_e_instalacao() {
    for identidade in [
        Identidade::AdHoc,
        Identidade::AppleDevelopment,
        Identidade::Desconhecida,
        Identidade::Ausente,
    ] {
        let artefato = Artefato {
            identidade,
            ..artefato_ok(Arch::AppleSilicon)
        };
        let matriz = [artefato.clone(), artefato_ok(Arch::Intel)];
        assert_eq!(
            problemas(&matriz),
            vec![Problema::IdentidadeNaoDistribuivel(Arch::AppleSilicon)],
            "{identidade:?}"
        );
        assert!(entrega_bloqueada(&matriz));
        assert_eq!(
            bloqueio_instalacao("14.0", /*arm64*/ true, &artefato),
            Bloqueio::QuarentenaSemNotarizacao,
            "{identidade:?}"
        );
    }
}

#[test]
fn instalacao_em_quarentena_exige_artefato_assinado_e_notarizado() {
    // Download real carrega com.apple.quarantine; sem notarização o sistema
    // bloqueia, e a saída não pode ser pedir para ignorar a proteção.
    let bloqueado = bloqueio_instalacao("13.5", /*arm64*/ true, &artefato_ok(Arch::Intel));
    assert_eq!(bloqueado, Bloqueio::ArtefatoDeOutraArquitetura);

    let mut nao_notarizado = artefato_ok(Arch::AppleSilicon);
    nao_notarizado.notarizado = false;
    assert_eq!(
        bloqueio_instalacao("13.5", true, &nao_notarizado),
        Bloqueio::QuarentenaSemNotarizacao
    );
    assert_eq!(
        bloqueio_instalacao("13.5", true, &artefato_ok(Arch::AppleSilicon)),
        Bloqueio::Nenhum
    );
    // Notarizado sem staple exige rede para validar na primeira abertura:
    // numa máquina sem rede a instalação é recusada pelo sistema.
    let sem_staple = Artefato {
        stapleado: false,
        ..artefato_ok(Arch::AppleSilicon)
    };
    assert_eq!(
        bloqueio_instalacao("13.5", true, &sem_staple),
        Bloqueio::QuarentenaSemNotarizacao
    );
    // Sem assinatura nenhuma, a quarentena também fecha a porta.
    let sem_assinatura = Artefato {
        assinado: false,
        ..artefato_ok(Arch::AppleSilicon)
    };
    assert_eq!(
        bloqueio_instalacao("13.5", true, &sem_assinatura),
        Bloqueio::QuarentenaSemNotarizacao
    );
    assert_eq!(
        bloqueio_instalacao("10.15", true, &artefato_ok(Arch::AppleSilicon)),
        Bloqueio::SistemaAntigo
    );
}

#[test]
fn estrategia_de_empacotamento_e_universal_ou_dois_dmg() {
    // Universal é aceito quando sai de duas fatias reais; separar por
    // arquitetura também serve. "Universal" sem as duas fatias, não.
    assert_eq!(
        estrategia(&[Arch::AppleSilicon, Arch::Intel], true),
        Estrategia::Universal
    );
    assert_eq!(
        estrategia(&[Arch::AppleSilicon, Arch::Intel], false),
        Estrategia::PorArquitetura
    );
    assert_eq!(
        estrategia(&[Arch::AppleSilicon], true),
        Estrategia::Recusada
    );
}
