//! Conclusão da atualização: versão confirmada **e** configuração preservada
//! (#2085, S02).
//!
//! O executor (#2122) sabe provar que a versão que subiu é a alvo; a
//! preservação (#2129) sabe provar que o que o usuário configurou sobreviveu.
//! Separados, cada um aprova a sua metade — e uma casca que só chama
//! `confirmar` declara atualização bem-sucedida com a credencial perdida. Este
//! módulo é o único caminho que devolve sucesso, e ele exige as duas provas.

use super::atualizacao::{Atualizacao, ErroAtualizacao};
use super::execucao::{ErroExecucao, ManifestoBackup, ResultadoMigracao};
use super::preservacao::{ErroPreservacao, Item, Retrato};

fn retrato(pares: &[(Item, &str)]) -> Retrato {
    let mut r = Retrato::novo();
    for (item, fp) in pares {
        r.definir(*item, *fp);
    }
    r
}

fn manifesto() -> ManifestoBackup {
    ManifestoBackup {
        arquivos: 12,
        bytes: 4096,
        sha256_manifesto: "9f2c".into(),
    }
}

/// Os oito itens com o valor que a casca teria lido.
const VALORES: [(Item, &str); 8] = [
    (Item::Nome, "garra"),
    (Item::Prompt, "p1"),
    (Item::Idioma, "pt"),
    (Item::Credenciais, "k1"),
    (Item::Canais, "tg"),
    (Item::Dados, "db1"),
    (Item::Modelos, "local"),
    (Item::Permissoes, "always"),
];

fn antes_completo() -> Retrato {
    retrato(&VALORES)
}

fn pronta(antes: Retrato) -> Atualizacao {
    let mut a = Atualizacao::nova("0.6.0", false, false, antes, Vec::new())
        .expect("retrato com itens deveria abrir a atualizacao");
    a.registrar_backup(manifesto()).expect("backup valido");
    a.trocar().expect("troca liberada apos backup");
    a
}

#[test]
fn versao_confirmada_e_configuracao_intacta_concluem() {
    let antes = antes_completo();
    let mut a = pronta(antes.clone());

    assert_eq!(a.concluir("0.6.0", &antes.clone()), Ok(()));
    assert_eq!(
        a.transacao().estado(),
        super::execucao::EstadoTransacao::Confirmada
    );
}

#[test]
fn credencial_perdida_reprova_mesmo_com_a_versao_certa() {
    // O caso real: o binário novo subiu e responde, mas a chave do provedor
    // sumiu. A versão está certa; a atualização não está.
    let antes = antes_completo();
    // O retrato hasheia na entrada, entao o "depois" e relido dos valores,
    // como a casca faz — nao copiado do fingerprint de antes.
    let mut sem_chave = Retrato::novo();
    for (item, valor) in VALORES {
        if item != Item::Credenciais {
            sem_chave.definir(item, valor);
        }
    }
    let mut a = pronta(antes);

    assert_eq!(
        a.concluir("0.6.0", &sem_chave),
        Err(ErroAtualizacao::Preservacao(vec![
            ErroPreservacao::Perdido(Item::Credenciais)
        ]))
    );
}

#[test]
fn versao_errada_e_item_perdido_aparecem_juntos() {
    let antes = antes_completo();
    let mut a = pronta(antes.clone());
    let depois = retrato(&[(Item::Nome, "garra")]);

    let erro = a.concluir("0.5.9", &depois).expect_err("nao pode concluir");
    let ErroAtualizacao::Conjunto {
        execucao,
        preservacao,
    } = erro
    else {
        panic!("esperava erro conjunto, veio {erro:?}");
    };
    assert!(matches!(execucao, ErroExecucao::VersaoDivergente { .. }));
    assert!(preservacao.contains(&ErroPreservacao::Perdido(Item::Prompt)));
    assert!(preservacao.contains(&ErroPreservacao::Perdido(Item::Dados)));
}

#[test]
fn troca_de_modelo_declarada_nao_reprova() {
    let antes = antes_completo();
    let mut depois = antes.clone();
    depois.definir(Item::Modelos, "qwen-2.5");

    let mut a = Atualizacao::nova("0.6.0", false, false, antes, vec![Item::Modelos])
        .expect("abre com itens");
    a.registrar_backup(manifesto()).unwrap();
    a.trocar().unwrap();

    assert_eq!(a.concluir("0.6.0", &depois), Ok(()));
}

#[test]
fn troca_de_modelo_nao_declarada_reprova() {
    let antes = antes_completo();
    let mut depois = antes.clone();
    depois.definir(Item::Modelos, "qwen-2.5");
    let mut a = pronta(antes);

    assert_eq!(
        a.concluir("0.6.0", &depois),
        Err(ErroAtualizacao::Preservacao(vec![
            ErroPreservacao::Alterado(Item::Modelos)
        ]))
    );
}

#[test]
fn retrato_antes_vazio_nao_abre_a_atualizacao() {
    let erro = Atualizacao::nova("0.6.0", false, false, Retrato::novo(), Vec::new())
        .expect_err("retrato vazio nao prova nada");
    assert_eq!(
        erro,
        ErroAtualizacao::Preservacao(vec![ErroPreservacao::SemItensComparados])
    );
}

