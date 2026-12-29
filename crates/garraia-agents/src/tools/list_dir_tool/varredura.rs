//! O que a varredura do `list_dir` juntou, e o que ela diz que ficou de fora.

/// #1909: arvore so com diretorios e resultado do filtro, nao do disco.
pub(super) const NENHUM_CASOU: &str = "(no file listed here matched the pattern: * and ? are the only wildcards, and plain text matches any part of the name)";

#[derive(Default)]
pub(super) struct Varredura {
    pub(super) entries: Vec<String>,
    /// Arquivos que passaram pelo filtro.
    pub(super) arquivos: usize,
    /// Diretorios que o limite de profundidade deixou fechados.
    pub(super) nao_abertos: usize,
}

impl Varredura {
    /// A listagem pronta, com os avisos sem os quais uma ausencia leria como
    /// "nao existe" (#1909).
    pub(super) fn concluir(mut self, max_entries: usize, depth: usize, filtrada: bool) -> String {
        if self.entries.len() >= max_entries {
            self.entries
                .push(format!("\n(listing truncated at {max_entries} entries)"));
        }
        if self.nao_abertos > 0 {
            self.entries.push(format!(
                "\n(directories not opened: {}, depth limit {depth})",
                self.nao_abertos
            ));
        }
        if filtrada && self.arquivos == 0 {
            self.entries.push(format!("\n{NENHUM_CASOU}"));
        }
        self.entries.join("\n")
    }
}
