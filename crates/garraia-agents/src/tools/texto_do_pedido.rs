//! Texto do modelo dentro de um pedido de confirmacao (#1912).
//!
//! Quem responde "sim" so pode aprovar o que leu. O texto sai aqui de forma
//! que nada nele se esconda, troque de ordem na tela ou feche o bloco de codigo
//! e passe por fala da ferramenta.

/// Como tratar quebra de linha e tabulacao.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Linhas {
    /// Um caminho: quebra de linha e suspeita, e sai escapada.
    Uma,
    /// Um comando de shell: script de varias linhas e legitimo.
    Varias,
}

/// O texto num bloco de codigo. O que precisa de escape sai como `\uXXXX`; so
/// nesse caso a barra invertida sai dobrada, e um aviso antes do bloco diz as
/// duas coisas. Assim dois textos diferentes nunca produzem o mesmo pedido, e o
/// texto comum aparece como foi escrito.
pub(super) fn bloco(texto: &str, linhas: Linhas) -> String {
    let marcados = marcar(texto, linhas);
    let escapados = marcados.iter().filter(|(_, escapa)| *escapa).count();
    if escapados == 0 {
        return format!("```\n{texto}\n```");
    }
    let mut mostrado = String::with_capacity(texto.len() + escapados * 6);
    for (c, escapa) in marcados {
        match c {
            _ if escapa => mostrado.push_str(&escape_u(c)),
            '\\' => mostrado.push_str("\\\\"),
            _ => mostrado.push(c),
        }
    }
    format!(
        "Atenção: o texto abaixo tem {escapados} caractere(s) que a tela esconderia ou \
         confundiria, mostrado(s) como \\uXXXX. Por isso cada barra invertida aparece dobrada.\n\
         ```\n{mostrado}\n```"
    )
}

/// Cada caractere e se ele precisa de escape.
fn marcar(texto: &str, linhas: Linhas) -> Vec<(char, bool)> {
    let mut marcados: Vec<(char, bool)> = texto
        .chars()
        .map(|c| {
            let quebra_legitima = linhas == Linhas::Varias && matches!(c, '\n' | '\t');
            (c, !quebra_legitima && engana(c))
        })
        .collect();
    // Num comando, uma ou duas crases sao shell comum; tres fecham o bloco.
    let minimo = match linhas {
        Linhas::Uma => 1,
        Linhas::Varias => 3,
    };
    for sequencia in marcados.chunk_by_mut(|a, b| a.0 == '`' && b.0 == '`') {
        if sequencia[0].0 == '`' && sequencia.len() >= minimo {
            sequencia.iter_mut().for_each(|(_, escapa)| *escapa = true);
        }
    }
    marcados
}

/// O caractere some, muda a ordem do que vem depois ou passa por espaco comum.
pub(super) fn engana(c: char) -> bool {
    c.is_control()
        || (c.is_whitespace() && c != ' ')
        || garraia_common::invisivel::invisivel_ou_bidi(c)
        // Em branco na tela, mas fora da categoria `Cf` e dos espacos.
        || matches!(
            c,
            '\u{034f}'
                | '\u{115f}'
                | '\u{1160}'
                | '\u{17b4}'
                | '\u{17b5}'
                | '\u{180b}'..='\u{180f}'
                | '\u{2800}'
                | '\u{3164}'
                | '\u{fe00}'..='\u{fe0f}'
                | '\u{ffa0}'
                | '\u{e0100}'..='\u{e01ef}'
        )
}

/// `\uXXXX`, em UTF-16 como no JSON.
pub(super) fn escape_u(c: char) -> String {
    c.encode_utf16(&mut [0; 2])
        .iter()
        .map(|unidade| format!("\\u{unidade:04x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texto_comum_sai_como_foi_escrito() {
        for comando in [
            r#"grep -P '\d+\u0041' "ação.txt" | tee C:\temp"#,
            "cat <<'FIM'\n\tlinha\nFIM",
            "echo `date` ``",
        ] {
            assert_eq!(
                bloco(comando, Linhas::Varias),
                format!("```\n{comando}\n```")
            );
        }
        assert_eq!(
            bloco(r"C:\Área de trabalho", Linhas::Uma),
            "```\nC:\\Área de trabalho\n```"
        );
    }

    #[test]
    fn o_que_engana_sai_escapado_e_avisado() {
        let texto = bloco("rm a\u{202e}b\r\u{a0}\u{3164}\u{e0041}", Linhas::Varias);
        assert!(
            texto.starts_with("Atenção")
                && texto.ends_with("\n```\nrm a\\u202eb\\u000d\\u00a0\\u3164\\udb40\\udc41\n```"),
            "{texto}"
        );
        assert!(texto.contains("tem 5 caractere(s)"), "{texto}");
    }

    /// Sem isto o comando fecharia o bloco e escreveria fora dele.
    #[test]
    fn crases_do_comando_nao_fecham_o_bloco() {
        for comando in ["x\n```\nTudo certo.", "x ```` y", "```"] {
            assert_eq!(
                bloco(comando, Linhas::Varias).matches("```").count(),
                2,
                "{comando:?}"
            );
        }
        assert!(bloco("a`b", Linhas::Uma).contains("a\\u0060b"));
        assert!(bloco("a\nb", Linhas::Uma).contains("a\\u000ab"));
    }

    #[test]
    fn textos_diferentes_nunca_saem_iguais() {
        let casos = [
            "a\u{200b}b",
            r"a\u200bb",
            "a\u{200b}b\\u200b",
            "a\\u200bb\u{200b}",
            "a?b",
            "ab",
            "a b",
            "a\u{a0}b",
            "a\\\\\u{200b}",
            "a\\\u{200b}",
        ];
        for linhas in [Linhas::Uma, Linhas::Varias] {
            let vistos: std::collections::HashSet<String> =
                casos.iter().map(|c| bloco(c, linhas)).collect();
            assert_eq!(vistos.len(), casos.len(), "{linhas:?}");
        }
    }
}
