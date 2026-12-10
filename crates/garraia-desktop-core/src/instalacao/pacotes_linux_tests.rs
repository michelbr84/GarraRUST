//! Pacotes Linux gráficos do Garra Setup (#2094, S11).
//!
//! A release histórica publica `.deb`/AppImage do Desktop e um `.rpm` **da
//! CLI**. Um `.rpm` da CLI não cumpre a promessa do Setup gráfico: ele instala
//! outro produto. Estes testes fixam a distinção e as regras de propriedade de
//! arquivo que impedem o pacote gráfico de sobrescrever o pacote de CLI (ou
//! criar um segundo gateway disputando a mesma porta e a mesma configuração).

use super::pacotes_linux::{
    Alvo, Classe, Conflito, Dependencia, Formato, Integracao, arquitetura_anunciada, conflitos,
    dependencias, integracao, pacote_grafico, proprietario, requer_remocao_previa,
};

fn todos() -> [Alvo; 3] {
    [Alvo::Deb, Alvo::Rpm, Alvo::AppImage]
}

#[test]
fn rpm_da_cli_nao_e_pacote_grafico() {
    // O `.rpm` publicado hoje empacota a CLI; tratá-lo como Setup gráfico é o
    // erro que a issue proíbe explicitamente.
    assert!(!pacote_grafico(Alvo::Rpm, Formato::Cli));
    assert!(pacote_grafico(Alvo::Rpm, Formato::Desktop));
    assert!(pacote_grafico(Alvo::Deb, Formato::Desktop));
    assert!(pacote_grafico(Alvo::AppImage, Formato::Desktop));
}

#[test]
fn deb_e_rpm_integram_ao_desktop_e_appimage_explica_arquivo() {
    assert_eq!(integracao(Alvo::Deb), Integracao::Automatica);
    assert_eq!(integracao(Alvo::Rpm), Integracao::Automatica);
    // AppImage não tem gerenciador: a UI precisa dizer onde o arquivo está e
    // como integrá-lo; prometer atalho automático seria falso.
    assert_eq!(integracao(Alvo::AppImage), Integracao::Explicada);
}

#[test]
fn todo_alvo_grafico_declara_proprietario_de_arquivo() {
    // Sem proprietário explícito não há como recusar sobrescrita. Deb e rpm
    // têm gerenciador dono; AppImage é arquivo do usuário, sem gerenciador.
    for alvo in [Alvo::Deb, Alvo::Rpm] {
        assert!(
            proprietario(alvo).is_some(),
            "alvo sem proprietario: {alvo:?}"
        );
    }
    assert_eq!(proprietario(Alvo::Deb), Some("dpkg"));
    assert_eq!(proprietario(Alvo::Rpm), Some("rpm"));
    // AppImage é arquivo do usuário: nenhum gerenciador o reivindica.
    assert_eq!(proprietario(Alvo::AppImage), None);
}

#[test]
fn pacote_grafico_nunca_sobrescreve_caminho_da_cli() {
    // Caminho compartilhado entre pacote gráfico e pacote CLI: instalar por
    // cima é conflito, não atualização.
    let conflito = conflitos(Alvo::Deb, &["/usr/bin/garraia", "/usr/lib/garraia/app"]);
    assert!(conflito.deve_recusar());
    assert_eq!(
        conflito,
        Conflito::CaminhoDaCli {
            caminho: "/usr/bin/garraia".into()
        }
    );
}

#[test]
fn caminho_livre_permite_instalar() {
    let conflito = conflitos(Alvo::Deb, &["/opt/garraia-setup/garraia-setup"]);
    assert!(!conflito.deve_recusar());
    assert_eq!(conflito, Conflito::Nenhum);
}

#[test]
fn vizinho_de_nome_mais_longo_nao_e_caminho_da_cli() {
    for caminho in [
        "/usr/bin/garraia-setup",
        "/usr/bin/garraia-desktop",
        "/usr/bin/garra-setup",
        "/usr/lib/garraia-setup/app",
        "/etc/garraia-setup/config.yml",
        "/opt/usr/bin/garraia",
    ] {
        assert_eq!(
            conflitos(Alvo::Deb, &[caminho]),
            Conflito::Nenhum,
            "{caminho}"
        );
    }
}

