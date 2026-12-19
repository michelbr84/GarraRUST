//! Migracao da credencial legada para o cofre do SO (#2087, S04-f).
//!
//! Instalacoes antigas deixaram a credencial em texto aberto (config/.env). A
//! atualizacao precisa levar esse valor para o cofre **sem** apagar a unica
//! credencial valida antes de provar que a nova persistiu, e **sem** migrar em
//! silencio dados de outra instalacao.
//!
//! Este modulo e a porta unica dessa decisao:
//!
//! - instalacao do legado diferente do alvo -> recusa, nada e escrito;
//! - legado vazio -> recusa (gravar vazio apagaria a credencial util);
//! - cofre ausente/bloqueado -> recusa com o estado, nada e escrito;
//! - cofre ja com valor **igual** -> [`RelatoMigracao::JaPresente`], sem
//!   reescrever;
//! - cofre com valor **divergente** -> recusa, o valor existente continua
//!   intacto (sobrescrever a unica credencial valida por um legado duvidoso e
//!   exatamente o que a issue proibe);
//! - cofre vazio -> grava e **rele** o valor; releitura divergente reverte ao
//!   estado anterior, e reversao que falha e [`FalhaMigracao::EstadoIncerto`].
//!
//! O legado nunca e apagado aqui: o relato diz quando ele **pode** ser
//! removido ([`RelatoMigracao::legado_pode_ser_removido`]), e so a casca, com a
//! credencial ja confirmada no cofre, decide remover o arquivo antigo.

use std::fmt;

use zeroize::Zeroizing;

use crate::credenciais::{
    Alvo, CampoCredencial, Cofre, ErroCofre, EstadoCofre, FalhaTroca, RelatoTroca, substituir,
};

/// Credencial que a instalacao antiga guardou em texto aberto.
///
/// `instalacao` e o identificador da instalacao que gravou o legado — um dado
/// de diagnostico, nunca o segredo. Na fiacao de `config.yml`
/// ([`migrar_do_texto`]) esse identificador e o nome da entrada do provedor
/// (`llm.<provedor>`), a mesma identidade que o cofre guarda para
/// `ProvedorApi`; a proveniencia do arquivo e decidida pelo chamador.
///
/// O `Debug` e manual e redige o valor (como o de `Segredo`), e o valor e
/// zerado da memoria quando o `Legado` cai.
#[derive(Clone, PartialEq, Eq)]
pub struct Legado {
    valor: Zeroizing<String>,
    instalacao: String,
}

impl fmt::Debug for Legado {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Legado")
            .field("valor", &"<redigido>")
            .field("instalacao", &self.instalacao)
            .finish()
    }
}

impl Legado {
    /// Monta o legado. O valor continua em memoria: este tipo nunca e
    /// serializado, registrado ou mostrado na UI.
    pub fn new(valor: impl Into<String>, instalacao: impl Into<String>) -> Self {
        Self {
            valor: Zeroizing::new(valor.into()),
            instalacao: instalacao.into(),
        }
    }

    /// Valor legado (uso interno da migracao).
    fn valor(&self) -> &str {
        &self.valor
    }

    /// Instalacao de origem do legado.
    pub fn instalacao(&self) -> &str {
        &self.instalacao
    }
}

/// Falha da migracao, ja classificada para a UI decidir o fluxo.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FalhaMigracao {
    /// O legado veio de outra instalacao: migrar seria adotar dados alheios.
    #[error("legado da instalacao '{legado}', esperado '{esperada}'")]
    OutraInstalacao {
        /// Instalacao de destino (o alvo).
        esperada: String,
        /// Instalacao que gravou o legado.
        legado: String,
    },
    /// O legado esta vazio: nada a migrar, e gravar vazio apagaria a
    /// credencial util.
    #[error("legado vazio")]
    ValorVazio,
    /// O cofre ja tem outra credencial para o alvo; o legado nao a sobrescreve.
    #[error("o cofre ja tem uma credencial diferente para este alvo")]
    Divergente,
    /// A releitura do cofre nao confirmou o valor migrado; a migracao foi
    /// revertida.
    #[error("a releitura do cofre nao confirmou a credencial migrada; revertida")]
    NaoConfirmada,
    /// O valor entrou, nao foi confirmado **e a reversao falhou**: o cofre pode
    /// conter valor nao confirmado. A UI precisa pedir a credencial de novo.
    #[error("credencial migrada nao confirmada e a reversao falhou")]
    EstadoIncerto,
    /// O cofre recusou a leitura/escrita; o estado anterior continua valido.
    #[error("cofre: {0}")]
    Cofre(ErroCofre),
}

