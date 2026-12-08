//! Preservação da configuração na atualização (#2085, S02).
//!
//! O upgrade que repete o onboarding apagou, na v0.5.2-rc2, o prompt de um bot
//! já instalado (#1824). A regra aqui é a que impede a repetição: o que existia
//! antes da troca tem de continuar existindo depois, com o mesmo conteúdo, a
//! menos que a mudança seja declarada e explícita (troca de modelo, por
//! exemplo).
//!
//! Os valores nunca entram no retrato em claro: só um fingerprint. Um retrato
//! que carrega o segredo não pode ser logado nem anexado a um relatório de erro.

use super::preservacao::{ErroPreservacao, Item, Retrato, verificar};

fn retrato(pares: &[(Item, &str)]) -> Retrato {
    let mut r = Retrato::novo();
    for (item, fp) in pares {
        r.definir(*item, *fp);
    }
    r
}

#[test]
fn todos_os_itens_iguais_passam() {
    let antes = retrato(&[
        (Item::Nome, "a1"),
        (Item::Prompt, "b2"),
        (Item::Idioma, "c3"),
    ]);
    let depois = retrato(&[
        (Item::Nome, "a1"),
        (Item::Prompt, "b2"),
        (Item::Idioma, "c3"),
    ]);

    assert_eq!(verificar(&antes, &depois, &[]), Ok(()));
}

#[test]
fn credenciais_sumidas_reprovam_mesmo_com_o_resto_igual() {
    let antes = retrato(&[(Item::Credenciais, "hash"), (Item::Nome, "a1")]);
    let depois = retrato(&[(Item::Nome, "a1")]);

    assert_eq!(
        verificar(&antes, &depois, &[]),
        Err(vec![ErroPreservacao::Perdido(Item::Credenciais)])
    );
}

#[test]
fn prompt_alterado_sem_autorizacao_reprova() {
    let antes = retrato(&[(Item::Prompt, "original")]);
    let depois = retrato(&[(Item::Prompt, "outro")]);

    assert_eq!(
        verificar(&antes, &depois, &[]),
        Err(vec![ErroPreservacao::Alterado(Item::Prompt)])
    );
}

#[test]
fn mudanca_declarada_passa_e_so_para_o_item_declarado() {
    let antes = retrato(&[(Item::Modelos, "llama-3"), (Item::Prompt, "p")]);
    let depois = retrato(&[(Item::Modelos, "qwen-2.5"), (Item::Prompt, "outro")]);

    assert_eq!(
        verificar(&antes, &depois, &[Item::Modelos]),
        Err(vec![ErroPreservacao::Alterado(Item::Prompt)])
    );

    let depois_ok = retrato(&[(Item::Modelos, "qwen-2.5"), (Item::Prompt, "p")]);
    assert_eq!(verificar(&antes, &depois_ok, &[Item::Modelos]), Ok(()));
}

#[test]
fn item_que_so_aparece_depois_nao_reprova() {
    let antes = retrato(&[(Item::Nome, "a1")]);
    let depois = retrato(&[(Item::Nome, "a1"), (Item::Canais, "telegram")]);

    assert_eq!(verificar(&antes, &depois, &[]), Ok(()));
}

#[test]
fn retrato_vazio_nao_e_prova_de_nada() {
    let vazio = Retrato::novo();
    let depois = retrato(&[(Item::Dados, "x")]);

    assert_eq!(
        verificar(&vazio, &depois, &[]),
        Err(vec![ErroPreservacao::SemItensComparados])
    );
}

#[test]
fn fingerprint_em_branco_depois_nao_e_prova() {
    let antes = retrato(&[(Item::Dados, "x")]);
    let depois = retrato(&[(Item::Dados, "   ")]);

    assert_eq!(
        verificar(&antes, &depois, &[]),
        Err(vec![ErroPreservacao::SemProva(Item::Dados)])
    );
}

#[test]
fn relata_todos_os_problemas_de_uma_vez() {
    let antes = retrato(&[
        (Item::Credenciais, "c"),
        (Item::Canais, "t"),
        (Item::Permissoes, "p"),
    ]);
    let depois = retrato(&[(Item::Permissoes, "outra")]);

    assert_eq!(
        verificar(&antes, &depois, &[]),
        Err(vec![
            ErroPreservacao::Perdido(Item::Credenciais),
            ErroPreservacao::Perdido(Item::Canais),
            ErroPreservacao::Alterado(Item::Permissoes),
        ])
    );
}

#[test]
fn todos_os_itens_do_upgrade_estao_listados() {
    // A issue #2085 exige nome, prompt, idioma, credenciais, canais, dados,
    // modelos e permissões. Perder um item desta lista em silêncio é o próprio
    // defeito que o módulo existe para pegar.
    assert_eq!(Item::TODOS.len(), 8);
    for exigido in [
        "nome",
        "prompt",
        "idioma",
        "credenciais",
        "canais",
        "dados",
        "modelos",
        "permissoes",
    ] {
        assert!(
            Item::TODOS.iter().any(|i| i.slug() == exigido),
            "item '{exigido}' sumiu de Item::TODOS"
        );
    }
}
