//! O que a tela mostra quando o contrato do serviço não é o nosso (#2090).

use super::nuvem::{Autorizacao, CONTRATO, ErroNuvem, Estado, VALIDADE_SEGUNDOS};
use super::nuvem_sessao::Sessao;
use super::nuvem_vista::{ACAO_ATUALIZAR, ACAO_CONCLUIR_CONEXAO, Vista};

const BASE: &str = "https://garra.cloud";
const STATE: &str = "estado-de-teste";
const DESAFIO: &str = "desafio-de-teste";

fn autorizacao(contrato: u32) -> Autorizacao {
    Autorizacao {
        contrato,
        conta: "conta@example.com".to_string(),
        instancia: "inst-1".to_string(),
        modelos: vec!["modelo-a".to_string()],
    }
}

fn sessao_com_retorno() -> Sessao {
    let mut s = Sessao::nova();
    s.iniciar(BASE, STATE, DESAFIO, 1_000).expect("pedido");
    s.retorno(&format!("code=abc&state={STATE}"), 1_001)
        .expect("retorno");
    s
}

#[test]
fn incompativel_tem_codigo_proprio_acao_de_atualizar_e_nao_e_conectado() {
    let vista = Vista::de(
        Estado::Incompativel,
        Some(&ErroNuvem::ContratoIncompativel {
            cliente: 1,
            servico: 2,
        }),
    );

    assert_eq!(vista.codigo, "contrato_incompativel");
    assert_eq!(vista.acao, Some(ACAO_ATUALIZAR));
    assert!(
        vista.mensagem.contains("contrato 2"),
        "cita o do servico: {}",
        vista.mensagem
    );
    assert!(
        vista.mensagem.contains("fala o 1"),
        "cita o do cliente: {}",
        vista.mensagem
    );
    assert!(vista.mensagem.contains("Atualize"), "diz o que fazer");
    assert!(
        !vista.conectada(),
        "incompativel nunca aparece como conectado"
    );
    assert_eq!(vista.contrato_cliente, CONTRATO);
}

#[test]
fn indisponivel_e_incompativel_nao_se_confundem() {
    let indisponivel = Vista::de(Estado::Indisponivel, None);
    let incompativel = Vista::de(Estado::Incompativel, None);

    assert_eq!(indisponivel.codigo, "indisponivel");
    assert_eq!(indisponivel.acao, Some("tentar_de_novo"));
    assert_ne!(indisponivel.codigo, incompativel.codigo);
    assert_ne!(
        indisponivel.acao, incompativel.acao,
        "tentar de novo nao resolve contrato velho"
    );
}

#[test]
fn aguardando_conta_oferece_acao_de_concluir() {
    // O login devolve `AguardandoConta`; sem ação, a tela não teria gesto
    // nenhum para provar a sessão e o vínculo ficaria parado nesse estado
    // para sempre (#2090, S106).
    let vista = Vista::de(Estado::AguardandoConta, None);
    assert_eq!(vista.codigo, "aguardando_conta");
    assert_eq!(
        vista.acao,
        Some(ACAO_CONCLUIR_CONEXAO),
        "a tela precisa saber qual gesto conclui o vínculo"
    );
    assert!(!vista.conectada(), "aguardando conta nao e conectada");
}

#[test]
fn so_o_estado_conectada_marca_conectada() {
    for estado in [
        Estado::Iniciada,
        Estado::AguardandoConta,
        Estado::Expirada,
        Estado::Cancelada,
        Estado::Indisponivel,
        Estado::Incompativel,
        Estado::Desconectado,
    ] {
        assert!(
            !Vista::de(estado, None).conectada(),
            "{estado:?} nao e conectada"
        );
    }
    assert!(Vista::de(Estado::Conectada, None).conectada());
}

#[test]
fn sessao_incompativel_recusa_vincular_e_persiste_o_estado() {
    let mut sessao = sessao_com_retorno();

    let erro = sessao
        .vincular(autorizacao(2))
        .expect_err("contrato 2 nao vincula");

    assert_eq!(erro.estado, Estado::Incompativel);
    assert_eq!(erro.codigo, "contrato_incompativel");
    assert!(!erro.conectada());
    assert_eq!(
        sessao.vista().estado,
        Estado::Incompativel,
        "o estado fica para a proxima leitura da tela"
    );
    let depois = sessao.testar_sessao("modelo-a", "inst-1");
    assert_eq!(
        depois.estado,
        Estado::Incompativel,
        "prova de sessao nao reabre contrato velho"
    );
    assert!(!depois.conectada());
}

#[test]
fn sessao_com_contrato_certo_conecta_so_com_a_prova() {
    let mut sessao = sessao_com_retorno();

    let vinculada = sessao.vincular(autorizacao(CONTRATO)).expect("vincula");
    assert_eq!(vinculada.estado, Estado::AguardandoConta);
    assert!(!vinculada.conectada(), "vincular nao e conectar");

    let sem_prova = sessao.testar_sessao("modelo-b", "inst-1");
    assert_eq!(
        sem_prova.estado,
        Estado::AguardandoConta,
        "modelo fora da autorizacao"
    );

    let prova = sessao.testar_sessao("modelo-a", "inst-1");
    assert_eq!(prova.estado, Estado::Conectada);
    assert!(prova.conectada());
}

