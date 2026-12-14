//! Transporte Secret Service sobre D-Bus (#2087, S04).
//!
//! Fala apenas o protocolo padrao (`org.freedesktop.secrets`), entao serve a
//! qualquer colecao compativel: GNOME Keyring, KWallet (com backend de
//! segredos) e KeePassXC. Nada de arquivo, `.env` ou leitura de disco: o valor
//! so existe na resposta D-Bus do item pedido.
//!
//! Erros do barramento sao classificados em [`Falha`] sem repassar texto do
//! backend, que pode conter rotulos do item.

use std::collections::HashMap;
use std::time::Duration;

use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{OwnedObjectPath, Value};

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
#[derive(serde::Deserialize, zbus::zvariant::Type)]
#[zvariant(signature = "(oayays)")]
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
    /// `Some(true)` = servico usa a assinatura da especificacao para
    /// `CreateItem`; `Some(false)` = a do GNOME Keyring; `None` = ainda nao
    /// descoberto.
    forma_spec: Option<bool>,
}

impl Dbus {
    /// Conecta ao barramento de sessao. `None` quando nao ha sessao grafica
    /// D-Bus (servico/CI sem sessao) — o chamador expoe `Ausente`.
    pub fn conectar() -> Option<Self> {
        let conexao = Connection::session().ok()?;
        Some(Self {
            conexao,
            sessao: None,
            forma_spec: None,
        })
    }

    fn servico(&self) -> Result<Proxy<'static>, Falha> {
        Proxy::new(&self.conexao, SERVICO, CAMINHO_SERVICO, IFACE_SERVICO)
            .map_err(|e| classificar(&e))
    }

    fn sessao(&mut self) -> Result<OwnedObjectPath, Falha> {
        if let Some(sessao) = &self.sessao {
            return Ok(sessao.clone());
        }
        let servico = self.servico()?;
        let (_, caminho) = servico
            .call::<_, _, (zbus::zvariant::OwnedValue, OwnedObjectPath)>(
                "OpenSession",
                &("plain", Value::new("")),
            )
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
    fn aguardar_prompt(&self, prompt: &OwnedObjectPath) -> Result<bool, Falha> {
        let proxy = Proxy::new(&self.conexao, SERVICO, prompt.clone(), IFACE_PROMPT)
            .map_err(|e| classificar(&e))?;
        let mut sinais = proxy
            .receive_signal("Completed")
            .map_err(|e| classificar(&e))?;
        proxy
            .call_method("Prompt", &(""))
            .map_err(|e| classificar(&e))?;

        let (tx, rx) = std::sync::mpsc::channel::<Option<bool>>();
        std::thread::spawn(move || {
            let resultado = sinais.next().map(|msg| {
                msg.body()
                    .deserialize::<(bool, zbus::zvariant::OwnedValue)>()
                    .map(|(ok, _)| ok)
                    .unwrap_or(false)
            });
            let _ = tx.send(resultado);
        });

        match rx.recv_timeout(ESPERA_PROMPT) {
            Ok(Some(ok)) => Ok(ok),
            Ok(None) => Err(Falha::Recusado),
            Err(_) => Err(Falha::Recusado),
        }
    }
}

fn classificar(erro: &zbus::Error) -> Falha {
    use zbus::Error as E;
    match erro {
        E::MethodError(nome, _, _) => {
            let nome = nome.as_str();
            if nome.contains("Locked") || nome.contains("IsLocked") {
                Falha::Trancada
            } else if nome.contains("UnknownObject")
                || nome.contains("ServiceUnknown")
                || nome.contains("NameHasNoOwner")
            {
                Falha::Ausente
            } else {
                Falha::Recusado
            }
        }
        E::Failure(_) | E::Unsupported => Falha::Ausente,
        _ => Falha::Recusado,
    }
}

