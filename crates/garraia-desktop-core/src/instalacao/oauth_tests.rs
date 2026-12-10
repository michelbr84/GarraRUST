//! Regras do retorno do login por navegador (#2089, S06).
//!
//! O navegador, o HTTP e a janela sao da casca. O que so pode ser decidido uma
//! vez — e provado aqui — e a correlacao do retorno: o `state` que voltou e o
//! que pedimos, o `code` existe e e decodificado uma unica vez, o provedor
//! recusando e um resultado (nao um sucesso vazio) e o `code_verifier` que a
//! casca guardou tem o formato que o protocolo aceita.

use super::oauth::{ErroOauth, desafio_s256, ler_callback, validar_verifier};

// Vetor do RFC 7636, Apendice B: o desafio e o SHA-256 do verifier em base64url
// sem preenchimento. Um codificador que emite `=` ou usa o alfabeto padrao
// erra este valor.
const VERIFIER_RFC: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
const DESAFIO_RFC: &str = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";

#[test]
fn desafio_s256_bate_o_vetor_do_rfc_7636() {
    assert_eq!(
        desafio_s256(VERIFIER_RFC).expect("verifier valido"),
        DESAFIO_RFC
    );
}

#[test]
fn verifier_fora_do_tamanho_do_protocolo_e_recusado() {
    // 43 e o minimo, 128 o maximo; um a menos e um a mais sao recusados.
    assert_eq!(validar_verifier(&"a".repeat(43)), Ok(()));
    assert_eq!(validar_verifier(&"a".repeat(128)), Ok(()));
    assert_eq!(
        validar_verifier(&"a".repeat(42)),
        Err(ErroOauth::VerifierInvalido)
    );
    assert_eq!(
        validar_verifier(&"a".repeat(129)),
        Err(ErroOauth::VerifierInvalido)
    );
}

#[test]
fn verifier_com_caractere_fora_do_alfabeto_e_recusado() {
    // O alfabeto e `[A-Za-z0-9-._~]`. `+`, `/` e `=` sao o base64 comum, nao o
    // url-safe, e um verifier assim nao casa com o desafio enviado.
    for ruim in ['+', '/', '=', ' '] {
        let mut v = "a".repeat(43);
        v.replace_range(0..1, &ruim.to_string());
        assert_eq!(
            validar_verifier(&v),
            Err(ErroOauth::VerifierInvalido),
            "{ruim:?}"
        );
    }
}

#[test]
fn desafio_de_verifier_invalido_nao_e_calculado() {
    // Calcular primeiro e validar depois deixaria um desafio pronto para uso
    // com um verifier que o provedor nao aceita.
    assert_eq!(desafio_s256("curto"), Err(ErroOauth::VerifierInvalido));
}

#[test]
fn callback_com_state_correspondente_devolve_o_code() {
    let q = "state=xyz123&code=SplxlOBeZQQYbYS6WxSbIA";
    assert_eq!(
        ler_callback(q, "xyz123").expect("callback valido"),
        "SplxlOBeZQQYbYS6WxSbIA"
    );
}

#[test]
fn callback_com_state_diferente_e_recusado() {
    let q = "state=outro&code=SplxlOBeZQQYbYS6WxSbIA";
    assert_eq!(ler_callback(q, "xyz123"), Err(ErroOauth::StateDivergente));
}

#[test]
fn callback_sem_state_e_recusado() {
    // Sem `state` nao ha como saber a quem o code pertence.
    let q = "code=SplxlOBeZQQYbYS6WxSbIA";
    assert_eq!(ler_callback(q, "xyz123"), Err(ErroOauth::StateDivergente));
}

#[test]
fn recusa_do_provedor_nao_vira_sucesso_vazio() {
    let q = "state=xyz123&error=access_denied&error_description=user%20denied";
    match ler_callback(q, "xyz123") {
        Err(ErroOauth::Recusado { motivo }) => {
            assert_eq!(motivo, "access_denied: user denied");
        }
        outro => panic!("recusa deveria ser ErroOauth::Recusado, veio {outro:?}"),
    }
}

#[test]
fn callback_sem_code_e_recusado() {
    let q = "state=xyz123";
    assert_eq!(ler_callback(q, "xyz123"), Err(ErroOauth::SemCodigo));
}

#[test]
fn code_repetido_e_ambiguo_e_nao_escolhe_o_primeiro() {
    // Dois `code` na mesma resposta: escolher um deles seria adivinhar.
    let q = "state=xyz123&code=primeiro&code=segundo";
    assert_eq!(ler_callback(q, "xyz123"), Err(ErroOauth::CallbackAmbiguo));
}

#[test]
fn code_e_porcentagem_decodificado_uma_vez() {
    // O code chega escapado pela URL; decodificar duas vezes trocaria `%2F`
    // literal por `/`.
    let q = "state=xyz123&code=a%2Fb%2Bc";
    assert_eq!(ler_callback(q, "xyz123").expect("callback valido"), "a/b+c");

    let q2 = "state=xyz123&code=a%252Fb";
    assert_eq!(
        ler_callback(q2, "xyz123").expect("callback valido"),
        "a%2Fb"
    );
}
