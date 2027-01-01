//! Quando cada mensagem do Telegram chegou (#1912).
//!
//! O teloxide atende um chat por vez: a mensagem que chega durante um turno
//! espera numa fila interna, e o handler so a ve quando o turno termina. A hora
//! em que o handler roda, entao, nao diz se a pessoa escreveu antes ou depois
//! de ver a resposta. O unico codigo nosso que roda na chegada e a funcao de
//! distribuicao, e ela e um `fn` sem captura: por isso o registro e global.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use teloxide::types::{ChatId, Update, UpdateKind};

/// O id do update so e unico por bot; o chat separa quase todo o resto.
type Chave = (u32, Option<ChatId>);

static CHEGADAS: LazyLock<Mutex<HashMap<Chave, Instant>>> = LazyLock::new(Mutex::default);

fn chegadas() -> MutexGuard<'static, HashMap<Chave, Instant>> {
    CHEGADAS.lock().unwrap_or_else(PoisonError::into_inner)
}

fn chave(update: &Update) -> Chave {
    (update.id.0, update.chat().map(|c| c.id))
}

/// Funcao de distribuicao do dispatcher: anota a chegada e distribui por chat,
/// como a padrao do teloxide.
pub(crate) fn anotar(update: &Update) -> Option<ChatId> {
    // So mensagem chega ao nosso handler, que e quem retira a anotacao.
    if matches!(update.kind, UpdateKind::Message(_)) {
        // Em colisao de chave entre dois bots fica a mais antiga, que no pior
        // caso faz o pedido ser repetido.
        chegadas().entry(chave(update)).or_insert_with(Instant::now);
    }
    update.chat().map(|c| c.id)
}

/// A chegada anotada; sem anotacao, agora.
pub(crate) fn retirar(update: &Update) -> Instant {
    chegadas()
        .remove(&chave(update))
        .unwrap_or_else(Instant::now)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn mensagem(update_id: u32, chat: i64) -> Update {
        // De texto, como chega da API: o teloxide nao le um `Update` de `Value`,
        // e o que ele nao le vira `UpdateKind::Error` em silencio.
        let json = serde_json::json!({
            "update_id": update_id,
            "message": {
                "message_id": 7,
                "date": 1_700_000_000,
                "chat": { "id": chat, "type": "private", "first_name": "A" },
                "from": { "id": chat, "is_bot": false, "first_name": "A" },
                "text": "sim"
            }
        });
        let update: Update = serde_json::from_str(&json.to_string()).expect("json valido");
        assert!(matches!(update.kind, UpdateKind::Message(_)), "{update:?}");
        update
    }

    /// O handler que so roda depois da fila le a hora da chegada, e nao a dele.
    #[test]
    fn a_hora_e_a_da_chegada_e_sai_uma_vez() {
        let upd = mensagem(1_912_001, 42);
        let antes = Instant::now();
        assert_eq!(
            anotar(&upd),
            Some(ChatId(42)),
            "um chat por vez, como antes"
        );
        let depois = Instant::now();
        std::thread::sleep(Duration::from_millis(20));

        let chegada = retirar(&upd);
        assert!(chegada >= antes && chegada <= depois);
        assert!(!chegadas().contains_key(&chave(&upd)), "nada fica no mapa");
        assert!(retirar(&upd) > depois, "sem anotacao, vale agora");
    }

    /// O mesmo id de update em outro chat (outro bot) nao troca as horas.
    #[test]
    fn chats_diferentes_nao_se_misturam() {
        let (a, b) = (mensagem(1_912_002, 1), mensagem(1_912_002, 2));
        anotar(&a);
        std::thread::sleep(Duration::from_millis(5));
        anotar(&b);
        assert!(retirar(&a) < retirar(&b));
    }
}
