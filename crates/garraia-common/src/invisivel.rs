//! Caracteres que nao desenham nada mas mudam o que um humano le.
//!
//! Uma lista so para todo texto nao confiavel que o workspace ecoa ou
//! entrega ao modelo: o nome de revisao e o stderr do git no
//! `garraia-agents` (#1909), o texto que uma placa serial devolve no
//! `garraia-hardware` (#1130) e a deteccao de injecao indireta do
//! `garraia-security` (`injection.rs`, #2048). Antes cada crate tinha a sua,
//! e as tres ja tinham divergido.

/// Caractere de formatacao (`Cf`) que nao desenha nada mas muda o que um
/// humano le: a superficie do Trojan Source (CVE-2021-42574). Um `U+202E`
/// reordena na tela o texto em volta; um zero-width faz `main` parecer o
/// ramo `main` sem ser.
///
/// O workspace nao tem tabela de categoria Unicode (nao ha
/// `unicode-general-category` no `Cargo.lock`), entao `Cf` entra como lista
/// explicita de faixas: `U+061C` (ALM), `U+200B`–`U+200F` (zero-width +
/// LRM/RLM), `U+202A`–`U+202E` (embeddings/overrides), `U+2060`–`U+2064`
/// (word joiner e invisiveis matematicos), `U+2066`–`U+2069` (isolates) e
/// `U+FEFF` (BOM). Alem delas, tres que nao desenham nada na maioria dos
/// renderizadores: `U+00AD` (soft hyphen), `U+180E` (separador de vogal
/// mongol) e o bloco de tags `U+E0000`–`U+E007F`, que carrega texto ASCII
/// invisivel para o humano e legivel para um LLM.
///
/// Os separadores `U+2028`/`U+2029` NAO estao aqui: sao quebra de linha, e
/// cada chamador decide o que fazer com eles. Controle (`Cc`) tambem nao:
/// e `char::is_control`.
pub fn invisivel_ou_bidi(c: char) -> bool {
    matches!(c, '\u{00ad}' | '\u{061c}' | '\u{180e}' | '\u{feff}')
        || ('\u{e0000}'..='\u{e007f}').contains(&c)
        || ('\u{200b}'..='\u{200f}').contains(&c)
        || ('\u{202a}'..='\u{202e}').contains(&c)
        || ('\u{2060}'..='\u{2064}').contains(&c)
        || ('\u{2066}'..='\u{2069}').contains(&c)
}

#[cfg(test)]
mod tests {
    use super::invisivel_ou_bidi;

    /// As pontas de cada faixa, para que um `..` virado `..=` (ou o inverso)
    /// apareca aqui.
    #[test]
    fn cobre_as_pontas_de_cada_faixa() {
        for c in [
            '\u{00ad}',
            '\u{061c}',
            '\u{180e}',
            '\u{feff}',
            '\u{200b}',
            '\u{200f}',
            '\u{202a}',
            '\u{202e}',
            '\u{2060}',
            '\u{2064}',
            '\u{2066}',
            '\u{2069}',
            '\u{e0000}',
            '\u{e0041}',
            '\u{e007f}',
        ] {
            assert!(invisivel_ou_bidi(c), "U+{:04X}", c as u32);
        }
    }

    #[test]
    fn nao_inclui_vizinhos_separadores_nem_texto_comum() {
        for c in [
            '\u{2028}',
            '\u{2029}',
            '\u{200a}',
            '\u{2010}',
            '\u{2065}',
            '\u{206a}',
            '\u{e0080}',
            'a',
            'é',
            ' ',
            '\t',
            '\n',
        ] {
            assert!(!invisivel_ou_bidi(c), "U+{:04X}", c as u32);
        }
    }
}
