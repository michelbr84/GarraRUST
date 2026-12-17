//! Retorno do login por navegador: correlacao e formato (#2089, S06).
//!
//! O navegador do sistema, o servidor local de callback e o HTTP sao da casca.
//! Aqui mora o que a casca **nao pode decidir sozinha** sem teste:
//!
//! * o `code_verifier` tem de caber no alfabeto e no tamanho do protocolo
//!   (RFC 7636 §4.1) — um verifier com `+`, `/` ou `=` gera um desafio que o
//!   provedor nao reconhece;
//! * o desafio e `base64url(SHA-256(verifier))` **sem preenchimento**;
//! * o retorno so vale se o `state` for exatamente o que pedimos — sem isso o
//!   `code` pode pertencer a outra sessao;
//! * recusa do provedor (`error=...`) e um resultado, nunca um sucesso vazio
//!   seguido de troca de codigo que falha depois;
//! * parâmetro repetido e ambiguo: escolher um deles seria adivinhar;
//! * o `code` e decodificado **uma** vez (decodificar duas vezes troca um
//!   `%2F` literal por `/`);
//! * a troca do `code` por chave tem corpo e resposta com contrato: erro no
//!   corpo, status fora de `2xx`, chave vazia ou resposta ambigua sao recusa.
//!
//! Nada aqui abre socket, janela ou arquivo: a funcao e pura, e por isso roda
//! em qualquer um dos tres sistemas no CI.

use std::fmt;

use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

/// Motivo pelo qual o retorno do login nao pode ser aceito.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ErroOauth {
    /// O `code_verifier` esta fora do tamanho ou do alfabeto do RFC 7636.
    #[error("code_verifier fora do formato do protocolo")]
    VerifierInvalido,
    /// O `state` que voltou nao e o que foi enviado (ou nao voltou).
    #[error("state do retorno nao corresponde ao pedido")]
    StateDivergente,
    /// O provedor recusou: `error` (+ `error_description`) no retorno.
    #[error("o provedor recusou o login: {motivo}")]
    Recusado {
        /// `error` e, quando houver, `error_description` ja decodificados.
        motivo: String,
    },
    /// Retorno sem `code`.
    #[error("retorno sem code")]
    SemCodigo,
    /// O mesmo parametro apareceu duas vezes.
    #[error("retorno ambiguo: parametro repetido")]
    CallbackAmbiguo,
    /// O `code` veio vazio ou com caractere de controle.
    #[error("code do retorno invalido")]
    CodigoInvalido,
    /// O provedor recusou a troca do `code` (ou respondeu erro no corpo).
    #[error("o provedor recusou a troca do code: {motivo}")]
    TrocaRecusada {
        /// Mensagem do provedor (`error.message`, `error` ou o status HTTP).
        motivo: String,
    },
    /// Resposta da troca sem `key`.
    #[error("resposta da troca sem chave")]
    SemChave,
    /// `key` com espaco ou caractere de controle — nao e chave utilizavel.
    #[error("chave devolvida pelo provedor invalida")]
    ChaveInvalida,
    /// Corpo da troca fora do contrato (nao e JSON ou e ambiguo).
    #[error("resposta da troca fora do contrato")]
    RespostaInvalida,
}

/// Tamanho minimo do `code_verifier` (RFC 7636 §4.1).
const VERIFIER_MIN: usize = 43;
/// Tamanho maximo do `code_verifier` (RFC 7636 §4.1).
const VERIFIER_MAX: usize = 128;

fn verifier_aceito(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_' | '~')
}

/// Valida o `code_verifier` contra o alfabeto e o tamanho do RFC 7636.
///
/// A casca gera o verifier com o RNG do SO; esta funcao e a guarda que impede
/// um gerador quebrado (base64 comum, UUID com `=`) de chegar ao provedor.
pub fn validar_verifier(verifier: &str) -> Result<(), ErroOauth> {
    if !(VERIFIER_MIN..=VERIFIER_MAX).contains(&verifier.len()) {
        return Err(ErroOauth::VerifierInvalido);
    }
    if !verifier.chars().all(verifier_aceito) {
        return Err(ErroOauth::VerifierInvalido);
    }
    Ok(())
}

const ALFABETO_URL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// base64url sem preenchimento, como o RFC 7636 exige no desafio.
fn base64url_sem_padding(bytes: &[u8]) -> String {
    let mut saida = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for pedaco in bytes.chunks(3) {
        let b0 = pedaco[0] as u32;
        let b1 = *pedaco.get(1).unwrap_or(&0) as u32;
        let b2 = *pedaco.get(2).unwrap_or(&0) as u32;
        let tri = (b0 << 16) | (b1 << 8) | b2;
        let quantos = pedaco.len() + 1; // 2 bytes -> 3 caracteres, 1 -> 2
        for i in 0..quantos {
            let sexteto = (tri >> (18 - 6 * i)) & 0x3f;
            saida.push(ALFABETO_URL[sexteto as usize] as char);
        }
    }
    saida
}

