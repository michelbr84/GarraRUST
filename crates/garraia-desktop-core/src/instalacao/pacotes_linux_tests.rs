//! Pacotes Linux gráficos do Garra Setup (#2094, S11).
//!
//! A release histórica publica `.deb`/AppImage do Desktop e um `.rpm` **da
//! CLI**. Um `.rpm` da CLI não cumpre a promessa do Setup gráfico: ele instala
//! outro produto. Estes testes fixam a distinção e as regras de propriedade de
//! arquivo que impedem o pacote gráfico de sobrescrever o pacote de CLI (ou
//! criar um segundo gateway disputando a mesma porta e a mesma configuração).

use super::pacotes_linux::{
    Alvo, Classe, Conflito, Dependencia, Formato, Gerenciador, Integracao, Preparo,
    arquitetura_anunciada, conflitos, dependencias, gerenciador_do_os_release, integracao,
    pacote_grafico, preparo, preparo_do_sistema, presentes_da_listagem, proprietario,
    requer_remocao_previa,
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

// --- Bootstrap de dependências nativas (S11/#2094) ---
//
// Declarar a dependência não basta: a issue exige que a UI resolva o bootstrap
// ANTES de a interface dela abrir. A decisão é pura (lista de presentes entra
// como dado); quem lê o sistema é a casca. Nenhum comando é executado aqui —
// o texto é para o usuário rodar, e a UI nunca roda `sudo` sozinha.

#[test]
fn preparo_completo_quando_obrigatorias_presentes_e_opcional_so_avisa() {
    let preparo = preparo(
        Alvo::Deb,
        &["libwebkit2gtk-4.1-0", "libgtk-3-0"],
        Gerenciador::Apt,
    );
    match preparo {
        Preparo::Completo { opcionais_faltando } => {
            assert_eq!(opcionais_faltando, vec!["libayatana-appindicator3-1"]);
        }
        outro => panic!("esperava Completo, veio {outro:?}"),
    }
}

#[test]
fn falta_de_obrigatoria_bloqueia_e_devolve_comando_do_gerenciador_deb() {
    let preparo = preparo(Alvo::Deb, &[], Gerenciador::Apt);
    match preparo {
        Preparo::Bloqueado {
            faltando,
            comando,
            alternativa,
        } => {
            assert_eq!(faltando, vec!["libwebkit2gtk-4.1-0", "libgtk-3-0"]);
            assert!(
                comando.starts_with("sudo apt-get install -y "),
                "comando do deb deve ser apt-get: {comando}"
            );
            assert!(comando.contains("libwebkit2gtk-4.1-0"), "{comando}");
            assert!(comando.contains("libgtk-3-0"), "{comando}");
            // Opcional não entra no comando: instalar o que degrada não é pré-requisito.
            assert!(!comando.contains("libayatana"), "{comando}");
            // Sem alternativa genérica: no deb não há como rodar sem o webview.
            assert_eq!(alternativa, None);
        }
        outro => panic!("esperava Bloqueado, veio {outro:?}"),
    }
}

#[test]
fn rpm_usa_dnf_e_nomes_do_mundo_rpm_sem_vazar_apt() {
    let preparo = preparo(Alvo::Rpm, &[], Gerenciador::Dnf);
    match preparo {
        Preparo::Bloqueado { comando, .. } => {
            assert!(
                comando.starts_with("sudo dnf install -y "),
                "rpm usa dnf, nao apt: {comando}"
            );
            assert!(comando.contains("webkit2gtk4.1"), "{comando}");
            assert!(comando.contains("gtk3"), "{comando}");
            assert!(
                !comando.contains("apt"),
                "comando do rpm nao pode citar apt: {comando}"
            );
        }
        outro => panic!("esperava Bloqueado, veio {outro:?}"),
    }
}

#[test]
fn appimage_sem_fuse_bloqueia_mas_oferece_extracao_sem_fuse() {
    // Sem FUSE o AppImage não monta. A alternativa real do runtime é extrair e
    // rodar do diretório — a UI não pode prometer "dois cliques" nem exigir
    // que o usuário instale FUSE para ver o assistente.
    let preparo = preparo(
        Alvo::AppImage,
        &["libwebkit2gtk-4.1-0"],
        Gerenciador::Desconhecido,
    );
    match preparo {
        Preparo::Bloqueado {
            faltando,
            comando,
            alternativa,
        } => {
            assert_eq!(faltando, vec!["fuse"]);
            // Sem FUSE ainda dá para abrir: o runtime extrai e roda. Nada de sudo.
            assert!(
                comando.contains("APPIMAGE_EXTRACT_AND_RUN=1"),
                "comando tem de rodar por extracao: {comando}"
            );
            assert!(!comando.contains("sudo"), "{comando}");
            // O comando nomeia o asset publicado (`desktop.yml`/`release.yml`):
            // um nome que nao existe no disco do usuario e um comando que falha.
            assert!(
                comando.ends_with("./garraia-desktop-linux-x86_64.AppImage"),
                "comando tem de nomear o asset publicado: {comando}"
            );
            assert_eq!(alternativa, Some("--appimage-extract-and-run"));
        }
        outro => panic!("esperava Bloqueado, veio {outro:?}"),
    }
}

#[test]
fn appimage_com_fuse_e_webkit_esta_pronto_mesmo_sem_xdg_utils() {
    let preparo = preparo(
        Alvo::AppImage,
        &["fuse", "libwebkit2gtk-4.1-0"],
        Gerenciador::Desconhecido,
    );
    match preparo {
        Preparo::Completo { opcionais_faltando } => {
            assert_eq!(opcionais_faltando, vec!["xdg-utils"]);
        }
        outro => panic!("esperava Completo, veio {outro:?}"),
    }
}

#[test]
fn presenca_e_comparada_sem_caixa_e_sem_espaco_sobrando() {
    let preparo = preparo(
        Alvo::Deb,
        &["  LibWebKit2GTK-4.1-0 ", "LIBGTK-3-0"],
        Gerenciador::Apt,
    );
    assert!(
        matches!(preparo, Preparo::Completo { .. }),
        "caixa/espaco nao podem esconder dependencia presente: {preparo:?}"
    );
}

#[test]
fn nome_parecido_nao_conta_como_dependencia_presente() {
    // `libgtk-3-dev`/`libwebkit2gtk-4.0` são pacotes diferentes; casar por
    // prefixo liberaria a UI sem o runtime que ela precisa.
    let preparo = preparo(
        Alvo::Deb,
        &[
            // GTK presente: a decisão fica só com o webkit, e o teste passa a
            // medir O QUE falta, não apenas que algo falta.
            "libgtk-3-0",
            "libwebkit2gtk-4.0-dev",
            // Nome declarado + sufixo: um casamento por prefixo liberaria a
            // abertura aqui, e é exatamente este caso que o mutante explora.
            "libwebkit2gtk-4.1-0+extra",
        ],
        Gerenciador::Apt,
    );
    match preparo {
        Preparo::Bloqueado { faltando, .. } => {
            assert_eq!(faltando, vec!["libwebkit2gtk-4.1-0"]);
        }
        outro => panic!("nome parecido liberou a abertura: {outro:?}"),
    }
}

// ---- S11/#2094: a distro e a listagem do gerenciador viram dados do preparo ----

#[test]
fn gerenciador_do_os_release_das_familias_reais() {
    // Debian/Ubuntu e derivados (ID ou ID_LIKE) -> apt.
    for texto in [
        "NAME=\"Ubuntu\"\nID=ubuntu\nID_LIKE=debian\nVERSION_ID=\"22.04\"\n",
        "NAME=\"Debian GNU/Linux\"\nID=debian\n",
        "NAME=\"Linux Mint\"\nID=linuxmint\nID_LIKE=\"ubuntu debian\"\n",
        "NAME=\"Pop!_OS\"\nID=pop\nID_LIKE=\"ubuntu debian\"\n",
    ] {
        assert_eq!(
            gerenciador_do_os_release(texto),
            Gerenciador::Apt,
            "texto: {texto}"
        );
    }
    // Fedora/RHEL e derivados -> dnf.
    for texto in [
        "NAME=\"Fedora Linux\"\nID=fedora\n",
        "NAME=\"Red Hat Enterprise Linux\"\nID=\"rhel\"\n",
        "NAME=\"CentOS Stream\"\nID=\"centos\"\nID_LIKE=\"rhel fedora\"\n",
        "NAME=\"Rocky Linux\"\nID=\"rocky\"\nID_LIKE=\"rhel centos fedora\"\n",
    ] {
        assert_eq!(
            gerenciador_do_os_release(texto),
            Gerenciador::Dnf,
            "texto: {texto}"
        );
    }
}

#[test]
fn gerenciador_desconhecido_nao_adivinha_apt() {
    // openSUSE usa zypper: tratar como apt/dnf daria um comando que falha.
    assert_eq!(
        gerenciador_do_os_release(
            "NAME=\"openSUSE Leap\"\nID=\"opensuse-leap\"\nID_LIKE=\"suse opensuse\"\n"
        ),
        Gerenciador::Desconhecido
    );
    // Gentoo/Arch/Alpine também não têm apt nem dnf.
    assert_eq!(
        gerenciador_do_os_release("NAME=Arch\nID=arch\n"),
        Gerenciador::Desconhecido
    );
    // Texto ausente/ilegível não vira suposição.
    assert_eq!(gerenciador_do_os_release(""), Gerenciador::Desconhecido);
    assert_eq!(
        gerenciador_do_os_release("isto nao e os-release\n"),
        Gerenciador::Desconhecido
    );
}

#[test]
fn pacote_removido_com_resto_de_configuracao_nao_conta_como_instalado() {
    // `dpkg-query -W` lista TODA entrada do status do dpkg — inclusive as de
    // status `config-files` (pacote removido, resto de configuração). Medido
    // neste host Ubuntu 24.04: 36 entradas nesse estado. Sem a coluna de
    // status, um pacote removido aparecia como presente e o preparo dizia
    // "completo" para um sistema onde o app não abre (libfuse/libwebkit).
    let saida =
        "libgtk-3-0\tinstalled\nlibwebkit2gtk-4.1-0\tconfig-files\nxf86-video-foo\tnot-installed\n";
    assert_eq!(presentes_da_listagem(saida), vec!["libgtk-3-0".to_string()]);
    let p = preparo_do_sistema(Alvo::Deb, "ID=ubuntu\n", saida);
    match p {
        Preparo::Bloqueado { faltando, .. } => {
            assert_eq!(faltando, vec!["libwebkit2gtk-4.1-0"]);
        }
        outro => panic!("removido com configuração não pode liberar o preparo: {outro:?}"),
    }
}

#[test]
fn listagem_vira_presentes_sem_linhas_vazias_nem_repeticao() {
    // Saída de `dpkg-query -W -f='${Package}\n'` / `rpm -qa --qf '%{NAME}\n'`:
    // um nome por linha, sem versão.
    let saida = "libgtk-3-0\nlibwebkit2gtk-4.1-0\n\n  libgtk-3-0  \nxdg-utils\n";
    let lista = presentes_da_listagem(saida);
    assert_eq!(
        lista,
        vec![
            "libgtk-3-0".to_string(),
            "libwebkit2gtk-4.1-0".to_string(),
            "xdg-utils".to_string()
        ]
    );
    assert!(presentes_da_listagem("").is_empty());
    // Linha com versão colada não é nome de pacote: `presente()` compara exato,
    // então o preparo bloqueia em vez de liberar a abertura por prefixo.
    let com_versao = "webkit2gtk4.1-2.44.3-1.fc41.x86_64\n";
    let p = preparo_do_sistema(Alvo::Rpm, "ID=fedora\n", com_versao);
    match p {
        Preparo::Bloqueado {
            faltando, comando, ..
        } => {
            assert!(faltando.contains(&"webkit2gtk4.1"));
            assert!(comando.starts_with("sudo dnf install -y "));
        }
        outro => panic!("versão colada não pode liberar o preparo: {outro:?}"),
    }
}

#[test]
fn preparo_do_sistema_usa_a_distro_para_montar_o_comando() {
    // Ubuntu sem o runtime webkit: bloqueia com o comando do apt.
    let p = preparo_do_sistema(Alvo::Deb, "ID=ubuntu\nID_LIKE=debian\n", "libgtk-3-0\n");
    match p {
        Preparo::Bloqueado {
            faltando,
            comando,
            alternativa,
        } => {
            assert_eq!(faltando, vec!["libwebkit2gtk-4.1-0"]);
            assert_eq!(comando, "sudo apt-get install -y libwebkit2gtk-4.1-0");
            assert!(alternativa.is_none());
        }
        outro => panic!("faltando o runtime deve bloquear: {outro:?}"),
    }

    // Distro desconhecida: texto neutro, sem prometer um comando executável.
    let p = preparo_do_sistema(Alvo::Rpm, "ID=opensuse-leap\n", "gtk3\n");
    match p {
        Preparo::Bloqueado { comando, .. } => {
            assert!(comando.contains("gerenciador da sua distribuicao"));
            // O texto neutro cita os dois gerenciadores como exemplo; o que não
            // pode existir é a forma executável (com sudo + install).
            assert!(!comando.starts_with("sudo"));
        }
        outro => panic!("distro desconhecida deve bloquear com texto neutro: {outro:?}"),
    }

    // Com as obrigatórias presentes, o preparo fecha (opcionais só degradam).
    let p = preparo_do_sistema(Alvo::Rpm, "ID=fedora\n", "webkit2gtk4.1\ngtk3\n");
    assert_eq!(
        p,
        Preparo::Completo {
            opcionais_faltando: vec!["libappindicator-gtk3"]
        }
    );

    // AppImage sem FUSE na distro sem gerenciador reconhecido: a alternativa
    // extract-and-run vale mesmo assim.
    let p = preparo_do_sistema(Alvo::AppImage, "ID=arch\n", "libwebkit2gtk-4.1-0\n");
    match p {
        Preparo::Bloqueado {
            comando,
            alternativa,
            ..
        } => {
            assert!(comando.contains("APPIMAGE_EXTRACT_AND_RUN=1"));
            assert_eq!(alternativa, Some("--appimage-extract-and-run"));
        }
        outro => panic!("AppImage sem FUSE deve oferecer a alternativa: {outro:?}"),
    }
}

#[test]
fn ubuntu_24_04_com_gtk_t64_nao_acusa_gtk_ausente() {
    // A transicao de time_t de 64 bits (Ubuntu 24.04, Debian 13) renomeou o
    // pacote para `libgtk-3-0t64`, que declara `Provides: libgtk-3-0`.
    let p = preparo_do_sistema(
        Alvo::Deb,
        "ID=ubuntu\nVERSION_ID=\"24.04\"\nID_LIKE=debian\n",
        "libgtk-3-0t64\nlibwebkit2gtk-4.1-0\nlibayatana-appindicator3-1\n",
    );
    assert_eq!(
        p,
        Preparo::Completo {
            opcionais_faltando: Vec::new()
        }
    );
}

#[test]
fn sufixo_t64_nao_abre_casamento_por_prefixo() {
    for vizinho in ["libgtk-3-0t64-dbgsym", "libgtk-3-0t6", "libgtk-3-dev"] {
        let listagem = format!("{vizinho}\nlibwebkit2gtk-4.1-0\n");
        match preparo_do_sistema(Alvo::Deb, "ID=ubuntu\n", &listagem) {
            Preparo::Bloqueado { faltando, .. } => {
                assert_eq!(faltando, vec!["libgtk-3-0"], "vizinho {vizinho}");
            }
            outro => panic!("{vizinho} liberou a abertura: {outro:?}"),
        }
    }
}

#[test]
fn appimage_sem_fuse_nem_webkit_nao_manda_instalar_fuse() {
    // No Ubuntu 24.04 `fuse3` declara `Breaks: fuse`: `apt-get install -y fuse`
    // remove `fuse3`, `gvfs-fuse` e `xdg-desktop-portal` do desktop. O AppImage
    // roda por extracao, entao o comando so pede o que nao tem alternativa.
    for (gerenciador, inicio, webkit) in [
        (
            Gerenciador::Apt,
            "sudo apt-get install -y ",
            "libwebkit2gtk-4.1-0",
        ),
        (Gerenciador::Dnf, "sudo dnf install -y ", "webkit2gtk4.1"),
        (Gerenciador::Desconhecido, "instale ", "libwebkit2gtk-4.1-0"),
    ] {
        match preparo(Alvo::AppImage, &[], gerenciador) {
            Preparo::Bloqueado {
                faltando,
                comando,
                alternativa,
            } => {
                assert_eq!(faltando, vec!["fuse", webkit]);
                assert!(comando.starts_with(inicio), "{comando}");
                assert!(comando.contains(webkit), "{comando}");
                assert!(!comando.contains("fuse"), "{comando}");
                // Extrair nao resolve o WebKit ausente: oferecer a alternativa
                // aqui mandaria abrir um assistente que nao abre.
                assert_eq!(alternativa, None);
            }
            outro => panic!("esperava Bloqueado, veio {outro:?}"),
        }
    }
}

#[test]
fn appimage_no_fedora_reconhece_o_webkit_pelo_nome_do_rpm() {
    let p = preparo_do_sistema(
        Alvo::AppImage,
        "ID=fedora\n",
        "fuse\nwebkit2gtk4.1\nxdg-utils\n",
    );
    assert_eq!(
        p,
        Preparo::Completo {
            opcionais_faltando: Vec::new()
        }
    );
}

#[test]
fn appimage_aceita_a_libfuse2_como_fuse_presente() {
    // O runtime do AppImage carrega `libfuse.so.2`; no Ubuntu 22.04+ ela vem de
    // `libfuse2`/`libfuse2t64`, ao lado do `fuse3`, sem o pacote `fuse`.
    for lib in ["libfuse2", "libfuse2t64"] {
        let listagem = format!("{lib}\nfuse3\nlibwebkit2gtk-4.1-0\nxdg-utils\n");
        assert_eq!(
            preparo_do_sistema(Alvo::AppImage, "ID=ubuntu\n", &listagem),
            Preparo::Completo {
                opcionais_faltando: Vec::new()
            },
            "{lib}"
        );
    }
    // No Fedora a mesma biblioteca vem de `fuse-libs`.
    assert_eq!(
        preparo_do_sistema(
            Alvo::AppImage,
            "ID=fedora\n",
            "fuse-libs\nwebkit2gtk4.1\nxdg-utils\n"
        ),
        Preparo::Completo {
            opcionais_faltando: Vec::new()
        }
    );
    // `fuse3` sozinho nao traz a `libfuse.so.2`.
    assert!(matches!(
        preparo_do_sistema(
            Alvo::AppImage,
            "ID=ubuntu\n",
            "fuse3\nlibwebkit2gtk-4.1-0\n"
        ),
        Preparo::Bloqueado { .. }
    ));
}