#[test]
fn concluir_sem_trocar_fica_fora_de_ordem_e_nao_confirma() {
    let antes = antes_completo();
    let mut a = Atualizacao::nova("0.6.0", false, false, antes.clone(), Vec::new()).unwrap();
    a.registrar_backup(manifesto()).unwrap();

    let erro = a
        .concluir("0.6.0", &antes)
        .expect_err("nao pode concluir sem trocar");
    assert_eq!(
        erro,
        ErroAtualizacao::Execucao(super::execucao::ErroExecucao::ForaDeOrdem {
            passo: "confirmacao",
            requisito: "troca executada",
        })
    );
    assert_ne!(
        a.transacao().estado(),
        super::execucao::EstadoTransacao::Confirmada
    );
}

#[test]
fn preservacao_e_medida_mesmo_quando_a_confirmacao_falha() {
    // A casca precisa das duas listas para decidir o rollback: parar na
    // primeira prova esconde a segunda e o relatório ao usuário fica pela
    // metade.
    let antes = antes_completo();
    let mut a = pronta(antes.clone());
    let depois = retrato(&[(Item::Nome, "garra")]);

    let erro = a.concluir("0.6.1", &depois).expect_err("nao pode concluir");
    match erro {
        ErroAtualizacao::Conjunto { preservacao, .. } => {
            assert_eq!(
                preservacao.len(),
                7,
                "todos os itens ausentes devem ser relatados: {preservacao:?}"
            );
        }
        outro => panic!("esperava erro conjunto, veio {outro:?}"),
    }
}

#[test]
fn migracao_obrigatoria_sem_prova_impede_a_troca_e_a_conclusao() {
    let antes = antes_completo();
    let mut a = Atualizacao::nova("0.6.0", true, false, antes.clone(), Vec::new()).unwrap();
    a.registrar_backup(manifesto()).unwrap();

    assert!(matches!(
        a.trocar(),
        Err(ErroAtualizacao::Execucao(
            super::execucao::ErroExecucao::MigracaoNaoValidada
        ))
    ));

    a.registrar_migracao(ResultadoMigracao::Migrada {
        schema_anterior: 3,
        schema_atual: 4,
    })
    .unwrap();
    a.trocar().expect("migracao validada libera a troca");
    assert_eq!(a.concluir("0.6.0", &antes), Ok(()));
}

#[test]
fn retrato_incompleto_nao_abre_a_atualizacao() {
    // Cofre trancado na leitura: a casca omite Credenciais. Sem o "antes",
    // a troca poderia apagar a chave e a conclusao aprovaria.
    let mut pares = vec![
        (Item::Nome, "garra"),
        (Item::Prompt, "p1"),
        (Item::Idioma, "pt"),
        (Item::Canais, "tg"),
        (Item::Dados, "db1"),
        (Item::Modelos, "local"),
    ];
    let erro = Atualizacao::nova("0.6.0", false, false, retrato(&pares), Vec::new())
        .expect_err("retrato sem credenciais e permissoes nao abre");
    assert_eq!(
        erro,
        ErroAtualizacao::Preservacao(vec![
            ErroPreservacao::NaoObservado(Item::Credenciais),
            ErroPreservacao::NaoObservado(Item::Permissoes),
        ])
    );

    pares.push((Item::Credenciais, "k1"));
    pares.push((Item::Permissoes, "always"));
    assert!(Atualizacao::nova("0.6.0", false, false, retrato(&pares), Vec::new()).is_ok());
}

#[test]
fn versao_alvo_em_branco_nao_abre_a_atualizacao() {
    // Alvo vazio + `--version` que devolve vazio "confirmaria" a troca sem
    // prova nenhuma de que a versao subiu.
    for alvo in ["", "   "] {
        let erro = Atualizacao::nova(alvo, false, false, antes_completo(), Vec::new())
            .expect_err("alvo em branco nao abre");
        assert_eq!(erro, ErroAtualizacao::VersaoAlvoVazia);
    }
}

#[test]
fn versao_executada_em_branco_nunca_conclui() {
    let antes = antes_completo();
    let mut a = pronta(antes.clone());
    assert!(matches!(
        a.concluir("", &antes),
        Err(ErroAtualizacao::Execucao(
            ErroExecucao::VersaoDivergente { .. }
        ))
    ));
}

#[test]
fn debug_da_atualizacao_nao_imprime_o_que_foi_observado() {
    let mut antes = antes_completo();
    antes.definir(Item::Credenciais, "sk-ant-TOKEN-SECRETO");
    let a = pronta(antes);
    assert!(!format!("{a:?}").contains("TOKEN"));
}

#[test]
fn item_em_branco_antes_nao_abre_nem_com_mudanca_declarada() {
    // Declarar a mudanca dispensa "Alterado", nunca a existencia do "antes".
    let mut antes = antes_completo();
    antes.definir(Item::Credenciais, "");
    let erro = Atualizacao::nova("0.6.0", false, false, antes, vec![Item::Credenciais])
        .expect_err("credencial sem prova antes nao abre");
    assert_eq!(
        erro,
        ErroAtualizacao::Preservacao(vec![ErroPreservacao::NaoObservado(Item::Credenciais)])
    );
}

#[test]
fn versao_alvo_com_espaco_em_volta_ainda_confirma() {
    let antes = antes_completo();
    let mut a =
        Atualizacao::nova(" 0.6.0 ", false, false, antes.clone(), Vec::new()).expect("abre");
    a.registrar_backup(manifesto()).expect("backup");
    a.trocar().expect("troca");
    assert_eq!(a.concluir("0.6.0", &antes), Ok(()));
}