/// Desafio `S256`: `base64url(SHA-256(verifier))` sem preenchimento.
pub fn desafio_s256(verifier: &str) -> Result<String, ErroOauth> {
    validar_verifier(verifier)?;
    let digest = Sha256::digest(verifier.as_bytes());
    Ok(base64url_sem_padding(&digest))
}

/// Decodifica `%XX` uma vez e trata `+` como espaco (form-urlencoded).
fn decodificar(valor: &str) -> String {
    let bytes = valor.as_bytes();
    let mut saida: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                saida.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok();
                match hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                    Some(b) => {
                        saida.push(b);
                        i += 3;
                    }
                    None => {
                        saida.push(bytes[i]);
                        i += 1;
                    }
                }
            }
            b => {
                saida.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&saida).into_owned()
}

/// Le o retorno do provedor (`?code=..&state=..`) e devolve o `code` aceito.
///
/// `state_esperado` e o valor enviado no pedido de autorizacao; um retorno sem
/// `state`, com `state` diferente ou com parametro repetido e recusado.
pub fn ler_callback(query: &str, state_esperado: &str) -> Result<String, ErroOauth> {
    let mut state: Option<String> = None;
    let mut code: Option<String> = None;
    let mut erro: Option<String> = None;
    let mut descricao: Option<String> = None;

    for par in query.split('&').filter(|p| !p.is_empty()) {
        let (chave, valor) = match par.split_once('=') {
            Some((k, v)) => (k, v),
            None => (par, ""),
        };
        let valor = decodificar(valor);
        let destino = match chave {
            "state" => &mut state,
            "code" => &mut code,
            "error" => &mut erro,
            "error_description" => &mut descricao,
            _ => continue,
        };
        if destino.is_some() {
            return Err(ErroOauth::CallbackAmbiguo);
        }
        *destino = Some(valor);
    }

    match state.as_deref() {
        Some(s) if s == state_esperado => {}
        _ => return Err(ErroOauth::StateDivergente),
    }

    if let Some(e) = erro {
        let motivo = match descricao {
            Some(d) if !d.is_empty() => format!("{e}: {d}"),
            _ => e,
        };
        return Err(ErroOauth::Recusado { motivo });
    }

    match code {
        Some(c) if !c.is_empty() => Ok(c),
        _ => Err(ErroOauth::SemCodigo),
    }
}

/// Teto do corpo da resposta da troca: a resposta oficial e um JSON pequeno
/// (`{"key": "..."}`); um corpo maior que isso nao e contrato, e
/// [`ler_resposta_troca`] o recusa sem interpretar.
pub const RESPOSTA_TROCA_MAX: usize = 16 * 1024;

/// Teto do motivo de recusa que sai para a casca (e dali para a tela).
pub const MOTIVO_TROCA_MAX: usize = 200;

/// A chave devolvida pelo provedor, sem expor o valor em `Debug`.
///
/// A copia guardada aqui e zerada quando este valor sai de escopo (o corpo
/// HTTP de onde ela veio e de quem o leu — a casca); `Debug` mostra so que ha
/// chave, porque um `{:?}` acidental (log, `panic!`, mensagem de erro) nao
/// pode imprimi-la. Sem `Clone`: cada copia seria mais um buffer a zerar.
#[derive(PartialEq, Eq)]
pub struct ChaveDoProvedor {
    chave: Zeroizing<String>,
}

impl ChaveDoProvedor {
    /// A chave, para a casca gravar no armazenamento protegido (S04).
    pub fn chave(&self) -> &str {
        self.chave.as_str()
    }
}

impl fmt::Debug for ChaveDoProvedor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ChaveDoProvedor")
            .field("chave", &"[redigida]")
            .finish()
    }
}

