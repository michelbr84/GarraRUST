//! Preservação da configuração na atualização (#2085, S02).
//!
//! Atualizar não é reinstalar: o que o usuário já configurou — nome, prompt,
//! idioma, credenciais, canais, dados, modelos e permissões — tem de continuar
//! existindo depois da troca de versão. Repetir o onboarding em cima de uma
//! instalação existente já trocou o prompt de um bot em produção (#1824).
//!
//! Este módulo é o portão entre "a troca aconteceu" e "a atualização deu certo".
//! A casca lê os valores antes e depois de executar o plano, entrega cada um a
//! [`Retrato::definir`] — que o reduz a um *fingerprint* SHA-256 na entrada — e
//! chama [`verificar`].
//!
//! # Por que fingerprint e não o valor
//!
//! Credencial, token e prompt são dados que não podem aparecer num relatório de
//! erro, num log ou numa tela de diagnóstico. O retrato guarda só o hash: dá
//! para provar igualdade sem expor o conteúdo, e a mensagem de erro nomeia o
//! item perdido, nunca o valor. Isso é propriedade do tipo, não disciplina de
//! quem chama: não há como guardar um valor em claro num [`Retrato`], e o
//! `Debug` dele lista só os itens observados — nem o hash sai, porque hash de
//! valor curto (idioma, nome) se adivinha por tentativa.
//!
//! # Somente estado
//!
//! Nada aqui lê arquivo, abre banco ou copia dado. A casca observa e entrega;
//! as regras ficam testáveis em qualquer host, inclusive onde o caminho real
//! não roda no CI.

use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fmt;

/// O que a atualização precisa preservar, na ordem em que aparece na issue
/// (#2085).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Item {
    /// O nome que o assistente usa ("Garra" por padrão).
    Nome,
    /// O prompt de sistema opcional.
    Prompt,
    /// O idioma da interface (EN/PT/ES/FR).
    Idioma,
    /// Chaves e tokens dos provedores, inclusive o cofre.
    Credenciais,
    /// Canais conectados (Telegram, WhatsApp) e sua política de acesso.
    Canais,
    /// A base de dados e o histórico de conversas.
    Dados,
    /// Modelo local ou online escolhido.
    Modelos,
    /// Permissões e aprovações configuradas.
    Permissoes,
}

impl Item {
    /// Todos os itens que a atualização tem de preservar.
    pub const TODOS: [Item; 8] = [
        Item::Nome,
        Item::Prompt,
        Item::Idioma,
        Item::Credenciais,
        Item::Canais,
        Item::Dados,
        Item::Modelos,
        Item::Permissoes,
    ];

    /// Rótulo curto, ASCII, próprio para log e para a tela de erro.
    pub fn slug(self) -> &'static str {
        match self {
            Item::Nome => "nome",
            Item::Prompt => "prompt",
            Item::Idioma => "idioma",
            Item::Credenciais => "credenciais",
            Item::Canais => "canais",
            Item::Dados => "dados",
            Item::Modelos => "modelos",
            Item::Permissoes => "permissoes",
        }
    }
}

/// O que sobreviveu (ou não) a uma atualização, sem guardar valor em claro.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Retrato {
    itens: BTreeMap<Item, String>,
}

impl fmt::Debug for Retrato {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Só quais itens foram observados; ver "Por que fingerprint".
        f.debug_struct("Retrato")
            .field(
                "observados",
                &self.itens.keys().map(|i| i.slug()).collect::<Vec<_>>(),
            )
            .finish()
    }
}

