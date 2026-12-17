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

// ---------------------------------------------------------------------------
// Troca do `code` por chave (#2089, S06) — contrato oficial do OpenRouter:
// POST https://openrouter.ai/api/v1/auth/keys, JSON
// {code, code_verifier, code_challenge_method: "S256"} -> {"key": "..."}.
// ---------------------------------------------------------------------------

use super::oauth::{MOTIVO_TROCA_MAX, RESPOSTA_TROCA_MAX, corpo_troca, ler_resposta_troca};

#[test]
fn corpo_troca_bate_o_contrato_oficial_do_openrouter() {
    let corpo = corpo_troca("codigo-123", VERIFIER_RFC).expect("troca valida");
    let json: serde_json::Value = serde_json::from_str(&corpo).expect("JSON valido");
    assert_eq!(json["code"], "codigo-123");
    assert_eq!(json["code_verifier"], VERIFIER_RFC);
    assert_eq!(json["code_challenge_method"], "S256");
    // O provedor recebe exatamente estes tres campos: um quarto campo seria
    // contrato inventado.
    assert_eq!(json.as_object().expect("objeto").len(), 3);
}

#[test]
fn corpo_troca_escapa_code_para_json_valido() {
    // O `code` vem de uma URL; se ele trouxer aspas ou barra invertida, o
    // corpo tem de continuar sendo JSON valido e devolver o mesmo valor.
    let code = "a\"b\\c";
    let corpo = corpo_troca(code, VERIFIER_RFC).expect("troca valida");
    let json: serde_json::Value = serde_json::from_str(&corpo).expect("JSON valido");
    assert_eq!(json["code"], code);
}

#[test]
fn corpo_troca_recusa_verifier_fora_do_protocolo() {
    // Mandar um verifier que o provedor nao reconhece troca falha adiantada
    // por falha silenciosa depois do navegador fechar.
    assert_eq!(
        corpo_troca("codigo-123", "curto"),
        Err(ErroOauth::VerifierInvalido)
    );
}

#[test]
fn corpo_troca_recusa_code_vazio() {
    assert_eq!(
        corpo_troca("", VERIFIER_RFC),
        Err(ErroOauth::CodigoInvalido)
    );
    assert_eq!(
        corpo_troca("   ", VERIFIER_RFC),
        Err(ErroOauth::CodigoInvalido)
    );
    // Quebra de linha/controle no code tambem e recusada, nao enviada.
    assert_eq!(
        corpo_troca("a\nb", VERIFIER_RFC),
        Err(ErroOauth::CodigoInvalido)
    );
}

#[test]
fn corpo_troca_volta_em_memoria_zerada_sem_realocar() {
    // #2272: o corpo carrega o verifier, entao ele tem de voltar em
    // `Zeroizing` (o tipo e fixado aqui em tempo de compilacao) e ser montado
    // com a capacidade exata, sem realocacao que deixe copia solta no heap.
    let corpo: zeroize::Zeroizing<String> =
        corpo_troca("a\"b\\c-é", VERIFIER_RFC).expect("troca valida");
    assert_eq!(corpo.len(), corpo.capacity());
    let json: serde_json::Value = serde_json::from_str(&corpo).expect("JSON valido");
    assert_eq!(json["code"], "a\"b\\c-é");
    assert_eq!(json["code_verifier"], VERIFIER_RFC);
}

#[test]
fn corpo_troca_nao_passa_o_verifier_por_value_intermediario() {
    // Um `serde_json::json!`/`Value` no meio do caminho deixaria copias do
    // verifier que o `Zeroizing` do retorno nao alcanca (#2272).
    // O checkout do Windows traz CRLF: normaliza antes de procurar o fim.
    let fonte = include_str!("oauth.rs").replace("\r\n", "\n");
    let inicio = fonte
        .find("pub fn corpo_troca")
        .expect("corpo_troca existe");
    let fim = inicio + fonte[inicio..].find("\n}\n").expect("fim de corpo_troca");
    let corpo = &fonte[inicio..fim];
    assert!(!corpo.contains("json!"), "corpo_troca nao monta via json!");
    assert!(
        !corpo.contains("to_string()"),
        "corpo_troca nao copia para String"
    );
}

