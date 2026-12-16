//! Testes da conferência da instância executada (#2085, S02).
//!
//! A conclusão da atualização ([`super::atualizacao::Atualizacao::concluir`])
//! recebe a versão que a casca leu. Ela prova que a **versão subiu**, não que o
//! processo que respondeu é a instalação de destino: duas instalações da mesma
//! versão respondem o mesmo número, e um serviço antigo ainda no ar responde a
//! versão antiga com o diretório certo. A issue #2085 exige confirmar versão
//! **e** instância realmente executadas após o restart.
//!
//! Os testes fixam que a confirmação só existe com os dois fatos relatados pelo
//! processo vivo e ambos casando com o esperado. Versão igual com instância
//! diferente reprova — é o teste que mata "só comparar a versão".

use super::conferencia_execucao::{Esperado, Observado, Recusa, conferir};

fn esperado() -> Esperado {
    Esperado {
        id: "3f2c8a1b7d4e5f60718293a4b5c6d7e8".to_owned(),
        versao: "0.6.0".to_owned(),
    }
}

fn observado(versao: &str, id: &str) -> Observado {
    Observado {
        versao: Some(versao.to_owned()),
        id: Some(id.to_owned()),
    }
}

#[test]
fn versao_e_instancia_iguais_confirmam() {
    let e = esperado();
    let confirmado = conferir(&e, &observado("0.6.0", "3f2c8a1b7d4e5f60718293a4b5c6d7e8"))
        .expect("os dois fatos casam com o esperado");
    assert_eq!(confirmado.versao, "0.6.0");
    assert_eq!(confirmado.id, e.id);
}

#[test]
fn processo_sem_resposta_nao_confirma() {
    let r = conferir(&esperado(), &Observado::default());
    assert_eq!(r, Err(Recusa::SemResposta));
}

#[test]
fn versao_divergente_recusa() {
    let r = conferir(
        &esperado(),
        &observado("0.5.4", "3f2c8a1b7d4e5f60718293a4b5c6d7e8"),
    );
    assert_eq!(
        r,
        Err(Recusa::VersaoDivergente {
            alvo: "0.6.0".to_owned(),
            relatada: "0.5.4".to_owned(),
        })
    );
}

/// O teste central: mesma versão, outra instalação. Um gate que só compare
/// versão aprova este caso — e é exatamente o erro que o módulo existe para
/// impedir.
#[test]
fn mesma_versao_outra_instancia_recusa() {
    let r = conferir(
        &esperado(),
        &observado("0.6.0", "9999999999999999999999999999999999"),
    );
    assert_eq!(
        r,
        Err(Recusa::InstanciaDivergente {
            esperado: "3f2c8a1b7d4e5f60718293a4b5c6d7e8".to_owned(),
            relatado: "9999999999999999999999999999999999".to_owned(),
        })
    );
}

#[test]
fn identidade_nao_relatada_recusa() {
    let o = Observado {
        versao: Some("0.6.0".to_owned()),
        id: None,
    };
    assert_eq!(
        conferir(&esperado(), &o),
        Err(Recusa::IdentidadeNaoRelatada)
    );
}

#[test]
fn versao_nao_relatada_recusa() {
    let o = Observado {
        versao: Some("  ".to_owned()),
        id: Some("3f2c8a1b7d4e5f60718293a4b5c6d7e8".to_owned()),
    };
    assert_eq!(conferir(&esperado(), &o), Err(Recusa::VersaoNaoRelatada));
}

#[test]
fn relato_vazio_de_instancia_recusa() {
    let r = conferir(&esperado(), &observado("0.6.0", ""));
    assert_eq!(r, Err(Recusa::IdentidadeNaoRelatada));
}

#[test]
fn esperado_sem_versao_recusa() {
    let e = Esperado {
        id: "3f2c8a1b7d4e5f60718293a4b5c6d7e8".to_owned(),
        versao: " ".to_owned(),
    };
    let r = conferir(&e, &observado("0.6.0", "3f2c8a1b7d4e5f60718293a4b5c6d7e8"));
    assert_eq!(r, Err(Recusa::EsperadoInvalido));
}

#[test]
fn esperado_com_id_invalido_recusa() {
    let e = Esperado {
        id: "curto".to_owned(),
        versao: "0.6.0".to_owned(),
    };
    let r = conferir(&e, &observado("0.6.0", "curto"));
    assert_eq!(r, Err(Recusa::EsperadoInvalido));
}
