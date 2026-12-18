//! Leitura do `/api/health` para a conferência pós-restart (#2085, S02).
//!
//! [`super::conferencia_execucao::conferir`] e [`super::reinicio::decidir`]
//! recebem os fatos do processo vivo como dados. Falta o passo entre o corpo
//! HTTP que a casca lê e esses fatos: sem ele cada tela inventa a própria
//! leitura do mesmo JSON, e uma delas acaba preenchendo com default o que o
//! processo não relatou.
//!
//! # Regras de leitura
//!
//! - Sem `gateway_url` o corpo não é o health de um gateway GarraIA: nenhum
//!   campo dele vira fato, mesmo que traga `version` e `instalacao_id`.
//! - `version` só vale no alfabeto de versão ([`crate::provedor::health_do_gateway`]):
//!   é texto que vai para tela e log, não pode carregar escape.
//! - `instalacao_id` só vale quando passa em [`crate::instancia::id_valido`] —
//!   o mesmo formato que a guarda de escrita confere. Campo ausente, número ou
//!   string fora do formato é tratado como **não relatado**, nunca como igual ao
//!   esperado.
//!
//! # Somente leitura
//!
//! Nada aqui abre socket, processo ou arquivo: o corpo entra como `&str`. Quem
//! faz o GET é a casca; esta função é o que os testes desta crate conseguem
//! exercitar sem rede.

use serde_json::Value;

use super::conferencia_execucao::{Esperado, Observado};
use super::reinicio_vista::{Vista, vista};

/// Traduz o corpo do `/api/health` nos fatos que o processo vivo relatou.
///
/// Fatos ausentes ou fora de formato ficam `None`. Um corpo que não é o health
/// de um gateway GarraIA (sem `gateway_url`, JSON inválido) devolve
/// [`Observado::default`] — o mesmo que "o processo não relatou nada".
pub fn observado_do_health(corpo: &str) -> Observado {
    let Ok(json) = serde_json::from_str::<Value>(corpo) else {
        return Observado::default();
    };
    if json.get("gateway_url").is_none() {
        return Observado::default();
    }
    let versao = crate::provedor::health_do_gateway(corpo).map(|h| h.versao);
    let id = json
        .get("instalacao_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|id| crate::instancia::id_valido(id))
        .map(str::to_owned);
    Observado { versao, id }
}

/// Lê o health e já monta a vista da retomada que a tela desenha.
///
/// É a mesma composição que a casca faz depois do GET: fatos do processo vivo +
/// esperado da transação + versão anterior registrada. Sem resposta ou com
/// fato faltando, a vista pede o próximo passo em vez de declarar sucesso.
pub fn vista_do_health(esperado: &Esperado, corpo: &str, versao_anterior: Option<&str>) -> Vista {
    vista(esperado, &observado_do_health(corpo), versao_anterior)
}
