use super::*;
use std::fs;

fn pasta() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

fn com_config(dir: &tempfile::TempDir) -> &std::path::Path {
    fs::write(
        dir.path().join("config.yml"),
        "agent:\n  system_prompt: null\n",
    )
    .unwrap();
    dir.path()
}

fn com_id<'a>(dir: &'a tempfile::TempDir, id: &str) -> &'a std::path::Path {
    fs::write(dir.path().join(ARQUIVO_IDENTIDADE), format!("{id}\n")).unwrap();
    dir.path()
}

const ID: &str = "inst-0000aaaa-1111";

#[test]
fn pasta_sem_marcadores_e_nova_e_nao_recebe_escrita() {
    let dir = pasta();
    assert_eq!(identificar(dir.path()).unwrap(), Procedencia::Nova);
    assert!(matches!(
        garantir_dona(dir.path(), ID).unwrap_err(),
        ErroIdentidade::DestinoAusente
    ));
    let erro = gravar(dir.path(), ID, "config.yml", b"x").unwrap_err();
    assert!(matches!(erro, ErroIdentidade::DestinoAusente));
    assert!(!dir.path().join("config.yml").exists());
}

#[test]
fn pasta_inexistente_nao_e_criada_nem_substituida() {
    let base = pasta();
    let alvo = base.path().join("nao-existe");
    assert!(matches!(
        identificar(&alvo).unwrap_err(),
        ErroIdentidade::DestinoAusente
    ));
    let erro = gravar(&alvo, ID, "config.yml", b"x").unwrap_err();
    assert!(matches!(erro, ErroIdentidade::DestinoAusente));
    assert!(!alvo.exists(), "nenhum diretorio inventado");
    assert_eq!(fs::read_dir(base.path()).unwrap().count(), 0);
}

#[test]
fn identidade_valida_libera_so_a_propria_dona() {
    let dir = pasta();
    com_id(&dir, ID);
    assert_eq!(
        identificar(dir.path()).unwrap(),
        Procedencia::DestaInstalacao { id: ID.to_string() }
    );
    garantir_dona(dir.path(), ID).unwrap();
    let erro = garantir_dona(dir.path(), "outra-9999bbbb").unwrap_err();
    match erro {
        ErroIdentidade::OutraInstalacao {
            esperado,
            encontrado,
        } => {
            assert_eq!(esperado, "outra-9999bbbb");
            assert_eq!(encontrado, ID);
        }
        outro => panic!("esperava OutraInstalacao, veio {outro:?}"),
    }
}

#[test]
fn identidade_nao_depende_do_caminho() {
    let a = pasta();
    com_id(&a, ID);
    let b = pasta();
    // Copia da instalacao em outro caminho: mesma identidade.
    fs::copy(
        a.path().join(ARQUIVO_IDENTIDADE),
        b.path().join(ARQUIVO_IDENTIDADE),
    )
    .unwrap();
    assert_eq!(
        identificar(b.path()).unwrap(),
        Procedencia::DestaInstalacao { id: ID.to_string() }
    );
    gravar(b.path(), ID, "config.yml", b"novo").unwrap();
    assert_eq!(
        fs::read_to_string(b.path().join("config.yml")).unwrap(),
        "novo"
    );
    assert!(
        !a.path().join("config.yml").exists(),
        "gravar na copia nao toca a original"
    );
}

#[test]
fn instalacao_legada_exige_adocao_explicita() {
    let dir = pasta();
    com_config(&dir);
    assert_eq!(identificar(dir.path()).unwrap(), Procedencia::Legada);
    assert!(matches!(
        gravar(dir.path(), ID, "config.yml", b"novo").unwrap_err(),
        ErroIdentidade::AdocaoNecessaria
    ));
    assert_eq!(
        fs::read_to_string(dir.path().join("config.yml")).unwrap(),
        "agent:\n  system_prompt: null\n"
    );

    // Sem confirmacao, nada e escrito.
    assert!(matches!(
        adotar_legada(dir.path(), ID, false).unwrap_err(),
        ErroIdentidade::AdocaoNecessaria
    ));
    assert!(!dir.path().join(ARQUIVO_IDENTIDADE).exists());

    // Com confirmacao, a identidade entra e destrava a escrita.
    adotar_legada(dir.path(), ID, true).unwrap();
    assert_eq!(
        identificar(dir.path()).unwrap(),
        Procedencia::DestaInstalacao { id: ID.to_string() }
    );
    gravar(dir.path(), ID, "config.yml", b"novo").unwrap();
    assert_eq!(
        fs::read_to_string(dir.path().join("config.yml")).unwrap(),
        "novo"
    );
}

#[test]
fn adocao_nao_sobrescreve_identidade_existente() {
    let dir = pasta();
    com_id(&dir, ID);
    let erro = adotar_legada(dir.path(), "outra-9999bbbb", true).unwrap_err();
    assert!(matches!(erro, ErroIdentidade::OutraInstalacao { .. }));
    assert_eq!(
        fs::read_to_string(dir.path().join(ARQUIVO_IDENTIDADE))
            .unwrap()
            .trim(),
        ID
    );
}