/// Resultado da migracao. Todos os casos de sucesso provam que o valor esta no
/// cofre, portanto o legado em texto aberto pode ser removido.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RelatoMigracao {
    /// O cofre ja tinha exatamente esse valor; nada foi reescrito.
    JaPresente,
    /// O valor foi gravado e confirmado por releitura.
    Migrado,
}

impl RelatoMigracao {
    /// O legado em texto aberto pode ser apagado com seguranca?
    ///
    /// Verdadeiro so nos casos de sucesso — as falhas saem por `Err` e nunca
    /// produzem um relato que autorize apagar o legado.
    pub fn legado_pode_ser_removido(&self) -> bool {
        true
    }
}

/// Migra o legado de `alvo` para o `cofre`, sem perder a credencial valida.
pub fn migrar(
    cofre: &mut dyn Cofre,
    alvo: &Alvo,
    legado: &Legado,
) -> Result<RelatoMigracao, FalhaMigracao> {
    if legado.instalacao() != alvo.conta() {
        return Err(FalhaMigracao::OutraInstalacao {
            esperada: alvo.conta().to_string(),
            legado: legado.instalacao().to_string(),
        });
    }
    if legado.valor().trim().is_empty() {
        return Err(FalhaMigracao::ValorVazio);
    }

    // Estado vivo do cofre antes de qualquer escrita: ausente/bloqueado/sem
    // permissao recusam aqui, com o estado, sem tocar no disco.
    if cofre.estado() != EstadoCofre::Disponivel {
        return Err(FalhaMigracao::Cofre(ErroCofre::Indisponivel {
            estado: cofre.estado(),
        }));
    }

    match cofre.ler(alvo) {
        Ok(Some(existente)) if existente.expor() == legado.valor() => {
            return Ok(RelatoMigracao::JaPresente);
        }
        Ok(Some(_)) => return Err(FalhaMigracao::Divergente),
        Ok(None) => {}
        Err(falha) => return Err(FalhaMigracao::Cofre(falha)),
    }

    match substituir(cofre, alvo, legado.valor(), |novo| {
        if novo.trim().is_empty() {
            return Err("valor vazio");
        }
        Ok(())
    }) {
        Ok(RelatoTroca { .. }) => Ok(RelatoMigracao::Migrado),
        Err(FalhaTroca::Cofre(falha)) => Err(FalhaMigracao::Cofre(falha)),
        Err(FalhaTroca::Recusada(_)) => Err(FalhaMigracao::ValorVazio),
        Err(FalhaTroca::Verificacao) => Err(FalhaMigracao::NaoConfirmada),
        Err(FalhaTroca::EstadoIncerto) => Err(FalhaMigracao::EstadoIncerto),
    }
}

// ---------------------------------------------------------------------------
// Fiacao: ler o legado do texto do `config.yml` e remover a linha so depois do
// relato de sucesso.
//
// A instalacao antiga deixou a chave em `llm.<provedor>.api_key`, em texto
// aberto. Este trecho e a porta unica dessa leitura: ele **nao** toca no disco
// (a casca grava o texto devolvido, e so com `Ok`), le apenas o bloco `llm:` do
// topo e recusa o que nao consegue reproduzir com seguranca — ambiguidade,
// valor vazio, bloco/flow/alias, aspas com escape.
//
// [`Legado::instalacao`] aqui e o **nome da entrada do provedor**, a mesma
// identidade que [`Alvo::conta`] guarda no cofre para `ProvedorApi`; a
// proveniencia do arquivo (de qual instalacao ele veio) e decidida pelo
// chamador, que so entrega o `config.yml` do alvo escolhido.
// ---------------------------------------------------------------------------