#[test]
fn resposta_com_chave_e_aceita() {
    let chave = ler_resposta_troca(200, r#"{"key":"sk-or-v1-abc123"}"#).expect("resposta valida");
    assert_eq!(chave.chave(), "sk-or-v1-abc123");
}

#[test]
fn chave_nao_aparece_em_debug() {
    // A chave e um segredo: um `{:?}` acidental (log, panic, mensagem de erro)
    // nao pode imprimi-la.
    let chave = ler_resposta_troca(200, r#"{"key":"sk-or-v1-segredo"}"#).expect("resposta valida");
    let debug = format!("{chave:?}");
    assert!(
        !debug.contains("sk-or-v1-segredo"),
        "Debug vazou a chave: {debug}"
    );
}

#[test]
fn resposta_sem_chave_e_recusada() {
    assert_eq!(
        ler_resposta_troca(200, r#"{"ok":true}"#),
        Err(ErroOauth::SemChave)
    );
    assert_eq!(
        ler_resposta_troca(200, r#"{"key":""}"#),
        Err(ErroOauth::SemChave)
    );
    assert_eq!(
        ler_resposta_troca(200, r#"{"key":"   "}"#),
        Err(ErroOauth::SemChave)
    );
}

#[test]
fn chave_com_caractere_de_controle_e_recusada() {
    // Chave com espaco ou controle (colada/corrompida) nao e chave: gravar
    // isso faria o runtime autenticar com lixo.
    assert_eq!(
        ler_resposta_troca(200, r#"{"key":"sk-or 123"}"#),
        Err(ErroOauth::ChaveInvalida)
    );
    assert_eq!(
        ler_resposta_troca(200, r#"{"key":"sk-or\n123"}"#),
        Err(ErroOauth::ChaveInvalida)
    );
}

#[test]
fn resposta_nao_json_e_recusada() {
    assert_eq!(
        ler_resposta_troca(200, "<html>oops</html>"),
        Err(ErroOauth::RespostaInvalida)
    );
    assert_eq!(
        ler_resposta_troca(200, ""),
        Err(ErroOauth::RespostaInvalida)
    );
}

#[test]
fn status_nao_2xx_e_recusado_com_motivo_do_corpo() {
    let erro = ler_resposta_troca(403, r#"{"error":{"message":"invalid code","code":403}}"#);
    match erro {
        Err(ErroOauth::TrocaRecusada { motivo }) => {
            assert!(motivo.contains("invalid code"), "motivo: {motivo}");
        }
        outro => panic!("403 deveria ser TrocaRecusada, veio {outro:?}"),
    }
    // Sem corpo legivel o motivo ainda diz o status, sem inventar sucesso.
    match ler_resposta_troca(500, "") {
        Err(ErroOauth::TrocaRecusada { motivo }) => assert!(motivo.contains("500"), "{motivo}"),
        outro => panic!("500 deveria ser TrocaRecusada, veio {outro:?}"),
    }
}

#[test]
fn erro_no_corpo_com_status_200_nao_e_sucesso() {
    // Alguns gateways respondem 200 com o erro no corpo: sem esta guarda a
    // casca seguiria como autenticada sem chave nenhuma.
    match ler_resposta_troca(200, r#"{"error":"invalid_verifier"}"#) {
        Err(ErroOauth::TrocaRecusada { motivo }) => {
            assert!(motivo.contains("invalid_verifier"), "motivo: {motivo}");
        }
        outro => panic!("erro no corpo deveria ser TrocaRecusada, veio {outro:?}"),
    }
}

#[test]
fn chave_e_erro_juntos_sao_resposta_ambigua() {
    // Nao escolher a chave quando o corpo tambem declara erro.
    assert_eq!(
        ler_resposta_troca(200, r#"{"key":"sk-or-v1-x","error":"consumed"}"#),
        Err(ErroOauth::RespostaInvalida)
    );
}

#[test]
fn chave_do_provedor_e_comparavel_sem_expor_o_valor() {
    // PartialEq pelo valor e util nos testes da casca; o Debug continua redigido.
    let a = ler_resposta_troca(200, r#"{"key":"sk-or-v1-abc"}"#).expect("ok");
    let b = ler_resposta_troca(200, r#"{"key":"sk-or-v1-abc"}"#).expect("ok");
    let c = ler_resposta_troca(200, r#"{"key":"sk-or-v1-outra"}"#).expect("ok");
    assert_eq!(a, b);
    assert_ne!(a, c);
}

#[test]
fn corpo_acima_do_teto_e_recusado_sem_interpretar() {
    // JSON valido e com chave, mas maior que o contrato: nao vira sucesso.
    let enchimento = "x".repeat(RESPOSTA_TROCA_MAX);
    let corpo = format!(r#"{{"key":"sk-or-v1-abc","lixo":"{enchimento}"}}"#);
    assert_eq!(
        ler_resposta_troca(200, &corpo),
        Err(ErroOauth::RespostaInvalida)
    );
    assert_eq!(
        ler_resposta_troca(400, &corpo),
        Err(ErroOauth::RespostaInvalida)
    );
}

#[test]
fn motivo_do_provedor_sai_cortado_e_sem_controle() {
    let longo = "Z".repeat(5000);
    let corpo = format!(r#"{{"error":"linha1\nlinha2\u0007{longo}"}}"#);
    match ler_resposta_troca(400, &corpo) {
        Err(ErroOauth::TrocaRecusada { motivo }) => {
            assert_eq!(motivo.chars().count(), MOTIVO_TROCA_MAX);
            assert!(!motivo.chars().any(char::is_control), "{motivo:?}");
            assert!(motivo.starts_with("linha1linha2Z"), "{motivo:?}");
        }
        outro => panic!("esperava TrocaRecusada, veio {outro:?}"),
    }
    let objeto = format!(r#"{{"error":{{"message":"{longo}","code":403}}}}"#);
    match ler_resposta_troca(200, &objeto) {
        Err(ErroOauth::TrocaRecusada { motivo }) => {
            assert!(motivo.ends_with(" (code 403)"), "{motivo:?}");
            assert!(motivo.chars().count() <= MOTIVO_TROCA_MAX + 11);
        }
        outro => panic!("esperava TrocaRecusada, veio {outro:?}"),
    }
}
