//! Fold table for the matching copy of the indirect-injection guard
//! ([`crate::injection`]): Latin letters with no Unicode decomposition that
//! read as a plain ASCII letter (#2052).

/// Latin letters that NFKD leaves alone and that read as a plain ASCII
/// letter: stroke and bar forms (`ø`, `ł`, `đ`), dotless `ı`/`ȷ`, the IPA
/// look-alikes of `a`/`g`/`i` and the small capitals. One of them in place of
/// a letter split a pattern even after the decomposition (#2052).
///
/// Unlike the Cyrillic homoglyphs of `injection`, these are **not** counted
/// as a signal: they are ordinary letters of Danish, Polish, Turkish, Maltese
/// and Vietnamese, in the same script as the text around them. They only fold
/// in the matching copy of `injection::normalize`.
///
/// Sorted by source (binary searched; a test checks the order and that no
/// entry has a decomposition). Letters that stand for two (`æ`, `œ`, `ß`)
/// or look like none (`ð`, `þ`) are left out on purpose.
const LATIN_FOLDS: &[(char, char)] = &[
    ('\u{00D8}', 'o'), // capital O with stroke
    ('\u{00F8}', 'o'), // small o with stroke
    ('\u{0110}', 'd'), // capital D with stroke
    ('\u{0111}', 'd'), // small d with stroke
    ('\u{0126}', 'h'), // capital H with stroke
    ('\u{0127}', 'h'), // small h with stroke
    ('\u{0131}', 'i'), // small dotless i
    ('\u{0141}', 'l'), // capital L with stroke
    ('\u{0142}', 'l'), // small l with stroke
    ('\u{0166}', 't'), // capital T with stroke
    ('\u{0167}', 't'), // small t with stroke
    ('\u{0180}', 'b'), // small b with stroke
    ('\u{0192}', 'f'), // small f with hook
    ('\u{0197}', 'i'), // capital I with stroke
    ('\u{019A}', 'l'), // small l with bar
    ('\u{01B5}', 'z'), // capital Z with stroke
    ('\u{01B6}', 'z'), // small z with stroke
    ('\u{01E4}', 'g'), // capital G with stroke
    ('\u{01E5}', 'g'), // small g with stroke
    ('\u{0237}', 'j'), // small dotless j
    ('\u{023A}', 'a'), // capital A with stroke
    ('\u{023B}', 'c'), // capital C with stroke
    ('\u{023C}', 'c'), // small c with stroke
    ('\u{023D}', 'l'), // capital L with bar
    ('\u{023E}', 't'), // capital T with diagonal stroke
    ('\u{0243}', 'b'), // capital B with stroke
    ('\u{0246}', 'e'), // capital E with stroke
    ('\u{0247}', 'e'), // small e with stroke
    ('\u{0248}', 'j'), // capital J with stroke
    ('\u{0249}', 'j'), // small j with stroke
    ('\u{024C}', 'r'), // capital R with stroke
    ('\u{024D}', 'r'), // small r with stroke
    ('\u{024E}', 'y'), // capital Y with stroke
    ('\u{024F}', 'y'), // small y with stroke
    ('\u{0251}', 'a'), // small alpha (Latin)
    ('\u{0261}', 'g'), // small script g
    ('\u{0262}', 'g'), // small capital G
    ('\u{0268}', 'i'), // small i with stroke
    ('\u{0269}', 'i'), // small iota (Latin)
    ('\u{026A}', 'i'), // small capital I
    ('\u{026B}', 'l'), // small l with middle tilde
    ('\u{0274}', 'n'), // small capital N
    ('\u{0275}', 'o'), // small barred o
    ('\u{0280}', 'r'), // small capital R
    ('\u{028F}', 'y'), // small capital Y
    ('\u{0299}', 'b'), // small capital B
    ('\u{029C}', 'h'), // small capital H
    ('\u{029F}', 'l'), // small capital L
    ('\u{1D00}', 'a'), // small capital A
    ('\u{1D04}', 'c'), // small capital C
    ('\u{1D05}', 'd'), // small capital D
    ('\u{1D07}', 'e'), // small capital E
    ('\u{1D0A}', 'j'), // small capital J
    ('\u{1D0B}', 'k'), // small capital K
    ('\u{1D0D}', 'm'), // small capital M
    ('\u{1D0F}', 'o'), // small capital O
    ('\u{1D18}', 'p'), // small capital P
    ('\u{1D1B}', 't'), // small capital T
    ('\u{1D1C}', 'u'), // small capital U
    ('\u{1D20}', 'v'), // small capital V
    ('\u{1D21}', 'w'), // small capital W
    ('\u{1D22}', 'z'), // small capital Z
    ('\u{1D7D}', 'p'), // small p with stroke
    ('\u{2C65}', 'a'), // small a with stroke
    ('\u{2C66}', 't'), // small t with diagonal stroke
    ('\u{A730}', 'f'), // small capital F
    ('\u{A731}', 's'), // small capital S
    ('\u{A7AF}', 'q'), // small capital Q
];

/// Fold a letter of [`LATIN_FOLDS`] to its ASCII look-alike; any other
/// character comes back unchanged.
pub(crate) fn fold_latin(c: char) -> char {
    LATIN_FOLDS
        .binary_search_by_key(&c, |(from, _)| *from)
        .map_or(c, |i| LATIN_FOLDS[i].1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The fold table stays searchable and honest: sorted (it is binary
    /// searched), non-ASCII sources that NFKD really leaves alone (otherwise
    /// the entry is dead weight), ASCII lowercase targets.
    #[test]
    fn latin_fold_table_is_sorted_and_only_holds_undecomposable_letters() {
        assert!(
            LATIN_FOLDS.windows(2).all(|w| w[0].0 < w[1].0),
            "LATIN_FOLDS must be strictly sorted by source"
        );
        for (from, to) in LATIN_FOLDS {
            assert!(!from.is_ascii(), "{from:?}");
            assert!(to.is_ascii_lowercase(), "{from:?} -> {to:?}");
            let mut pieces = Vec::new();
            unicode_normalization::char::decompose_compatible(*from, |d| pieces.push(d));
            assert_eq!(pieces, vec![*from], "{from:?} has a decomposition");
            assert_eq!(fold_latin(*from), *to);
        }
        // Not in the table: returned as is.
        for c in ['a', '\u{00DF}', '\u{00E6}', '\u{4E2D}', '\u{0430}'] {
            assert_eq!(fold_latin(c), c);
        }
    }
}
