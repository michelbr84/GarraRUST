//! Testes do plano de execução da instalação (#2085, S02).
//!
//! Puro como o pré-voo: nada aqui toca disco, rede ou processo. O que se prova
//! é a **ordem** das etapas, **onde** a elevação é pedida e o que o plano se
//! recusa a planejar (diretórios sobrepostos, origem desconhecida).

use super::plano::*;
use crate::instalacao::{Gerenciador, Origem};
use std::path::PathBuf;

/// Base absoluta e portátil: `Path::is_absolute` difere entre Unix e Windows,
/// e um fixture `/opt/...` faria o teste de diretórios falhar no Windows sem
/// que a regra estivesse errada.
fn base() -> PathBuf {
    std::env::temp_dir().join("garraia-plano-teste")
}

fn dirs() -> Diretorios {
    Diretorios {
        programa: base().join("programa"),
        dados: base().join("dados"),
        modelos: base().join("modelos"),
    }
}

fn tamanhos() -> Tamanhos {
    Tamanhos {
        download: 40_000_000,
        instalado: 120_000_000,
    }
}

fn entrada(instalada: Option<Origem>, nova: Origem) -> EntradaPlano {
    EntradaPlano {
        instalada,
        nova,
        dirs: dirs(),
        programa_do_sistema: false,
        tamanhos: tamanhos(),
    }
}

fn etapas(plano: &Plano) -> Vec<Etapa> {
    plano.passos().iter().map(|p| p.etapa).collect()
}

// ---------------------------------------------------------------------------
// Instalação limpa
// ---------------------------------------------------------------------------

#[test]
fn instalacao_limpa_deb_planeja_baixar_verificar_instalar_e_atalho() {
    let plano = planejar(entrada(None, Origem::Deb)).expect("plano valido");

    assert_eq!(
        etapas(&plano),
        vec![
            Etapa::Baixar,
            Etapa::VerificarArtefato,
            Etapa::InstalarPacoteNativo,
            Etapa::CriarAtalho,
        ]
    );
    // Instalação limpa não remove nada.
    assert!(!plano.tem_passo_destrutivo());
    // O gerenciador nativo escreve no sistema: só ele pede elevação.
    let elevacoes: Vec<bool> = plano.passos().iter().map(|p| p.elevacao).collect();
    assert_eq!(elevacoes, vec![false, false, true, false]);
    assert!(plano.requer_elevacao());
}

#[test]
fn instalacao_limpa_appimage_substitui_arquivo_sem_elevacao_em_diretorio_do_usuario() {
    let plano = planejar(entrada(None, Origem::AppImage)).expect("plano valido");

    assert_eq!(
        etapas(&plano),
        vec![
            Etapa::Baixar,
            Etapa::VerificarArtefato,
            Etapa::SubstituirBinario,
            Etapa::CriarAtalho,
        ]
    );
    assert!(!plano.requer_elevacao(), "AppImage do usuário não eleva");
}

#[test]
fn instalacao_limpa_dmg_nao_pede_elevacao_em_aplicacoes_do_usuario() {
    let mut e = entrada(None, Origem::Dmg);
    e.dirs.programa = base().join("Applications").join("Garra.app");
    let plano = planejar(e).expect("plano valido");

    assert!(etapas(&plano).contains(&Etapa::SubstituirBinario));
    assert!(!plano.requer_elevacao());
}

// ---------------------------------------------------------------------------
// Atualização
// ---------------------------------------------------------------------------

#[test]
fn upgrade_deb_sobre_deb_nao_remove_e_usa_o_gerenciador() {
    let plano = planejar(entrada(Some(Origem::Deb), Origem::Deb)).expect("plano valido");

    assert!(!plano.tem_passo_destrutivo());
    assert!(etapas(&plano).contains(&Etapa::InstalarPacoteNativo));
    assert_eq!(
        plano.escolha_programa(),
        EscolhaPrograma::Fixo(Gerenciador::Apt)
    );
}

#[test]
fn upgrade_appimage_em_diretorio_do_sistema_pede_elevacao_apenas_na_substituicao() {
    let mut e = entrada(Some(Origem::AppImage), Origem::AppImage);
    e.dirs.programa = base().join("sistema").join("Garra.AppImage");
    e.programa_do_sistema = true;
    let plano = planejar(e).expect("plano valido");

    let elevados: Vec<Etapa> = plano
        .passos()
        .iter()
        .filter(|p| p.elevacao)
        .map(|p| p.etapa)
        .collect();
    assert_eq!(elevados, vec![Etapa::SubstituirBinario]);
}

