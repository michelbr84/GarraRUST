//! Vista serializável do preparo de pacotes (#2094, S11).
//!
//! A decisão vive em [`super::pacotes_linux`] e a leitura do host em
//! [`super::pacotes_sonda`]; aqui só existe o contrato que a tela consome. A
//! vista não recalcula nada — cada campo é derivado do [`Preparo`] ou do
//! [`MotivoNaoMedido`] já decidido, para que tela e core não discordem.
//!
//! # O que a vista garante
//!
//! * Leitura não medida sai como `nao_medido` com `faltando` vazio e sem
//!   `comando`: não existe caminho em que um `dpkg-query` mudo vire "instale
//!   tudo isto".
//! * Cada motivo de não-medido tem código estável (o texto traduzido é da
//!   interface, não deste módulo).
//! * O formato de destino viaja como código estável (`deb`/`rpm`/`appimage`);
//!   código desconhecido não cai em default — quem chama recebe `None`.
//!
//! # Somente leitura
//!
//! Nada aqui toca disco, rede ou processo.

use serde::{Deserialize, Serialize};

use super::pacotes_linux::{Alvo, Preparo};
use super::pacotes_sonda::{Leitura, MotivoNaoMedido};
use super::passo_instalacao;
use super::Origem;

/// Estado do preparo como a tela o exibe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VistaDoPreparo {
    /// Formato de destino medido (`deb`, `rpm`, `appimage`).
    pub alvo: String,
    /// `completo`, `bloqueado` ou `nao_medido` — estado estável, sem tradução.
    pub estado: String,
    /// Dependências obrigatórias ausentes. **Vazio** quando não medido.
    pub faltando: Vec<String>,
    /// Dependências opcionais ausentes: degradam recurso, não bloqueiam.
    pub opcionais_faltando: Vec<String>,
    /// Comando para o usuário rodar. `None` quando completo ou não medido — a
    /// UI nunca executa `sudo`; ela mostra o texto.
    pub comando: Option<String>,
    /// Alternativa declarada pelo core (ex.: AppImage sem FUSE), quando houver.
    pub alternativa: Option<String>,
    /// Código do motivo, só em `nao_medido`.
    pub motivo: Option<String>,
}

/// Código estável do formato de destino.
pub fn codigo_de_alvo(alvo: Alvo) -> &'static str {
    match alvo {
        Alvo::Deb => "deb",
        Alvo::Rpm => "rpm",
        Alvo::AppImage => "appimage",
    }
}

/// Formato a partir do código da tela.
///
/// Código desconhecido devolve `None` em vez de assumir `Deb`: medir outro
/// formato mostraria dependências que não são as do pacote escolhido.
pub fn alvo_de_codigo(codigo: &str) -> Option<Alvo> {
    match codigo {
        "deb" => Some(Alvo::Deb),
        "rpm" => Some(Alvo::Rpm),
        "appimage" => Some(Alvo::AppImage),
        _ => None,
    }
}

/// Formato de pacote que o nome do asset da release declara.
///
/// O nome do asset é a única fonte do formato antes do download: a tela não
/// escolhe `deb` num host rpm. Formato que este preparo não mede (DMG, MSI,
/// NSIS, binário por cópia) devolve `None` — a tela diz que o preparo não se
/// aplica em vez de herdar `Deb`.
pub fn alvo_do_asset(asset: &str) -> Option<Alvo> {
    match passo_instalacao::origem_do_asset(asset) {
        Ok(Origem::Deb) => Some(Alvo::Deb),
        Ok(Origem::Rpm) => Some(Alvo::Rpm),
        Ok(Origem::AppImage) => Some(Alvo::AppImage),
        _ => None,
    }
}

/// Código estável do motivo de não-medido.
fn codigo_do_motivo(motivo: MotivoNaoMedido) -> &'static str {
    match motivo {
        MotivoNaoMedido::GerenciadorNaoIdentificado => "gerenciador_nao_identificado",
        MotivoNaoMedido::ListagemFalhou => "listagem_falhou",
        MotivoNaoMedido::ListagemVazia => "listagem_vazia",
    }
}

/// Monta a vista a partir da leitura do host.
///
/// Não medido nunca preenche `faltando` nem `comando`: a ausência de medida não
/// é evidência de ausência de pacote.
pub fn vista_do_preparo(alvo: Alvo, leitura: &Leitura) -> VistaDoPreparo {
    let mut vista = VistaDoPreparo {
        alvo: codigo_de_alvo(alvo).to_string(),
        estado: "nao_medido".to_string(),
        faltando: Vec::new(),
        opcionais_faltando: Vec::new(),
        comando: None,
        alternativa: None,
        motivo: None,
    };

    match leitura {
        Leitura::NaoMedido(motivo) => {
            vista.motivo = Some(codigo_do_motivo(*motivo).to_string());
        }
        Leitura::Medido(Preparo::Completo { opcionais_faltando }) => {
            vista.estado = "completo".to_string();
            vista.opcionais_faltando = opcionais_faltando
                .iter()
                .map(|n| (*n).to_string())
                .collect();
        }
        Leitura::Medido(Preparo::Bloqueado {
            faltando,
            comando,
            alternativa,
        }) => {
            vista.estado = "bloqueado".to_string();
            vista.faltando = faltando.iter().map(|n| (*n).to_string()).collect();
            vista.comando = Some(comando.clone());
            vista.alternativa = alternativa.map(str::to_string);
        }
    }

    vista
}
