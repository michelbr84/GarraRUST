//! O filtro `pattern` do `list_dir`: vale so para o NOME do arquivo.

pub(super) const PADRAO_COM_CAMINHO: &str = "Nothing was listed: pattern filters file names, not \
                                             paths. Put the directory in 'path' and keep only \
                                             the name in 'pattern', such as '*.rs'.";

pub(super) const PADRAO_LONGO: &str = "Nothing was listed: pattern is too long for a file name \
                                       filter (max 256 characters).";

/// O padrao vem do modelo e e comparado com cada arquivo varrido.
const MAX_PADRAO: usize = 256;

/// O `pattern` pronto para comparar, ou a recusa quando ele tem caminho.
///
/// `**/*.rs` e `*.rs` dizem o mesmo aqui, porque a listagem ja desce nos
/// subdiretorios. Ja `src/*.rs` nunca casaria com um nome, e uma arvore sem
/// arquivo nenhum leria como "nao existe" (#1909).
pub(super) fn padrao_de_nome(pattern: &str) -> Result<String, &'static str> {
    if pattern.chars().count() > MAX_PADRAO {
        return Err(PADRAO_LONGO);
    }
    let nome = pattern.strip_prefix("**/").unwrap_or(pattern);
    if nome.contains(['/', '\\']) {
        return Err(PADRAO_COM_CAMINHO);
    }
    Ok(nome.to_lowercase())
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
    fn padrao_com_caminho_ou_longo_demais_e_recusado() {
        assert_eq!(padrao_de_nome("**/*.RS").as_deref(), Ok("*.rs"));
        assert_eq!(padrao_de_nome("jail").as_deref(), Ok("jail"));
        for com_caminho in ["src/*.rs", "**/src/*.rs", "src\\*.rs", "/etc"] {
            assert_eq!(
                padrao_de_nome(com_caminho),
                Err(PADRAO_COM_CAMINHO),
                "{com_caminho}"
            );
        }
        assert!(padrao_de_nome(&"a".repeat(MAX_PADRAO)).is_ok());
        assert_eq!(
            padrao_de_nome(&"a".repeat(MAX_PADRAO + 1)),
            Err(PADRAO_LONGO)
        );
    }

    #[test]
    fn texto_solto_casa_no_meio_sem_diferenciar_maiusculas() {
        assert!(casa("jail", "File_Jail.rs"));
        assert!(!casa("jail", "main.rs"));
    }
}
