//! Testes da vista dos diretórios do assistente (#2085, S02).
//!
//! A vista é o que a tela mostra antes de qualquer plano: quais dos três
//! papéis existem, para onde apontam e — o ponto do critério — onde o formato
//! de instalação **não** permite escolha.

use super::diretorios_vista::{Fixacao, Papel, Vista, vista};
use crate::instalacao::plano::{Diretorios, ErroDiretorios, validar_diretorios};
use crate::instalacao::{Gerenciador, Origem};
use std::path::PathBuf;

/// Raiz absoluta nos três SO: `/home/u` é relativo no Windows (sem letra de
/// unidade), e a vista recusaria todo caminho antes do que o teste mede.
fn base() -> PathBuf {
    std::env::temp_dir().join("garraia-vista-teste")
}

fn dirs() -> Diretorios {
    Diretorios {
        programa: base().join(".local").join("bin"),
        dados: base().join(".garraia"),
        modelos: base().join("modelos"),
    }
}

fn papel(v: &Vista, p: Papel) -> &super::diretorios_vista::PapelVista {
    v.papeis.iter().find(|pv| pv.papel == p).expect("papel")
}

#[test]
fn pacote_nativo_fixa_programa_e_dados_mas_libera_modelos() {
    // O gerenciador possui os arquivos do pacote — inclusive a configuração
    // que ele instala. Os pesos de modelo são dados do usuário e continuam
    // podendo morar em outro disco.
    for (origem, gerenciador) in [
        (Origem::Deb, Gerenciador::Apt),
        (Origem::Rpm, Gerenciador::Rpm),
        (Origem::Msi, Gerenciador::Msi),
        (Origem::Nsis, Gerenciador::Nsis),
    ] {
        let v = vista(origem, Some(&dirs()));
        assert_eq!(v.codigo, "ok");
        assert_eq!(
            papel(&v, Papel::Programa).fixacao,
            Fixacao::Gerenciador(gerenciador)
        );
        assert_eq!(
            papel(&v, Papel::Dados).fixacao,
            Fixacao::Gerenciador(gerenciador)
        );
        assert_eq!(papel(&v, Papel::Modelos).fixacao, Fixacao::Livre);
        assert!(!papel(&v, Papel::Programa).escolhivel);
        assert!(!papel(&v, Papel::Dados).escolhivel);
        assert!(papel(&v, Papel::Modelos).escolhivel);
    }
}

#[test]
fn instalacao_direta_libera_os_tres_papeis() {
    for origem in [Origem::AppImage, Origem::Dmg, Origem::InstalacaoDireta] {
        let v = vista(origem, Some(&dirs()));
        assert_eq!(v.codigo, "ok");
        for p in [Papel::Programa, Papel::Dados, Papel::Modelos] {
            assert_eq!(papel(&v, p).fixacao, Fixacao::Livre);
            assert!(papel(&v, p).escolhivel);
        }
    }
}

#[test]
fn origem_desconhecida_nao_promete_nenhuma_escolha() {
    // Com origem desconhecida o plano já recusa; a vista não pode sugerir
    // campos de diretório que seriam descartados depois.
    let v = vista(Origem::Desconhecida, Some(&dirs()));
    assert_eq!(v.codigo, "informar_origem");
    for p in [Papel::Programa, Papel::Dados, Papel::Modelos] {
        assert_eq!(papel(&v, p).fixacao, Fixacao::Indefinida);
        assert!(!papel(&v, p).escolhivel);
    }
}

#[test]
fn sem_diretorios_a_vista_pede_para_definir() {
    let v = vista(Origem::AppImage, None);
    assert_eq!(v.codigo, "definir_diretorios");
    for p in [Papel::Programa, Papel::Dados, Papel::Modelos] {
        assert!(papel(&v, p).caminho.is_none());
    }
    // Sem caminhos ainda se sabe quem pode escolher: a tela mostra os campos
    // da instalação direta e oculta os do gerenciador.
    assert!(papel(&v, Papel::Programa).escolhivel);
    let deb = vista(Origem::Deb, None);
    assert!(!papel(&deb, Papel::Programa).escolhivel);
    assert!(papel(&deb, Papel::Modelos).escolhivel);
}

#[test]
fn diretorios_invalidos_saem_com_o_motivo_do_plano() {
    // A vista valida com a MESMA função do plano: se divergisse, a tela
    // aprovaria um conjunto que o executor recusa.
    let mut d = dirs();
    d.modelos = d.dados.clone();
    assert_eq!(
        validar_diretorios(&d),
        Err(ErroDiretorios::Iguais {
            a: "dados",
            b: "modelos",
        })
    );
    let v = vista(Origem::AppImage, Some(&d));
    assert_eq!(v.codigo, "corrigir_diretorios");
    assert_eq!(v.motivo, Some("iguais"));
}

#[test]
fn caminho_relativo_tambem_e_recusado_na_vista() {
    let mut d = dirs();
    d.dados = PathBuf::from("dados");
    let v = vista(Origem::AppImage, Some(&d));
    assert_eq!(v.codigo, "corrigir_diretorios");
    assert_eq!(v.motivo, Some("relativo"));
}

#[test]
fn caminho_com_ponto_ponto_e_recusado_na_vista() {
    let mut d = dirs();
    d.dados = base().join(".garraia").join("..").join(".garraia");
    let v = vista(Origem::AppImage, Some(&d));
    assert_eq!(v.codigo, "corrigir_diretorios");
    assert_eq!(v.motivo, Some("nao_normalizado"));
}

#[test]
fn cada_papel_tem_codigo_estavel_para_a_tela() {
    assert_eq!(Papel::Programa.codigo(), "programa");
    assert_eq!(Papel::Dados.codigo(), "dados");
    assert_eq!(Papel::Modelos.codigo(), "modelos");
    let v = vista(Origem::Deb, Some(&dirs()));
    for pv in &v.papeis {
        assert!(!pv.papel.codigo().is_empty());
        assert!(
            !pv.mensagem.is_empty(),
            "papel sem mensagem: {:?}",
            pv.papel
        );
    }
    assert!(!v.mensagem.is_empty());
}