#[test]
fn identidade_invalida_e_recusada_sem_escrita() {
    let dir = pasta();
    for ruim in [
        "",
        "   ",
        "../../etc",
        "curto",
        &"a".repeat(65),
        "id com espaco",
    ] {
        fs::write(dir.path().join(ARQUIVO_IDENTIDADE), ruim).unwrap();
        assert!(
            matches!(
                identificar(dir.path()).unwrap_err(),
                ErroIdentidade::IdInvalido
            ),
            "id {ruim:?} deveria ser invalido"
        );
        assert!(matches!(
            gravar(dir.path(), ID, "config.yml", b"x").unwrap_err(),
            ErroIdentidade::IdInvalido
        ));
        assert!(!dir.path().join("config.yml").exists());
    }
}

#[test]
fn arquivos_do_gateway_e_da_config_alheia_nunca_sao_escritos() {
    let dir = pasta();
    com_id(&dir, ID);
    fs::write(dir.path().join("gateway.lock"), b"").unwrap();
    fs::write(dir.path().join("config_alheia.yml"), b"alheia").unwrap();
    for nome in ["gateway.lock", "instalacao.id", "config_alheia.yml"] {
        let erro = gravar(dir.path(), ID, nome, b"invasor").unwrap_err();
        assert!(
            matches!(erro, ErroIdentidade::Reservado { .. }),
            "{nome}: {erro:?}"
        );
    }
    assert_eq!(fs::read(dir.path().join("gateway.lock")).unwrap(), b"");
    assert_eq!(
        fs::read(dir.path().join("config_alheia.yml")).unwrap(),
        b"alheia"
    );
}

#[test]
fn nome_com_caminho_ou_hifen_inicial_e_recusado() {
    let dir = pasta();
    com_id(&dir, ID);
    for nome in ["../fora.yml", "sub/config.yml", "a\\b", "", "-rf", ".."] {
        let erro = gravar(dir.path(), ID, nome, b"x").unwrap_err();
        assert!(
            matches!(erro, ErroIdentidade::NomeInvalido { .. }),
            "{nome:?}: {erro:?}"
        );
    }
    assert!(!dir.path().join("fora.yml").exists());
}

#[test]
fn pasta_que_e_link_simbolico_nao_recebe_escrita() {
    let real = pasta();
    com_id(&real, ID);
    let base = pasta();
    let link = base.path().join("atalho");
    #[cfg(unix)]
    std::os::unix::fs::symlink(real.path(), &link).unwrap();
    // No Windows o link equivalente é o symlink de diretório; runs privilegiados
    // (como os hosted runners) criam sem Developer Mode. Se o ambiente recusar,
    // o teste falha alto em vez de sair cedo e deixar o assert inalcançável.
    #[cfg(windows)]
    std::os::windows::fs::symlink_dir(real.path(), &link)
        .expect("windows runner deve permitir symlink de diretório");

    assert!(matches!(
        identificar(&link).unwrap_err(),
        ErroIdentidade::DestinoSimbolico
    ));
    assert!(matches!(
        gravar(&link, ID, "config.yml", b"x").unwrap_err(),
        ErroIdentidade::DestinoSimbolico
    ));
    assert!(!real.path().join("config.yml").exists());
}

#[test]
fn escrita_valida_troca_o_conteudo_e_nao_deixa_temporario() {
    let dir = pasta();
    com_id(&dir, ID);
    fs::write(dir.path().join("config.yml"), b"antigo").unwrap();
    gravar(dir.path(), ID, "config.yml", b"conteudo novo inteiro").unwrap();
    assert_eq!(
        fs::read_to_string(dir.path().join("config.yml")).unwrap(),
        "conteudo novo inteiro"
    );
    let sobrando: Vec<_> = fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .filter(|n| n.contains(".tmp-"))
        .collect();
    assert!(sobrando.is_empty(), "temporarios sobraram: {sobrando:?}");
}

#[test]
fn mutacao_da_identidade_entre_checagem_e_rename_descarta_o_temporario() {
    let dir = pasta();
    com_id(&dir, ID);
    let temporario = dir.path().join(format!(".config.yml.tmp-{ID}"));
    let destino = dir.path().join("config.yml");
    fs::write(&temporario, b"meio").unwrap();

    // A identidade estava certa na primeira checagem (acima) e muda antes do
    // rename, que e exatamente a janela de corrida.
    fs::write(dir.path().join(ARQUIVO_IDENTIDADE), "intrusa-0000cccc").unwrap();
    let erro = aplicar_rename(dir.path(), ID, &temporario, &destino).unwrap_err();
    assert!(matches!(erro, ErroIdentidade::IdentidadeMudou), "{erro:?}");
    assert!(!destino.exists(), "destino intocado");
    assert!(!temporario.exists(), "temporario descartado");
}