/// Falha ao ler/remover a credencial legada do texto de um `config.yml`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FalhaLegado {
    /// Mais de um `api_key` no bloco do mesmo provedor: nao ha como escolher.
    #[error("o config.yml tem mais de um `api_key` para o provedor '{provedor}'")]
    Ambiguo {
        /// Provedor consultado.
        provedor: String,
    },
    /// A chave existe, mas sem valor. Gravar vazio apagaria a credencial util.
    #[error("o `api_key` do provedor '{provedor}' esta vazio")]
    ValorVazio {
        /// Provedor consultado.
        provedor: String,
    },
    /// Valor que nao e um escalar simples (bloco, flow, ancora, escape): ler
    /// seria adivinhar o valor que o runtime viu.
    #[error("o `api_key` do provedor '{provedor}' nao e um escalar simples")]
    Formato {
        /// Provedor consultado.
        provedor: String,
    },
}

/// Erro da fiacao: legado ilegivel ou migracao recusada. Nenhum dos dois
/// carrega o segredo.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ErroMigracaoDoTexto {
    /// O texto do `config.yml` nao pode ser lido com seguranca.
    #[error("legado: {0}")]
    Legado(#[from] FalhaLegado),
    /// A migracao recusou; o texto original continua valido e intocado.
    #[error("migracao: {0}")]
    Migracao(#[from] FalhaMigracao),
}

/// Uma linha do `config.yml` com o `api_key` do provedor.
#[derive(Debug)]
struct LinhaLegado {
    /// Indice (0-based) na lista de linhas com terminador.
    indice: usize,
    /// Valor ja desembrulhado (sem aspas nem comentario).
    valor: String,
}

/// Le `llm.<provedor>.api_key` do texto de um `config.yml`.
///
/// `Ok(None)` quando a entrada nao existe; `Err` quando existe e nao pode ser
/// lida com seguranca (ambiguidade, valor vazio ou formato).
pub fn legado_da_config(texto: &str, provedor: &str) -> Result<Option<Legado>, FalhaLegado> {
    Ok(localizar(texto, provedor)?.map(|linha| Legado::new(linha.valor, provedor)))
}

/// Migra a chave de `llm.<provedor>` para o cofre e devolve o texto **sem** a
/// linha do segredo.
///
/// - `Ok(None)`: nao ha legado; nada foi escrito e o texto nao precisa mudar.
/// - `Ok(Some((relato, texto)))`: o valor esta confirmado no cofre (relato de
///   [`migrar`]) e `texto` e o original menos a linha do `api_key`, byte a byte
///   no resto. A casca grava esse texto; o modulo nunca grava sozinho.
/// - `Err`: nada foi gravado no cofre e **nao** ha texto novo — a casca nao
///   reescreve o arquivo legado.
pub fn migrar_do_texto(
    cofre: &mut dyn Cofre,
    texto: &str,
    provedor: &str,
) -> Result<Option<(RelatoMigracao, String)>, ErroMigracaoDoTexto> {
    let Some(linha) = localizar(texto, provedor)? else {
        return Ok(None);
    };
    let alvo = Alvo::new(provedor, CampoCredencial::ProvedorApi);
    let legado = Legado::new(linha.valor, provedor);
    // `migrar` so devolve `Ok` com o valor confirmado no cofre; a remocao do
    // legado vem depois disso e nunca antes.
    let relato = migrar(cofre, &alvo, &legado)?;
    Ok(Some((relato, sem_a_linha(texto, linha.indice))))
}

/// Texto original sem a linha `indice`, preservando terminadores de todas as
/// outras (inclusive CRLF e a ultima linha sem `\n`).
fn sem_a_linha(texto: &str, indice: usize) -> String {
    texto
        .split_inclusive('\n')
        .enumerate()
        .filter(|(i, _)| *i != indice)
        .map(|(_, parte)| parte)
        .collect()
}

/// Indentacao em espacos, ou `None` quando a linha usa tab na indentacao (YAML
/// nao aceita, e o runtime nunca leu essa chave assim).
fn indentacao(linha: &str) -> Option<usize> {
    let mut n = 0;
    for c in linha.chars() {
        match c {
            ' ' => n += 1,
            '\t' => return None,
            _ => break,
        }
    }
    Some(n)
}

/// Nomes das entradas de provedor declaradas no bloco `llm:` do topo, na ordem
/// do arquivo e sem repeticao (#2087, S04-n).
///
/// E so o nome da chave YAML (`openrouter:`, `openai:`, ...); nao diz se a
/// entrada tem `api_key`. Quem decide o que migrar continua sendo
/// [`migrar_do_texto`], que recusa ambiguidade e formato em vez de adivinhar.
/// A varredura respeita os mesmos limites de [`localizar`]: tab na indentacao e
/// bloco `llm:` aninhado em outra secao nao contam.
pub fn provedores_do_bloco_llm(texto: &str) -> Vec<String> {
    let mut em_llm = false;
    let mut nomes: Vec<String> = Vec::new();
    for parte in texto.split('\n') {
        let conteudo = parte.trim_end_matches('\r');
        let util = conteudo.trim();
        if util.is_empty() || util.starts_with('#') {
            continue;
        }
        let Some(indent) = indentacao(conteudo) else {
            continue;
        };
        let resto = &conteudo[indent..];
        if indent == 0 {
            em_llm = resto == "llm:";
            continue;
        }
        if !em_llm || indent != 2 {
            continue;
        }
        let Some((nome, _)) = resto.split_once(':') else {
            continue;
        };
        let nome = nome.trim();
        if nome.is_empty() {
            continue;
        }
        if !nomes.iter().any(|existente| existente == nome) {
            nomes.push(nome.to_string());
        }
    }
    nomes
}

/// Localiza o `api_key` do provedor dentro do bloco `llm:` do topo.
fn localizar(texto: &str, provedor: &str) -> Result<Option<LinhaLegado>, FalhaLegado> {
    let alvo = format!("{provedor}:");
    let mut em_llm = false;
    let mut no_provedor = false;
    let mut achado: Option<LinhaLegado> = None;
    for (indice, parte) in texto.split('\n').enumerate() {
        let conteudo = parte.trim_end_matches('\r');
        let util = conteudo.trim();
        if util.is_empty() || util.starts_with('#') {
            continue;
        }
        let Some(indent) = indentacao(conteudo) else {
            // Tab na indentacao: linha nao pertence a nenhum bloco valido.
            no_provedor = false;
            continue;
        };
        let resto = &conteudo[indent..];
        if indent == 0 {
            em_llm = resto == "llm:";
            no_provedor = false;
            continue;
        }
        if !em_llm {
            continue;
        }
        if indent == 2 {
            no_provedor = resto == alvo;
            continue;
        }
        if !no_provedor || indent != 4 {
            continue;
        }
        let Some(valor_bruto) = resto.strip_prefix("api_key:") else {
            continue;
        };
        if achado.is_some() {
            return Err(FalhaLegado::Ambiguo {
                provedor: provedor.to_string(),
            });
        }
        achado = Some(LinhaLegado {
            indice,
            valor: escalar(valor_bruto, provedor)?,
        });
    }
    Ok(achado)
}

/// Le um escalar simples depois de `api_key:`. Recusa o que nao se reproduz
/// sem adivinhacao.
fn escalar(resto: &str, provedor: &str) -> Result<String, FalhaLegado> {
    let r = resto.trim_start_matches([' ', '\t']);
    let formato = || FalhaLegado::Formato {
        provedor: provedor.to_string(),
    };
    let vazio = || FalhaLegado::ValorVazio {
        provedor: provedor.to_string(),
    };
    if r.is_empty() || r.starts_with('#') {
        return Err(vazio());
    }
    match r.as_bytes()[0] {
        b'"' | b'\'' => {
            let aspas = r.as_bytes()[0] as char;
            let depois = &r[1..];
            let Some(fim) = depois.find(aspas) else {
                return Err(formato());
            };
            let valor = &depois[..fim];
            let cauda = depois[fim + 1..].trim_start_matches([' ', '\t']);
            if !cauda.is_empty() && !cauda.starts_with('#') {
                return Err(formato());
            }
            // Escape/duplicacao de aspas muda o valor real; nao interpretar.
            if valor.contains('\\') || valor.contains(aspas) {
                return Err(formato());
            }
            if valor.trim().is_empty() {
                return Err(vazio());
            }
            Ok(valor.to_string())
        }
        b'|' | b'>' | b'{' | b'[' | b'&' | b'*' | b'!' => Err(formato()),
        _ => {
            // Comentario YAML so comeca com `#` precedido de espaco/tab.
            let mut fim = r.len();
            for (pos, _) in r.match_indices('#') {
                let antes = r[..pos].chars().next_back();
                if matches!(antes, Some(' ') | Some('\t')) {
                    fim = pos;
                    break;
                }
            }
            let valor = r[..fim].trim_end_matches([' ', '\t']);
            if valor.is_empty() {
                return Err(vazio());
            }
            Ok(valor.to_string())
        }
    }
}
