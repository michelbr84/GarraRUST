//! Observador do teste de conversa do Setup no runtime do gateway (#2092).
//!
//! # Por que existe
//!
//! A evidencia do teste de conversa e **observada pelo canal**: o arquivo que o
//! Setup le so nasce quando a resposta do modelo voltou ao chat autorizado,
//! correlacionada com o identificador do convite. O nucleo que decide isso
//! (`garraia_desktop_core::setup::observar_resposta_do_canal`) e puro e testado
//! no CI; este modulo e a costura do runtime — entrega o que o turno viu e
//! traduz o resultado para o log.
//!
//! Qualquer mensagem da conta passa por aqui: uma que nao e o teste nao escreve
//! nada e nao aparece como erro. O `warn` fica para a recusa de verdade (chat
//! diferente do vinculo), que e um teste tentado no lugar errado.

use std::path::Path;

use garraia_desktop_core::setup::{self, Canal, MotivoIgnorado, Observado};

/// Tipo de canal da config do gateway → canal do Setup.
pub fn canal_do_tipo(tipo: &str) -> Option<Canal> {
    match tipo {
        "whatsapp" | "whatsapp-linked" => Some(Canal::Whatsapp),
        "telegram" => Some(Canal::Telegram),
        _ => None,
    }
}

/// Observa a resposta de um turno e grava a evidencia do teste, se for o caso.
///
/// Devolve `true` quando a evidencia foi gravada. Nunca falha o turno: o Setup
/// e um consumidor lateral do turno, e o silencio da resposta ao usuario nao
/// pode depender dele.
pub fn observar_resposta(
    config_dir: &Path,
    tipo_do_canal: &str,
    chat: &str,
    texto_recebido: &str,
    resposta: &str,
) -> bool {
    let Some(canal) = canal_do_tipo(tipo_do_canal) else {
        return false;
    };
    let agora = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    match setup::observar_resposta_do_canal(
        config_dir,
        canal,
        chat,
        texto_recebido,
        resposta,
        env!("CARGO_PKG_VERSION"),
        agora,
    ) {
        Ok(Observado::Gravada(ev)) => {
            // Identificador e canal sao opacos; o chat nao vai para o log.
            tracing::info!(
                canal = %tipo_do_canal,
                id_teste = %ev.id_teste,
                "setup: evidencia do teste de conversa gravada pelo canal"
            );
            true
        }
        Ok(Observado::Ignorada(motivo)) => {
            // `SemIdentificador` e o caso normal (toda mensagem comum).
            if motivo != MotivoIgnorado::SemIdentificador {
                tracing::debug!(
                    canal = %tipo_do_canal,
                    motivo = ?motivo,
                    "setup: mensagem com identificador nao virou evidencia"
                );
            }
            false
        }
        Err(e) => {
            tracing::warn!(
                canal = %tipo_do_canal,
                erro = %e,
                "setup: recusa ao gravar a evidencia do teste de conversa"
            );
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{canal_do_tipo, observar_resposta};
    use garraia_desktop_core::setup;

    /// Estado que o Setup tem no ponto do teste: escolhas do canal, vinculo do
    /// pareamento e selo da instalacao, gravados pelo proprio nucleo.
    fn estado(canal: garraia_desktop_core::setup::Canal) -> tempfile::TempDir {
        use garraia_desktop_core::setup::{Destino, Escolhas, Intencao, VinculoGravado};
        let dir = tempfile::tempdir().expect("diretorio descartavel");
        let raiz = dir.path().join("produto");
        let mut escolhas = Escolhas::nova(
            Intencao::Instalar,
            Destino::novo(raiz.join("prog"), raiz.join("dados"), raiz.join("modelos"))
                .expect("destino de teste"),
        );
        escolhas.canal = canal;
        setup::gravar_escolhas(dir.path(), &escolhas).expect("escolhas");
        let vinculo = VinculoGravado::novo(canal, "5531999998888").expect("vinculo");
        setup::gravar_vinculo(dir.path(), &vinculo).expect("gravacao do vinculo");
        setup::selo::gravar(
            dir.path(),
            &setup::selo::Selo {
                versao: setup::selo::VERSAO_SELO,
                id: "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".to_string(),
            },
        )
        .expect("selo");
        dir
    }

    #[test]
    fn turno_comum_nao_grava_e_a_resposta_do_teste_grava() {
        let dir = estado(garraia_desktop_core::setup::Canal::Whatsapp);
        let id = "garra-setup-0123456789abcdef";
        assert!(
            !observar_resposta(
                dir.path(),
                "whatsapp",
                "5531999998888@s.whatsapp.net",
                "bom dia",
                "Bom dia! Como posso ajudar?",
            ),
            "mensagem comum nao e o teste"
        );
        assert!(
            !setup::ler_evidencia(dir.path()).expect("ler").is_some(),
            "nada foi escrito"
        );
        assert!(
            observar_resposta(
                dir.path(),
                "whatsapp",
                "5531999998888@s.whatsapp.net",
                &format!("teste {id}"),
                &format!("Recebi o teste {id}"),
            ),
            "a resposta correlacionada grava a evidencia"
        );
        let ev = setup::ler_evidencia(dir.path())
            .expect("ler")
            .expect("evidencia gravada pelo turno");
        assert_eq!(
            ev.chat, "5531999998888",
            "a evidencia usa o numero do vinculo"
        );
        assert!(matches!(
            ev.desfecho,
            garraia_desktop_core::setup::conversa::Desfecho::Entregue { .. }
        ));
    }

    #[test]
    fn tipo_do_canal_mapeia_para_o_canal_do_setup() {
        assert_eq!(canal_do_tipo("whatsapp"), Some(super::Canal::Whatsapp));
        assert_eq!(
            canal_do_tipo("whatsapp-linked"),
            Some(super::Canal::Whatsapp)
        );
        assert_eq!(canal_do_tipo("telegram"), Some(super::Canal::Telegram));
        assert_eq!(canal_do_tipo("discord"), None, "canal sem teste no Setup");
    }
}