#[test]
fn todo_caminho_da_cli_e_recusado_em_qualquer_grafia() {
    for caminho in [
        "/usr/bin/garraia",
        // Alias instalado ao lado do binario da CLI.
        "/usr/bin/garra",
        "/usr/lib/garraia",
        "/usr/lib/garraia/",
        "/usr/lib/garraia/app",
        "/usr/lib//garraia/app",
        "//usr/bin/garraia",
        "/etc/garraia",
        "/etc/garraia/config.yml",
    ] {
        assert_eq!(
            conflitos(Alvo::Rpm, &[caminho]),
            Conflito::CaminhoDaCli {
                caminho: caminho.into()
            },
            "{caminho}"
        );
    }
}

#[test]
fn caminho_que_nao_da_para_julgar_e_recusado() {
    for caminho in [
        "/usr/lib/./garraia/app",
        "/opt/../usr/bin/garraia",
        "usr/bin/garraia",
        "",
    ] {
        let conflito = conflitos(Alvo::Deb, &["/opt/garraia-setup/app", caminho]);
        assert!(conflito.deve_recusar(), "{caminho:?}");
        assert_eq!(
            conflito,
            Conflito::CaminhoNaoNormalizado {
                caminho: caminho.into()
            }
        );
    }
}

#[test]
fn troca_de_formato_com_instalacao_anterior_exige_remocao() {
    // deb → AppImage (ou AppImage → rpm) deixa dois gateways se o anterior
    // ficar; a remoção é pré-requisito.
    assert!(requer_remocao_previa(Some(Alvo::Deb), Alvo::AppImage));
    assert!(!requer_remocao_previa(Some(Alvo::Deb), Alvo::Deb));
    assert!(!requer_remocao_previa(None, Alvo::Deb));
}

#[test]
fn appimage_depende_de_fuse_e_declara_limitacao() {
    let deps = dependencias(Alvo::AppImage);
    let fuse = deps
        .iter()
        .find(|d| d.nome == "fuse")
        .expect("AppImage depende de fuse");
    assert_eq!(fuse.classe, Classe::Obrigatoria);
    assert!(fuse.motivo.contains("AppImage"));
}

#[test]
fn deb_e_rpm_declaram_webkit_e_gtk() {
    for alvo in [Alvo::Deb, Alvo::Rpm] {
        let nomes: Vec<&str> = dependencias(alvo).iter().map(|d| d.nome).collect();
        assert!(
            nomes.iter().any(|n| n.contains("webkit")),
            "{alvo:?} sem webkit: {nomes:?}"
        );
        assert!(
            nomes.iter().any(|n| n.contains("gtk")),
            "{alvo:?} sem gtk: {nomes:?}"
        );
    }
}

#[test]
fn dependencia_ausente_bloqueia_abertura_mas_opcional_so_avisa() {
    let deps = dependencias(Alvo::Deb);
    let obrigatoria = deps
        .iter()
        .find(|d| d.classe == Classe::Obrigatoria)
        .expect("ha dependencia obrigatoria");
    assert!(obrigatoria.ausente_bloqueia());

    let opcional = Dependencia {
        nome: "xdg-utils",
        classe: Classe::Opcional,
        motivo: "abrir links",
    };
    assert!(!opcional.ausente_bloqueia());
}

#[test]
fn somente_x86_64_e_anunciado_hoje() {
    // Anunciar aarch64 sem build/teste próprio é prometer pacote que não existe.
    assert!(arquitetura_anunciada("x86_64"));
    assert!(!arquitetura_anunciada("aarch64"));
    assert!(!arquitetura_anunciada("riscv64"));
}

#[test]
fn lista_de_alvos_cobre_os_tres_formatos_exigidos() {
    // Um teste falha se alguém remover um formato da lista sem remover a
    // exigência da issue.
    assert_eq!(Alvo::TODOS, todos());
}