#[test]
fn replay_e_estado_errado_viram_vista_acionavel() {
    let mut sessao = sessao_com_retorno();

    let replay = sessao
        .retorno(&format!("code=abc&state={STATE}"), 1_002)
        .expect_err("segundo retorno");
    assert_eq!(replay.codigo, "replay");
    assert_eq!(replay.acao, Some("recomecar"));
}

#[test]
fn aguardando_conta_mostra_conta_e_instancia_que_serao_confirmadas() {
    // O texto da etapa manda confirmar "a conta, a instância e o modelo", mas a
    // vista não trazia nenhum deles: o usuário era convidado a confirmar o que
    // não via (#2090, S107).
    let mut sessao = sessao_com_retorno();
    sessao.vincular(autorizacao(CONTRATO)).expect("vincula");

    let vista = sessao.vista();
    assert_eq!(vista.estado, Estado::AguardandoConta);
    let confirmacao = vista
        .confirmacao
        .expect("a tela precisa ver o que vai confirmar antes do gesto");
    assert_eq!(confirmacao.conta, "conta@example.com");
    assert_eq!(confirmacao.instancia, "inst-1");
    assert_eq!(confirmacao.modelos, vec!["modelo-a".to_string()]);
}

#[test]
fn confirmacao_nao_aparece_sem_autorizacao_nem_depois_de_conectar() {
    // Login voltou, mas o serviço ainda não autorizou conta/instância/modelo:
    // não há o que confirmar e a tela não inventa dado.
    let sessao = sessao_com_retorno();
    assert!(
        sessao.vista().confirmacao.is_none(),
        "sem autorizacao nao ha confirmacao"
    );
    assert!(Vista::de(Estado::Desconectado, None).confirmacao.is_none());

    // Conectada já provou o que precisava: não pede confirmação de novo.
    let mut conectada = sessao_com_retorno();
    conectada.vincular(autorizacao(CONTRATO)).expect("vincula");
    let vista = conectada.testar_sessao("modelo-a", "inst-1");
    assert_eq!(vista.estado, Estado::Conectada);
    assert!(
        vista.confirmacao.is_none(),
        "conectada nao pede confirmacao"
    );
}

#[test]
fn login_adotado_ja_traz_o_que_sera_confirmado() {
    // Caminho do fluxo loopback: a conexão chega pronta de fora da sessão.
    let mut pedido = super::nuvem::Conexao::iniciar(BASE, STATE, DESAFIO, 1_000).expect("pedido");
    pedido
        .retorno(&format!("code=abc&state={STATE}"), 1_001)
        .expect("retorno");
    pedido
        .vincular(autorizacao(CONTRATO))
        .expect("autorizacao do servico");

    let mut sessao = Sessao::nova();
    let vista = sessao.adotar(pedido).expect("adota");

    assert_eq!(vista.estado, Estado::AguardandoConta);
    let confirmacao = vista.confirmacao.expect("adotado tambem mostra");
    assert_eq!(confirmacao.instancia, "inst-1");
}

#[test]
fn cancelar_nao_deixa_conectada() {
    let mut sessao = sessao_com_retorno();
    let vista = sessao.cancelar();
    assert_eq!(vista.estado, Estado::Cancelada);
    assert!(!vista.conectada());
    assert_eq!(vista.acao, Some("recomecar"));
}

#[test]
fn sessao_conectada_diz_ate_quando_vale_e_renovar_mostra_o_prazo_novo() {
    // A tela nao tinha como saber se a sessao estava perto de vencer: a vista
    // nao carregava prazo nenhum e o usuario so descobria o vencimento quando
    // tudo ja tinha expirado (#2090, S108).
    let mut sessao = sessao_com_retorno();
    sessao.vincular(autorizacao(CONTRATO)).expect("vincula");
    let vista = sessao.testar_sessao("modelo-a", "inst-1");

    assert_eq!(vista.estado, Estado::Conectada);
    assert_eq!(
        vista.expira_em,
        Some(1_000 + VALIDADE_SEGUNDOS),
        "prazo do pedido iniciado em 1000"
    );

    let renovada = sessao.renovar(1_100).expect("renova");
    assert_eq!(renovada.estado, Estado::Conectada);
    assert_eq!(
        renovada.expira_em,
        Some(1_100 + VALIDADE_SEGUNDOS),
        "renovar devolve o prazo novo na propria vista"
    );
}

#[test]
fn vista_sem_sessao_viva_nao_promete_prazo() {
    // Prazo so existe para sessao viva: desconectado, expirado e "aguardando
    // conta" nao tem validade a mostrar, e a tela nao pode inventar uma.
    assert_eq!(Vista::de(Estado::Desconectado, None).expira_em, None);
    assert_eq!(
        Vista::de(Estado::Expirada, None).expira_em,
        None,
        "expirada nao tem prazo futuro"
    );

    let sessao = sessao_com_retorno();
    assert_eq!(
        sessao.vista().expira_em,
        None,
        "aguardando conta ainda nao e sessao provada"
    );
}

#[test]
fn sessao_sem_pedido_esta_desconectada() {
    let sessao = Sessao::nova();
    let vista = sessao.vista();
    assert_eq!(vista.estado, Estado::Desconectado);
    assert_eq!(vista.codigo, "desconectado");
    assert!(!vista.conectada());
}
