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
/// O `garraia-common` nao depende de `regex` (nem de outra tabela de
/// categoria Unicode) fora de teste, entao `Cf` entra como lista
/// explicita de faixas — e a lista e a categoria **inteira**, nao so a parte
/// mais conhecida dela. O teste `cobre_toda_a_categoria_cf` compara com a
/// tabela do `regex` (dev-dependency), de modo que um `Cf` esquecido, ou um
/// que o Unicode ganhe numa versao nova, reprova em vez de passar calado.
///
/// - Bidi e largura zero: `U+061C` (ALM), `U+200B`–`U+200F` (zero-width +
///   LRM/RLM), `U+202A`–`U+202E` (embeddings/overrides), `U+2060`–`U+2064`
///   (word joiner e invisiveis matematicos), `U+2066`–`U+206F` (isolates e
///   os seis controles obsoletos de troca simetrica/forma de digito) e
///   `U+FEFF` (BOM).
/// - Anotacao interlinear `U+FFF9`–`U+FFFB`: o que fica entre o separador e
///   o terminador e texto que um renderizador pode nao desenhar.
/// - Controles de formato de escrita: taquigrafia `U+1BCA0`–`U+1BCA3`,
///   notacao musical `U+1D173`–`U+1D17A` e hieroglifos `U+13430`–`U+1343F`.
/// - Marcas que se prendem ao texto seguinte, arabes (`U+0600`–`U+0605`,
///   `U+06DD`, `U+0890`–`U+0891`, `U+08E2`), siriaca (`U+070F`) e kaithi
///   (`U+110BD`, `U+110CD`). Estas desenham, mas sobre os caracteres que vem
///   depois: mudam a leitura de um texto que nao e delas.
///
/// Entram tambem `U+00AD` (soft hyphen) e `U+180E` (separador de vogal
/// mongol), que sao `Cf` e nao desenham nada na maioria dos renderizadores.
///
/// Fora de `Cf` entram tres coisas:
///
/// - O bloco de tags `U+E0000`–`U+E007F`, **inteiro**, com os pontos que o
///   Unicode ainda nao atribuiu. Ele carrega texto ASCII invisivel para o
///   humano e legivel para um LLM.
/// - Os preenchedores que o Unicode marca como `Default_Ignorable_Code_Point`
///   sem serem `Cf`: o combining grapheme joiner `U+034F`, os preenchedores
///   hangul `U+115F`, `U+1160`, `U+3164` e `U+FFA0` e as vogais inerentes
///   khmer `U+17B4`–`U+17B5`. Sao letras ou marcas que nao desenham nada: um
///   `U+3164` faz um nome parecer vazio, e no meio de uma palavra a parte ao
///   meio sem que o humano veja (#1909). Texto coreano moderno nao usa os
///   preenchedores, e as duas khmer sao desaconselhadas pelo proprio Unicode.
/// - Os pontos que o Unicode reserva como `Default_Ignorable_Code_Point` e
///   ainda nao atribuiu: `U+2065`, `U+FFF0`–`U+FFF8`, `U+E0080`–`U+E00FF` e
///   `U+E01F0`–`U+E0FFF`. Um renderizador que segue o Unicode nao desenha
///   nada neles, e nao ha texto legitimo que os use. Quando o Unicode
///   atribui um, ele nao vira necessariamente `Cf` (o `U+FFA0` virou `Lo`),
///   entao a lista os cobre desde ja.
///
/// Os separadores `U+2028`/`U+2029` NAO estao aqui: sao quebra de linha, e
/// cada chamador decide o que fazer com eles. Controle (`Cc`) tambem nao:
/// e `char::is_control`. E os seletores de variacao (`U+FE00`–`U+FE0F`,
/// `U+E0100`–`U+E01EF`) e os seletores de forma livre mongol
/// (`U+180B`–`U+180D`, `U+180F`), que tambem sao `Default_Ignorable`, ficam
/// de fora de proposito: o `U+FE0F` faz parte de emoji comum e os mongois
/// fazem parte da escrita mongol. O teste `cobre_os_ignoraveis_por_padrao`
/// fixa essa fronteira.
pub fn invisivel_ou_bidi(c: char) -> bool {
    matches!(
        c,
        '\u{00ad}'
            | '\u{034f}'
            | '\u{061c}'
            | '\u{06dd}'
            | '\u{070f}'
            | '\u{08e2}'
            | '\u{180e}'
            | '\u{3164}'
            | '\u{feff}'
            | '\u{ffa0}'
            | '\u{110bd}'
            | '\u{110cd}'
    ) || ('\u{0600}'..='\u{0605}').contains(&c)
        || ('\u{0890}'..='\u{0891}').contains(&c)
        || ('\u{115f}'..='\u{1160}').contains(&c)
        || ('\u{17b4}'..='\u{17b5}').contains(&c)
        || ('\u{200b}'..='\u{200f}').contains(&c)
        || ('\u{202a}'..='\u{202e}').contains(&c)
        || ('\u{2060}'..='\u{206f}').contains(&c)
        || ('\u{fff0}'..='\u{fffb}').contains(&c)
        || ('\u{13430}'..='\u{1343f}').contains(&c)
        || ('\u{1bca0}'..='\u{1bca3}').contains(&c)
        || ('\u{1d173}'..='\u{1d17a}').contains(&c)
        || ('\u{e0000}'..='\u{e00ff}').contains(&c)
        || ('\u{e01f0}'..='\u{e0fff}').contains(&c)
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
            '\u{206a}',
            '\u{206f}',
            '\u{0600}',
            '\u{0605}',
            '\u{06dd}',
            '\u{070f}',
            '\u{0890}',
            '\u{0891}',
            '\u{08e2}',
            '\u{fff9}',
            '\u{fffb}',
            '\u{110bd}',
            '\u{110cd}',
            '\u{13430}',
            '\u{1343f}',
            '\u{1bca0}',
            '\u{1bca3}',
            '\u{1d173}',
            '\u{1d17a}',
            '\u{e0000}',
            '\u{e0041}',
            '\u{e007f}',
            '\u{2065}',
            '\u{fff0}',
            '\u{fff8}',
            '\u{e0080}',
            '\u{e00ff}',
            '\u{e01f0}',
            '\u{e0fff}',
            '\u{034f}',
            '\u{115f}',
            '\u{1160}',
            '\u{17b4}',
            '\u{17b5}',
            '\u{3164}',
            '\u{ffa0}',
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
            '\u{ffef}',
            '\u{2070}',
            '\u{05ff}',
            '\u{0606}',
            '\u{06dc}',
            '\u{06de}',
            '\u{070e}',
            '\u{0710}',
            '\u{088f}',
            '\u{0892}',
            '\u{08e1}',
            '\u{08e3}',
            '\u{fffc}',
            '\u{fffd}',
            '\u{110bc}',
            '\u{110be}',
            '\u{1342f}',
            '\u{13440}',
            '\u{1bc9f}',
            '\u{1bca4}',
            '\u{1d172}',
            '\u{1d17b}',
            '\u{fe0f}',
            '\u{e0100}',
            '\u{e01ef}',
            '\u{e1000}',
            '\u{034e}',
            '\u{0350}',
            '\u{115e}',
            '\u{1161}',
            '\u{17b3}',
            '\u{17b6}',
            '\u{3163}',
            '\u{3165}',
            '\u{ff9f}',
            '\u{ffa1}',
            '\u{180b}',
            '\u{180f}',
            '\u{2800}',
            '가',
            'ㄱ',
            'ع',
            '٣',
            'a',
            'é',
            ' ',
            '\t',
            '\n',
        ] {
            assert!(!invisivel_ou_bidi(c), "U+{:04X}", c as u32);
        }
    }

    /// Os preenchedores fora de `Cf` que a funcao aceita (ver a doc de
    /// [`invisivel_ou_bidi`]).
    const PREENCHEDORES_FORA_DE_CF: [char; 7] = [
        '\u{034f}', '\u{115f}', '\u{1160}', '\u{17b4}', '\u{17b5}', '\u{3164}', '\u{ffa0}',
    ];

    /// A lista e a categoria `Cf` inteira, conferida contra a tabela Unicode
    /// do `regex` em todos os escalares. O que a funcao aceita ALEM de `Cf`
    /// tambem fica fixado, ponto a ponto: os [`PREENCHEDORES_FORA_DE_CF`],
    /// os pontos que o bloco de tags ainda nao atribuiu e os ignoraveis por
    /// padrao reservados.
    ///
    /// Se este teste reprovar depois de um bump do `regex`, o Unicode ganhou
    /// um `Cf` (acrescente a faixa em `invisivel_ou_bidi`) ou atribuiu, fora
    /// de `Cf`, um ponto que a lista cobria como reservado: decida se ele
    /// entra em [`PREENCHEDORES_FORA_DE_CF`] ou sai da lista, e tire-o de
    /// `fora_de_cf_esperado`.
    #[test]
    fn cobre_toda_a_categoria_cf() {
        let cf = regex::Regex::new(r"^\p{Cf}$").unwrap();
        let mut buf = [0u8; 4];
        let mut faltando = Vec::new();
        let mut sobrando = Vec::new();
        for c in (0..=char::MAX as u32).filter_map(char::from_u32) {
            let e_cf = cf.is_match(c.encode_utf8(&mut buf));
            match (e_cf, invisivel_ou_bidi(c)) {
                (true, false) => faltando.push(format!("U+{:04X}", c as u32)),
                (false, true) => sobrando.push(c),
                _ => {}
            }
        }
        assert!(faltando.is_empty(), "Cf fora da lista: {faltando:?}");
        // Fora de `Cf`: os preenchedores, o que o bloco de tags ainda nao
        // atribuiu e os ignoraveis por padrao reservados.
        let mut fora_de_cf_esperado: Vec<char> = PREENCHEDORES_FORA_DE_CF
            .into_iter()
            .chain(std::iter::once('\u{e0000}'))
            .chain('\u{e0002}'..='\u{e001f}')
            .chain(std::iter::once('\u{2065}'))
            .chain('\u{fff0}'..='\u{fff8}')
            .chain('\u{e0080}'..='\u{e00ff}')
            .chain('\u{e01f0}'..='\u{e0fff}')
            .collect();
        fora_de_cf_esperado.sort_unstable();
        assert_eq!(sobrando, fora_de_cf_esperado);
    }

    /// Todo `Default_Ignorable_Code_Point`, atribuido ou reservado, esta na
    /// lista, menos os seletores que fazem parte de texto comum: os de
    /// variacao (emoji) e os de forma livre mongol.
    ///
    /// Se este teste reprovar depois de um bump do `regex`, o Unicode ganhou
    /// um ignoravel por padrao: decida se ele entra em `invisivel_ou_bidi` ou
    /// na lista de excecoes daqui, com o motivo.
    #[test]
    fn cobre_os_ignoraveis_por_padrao() {
        let di = regex::Regex::new(r"^\p{Default_Ignorable_Code_Point}$").unwrap();
        let excecao = |c: char| {
            ('\u{fe00}'..='\u{fe0f}').contains(&c)
                || ('\u{e0100}'..='\u{e01ef}').contains(&c)
                || ('\u{180b}'..='\u{180d}').contains(&c)
                || c == '\u{180f}'
        };
        let mut buf = [0u8; 4];
        let mut faltando = Vec::new();
        for c in (0..=char::MAX as u32).filter_map(char::from_u32) {
            let s = c.encode_utf8(&mut buf);
            if di.is_match(s) && !excecao(c) && !invisivel_ou_bidi(c) {
                faltando.push(format!("U+{:04X}", c as u32));
            }
        }
        assert!(
            faltando.is_empty(),
            "ignoravel por padrao fora da lista: {faltando:?}"
        );
        // As excecoes existem e sao mesmo ignoraveis: se o Unicode tirar uma
        // delas da propriedade, a lista de excecoes fica velha e reprova.
        for c in [
            '\u{fe00}',
            '\u{fe0f}',
            '\u{e0100}',
            '\u{e01ef}',
            '\u{180b}',
            '\u{180f}',
        ] {
            assert!(di.is_match(c.encode_utf8(&mut buf)), "U+{:04X}", c as u32);
            assert!(!invisivel_ou_bidi(c), "U+{:04X}", c as u32);
        }
    }
}
