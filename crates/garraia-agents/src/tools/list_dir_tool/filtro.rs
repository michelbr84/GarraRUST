//! O filtro `pattern` do `list_dir`: vale so para o NOME do arquivo.

/// O `pattern` pronto para comparar, ou `None` quando ele tem caminho.
///
/// `**/*.rs` e `*.rs` dizem o mesmo aqui, porque a listagem ja desce nos
/// subdiretorios. Ja `src/*.rs` nunca casaria com um nome, e uma arvore sem
/// arquivo nenhum leria como "nao existe" (#1909).
pub(super) fn padrao_de_nome(pattern: &str) -> Option<String> {
    let nome = pattern.strip_prefix("**/").unwrap_or(pattern);
    (!nome.contains(['/', '\\'])).then(|| nome.to_lowercase())
}

/// Texto solto casa em qualquer parte do nome; `*` e `?` sao curingas.
pub(super) fn casa(padrao: &str, nome: &str) -> bool {
    let nome = nome.to_lowercase();
    nome.contains(padrao) || glob_match(padrao, &nome)
}

/// `*` (qualquer trecho, inclusive vazio) e `?` (um caractere), em qualquer
/// posicao. Guarda so o ultimo `*`, entao o custo e no maximo o produto dos
/// tamanhos, mesmo com um padrao hostil.
fn glob_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut i, mut j) = (0, 0);
    let mut volta: Option<(usize, usize)> = None;
    while j < t.len() {
        if p.get(i) == Some(&'*') {
            volta = Some((i, j));
            i += 1;
        } else if p.get(i).is_some_and(|c| *c == '?' || *c == t[j]) {
            i += 1;
            j += 1;
        } else if let Some((estrela, inicio)) = volta {
            volta = Some((estrela, inicio + 1));
            i = estrela + 1;
            j = inicio + 1;
        } else {
            return false;
        }
    }
    p[i..].iter().all(|c| *c == '*')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curinga_vale_em_qualquer_posicao() {
        for (padrao, nome) in [
            ("*.rs", "main.rs"),
            ("*", "qualquer"),
            ("test*", "test_file"),
            ("test_*.rs", "test_jail.rs"),
            ("*_tool*.rs", "list_dir_tool.rs"),
            ("a?.rs", "ab.rs"),
            ("*ab", "aab"),
            ("caf?.txt", "café.txt"),
            ("a**b", "ab"),
        ] {
            assert!(glob_match(padrao, nome), "{padrao} x {nome}");
        }
        for (padrao, nome) in [
            ("*.rs", "main.py"),
            ("test_*.rs", "test_jail.py"),
            ("a?.rs", "a.rs"),
            ("a?.rs", "abc.rs"),
            ("", "a"),
            ("*.rs", "main.rs.bak"),
        ] {
            assert!(!glob_match(padrao, nome), "{padrao} x {nome}");
        }
    }

    #[test]
    fn padrao_com_caminho_e_recusado() {
        assert_eq!(padrao_de_nome("**/*.RS").as_deref(), Some("*.rs"));
        assert_eq!(padrao_de_nome("jail").as_deref(), Some("jail"));
        for com_caminho in ["src/*.rs", "**/src/*.rs", "src\\*.rs", "/etc"] {
            assert_eq!(padrao_de_nome(com_caminho), None, "{com_caminho}");
        }
    }

    #[test]
    fn texto_solto_casa_no_meio_sem_diferenciar_maiusculas() {
        assert!(casa("jail", "File_Jail.rs"));
        assert!(!casa("jail", "main.rs"));
    }
}
