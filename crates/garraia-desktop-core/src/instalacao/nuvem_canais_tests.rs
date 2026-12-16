//! Onde cada canal executa no contrato do Garra Cloud (#2090, S07).
//!
//! O que os testes travam:
//!
//! 1. o contrato diz, por canal, se executa localmente ou no Cloud — o cliente
//!    não adivinha;
//! 2. canal habilitado sem destino declarado é recusa: presumir "local"
//!    instalaria componentes dispensáveis, presumir "cloud" mandaria mensagem
//!    para um lugar que o serviço não confirmou;
//! 3. em modo Cloud a inferência é do serviço: **nenhum** modelo local entra no
//!    plano, mesmo quando um canal executa localmente (adaptador/gateway);
//! 4. formato fechado: campo extra, `onde` desconhecido ou contrato de outra
//!    versão são recusados sem interpretação parcial.

use super::nuvem::CONTRATO;
use super::nuvem_canais::{
    ComponenteLocal, DestinoDoCanal, ErroCanais, OndeExecuta, ler_contrato, planejar,
};

fn habilitados(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|s| (*s).to_string()).collect()
}

fn destino(canal: &str, onde: OndeExecuta) -> DestinoDoCanal {
    DestinoDoCanal {
        canal: canal.to_string(),
        onde,
    }
}

#[test]
fn contrato_todos_cloud_nao_pede_componente_local() {
    let contrato = format!(
        r#"{{"contrato":{},"canais":[
            {{"canal":"chat_local","onde":"cloud"}},
            {{"canal":"telegram","onde":"cloud"}},
            {{"canal":"whatsapp","onde":"cloud"}}
        ]}}"#,
        CONTRATO
    );
    let declarado = ler_contrato(&contrato).expect("contrato valido");
    let plano = planejar(
        &habilitados(&["chat_local", "telegram", "whatsapp"]),
        &declarado,
    )
    .expect("todos os canais declarados");
    assert_eq!(plano.onde("telegram"), Some(OndeExecuta::Cloud));
    assert_eq!(plano.onde("whatsapp"), Some(OndeExecuta::Cloud));
    assert_eq!(plano.onde("chat_local"), Some(OndeExecuta::Cloud));
    assert!(plano.componentes_locais().is_empty());
    assert!(!plano.precisa(ComponenteLocal::GatewayLocal));
    assert!(!plano.precisa(ComponenteLocal::ModeloLocal));
}

#[test]
fn canal_local_pede_gateway_mas_nunca_modelo_local_em_modo_cloud() {
    let declarado = vec![
        destino("telegram", OndeExecuta::Local),
        destino("chat_local", OndeExecuta::Cloud),
    ];
    let plano = planejar(&habilitados(&["telegram", "chat_local"]), &declarado)
        .expect("declarado cobre os habilitados");
    assert_eq!(plano.onde("telegram"), Some(OndeExecuta::Local));
    assert_eq!(plano.componentes_locais(), &[ComponenteLocal::GatewayLocal]);
    assert!(plano.precisa(ComponenteLocal::GatewayLocal));
    // Inferência é do serviço: o adaptador local do canal não traz modelo local.
    assert!(!plano.precisa(ComponenteLocal::ModeloLocal));
}

#[test]
fn habilitado_sem_destino_declarado_e_recusa_sem_presumir() {
    let declarado = vec![destino("chat_local", OndeExecuta::Cloud)];
    let erro = planejar(&habilitados(&["chat_local", "whatsapp"]), &declarado)
        .expect_err("whatsapp habilitado sem destino");
    assert_eq!(erro, ErroCanais::SemDestino);
}

#[test]
fn declaro_so_o_que_o_servico_respondeu_e_extra_nao_entra_no_plano() {
    let declarado = vec![
        destino("telegram", OndeExecuta::Cloud),
        destino("whatsapp", OndeExecuta::Local),
    ];
    let plano = planejar(&habilitados(&["telegram"]), &declarado)
        .expect("canal habilitado declarado; extra ignorado");
    assert_eq!(plano.execucao().len(), 1);
    assert_eq!(plano.onde("telegram"), Some(OndeExecuta::Cloud));
    assert_eq!(plano.onde("whatsapp"), None);
    assert!(plano.componentes_locais().is_empty());
}

#[test]
fn destino_duplicado_no_contrato_e_recusa() {
    let declarado = vec![
        destino("telegram", OndeExecuta::Cloud),
        destino(" telegram ", OndeExecuta::Local),
    ];
    let erro = planejar(&habilitados(&["telegram"]), &declarado)
        .expect_err("mesmo canal declarado duas vezes");
    assert_eq!(erro, ErroCanais::CanalDuplicado);
}

#[test]
fn canal_com_id_invalido_nao_entra_no_plano() {
    for id in ["", "   ", "tele gram", "tele\ngram", "tele&gram"] {
        let declarado = vec![destino(id, OndeExecuta::Local)];
        let erro = planejar(&[], &declarado).expect_err("id invalido");
        assert_eq!(erro, ErroCanais::CanalInvalido, "id aceito: {id:?}");
    }
}

#[test]
fn habilitado_repetido_aparece_uma_vez_na_execucao() {
    let declarado = vec![destino("telegram", OndeExecuta::Cloud)];
    let plano = planejar(&habilitados(&["telegram", " telegram "]), &declarado)
        .expect("repeticao do usuario nao e erro");
    assert_eq!(
        plano.execucao(),
        &[("telegram".to_string(), OndeExecuta::Cloud)]
    );
}

#[test]
fn formato_do_contrato_e_fechado() {
    let extra = format!(
        r#"{{"contrato":{},"canais":[{{"canal":"telegram","onde":"cloud","extra":1}}],"sobra":true}}"#,
        CONTRATO
    );
    assert_eq!(ler_contrato(&extra), Err(ErroCanais::FormatoInvalido));

    let onde_errado = format!(
        r#"{{"contrato":{},"canais":[{{"canal":"telegram","onde":"edge"}}]}}"#,
        CONTRATO
    );
    assert_eq!(ler_contrato(&onde_errado), Err(ErroCanais::FormatoInvalido));

    assert_eq!(ler_contrato("nao e json"), Err(ErroCanais::FormatoInvalido));
}

#[test]
fn contrato_de_outra_versao_e_recusado_nomeado() {
    let texto = r#"{"contrato":99,"canais":[{"canal":"telegram","onde":"cloud"}]}"#;
    assert_eq!(
        ler_contrato(texto),
        Err(ErroCanais::ContratoIncompativel { servico: 99 })
    );
}

#[test]
fn contrato_valido_com_lista_vazia_nao_cria_plano_para_canal_habilitado() {
    let texto = format!(r#"{{"contrato":{},"canais":[]}}"#, CONTRATO);
    let declarado = ler_contrato(&texto).expect("json valido");
    assert!(declarado.is_empty());
    assert_eq!(
        planejar(&habilitados(&["chat_local"]), &declarado),
        Err(ErroCanais::SemDestino)
    );
}