/// O servico recusou a chamada por **assinatura** (nao por estado): vale tentar
/// o outro formato do mesmo metodo.
fn incompativel(erro: &zbus::Error) -> bool {
    matches!(erro, zbus::Error::MethodError(nome, _, _)
        if nome.as_str().contains("InvalidArgs") || nome.as_str().contains("UnknownMethod"))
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
        let servico = self.servico()?;
        let (abertos, trancados) = servico
            .call::<_, _, (Vec<OwnedObjectPath>, Vec<OwnedObjectPath>)>("SearchItems", &(mapa,))
            .map_err(|e| classificar(&e))?;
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
            .call::<_, _, HashMap<OwnedObjectPath, SegredoItem>>(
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
        substituir: Option<&ItemId>,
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
        let mut propriedades: HashMap<String, Value<'static>> = HashMap::new();
        propriedades.insert(
            "org.freedesktop.Secret.Item.Label".to_string(),
            Value::new(rotulo.to_string()),
        );
        propriedades.insert(
            "org.freedesktop.Secret.Item.Attributes".to_string(),
            Value::new(mapa),
        );
        let segredo = || {
            Value::new((
                sessao.clone(),
                Vec::<u8>::new(),
                valor.as_bytes().to_vec(),
                "text/plain".to_string(),
            ))
        };

        // O GNOME Keyring implementa `CreateItem(a{sv}(oayays)b)` (segredo na
        // propria chamada, booleano de substituicao), enquanto a especificacao
        // do Secret Service define `CreateItem(a{sv}os)` + `Properties.Set` no
        // item. O primeiro formato e tentado; se o servico recusar por
        // assinatura, o adaptador passa ao formato da especificacao para o
        // resto da sessao. Assim o mesmo binario serve Keyring, KWallet e
        // KeePassXC sem configuracao por ambiente.
        if !self.forma_spec.unwrap_or(false) {
            let segredo_tupla = (
                sessao.clone(),
                Vec::<u8>::new(),
                valor.as_bytes().to_vec(),
                "text/plain".to_string(),
            );
            match colecao_proxy.call::<_, _, (OwnedObjectPath, OwnedObjectPath)>(
                "CreateItem",
                &(propriedades, segredo_tupla, substituir.is_some()),
            ) {
                Ok((item, prompt)) => {
                    if prompt.as_str() != "/" {
                        return Err(Falha::Recusado);
                    }
                    self.forma_spec = Some(false);
                    return Ok(ItemId::novo(item.as_str().to_string()));
                }
                Err(e) if incompativel(&e) => self.forma_spec = Some(true),
                Err(e) => return Err(classificar(&e)),
            }
        }

        let mapa: HashMap<String, String> = atributos.iter().cloned().collect();
        let mut propriedades: HashMap<String, Value<'static>> = HashMap::new();
        propriedades.insert(
            "org.freedesktop.Secret.Item.Label".to_string(),
            Value::new(rotulo.to_string()),
        );
        propriedades.insert(
            "org.freedesktop.Secret.Item.Attributes".to_string(),
            Value::new(mapa),
        );
        let replace = match substituir {
            Some(item) => OwnedObjectPath::try_from(item.como_texto().to_string())
                .map_err(|_| Falha::Ausente)?,
            None => OwnedObjectPath::try_from("/").expect("caminho raiz e valido"),
        };
        let (item, prompt) = colecao_proxy
            .call::<_, _, (OwnedObjectPath, OwnedObjectPath)>(
                "CreateItem",
                &(propriedades, replace, rotulo),
            )
            .map_err(|e| classificar(&e))?;
        if prompt.as_str() != "/" {
            return Err(Falha::Recusado);
        }
        // Formato da especificacao: o valor entra por Properties.Set no item.
        let props = Proxy::new(
            &self.conexao,
            SERVICO,
            item.clone(),
            "org.freedesktop.DBus.Properties",
        )
        .map_err(|e| classificar(&e))?;
        props
            .call_method("Set", &(IFACE_ITEM, "Secret", segredo()))
            .map_err(|e| classificar(&e))?;
        Ok(ItemId::novo(item.as_str().to_string()))
    }

    fn apagar(&mut self, item: &ItemId) -> Result<(), Falha> {
        let caminho =
            OwnedObjectPath::try_from(item.como_texto().to_string()).map_err(|_| Falha::Ausente)?;
        let proxy =
            Proxy::new(&self.conexao, SERVICO, caminho, IFACE_ITEM).map_err(|e| classificar(&e))?;
        proxy
            .call::<_, _, OwnedObjectPath>("Delete", &())
            .map(|_| ())
            .map_err(|e| classificar(&e))
    }

    fn desbloquear(&mut self) -> Result<(), Falha> {
        let colecao = self.colecao_padrao()?;
        if colecao.as_str() == "/" {
            return Ok(());
        }
        let servico = self.servico()?;
        let (abertas, prompt) = servico
            .call::<_, _, (Vec<OwnedObjectPath>, OwnedObjectPath)>(
                "Unlock",
                &(vec![colecao.clone()],),
            )
            .map_err(|e| classificar(&e))?;
        if abertas.contains(&colecao) {
            return Ok(());
        }
        if prompt.as_str() == "/" {
            return Err(Falha::Recusado);
        }
        if self.aguardar_prompt(&prompt)? {
            Ok(())
        } else {
            Err(Falha::Recusado)
        }
    }
}
