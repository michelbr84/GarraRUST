//! Transporte Secret Service sobre D-Bus (#2087, S04).
//!
//! Fala apenas o protocolo padrao (`org.freedesktop.secrets`), entao serve a
//! qualquer colecao compativel: GNOME Keyring, KWallet (com backend de
//! segredos) e KeePassXC. Nada de arquivo, `.env` ou leitura de disco: o valor
//! so existe na resposta D-Bus do item pedido.
//!
//! A sessao e `plain`: o valor nao e cifrado **no barramento de sessao** (ver
//! o limite declarado no modulo pai). Itens so sao lidos, trocados ou
//! apagados dentro da colecao padrao do usuario.
//!
//! Erros do barramento sao classificados em [`Falha`] sem repassar texto do
//! backend, que pode conter rotulos do item.

use std::collections::HashMap;
use std::time::Duration;

use zbus::{OwnedObjectPath, OwnedVariant, Variant};

use super::dbus_sincrono::{Connection, Proxy};
use super::{EstadoColecao, Falha, ItemId, Transporte};

const SERVICO: &str = "org.freedesktop.secrets";
const CAMINHO_SERVICO: &str = "/org/freedesktop/secrets";
const IFACE_SERVICO: &str = "org.freedesktop.Secret.Service";
const IFACE_COLECAO: &str = "org.freedesktop.Secret.Collection";
const IFACE_ITEM: &str = "org.freedesktop.Secret.Item";
const IFACE_PROMPT: &str = "org.freedesktop.Secret.Prompt";
const ALIAS_PADRAO: &str = "default";
/// Tempo maximo de espera pelo desbloqueio digitado pelo usuario no dialogo do
/// SO. Depois disso a UI volta a oferecer "tentar de novo".
const ESPERA_PROMPT: Duration = Duration::from_secs(120);

/// Estrutura `Secret` do protocolo: (sessao, parametros, valor, content-type).
#[derive(serde::Deserialize, zbus::Type)]
#[zbus(signature = "(oayays)")]
struct SegredoItem {
    #[allow(dead_code)]
    sessao: OwnedObjectPath,
    #[allow(dead_code)]
    parametros: Vec<u8>,
    valor: Vec<u8>,
    #[allow(dead_code)]
    tipo: String,
}

/// Conexao de sessao com o servico de segredos.
pub struct Dbus {
    conexao: Connection,
    sessao: Option<OwnedObjectPath>,
}

impl Dbus {
    /// Conecta ao barramento de sessao. `None` quando nao ha sessao grafica
    /// D-Bus (servico/CI sem sessao) — o chamador expoe `Ausente`.
    pub fn conectar() -> Option<Self> {
        let conexao = Connection::session().ok()?;
        Some(Self {
            conexao,
            sessao: None,
        })
    }

    fn servico(&self) -> Result<Proxy, Falha> {
        let caminho = OwnedObjectPath::try_from(CAMINHO_SERVICO).map_err(|_| Falha::Recusado)?;
        Proxy::new(&self.conexao, SERVICO, caminho, IFACE_SERVICO).map_err(|e| classificar(&e))
    }

    fn sessao(&mut self) -> Result<OwnedObjectPath, Falha> {
        if let Some(sessao) = &self.sessao {
            return Ok(sessao.clone());
        }
        let servico = self.servico()?;
        let (_, caminho) = servico
            .call::<_, (OwnedVariant, OwnedObjectPath)>("OpenSession", &("plain", Variant::new("")))
            .map_err(|e| classificar(&e))?;
        self.sessao = Some(caminho.clone());
        Ok(caminho)
    }

    fn colecao_padrao(&self) -> Result<OwnedObjectPath, Falha> {
        let servico = self.servico()?;
        servico
            .call("ReadAlias", &(ALIAS_PADRAO))
            .map_err(|e| classificar(&e))
    }

    fn trancada(&self, colecao: &OwnedObjectPath) -> Result<bool, Falha> {
        let proxy = Proxy::new(&self.conexao, SERVICO, colecao.clone(), IFACE_COLECAO)
            .map_err(|e| classificar(&e))?;
        proxy
            .get_property::<bool>("Locked")
            .map_err(|e| classificar(&e))
    }