/// Monta o corpo JSON da troca do `code` por chave.
///
/// Contrato oficial do OpenRouter (verificado em 2026-12-14):
/// `POST https://openrouter.ai/api/v1/auth/keys` com
/// `{code, code_verifier, code_challenge_method: "S256"}`. Quem faz o POST e a
/// casca; aqui so mora a forma do corpo — um verifier fora do RFC 7636 seria
/// recusado pelo provedor depois de o navegador fechar, sem mensagem util.
///
/// O corpo carrega o `code_verifier`, que e segredo ate a troca: ele volta em
/// [`Zeroizing`] e e montado direto nele, com a capacidade exata reservada de
/// antemao, para que nenhuma copia do verifier fique no heap sem zerar (nem um
/// `serde_json::Value` intermediario, nem a sobra de uma realocacao) (#2272).
/// Quem faz o POST deve passar o corpo adiante sem copia-lo para `String`.
pub fn corpo_troca(code: &str, verifier: &str) -> Result<Zeroizing<String>, ErroOauth> {
    validar_verifier(verifier)?;
    let code = code.trim();
    if code.is_empty() || code.chars().any(char::is_control) {
        return Err(ErroOauth::CodigoInvalido);
    }
    // O `code` vem da URL e pode trazer aspas ou barra invertida; controles ja
    // foram recusados acima, entao escapar `"` e `\` basta para JSON valido.
    // O verifier passou por `validar_verifier` (so caracteres nao reservados
    // do RFC 7636) e nao precisa de escape.
    const INICIO: &str = "{\"code\":\"";
    const MEIO: &str = "\",\"code_verifier\":\"";
    const FIM: &str = "\",\"code_challenge_method\":\"S256\"}";
    let escapes = code.chars().filter(|c| matches!(c, '"' | '\\')).count();
    let tamanho = INICIO.len() + code.len() + escapes + MEIO.len() + verifier.len() + FIM.len();
    let mut corpo = Zeroizing::new(String::with_capacity(tamanho));
    corpo.push_str(INICIO);
    for c in code.chars() {
        if matches!(c, '"' | '\\') {
            corpo.push('\\');
        }
        corpo.push(c);
    }
    corpo.push_str(MEIO);
    corpo.push_str(verifier);
    corpo.push_str(FIM);
    debug_assert_eq!(corpo.len(), tamanho, "capacidade exata: sem realocacao");
    Ok(corpo)
}

/// Interpreta a resposta da troca: so `2xx` com `{"key": "<chave>"}` e sucesso.
///
/// Regras travadas pelos testes: status fora de `2xx` e recusa (com o motivo
/// do corpo quando houver); erro no corpo com status `200` tambem e recusa;
/// `key` ausente/vazia ou com espaco/controle nao e chave; `key` e `error`
/// juntos sao ambiguos e recusados.
pub fn ler_resposta_troca(status: u16, corpo: &str) -> Result<ChaveDoProvedor, ErroOauth> {
    if corpo.len() > RESPOSTA_TROCA_MAX {
        return Err(ErroOauth::RespostaInvalida);
    }
    let json: Option<serde_json::Value> = serde_json::from_str(corpo).ok();

    if !(200..=299).contains(&status) {
        let motivo = json
            .as_ref()
            .and_then(mensagem_de_erro)
            .unwrap_or_else(|| format!("HTTP {status}"));
        return Err(ErroOauth::TrocaRecusada { motivo });
    }

    let json = json.ok_or(ErroOauth::RespostaInvalida)?;
    let tem_erro = json.get("error").is_some_and(|e| !e.is_null());
    let chave = json.get("key").and_then(|k| k.as_str());

    match (chave, tem_erro) {
        // Corpo declarando erro e chave ao mesmo tempo: escolher a chave seria
        // adivinhar qual dos dois o provedor quis dizer.
        (Some(_), true) => Err(ErroOauth::RespostaInvalida),
        (None, true) => Err(ErroOauth::TrocaRecusada {
            motivo: mensagem_de_erro(&json).unwrap_or_else(|| "erro no corpo".to_string()),
        }),
        (None, false) => Err(ErroOauth::SemChave),
        (Some(k), false) => {
            let k = k.trim();
            if k.is_empty() {
                return Err(ErroOauth::SemChave);
            }
            if k.chars().any(|c| c.is_control() || c.is_whitespace()) {
                return Err(ErroOauth::ChaveInvalida);
            }
            Ok(ChaveDoProvedor {
                chave: Zeroizing::new(k.to_string()),
            })
        }
    }
}

/// Extrai a mensagem de erro de um corpo JSON do provedor.
///
/// Aceita `error` como string (`"invalid_verifier"`) ou objeto
/// (`{"message": "invalid code", "code": 403}`), sem ecoar o corpo inteiro —
/// o corpo pode conter dados que nao devem chegar a webview. O texto vem de
/// fora: sai sem caractere de controle e cortado em [`MOTIVO_TROCA_MAX`]. A
/// casca continua obrigada a exibi-lo como texto, nunca como HTML.
fn mensagem_de_erro(json: &serde_json::Value) -> Option<String> {
    let erro = json.get("error")?;
    if erro.is_null() {
        return None;
    }
    if let Some(texto) = erro.as_str() {
        return Some(motivo_limpo(texto));
    }
    let mensagem = motivo_limpo(erro.get("message").and_then(|m| m.as_str())?);
    match erro.get("code").and_then(|c| c.as_u64()) {
        Some(codigo) => Some(format!("{mensagem} (code {codigo})")),
        None => Some(mensagem),
    }
}

/// Texto do provedor sem controles e com no maximo [`MOTIVO_TROCA_MAX`]
/// caracteres.
fn motivo_limpo(texto: &str) -> String {
    texto
        .chars()
        .filter(|c| !c.is_control())
        .take(MOTIVO_TROCA_MAX)
        .collect()
}
