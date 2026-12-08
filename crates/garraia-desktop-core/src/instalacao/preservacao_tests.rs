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

// ---------------------------------------------------------------------------
// O retrato não carrega nem imprime o valor observado
// ---------------------------------------------------------------------------

#[test]
fn retrato_nao_guarda_o_valor_em_claro() {
    let mut r = Retrato::novo();
    r.definir(Item::Credenciais, "sk-ant-TOKEN-SECRETO");
    let fp = r.fingerprint(Item::Credenciais).expect("observado");
    assert!(!fp.contains("TOKEN"), "fingerprint e o valor cru: {fp}");
    assert_eq!(fp.len(), 64, "sha256 em hex");
    assert!(fp.chars().all(|c| c.is_ascii_hexdigit()));
}

#[test]
fn debug_do_retrato_nao_imprime_valor_nem_fingerprint() {
    let mut r = Retrato::novo();
    r.definir(Item::Credenciais, "sk-ant-TOKEN-SECRETO");
    r.definir(Item::Prompt, "voce e o assistente da empresa X");
    let fp = r.fingerprint(Item::Prompt).expect("observado").to_owned();

    let texto = format!("{r:?}");
    assert!(!texto.contains("TOKEN"), "{texto}");
    assert!(!texto.contains("empresa"), "{texto}");
    assert!(!texto.contains(&fp), "{texto}");
    assert!(
        texto.contains("credenciais") && texto.contains("prompt"),
        "{texto}"
    );
}

#[test]
fn valores_iguais_tem_o_mesmo_fingerprint_e_diferentes_nao() {
    let a = retrato(&[(Item::Prompt, "ola")]);
    let b = retrato(&[(Item::Prompt, "ola")]);
    let c = retrato(&[(Item::Prompt, "ola ")]);
    assert_eq!(a.fingerprint(Item::Prompt), b.fingerprint(Item::Prompt));
    assert_ne!(a.fingerprint(Item::Prompt), c.fingerprint(Item::Prompt));
}

#[test]
fn valor_em_branco_continua_sem_prova_depois_do_hash() {
    let antes = retrato(&[(Item::Dados, "x")]);
    let depois = retrato(&[(Item::Dados, "  ")]);
    assert_eq!(
        verificar(&antes, &depois, &[]),
        Err(vec![ErroPreservacao::SemProva(Item::Dados)])
    );
}

#[test]
fn nao_observados_lista_o_que_falta_dos_oito_itens() {
    let r = retrato(&[(Item::Nome, "garra"), (Item::Idioma, "pt")]);
    let faltam = r.nao_observados();
    assert_eq!(faltam.len(), 6);
    assert!(faltam.contains(&Item::Credenciais));
    assert!(!faltam.contains(&Item::Nome));
}

#[test]
fn item_em_branco_antes_conta_como_nao_observado() {
    // Cofre trancado: a casca registra Credenciais sem valor. Presenca de
    // chave nao e prova — sem o "antes" nada garante que o item sobreviveu.
    let mut r = Retrato::novo();
    for item in Item::TODOS {
        r.definir(item, "x");
    }
    r.definir(Item::Credenciais, "  ");
    assert_eq!(r.nao_observados(), vec![Item::Credenciais]);
}