    /// Espera o `Completed` do dialogo do SO, com prazo. Sem prazo a UI ficaria
    /// presa para sempre se o usuario fechasse o dialogo.
    ///
    /// O primeiro argumento de `Completed` e `dismissed` (especificacao do
    /// Secret Service): `true` quer dizer que o usuario **cancelou**. Ver
    /// [`desfecho_do_prompt`].
    ///
    /// Estourado o prazo, chama `Prompt.Dismiss`: o servico emite `Completed`
    /// e a thread que esperava o sinal termina, em vez de ficar presa em
    /// `sinais.next()` com a conexao para sempre.
    fn aguardar_prompt(&self, prompt: &OwnedObjectPath) -> Result<(), Falha> {
        let proxy = Proxy::new(&self.conexao, SERVICO, prompt.clone(), IFACE_PROMPT)
            .map_err(|e| classificar(&e))?;
        let mut sinais = proxy
            .receive_signal("Completed")
            .map_err(|e| classificar(&e))?;
        proxy
            .call::<_, ()>("Prompt", &"")
            .map_err(|e| classificar(&e))?;

        let (tx, rx) = std::sync::mpsc::channel::<Option<bool>>();
        std::thread::spawn(move || {
            // `None` = corpo ilegivel ou fluxo encerrado: tratado como recusa.
            let dispensado = sinais.next().and_then(|msg| {
                msg.body()
                    .deserialize::<(bool, OwnedVariant)>()
                    .ok()
                    .map(|(dispensado, _)| dispensado)
            });
            let _ = tx.send(dispensado);
        });

        match rx.recv_timeout(ESPERA_PROMPT) {
            Ok(dispensado) => desfecho_do_prompt(dispensado),
            Err(_) => {
                // Best-effort: se o servico ja caiu, a conexao fecha e o
                // iterador de sinais termina sozinho.
                let _ = proxy.call::<_, ()>("Dismiss", &());
                Err(Falha::Recusado)
            }
        }
    }
}

/// Traduz o `dismissed` do sinal `Completed`: so `Some(false)` (o usuario
/// concluiu o dialogo) desbloqueia. Cancelado (`Some(true)`) ou sinal ilegivel
/// (`None`) e recusa — nunca sucesso.
fn desfecho_do_prompt(dispensado: Option<bool>) -> Result<(), Falha> {
    match dispensado {
        Some(false) => Ok(()),
        Some(true) | None => Err(Falha::Recusado),
    }
}

fn classificar(erro: &zbus::Error) -> Falha {
    use zbus::Error as E;
    use zbus::fdo::Error as Padrao;
    match erro {
        // Os nomes `org.freedesktop.DBus.Error.*` chegam aqui, nunca em
        // `MethodError`, que fica com os dos servicos (`...Secret.Error.*`).
        E::FDO(padrao) => match padrao.as_ref() {
            Padrao::AccessDenied(_) | Padrao::AuthFailed(_) => Falha::SemPermissao,
            Padrao::UnknownObject(_) | Padrao::ServiceUnknown(_) | Padrao::NameHasNoOwner(_) => {
                Falha::Ausente
            }
            Padrao::ZBus(interno) => classificar(interno),
            _ => Falha::Recusado,
        },
        E::MethodError(nome, _, _) => {
            let nome = nome.as_str();
            if nome.contains("Locked") || nome.contains("IsLocked") {
                Falha::Trancada
            } else if nome.contains("AccessDenied")
                || nome.contains("AuthFailed")
                || nome.contains("NotAuthorized")
            {
                Falha::SemPermissao
            } else if nome.contains("UnknownObject")
                || nome.contains("ServiceUnknown")
                || nome.contains("NameHasNoOwner")
            {
                Falha::Ausente
            } else {
                Falha::Recusado
            }
        }
        // `Failure` inclui resposta malformada: dizer `Ausente` faria `apagar`
        // passar por concluido sem ter apagado.
        E::Unsupported => Falha::Ausente,
        _ => Falha::Recusado,
    }
}

/// O item pertence a colecao `colecao`? Compara por segmento de caminho, para
/// que `.../login2/1` nunca passe por item de `.../login`.
fn dentro_da_colecao(item: &str, colecao: &str) -> bool {
    item.strip_prefix(colecao)
        .and_then(|resto| resto.strip_prefix('/'))
        .is_some_and(|nome| !nome.is_empty() && !nome.contains('/'))
}

