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

use teloxide::types::{ChatId, MessageId, Update, UpdateKind};

/// O id do update so e unico por bot, e em conversa privada o chat e o mesmo
/// para todos eles; o id da mensagem separa os bots de um mesmo processo.
type Chave = (u32, ChatId, MessageId);

/// Nunca depois da chegada de mensagem nenhuma: [`anotar`] o fixa na primeira.
static INICIO: LazyLock<Instant> = LazyLock::new(Instant::now);

static CHEGADAS: LazyLock<Mutex<HashMap<Chave, Instant>>> = LazyLock::new(Mutex::default);

fn chegadas() -> MutexGuard<'static, HashMap<Chave, Instant>> {
    CHEGADAS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// So mensagem tem chave: e o que chega ao nosso handler, que retira a anotacao.
fn chave(update: &Update) -> Option<Chave> {
    match &update.kind {
        UpdateKind::Message(m) => Some((update.id.0, m.chat.id, m.id)),
        _ => None,
    }
}

/// Funcao de distribuicao do dispatcher: anota a chegada e distribui por chat,
/// como a padrao do teloxide.
pub(crate) fn anotar(update: &Update) -> Option<ChatId> {
    LazyLock::force(&INICIO);
    if let Some(chave) = chave(update) {
        // Em colisao fica a mais antiga, que no pior caso repete o pedido.
        chegadas().entry(chave).or_insert_with(Instant::now);
    }
    update.chat().map(|c| c.id)
}

/// A chegada anotada. Sem anotacao nao se sabe quando a mensagem chegou, e
/// vale a hora mais antiga possivel: ela nao aprova pedido nenhum.
pub(crate) fn retirar(update: &Update) -> Instant {
    chave(update)
        .and_then(|chave| chegadas().remove(&chave))
        .unwrap_or(*INICIO)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn mensagem(update_id: u32, chat: i64, id: i32) -> Update {
        // De texto, como chega da API: o teloxide nao le um `Update` de `Value`,
        // e o que ele nao le vira `UpdateKind::Error` em silencio.
        let json = serde_json::json!({
            "update_id": update_id,
            "message": {
                "message_id": id,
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
        let upd = mensagem(1_912_001, 42, 7);
        LazyLock::force(&INICIO);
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
        assert!(
            retirar(&upd) <= antes,
            "sem anotacao, a mensagem conta como anterior a tudo"
        );
    }

    /// Dois bots no processo podem dar o mesmo id de update, e a mesma pessoa
    /// tem o mesmo chat nos dois: as horas nao se trocam.
    #[test]
    fn bots_diferentes_nao_se_misturam() {
        let (a, b) = (mensagem(1_912_002, 1, 7), mensagem(1_912_002, 1, 8));
        anotar(&a);
        std::thread::sleep(Duration::from_millis(5));
        anotar(&b);
        assert!(retirar(&a) < retirar(&b));
    }
}
