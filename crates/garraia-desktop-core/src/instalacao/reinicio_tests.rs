//! Testes da decisão de retomada depois do restart (#2085, S02).
//!
//! [`super::conferencia_execucao::conferir`] diz *se* o processo vivo é esta
//! instalação na versão alvo. A tela precisa do passo seguinte: o que fazer com
//! a recusa. Rollback automático em toda recusa é errado — binário trocado com
//! processo antigo no ar precisa de reinício, não de voltar o binário; serviço
//! parado precisa de start; instância estranha respondendo não autoriza matar
//! processo alheio.
//!
//! Os testes fixam a tabela de decisão: cada [`Recusa`] tem uma ação única, e
//! só os casos em que o binário anterior é a saída honesta pedem rollback. O
//! teste que importa é o de `VersaoDivergente` para a versão anterior: devolver
//! `Rollback` ali desfaria uma troca boa por causa de um restart que faltou.

use super::conferencia_execucao::{Esperado, Observado, Recusa};
use super::reinicio::{Acao, decidir};

fn esperado() -> Esperado {
    Esperado {
        id: "3f2c8a1b7d4e5f60718293a4b5c6d7e8".to_owned(),
        versao: "0.6.0".to_owned(),
    }
}

fn observado(versao: Option<&str>, id: Option<&str>) -> Observado {
    Observado {
        versao: versao.map(str::to_owned),
        id: id.map(str::to_owned),
    }
}

#[test]
fn versao_e_instancia_casando_encerram_a_retomada() {
    let d = decidir(
        &esperado(),
        &observado(Some("0.6.0"), Some("3f2c8a1b7d4e5f60718293a4b5c6d7e8")),
        Some("0.5.4"),
    );
    assert_eq!(d.acao, Acao::Concluida);
    assert!(d.recusa.is_none(), "sem recusa não há o que corrigir");
}

#[test]
fn processo_mudo_pede_inicio_e_nunca_rollback() {
    let d = decidir(&esperado(), &observado(None, None), Some("0.5.4"));
    assert_eq!(d.acao, Acao::IniciarServico);
    assert_eq!(d.recusa, Some(Recusa::SemResposta));
}

#[test]
fn versao_anterior_no_ar_pede_reinicio_nao_rollback() {
    let d = decidir(
        &esperado(),
        &observado(Some("0.5.4"), Some("3f2c8a1b7d4e5f60718293a4b5c6d7e8")),
        Some("0.5.4"),
    );
    assert_eq!(d.acao, Acao::Reiniciar);
    assert_eq!(
        d.recusa,
        Some(Recusa::VersaoDivergente {
            alvo: "0.6.0".to_owned(),
            relatada: "0.5.4".to_owned(),
        })
    );
}

#[test]
fn versao_antiga_desconhecida_tambem_pede_reinicio() {
    // Sem a versão anterior na transação ainda dá para concluir que o processo
    // é desta instalação e não subiu: o binário trocado é o que está no lugar.
    let d = decidir(
        &esperado(),
        &observado(Some("0.5.2"), Some("3f2c8a1b7d4e5f60718293a4b5c6d7e8")),
        None,
    );
    assert_eq!(d.acao, Acao::Reiniciar);
}

#[test]
fn versao_a_frente_do_alvo_nao_reinicia_nem_volta() {
    // Processo respondendo versão maior que a alvo não é restart pendente: é
    // outra instalação/atualização. Reiniciar não resolveria e rollback
    // rebaixaria uma instalação mais nova.
    let d = decidir(
        &esperado(),
        &observado(Some("0.6.1"), Some("3f2c8a1b7d4e5f60718293a4b5c6d7e8")),
        Some("0.5.4"),
    );
    assert_eq!(d.acao, Acao::CorrigirRegistro);
}

#[test]
fn outra_instancia_respondendo_nao_autoriza_parar_processo_alheio() {
    let d = decidir(
        &esperado(),
        &observado(Some("0.6.0"), Some("9a8b7c6d5e4f30211203940506070809")),
        Some("0.5.4"),
    );
    assert_eq!(d.acao, Acao::CorrigirInstancia);
}

#[test]
fn fato_nao_relatado_pede_leitura_e_nao_troca() {
    let so_versao = decidir(&esperado(), &observado(Some("0.6.0"), None), Some("0.5.4"));
    assert_eq!(so_versao.acao, Acao::LerProcessoVivo);
    assert_eq!(so_versao.recusa, Some(Recusa::IdentidadeNaoRelatada));

    let so_id = decidir(
        &esperado(),
        &observado(None, Some("3f2c8a1b7d4e5f60718293a4b5c6d7e8")),
        Some("0.5.4"),
    );
    assert_eq!(so_id.acao, Acao::LerProcessoVivo);
    assert_eq!(so_id.recusa, Some(Recusa::VersaoNaoRelatada));
}

#[test]
fn esperado_invalido_bloqueia_antes_de_agir() {
    let invalido = Esperado {
        id: "curto".to_owned(),
        versao: "0.6.0".to_owned(),
    };
    let d = decidir(
        &invalido,
        &observado(Some("0.6.0"), Some("3f2c8a1b7d4e5f60718293a4b5c6d7e8")),
        Some("0.5.4"),
    );
    assert_eq!(d.acao, Acao::CorrigirRegistro);
    assert_eq!(d.recusa, Some(Recusa::EsperadoInvalido));
}

#[test]
fn tabela_completa_nao_pede_rollback_em_nenhum_caso() {
    // A retomada do Setup nunca desfaz uma troca por conta própria: rollback
    // tem o seu próprio fluxo com aprovação (rollback_plano/rollback_execucao).
    // Uma ação por caso, para que trocar a tabela por "sempre rollback" morra.
    let casos = [
        (observado(None, None), Acao::IniciarServico),
        (observado(Some("0.5.4"), None), Acao::LerProcessoVivo),
        (
            observado(None, Some("3f2c8a1b7d4e5f60718293a4b5c6d7e8")),
            Acao::LerProcessoVivo,
        ),
        (
            observado(Some("0.5.4"), Some("3f2c8a1b7d4e5f60718293a4b5c6d7e8")),
            Acao::Reiniciar,
        ),
        (
            observado(Some("0.6.1"), Some("3f2c8a1b7d4e5f60718293a4b5c6d7e8")),
            Acao::CorrigirRegistro,
        ),
        (
            observado(Some("0.6.0"), Some("9a8b7c6d5e4f30211203940506070809")),
            Acao::CorrigirInstancia,
        ),
    ];
    for (caso, esperada) in casos {
        assert_eq!(decidir(&esperado(), &caso, Some("0.5.4")).acao, esperada);
    }
}