impl Transporte for Dbus {
    fn estado_colecao(&mut self) -> Result<EstadoColecao, Falha> {
        let colecao = match self.colecao_padrao() {
            Ok(c) => c,
            Err(Falha::Ausente) => return Ok(EstadoColecao::Ausente),
            Err(falha) => return Err(falha),
        };
        // Colecao "/" = nao ha colecao padrao criada ainda: o servico existe,
        // entao o cofre esta disponivel para criar o primeiro item.
        if colecao.as_str() == "/" {
            return Ok(EstadoColecao::Aberta);
        }
        if self.trancada(&colecao)? {
            return Ok(EstadoColecao::Trancada);
        }
        Ok(EstadoColecao::Aberta)
    }

    fn buscar(&mut self, atributos: &[(String, String)]) -> Result<Vec<ItemId>, Falha> {
        let mapa: HashMap<String, String> = atributos.iter().cloned().collect();
        // `SearchItems` casa por atributo em TODAS as colecoes: outro programa
        // do mesmo usuario pode plantar, numa colecao propria, um item com os
        // atributos do Garra. So vale o que esta na colecao padrao.
        let colecao = self.colecao_padrao()?;
        if colecao.as_str() == "/" {
            return Ok(Vec::new());
        }
        let servico = self.servico()?;
        let (abertos, trancados) = servico
            .call::<_, (Vec<OwnedObjectPath>, Vec<OwnedObjectPath>)>("SearchItems", &(mapa,))
            .map_err(|e| classificar(&e))?;
        let da_padrao = |caminhos: Vec<OwnedObjectPath>| -> Vec<OwnedObjectPath> {
            caminhos
                .into_iter()
                .filter(|c| dentro_da_colecao(c.as_str(), colecao.as_str()))
                .collect()
        };
        let abertos = da_padrao(abertos);
        let trancados = da_padrao(trancados);
        if abertos.is_empty() && !trancados.is_empty() {
            return Err(Falha::Trancada);
        }
        Ok(abertos
            .into_iter()
            .map(|caminho| ItemId::novo(caminho.as_str().to_string()))
            .collect())
    }

    fn obter(&mut self, item: &ItemId) -> Result<String, Falha> {
        let sessao = self.sessao()?;
        let servico = self.servico()?;
        let caminho =
            OwnedObjectPath::try_from(item.como_texto().to_string()).map_err(|_| Falha::Ausente)?;
        let mut mapa = servico
            .call::<_, HashMap<OwnedObjectPath, SegredoItem>>(
                "GetSecrets",
                &(vec![caminho.clone()], sessao),
            )
            .map_err(|e| classificar(&e))?;
        let segredo = mapa.remove(&caminho).ok_or(Falha::Ausente)?;
        String::from_utf8(segredo.valor).map_err(|_| Falha::Recusado)
    }

    fn criar(
        &mut self,
        atributos: &[(String, String)],
        rotulo: &str,
        valor: &str,
        _substituir: Option<&ItemId>,
    ) -> Result<ItemId, Falha> {
        let sessao = self.sessao()?;
        let colecao = self.colecao_padrao()?;
        if colecao.as_str() == "/" {
            // Sem colecao padrao o servico teria de criar uma (com prompt);
            // fora do escopo desta fatia — o chamador trata como indisponivel.
            return Err(Falha::Ausente);
        }
        let colecao_proxy = Proxy::new(&self.conexao, SERVICO, colecao, IFACE_COLECAO)
            .map_err(|e| classificar(&e))?;
        let mapa: HashMap<String, String> = atributos.iter().cloned().collect();
        let mut propriedades: HashMap<String, Variant<'static>> = HashMap::new();
        propriedades.insert(
            "org.freedesktop.Secret.Item.Label".to_string(),
            Variant::new(rotulo.to_string()),
        );
        propriedades.insert(
            "org.freedesktop.Secret.Item.Attributes".to_string(),
            Variant::new(mapa),
        );
        let segredo = (
            sessao,
            Vec::<u8>::new(),
            valor.as_bytes().to_vec(),
            "text/plain".to_string(),
        );

        // Assinatura da especificacao: `CreateItem(a{sv}(oayays)b)`, com o
        // segredo na propria chamada. Nao ha segundo formato: um item criado
        // sem o valor ficaria com os atributos certos e sem segredo.
        // `replace = true` sempre: o servico troca o item que tiver os mesmos
        // atributos, entao dois escritores simultaneos nao deixam duplicata.
        let (item, prompt) = colecao_proxy
            .call::<_, (OwnedObjectPath, OwnedObjectPath)>(
                "CreateItem",
                &(propriedades, segredo, true),
            )
            .map_err(|e| classificar(&e))?;
        if prompt.as_str() != "/" {
            return Err(Falha::Recusado);
        }
        Ok(ItemId::novo(item.as_str().to_string()))
    }

