//! Contrato da tela de credenciais (#2087, S04).
//!
//! A tela so pode receber codigo estavel, estado e acao — nunca o segredo.
//! Estes testes fixam a matriz estado do cofre x estado da credencial e a
//! regra que impede a UI de coletar valor sem necessidade.

use crate::credenciais::{AcaoRecuperacao, EstadoCofre, EstadoCredencial};
use crate::instalacao::credenciais_vista::vista;

#[test]
fn cofre_bloqueado_pede_desbloqueio_grafico_e_nao_coleta_valor() {
    let v = vista(EstadoCofre::Bloqueado, EstadoCredencial::Bloqueado);
    assert_eq!(v.codigo, "cofre_bloqueado");
    assert_eq!(v.acao, AcaoRecuperacao::DesbloquearGrafico);
    assert_eq!(v.acao_codigo, "desbloquear_grafico");
    assert!(!v.coletar_valor, "chaveiro trancado nao aceita valor novo");
    assert!(!v.mensagem.is_empty());
}

#[test]
fn cofre_ausente_oferece_alternativa_criptografada_e_nunca_texto_aberto() {
    let v = vista(EstadoCofre::Ausente, EstadoCredencial::Ausente);
    assert_eq!(v.codigo, "cofre_ausente");
    assert_eq!(v.acao, AcaoRecuperacao::OferecerAlternativaCriptografada);
    assert_eq!(v.acao_codigo, "oferecer_alternativa_criptografada");
    assert!(!v.coletar_valor);
}

#[test]
fn cofre_sem_permissao_pede_correcao_de_acl_sem_coletar_valor() {
    let v = vista(EstadoCofre::SemPermissao, EstadoCredencial::Ausente);
    assert_eq!(v.codigo, "cofre_sem_permissao");
    assert_eq!(v.acao, AcaoRecuperacao::ReconfigurarPermissoes);
    assert_eq!(v.acao_codigo, "reconfigurar_permissoes");
    assert!(!v.coletar_valor);
}

#[test]
fn cofre_disponivel_sem_credencial_pede_configuracao_e_aceita_valor_transitorio() {
    let v = vista(EstadoCofre::Disponivel, EstadoCredencial::NaoConfigurado);
    assert_eq!(v.codigo, "credencial_nao_configurada");
    assert_eq!(v.acao, AcaoRecuperacao::Configurar);
    assert_eq!(v.acao_codigo, "configurar");
    assert!(v.coletar_valor);
}

#[test]
fn credencial_configurada_nao_devolve_valor_para_a_ui() {
    let v = vista(EstadoCofre::Disponivel, EstadoCredencial::Configurado);
    assert_eq!(v.codigo, "credencial_configurada");
    assert_eq!(v.acao, AcaoRecuperacao::Nenhuma);
    assert_eq!(v.acao_codigo, "nenhuma");
    assert!(
        !v.coletar_valor,
        "segredo ja persistido nunca volta para a interface"
    );
}

#[test]
fn credencial_expirada_exige_reautenticacao() {
    let v = vista(EstadoCofre::Disponivel, EstadoCredencial::Expirado);
    assert_eq!(v.codigo, "credencial_expirada");
    assert_eq!(v.acao, AcaoRecuperacao::Reautenticar);
    assert_eq!(v.acao_codigo, "reautenticar");
    assert!(v.coletar_valor, "login novo coleta valor transitorio");
}

#[test]
fn estado_do_cofre_manda_sobre_credencial_inconsistente() {
    // Cofre trancado nao le: a credencial guardada nao pode ser mostrada como
    // configurada, e a tela precisa do desbloqueio antes de qualquer leitura.
    let v = vista(EstadoCofre::Bloqueado, EstadoCredencial::Configurado);
    assert_eq!(v.codigo, "cofre_bloqueado");
    assert!(!v.coletar_valor);

    // Sem backend, a credencial anterior nao existe para esta sessao.
    let v = vista(EstadoCofre::Ausente, EstadoCredencial::NaoConfigurado);
    assert_eq!(v.codigo, "cofre_ausente");
    assert_eq!(v.acao, AcaoRecuperacao::OferecerAlternativaCriptografada);
}

#[test]
fn codigos_de_tela_sao_unicos_para_toda_combinacao() {
    let mut codigos = std::collections::BTreeSet::new();
    for cofre in [
        EstadoCofre::Disponivel,
        EstadoCofre::Bloqueado,
        EstadoCofre::Ausente,
        EstadoCofre::SemPermissao,
    ] {
        for cred in [
            EstadoCredencial::Configurado,
            EstadoCredencial::Expirado,
            EstadoCredencial::Bloqueado,
            EstadoCredencial::Ausente,
            EstadoCredencial::NaoConfigurado,
        ] {
            let v = vista(cofre, cred);
            assert!(!v.codigo.is_empty());
            assert!(!v.acao_codigo.is_empty());
            // Cofre indisponivel (bloqueado/ausente/sem permissao) decide a
            // vista sozinho: o codigo tem de ser o mesmo para qualquer
            // credencial, porque nada pode ser lido.
            if cofre != EstadoCofre::Disponivel {
                for outro in [
                    EstadoCredencial::Configurado,
                    EstadoCredencial::Expirado,
                    EstadoCredencial::NaoConfigurado,
                ] {
                    assert_eq!(vista(cofre, outro).codigo, v.codigo);
                }
            }
            codigos.insert(v.codigo);
        }
    }
    assert_eq!(
        codigos.len(),
        6,
        "tres estados de cofre + tres credenciais com cofre disponivel = seis codigos de tela"
    );
}

#[test]
fn vista_serializada_nao_tem_campo_de_segredo() {
    let v = vista(EstadoCofre::Disponivel, EstadoCredencial::Configurado);
    let json = serde_json::to_value(&v).unwrap();
    let obj = json.as_object().unwrap();
    // Conjunto fechado: so metadados de tela. Um campo novo que carregue o
    // valor guardado quebra este teste antes de chegar a interface.
    let chaves: std::collections::BTreeSet<&str> = obj.keys().map(|k| k.as_str()).collect();
    assert_eq!(
        chaves,
        [
            "acao",
            "acao_codigo",
            "codigo",
            "coletar_valor",
            "estado",
            "mensagem"
        ]
        .into_iter()
        .collect()
    );
    assert_eq!(obj["coletar_valor"], serde_json::json!(false));
    assert!(obj["mensagem"].is_string());
    // O valor guardado nunca aparece: nenhum campo tem conteudo com cara de
    // segredo (string longa opaca) alem da mensagem de apoio.
    for (chave, valor) in obj {
        if chave == "mensagem" {
            continue;
        }
        if let Some(s) = valor.as_str() {
            assert!(
                s.len() <= 32,
                "campo {chave} carrega string longa demais para metadado de tela"
            );
        }
    }
}