fn sha256_hex(valor: &str) -> String {
    Sha256::digest(valor.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

impl Retrato {
    /// Retrato vazio: nada observado ainda.
    pub fn novo() -> Self {
        Self::default()
    }

    /// Registra um item observado, guardando só o SHA-256 do valor.
    ///
    /// O valor pode ser o conteúdo em si ou um carimbo que a casca já calculou
    /// (hash de arquivo, por exemplo): nos dois casos o que fica é o hash do
    /// que foi entregue. Valor em branco fica em branco — é presença sem
    /// prova, que [`verificar`] reprova como [`ErroPreservacao::SemProva`].
    ///
    /// Repetir o mesmo item substitui o valor anterior — o retrato descreve um
    /// instante, não um histórico.
    pub fn definir(&mut self, item: Item, valor: impl AsRef<str>) {
        let valor = valor.as_ref();
        let fingerprint = if valor.trim().is_empty() {
            String::new()
        } else {
            sha256_hex(valor)
        };
        self.itens.insert(item, fingerprint);
    }

    /// Os itens de [`Item::TODOS`] que este retrato não observou. Item
    /// registrado com valor em branco conta como não observado: presença de
    /// chave não é prova.
    ///
    /// Item omitido não é verificado por [`verificar`]; quem precisa da
    /// garantia sobre os oito itens exige esta lista vazia antes da troca.
    pub fn nao_observados(&self) -> Vec<Item> {
        Item::TODOS
            .into_iter()
            .filter(|i| self.fingerprint(*i).is_none_or(str::is_empty))
            .collect()
    }

    /// O item foi observado neste retrato?
    pub fn tem(&self, item: Item) -> bool {
        self.itens.contains_key(&item)
    }

    /// O fingerprint observado, quando houver.
    ///
    /// Restrito à crate de propósito: o hash não tem sal, e hash de valor
    /// curto (idioma, nome) se adivinha por tentativa. Fora daqui só se
    /// pergunta pelo resultado de [`verificar`].
    pub(crate) fn fingerprint(&self, item: Item) -> Option<&str> {
        self.itens.get(&item).map(String::as_str)
    }

    /// A quantidade de itens observados.
    pub fn len(&self) -> usize {
        self.itens.len()
    }

    /// Nenhum item observado.
    pub fn is_empty(&self) -> bool {
        self.itens.is_empty()
    }
}

/// Por que a atualização não preservou o que devia.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErroPreservacao {
    /// Havia o item antes e ele desapareceu depois.
    Perdido(Item),
    /// O item existe nos dois lados, mas o conteúdo mudou sem autorização.
    Alterado(Item),
    /// O item foi observado depois com fingerprint vazio: presença sem prova.
    SemProva(Item),
    /// Nada foi observado antes — comparar conjunto vazio aprova qualquer coisa.
    SemItensComparados,
    /// O item não foi lido antes da troca: sem o "antes", nada prova que ele
    /// sobreviveu.
    NaoObservado(Item),
}

/// Confere que a atualização preservou o que existia antes da troca.
///
/// `mudancas_declaradas` lista o que a atualização pode mudar de propósito
/// (o modelo escolhido pelo usuário, por exemplo). Mudança fora dessa lista é
/// falha, não detalhe.
///
/// Devolve **todos** os problemas de uma vez: parar no primeiro faria o usuário
/// corrigir um item, rodar de novo e descobrir o segundo.
pub fn verificar(
    antes: &Retrato,
    depois: &Retrato,
    mudancas_declaradas: &[Item],
) -> Result<(), Vec<ErroPreservacao>> {
    if antes.is_empty() {
        return Err(vec![ErroPreservacao::SemItensComparados]);
    }

    let mut erros = Vec::new();
    for (item, fingerprint_antes) in &antes.itens {
        let item = *item;
        let Some(fingerprint_depois) = depois.fingerprint(item) else {
            erros.push(ErroPreservacao::Perdido(item));
            continue;
        };
        if fingerprint_depois.trim().is_empty() {
            erros.push(ErroPreservacao::SemProva(item));
            continue;
        }
        if fingerprint_antes != fingerprint_depois && !mudancas_declaradas.contains(&item) {
            erros.push(ErroPreservacao::Alterado(item));
        }
    }

    if erros.is_empty() { Ok(()) } else { Err(erros) }
}