    fn apagar(&mut self, item: &ItemId) -> Result<(), Falha> {
        let caminho =
            OwnedObjectPath::try_from(item.como_texto().to_string()).map_err(|_| Falha::Ausente)?;
        let proxy =
            Proxy::new(&self.conexao, SERVICO, caminho, IFACE_ITEM).map_err(|e| classificar(&e))?;
        let prompt = proxy
            .call::<_, OwnedObjectPath>("Delete", &())
            .map_err(|e| classificar(&e))?;
        // Com dialogo pendente o item ainda esta la.
        if prompt.as_str() != "/" {
            return Err(Falha::Recusado);
        }
        Ok(())
    }

    fn desbloquear(&mut self) -> Result<(), Falha> {
        let colecao = self.colecao_padrao()?;
        if colecao.as_str() == "/" {
            return Ok(());
        }
        let servico = self.servico()?;
        let (abertas, prompt) = servico
            .call::<_, (Vec<OwnedObjectPath>, OwnedObjectPath)>("Unlock", &(vec![colecao.clone()],))
            .map_err(|e| classificar(&e))?;
        if abertas.contains(&colecao) {
            return Ok(());
        }
        if prompt.as_str() == "/" {
            return Err(Falha::Recusado);
        }
        self.aguardar_prompt(&prompt)
    }
}

#[cfg(test)]
mod tests {
    use super::{Falha, classificar, dentro_da_colecao, desfecho_do_prompt};
    use zbus::fdo::Error as Padrao;

    #[test]
    fn erros_padrao_do_barramento_mantem_a_classe() {
        let msg = String::new;
        for (erro, classe) in [
            (Padrao::AccessDenied(msg()), Falha::SemPermissao),
            (Padrao::AuthFailed(msg()), Falha::SemPermissao),
            (Padrao::ServiceUnknown(msg()), Falha::Ausente),
            (Padrao::NameHasNoOwner(msg()), Falha::Ausente),
            (Padrao::UnknownObject(msg()), Falha::Ausente),
            (Padrao::NoReply(msg()), Falha::Recusado),
        ] {
            assert_eq!(classificar(&zbus::Error::FDO(Box::new(erro))), classe);
        }
        assert_eq!(
            classificar(&zbus::Error::Failure(msg())),
            Falha::Recusado,
            "resposta malformada nao e item ausente"
        );
    }

    /// `Completed(dismissed, result)`: `dismissed = false` e o usuario que
    /// concluiu o desbloqueio.
    #[test]
    fn prompt_concluido_desbloqueia() {
        assert!(desfecho_do_prompt(Some(false)).is_ok());
    }

    /// Regressao: o primeiro argumento era lido como "ok", e cancelar o
    /// dialogo virava desbloqueio.
    #[test]
    fn prompt_cancelado_e_recusa() {
        assert!(matches!(
            desfecho_do_prompt(Some(true)),
            Err(Falha::Recusado)
        ));
    }

    #[test]
    fn sinal_ilegivel_e_recusa() {
        assert!(matches!(desfecho_do_prompt(None), Err(Falha::Recusado)));
    }

    const PADRAO: &str = "/org/freedesktop/secrets/collection/login";

    #[test]
    fn item_da_colecao_padrao_e_aceito() {
        assert!(dentro_da_colecao(
            "/org/freedesktop/secrets/collection/login/12",
            PADRAO
        ));
    }

    #[test]
    fn item_de_outra_colecao_e_recusado() {
        for alheio in [
            "/org/freedesktop/secrets/collection/outra/12",
            // Prefixo textual da padrao, mas outra colecao.
            "/org/freedesktop/secrets/collection/login2/12",
            "/org/freedesktop/secrets/collection/login",
            "/org/freedesktop/secrets/collection/login/",
            "/org/freedesktop/secrets/collection/login/a/b",
        ] {
            assert!(!dentro_da_colecao(alheio, PADRAO), "{alheio}");
        }
    }
}