#[test]
fn troca_de_formato_inclui_remocao_previa_destrutiva_antes_de_instalar() {
    // deb → AppImage: o dpkg continua dono de /usr/bin; instalar por cima sem
    // remover deixaria dois binários disputando o mesmo caminho.
    let plano = planejar(entrada(Some(Origem::Deb), Origem::AppImage)).expect("plano valido");
    let es = etapas(&plano);
    let remocao = es
        .iter()
        .position(|e| *e == Etapa::RemoverAnterior)
        .expect("troca de formato remove antes");
    let instalar = es
        .iter()
        .position(|e| *e == Etapa::SubstituirBinario)
        .expect("troca de formato instala o novo");

    assert!(remocao < instalar, "remocao precede a instalacao: {es:?}");
    let passo = &plano.passos()[remocao];
    assert!(passo.destrutivo);
    assert!(passo.elevacao, "remover pacote nativo exige elevacao");
}

#[test]
fn upgrade_preserva_configuracao_e_dados() {
    let plano = planejar(entrada(Some(Origem::Deb), Origem::Deb)).expect("plano valido");
    // Atualizar não repete onboarding nem remove nada: o mesmo fluxo da
    // instalação limpa, sem etapa de remoção e sem reescrever configuração.
    assert_eq!(
        etapas(&plano),
        vec![
            Etapa::Baixar,
            Etapa::VerificarArtefato,
            Etapa::InstalarPacoteNativo,
            Etapa::CriarAtalho,
        ]
    );
    assert!(!plano.tem_passo_destrutivo());
}

#[test]
fn totais_somam_download_e_instalado() {
    let plano = planejar(entrada(Some(Origem::Deb), Origem::Deb)).expect("plano valido");

    assert_eq!(plano.download_total(), tamanhos().download);
    assert_eq!(
        plano.disco_total(),
        tamanhos().download + tamanhos().instalado
    );
}

// ---------------------------------------------------------------------------
// Diretórios
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Espaço em disco
// ---------------------------------------------------------------------------

#[test]
fn instalacao_limpa_precisa_so_do_download_e_do_instalado() {
    let plano = planejar(entrada(None, Origem::Deb)).expect("plano valido");

    assert_eq!(plano.espaco_necessario(500_000_000), plano.disco_total());
}

#[test]
fn atualizacao_soma_a_copia_de_backup_dos_dados_ao_pico() {
    let plano = planejar(entrada(Some(Origem::Deb), Origem::Deb)).expect("plano valido");

    assert_eq!(
        plano.espaco_necessario(900_000_000),
        plano.disco_total() + 900_000_000
    );
}

#[test]
fn atualizacao_sem_dados_nao_soma_backup() {
    let plano = planejar(entrada(Some(Origem::Deb), Origem::Deb)).expect("plano valido");

    assert_eq!(plano.espaco_necessario(0), plano.disco_total());
}

#[test]
fn verificacao_de_espaco_do_plano_bloqueia_quando_falta_o_backup() {
    let plano = planejar(entrada(Some(Origem::Deb), Origem::Deb)).expect("plano valido");
    // Cabe o download+instalado, mas não a cópia dos 300 MB de dados antes da troca.
    let disponivel = plano.disco_total() + 100_000_000;

    let v = plano.verificar_espaco(disponivel, 300_000_000);

    assert!(v.bloqueia(), "faltando o backup o pre-voo precisa bloquear");
    match v.situacao {
        crate::instalacao::Situacao::Falha(msg) => {
            assert!(
                msg.contains("backup"),
                "a mensagem precisa citar o backup: {msg}"
            );
        }
        outro => panic!("esperava Falha, veio {outro:?}"),
    }
}

#[test]
fn verificacao_de_espaco_do_plano_aprova_quando_cabe_com_backup() {
    let plano = planejar(entrada(Some(Origem::Deb), Origem::Deb)).expect("plano valido");

    let v = plano.verificar_espaco(plano.espaco_necessario(300_000_000), 300_000_000);

    assert!(!v.bloqueia());
    assert_eq!(v.situacao, crate::instalacao::Situacao::Ok);
}

#[test]
fn diretorios_disjuntos_sao_aceitos() {
    validar_diretorios(&dirs()).expect("diretorios separados");
}

#[test]
fn diretorios_iguais_sao_rejeitados() {
    let mut d = dirs();
    d.dados = d.programa.clone();
    assert_eq!(
        validar_diretorios(&d),
        Err(ErroDiretorios::Iguais {
            a: "programa",
            b: "dados",
        })
    );
}

#[test]
fn diretorios_do_assistente_valem_no_plano() {
    // O destino do assistente guarda os modelos sob os dados — é o layout
    // padrão de uma instalação do usuário. O plano tem de aceitar o mesmo
    // conjunto: recusar aqui impediria planejar a instalação que a tela já
    // decidiu, e só apareceria no fim do assistente.
    let destino = crate::setup::Destino::novo(
        base().join("programa"),
        base().join("dados"),
        base().join("dados").join("modelos"),
    )
    .expect("o destino do assistente aceita modelos sob dados");
    let d = Diretorios::de_escolhas(&destino);
    assert_eq!(
        (d.programa.clone(), d.dados.clone(), d.modelos.clone()),
        (destino.programa, destino.dados, destino.modelos)
    );
    assert_eq!(validar_diretorios(&d), Ok(()));
}

