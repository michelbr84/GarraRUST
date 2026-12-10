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
//!   `%2F` literal por `/`).
//!
//! Nada aqui abre socket, janela ou arquivo: a funcao e pura, e por isso roda
//! em qualquer um dos tres sistemas no CI.

use sha2::{Digest, Sha256};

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