#[test]
fn dados_dentro_do_programa_sao_rejeitados() {
    // Substituir o programa apagaria a configuração junto.
    let mut d = dirs();
    d.dados = d.programa.join("dados");
    assert_eq!(
        validar_diretorios(&d),
        Err(ErroDiretorios::Sobreposto {
            interno: "dados",
            externo: "programa",
        })
    );
}

#[test]
fn programa_dentro_dos_dados_e_rejeitado() {
    // Restaurar/limpar dados apagaria o binário; o backup dos dados copiaria o
    // programa inteiro.
    let mut d = dirs();
    d.programa = d.dados.join("programa");
    assert_eq!(
        validar_diretorios(&d),
        Err(ErroDiretorios::Sobreposto {
            interno: "programa",
            externo: "dados",
        })
    );
}

#[test]
fn modelos_dentro_do_programa_sao_rejeitados() {
    let mut d = dirs();
    d.modelos = d.programa.join("modelos");
    assert_eq!(
        validar_diretorios(&d),
        Err(ErroDiretorios::Sobreposto {
            interno: "modelos",
            externo: "programa",
        })
    );
}

#[test]
fn caminho_relativo_e_rejeitado() {
    let mut d = dirs();
    d.modelos = PathBuf::from("modelos");
    assert_eq!(
        validar_diretorios(&d),
        Err(ErroDiretorios::Relativo("modelos"))
    );
}

#[test]
fn caminho_vazio_e_rejeitado() {
    let mut d = dirs();
    d.dados = PathBuf::from("");
    assert_eq!(validar_diretorios(&d), Err(ErroDiretorios::Vazio("dados")));
}

#[test]
fn parent_dir_que_esconde_sobreposicao_e_rejeitado() {
    // `.../outro/../programa/dados` é fisicamente `.../programa/dados`, mas
    // `starts_with` compara componentes e não enxerga o `..`: a validação
    // aceitaria dados dentro do programa (o upgrade apagaria a configuração).
    let mut d = dirs();
    d.dados = base()
        .join("outro")
        .join("..")
        .join("programa")
        .join("dados");
    assert_eq!(
        validar_diretorios(&d),
        Err(ErroDiretorios::NaoNormalizado("dados"))
    );
}

#[test]
fn parent_dir_no_programa_e_rejeitado_mesmo_sem_sobreposicao_aparente() {
    let mut d = dirs();
    d.programa = base().join("programa").join("..").join("programa");
    assert_eq!(
        validar_diretorios(&d),
        Err(ErroDiretorios::NaoNormalizado("programa"))
    );
}

#[cfg(windows)]
#[test]
fn variacao_de_caixa_no_windows_e_o_mesmo_caminho() {
    // NTFS não distingue `Programa` de `programa`; a checagem por componentes
    // distingue, então o plano aceitaria dados fisicamente dentro do programa.
    let mut d = dirs();
    d.programa = base().join("Programa");
    d.dados = base().join("programa").join("dados");
    assert_eq!(
        validar_diretorios(&d),
        Err(ErroDiretorios::Sobreposto {
            interno: "dados",
            externo: "programa",
        })
    );
}

#[cfg(windows)]
#[test]
fn variacao_de_caixa_no_windows_conta_como_igualdade() {
    let mut d = dirs();
    d.programa = base().join("Garra");
    d.dados = base().join("GARRA");
    assert_eq!(
        validar_diretorios(&d),
        Err(ErroDiretorios::Iguais {
            a: "programa",
            b: "dados",
        })
    );
}

#[cfg(not(windows))]
#[test]
fn no_unix_caixa_diferente_continua_sendo_caminho_diferente() {
    // Controle: o dobramento de caixa é só do Windows; no Unix `Garra` e
    // `garra` são diretórios distintos e não podem ser recusados.
    let mut d = dirs();
    d.programa = base().join("Garra");
    d.dados = base().join("garra");
    validar_diretorios(&d).expect("caixa diferente e caminho diferente no unix");
}

// ---------------------------------------------------------------------------
// Recusas
// ---------------------------------------------------------------------------

#[test]
fn origem_desconhecida_nao_gera_plano() {
    let r = planejar(entrada(Some(Origem::Desconhecida), Origem::AppImage));
    assert!(matches!(r, Err(ErroPlano::EstrategiaIndefinida)));
}

#[test]
fn diretorios_invalidos_impedem_o_plano() {
    let mut e = entrada(None, Origem::Deb);
    e.dirs.dados = e.dirs.programa.join("dados");
    assert!(matches!(planejar(e), Err(ErroPlano::Diretorios(_))));
}
