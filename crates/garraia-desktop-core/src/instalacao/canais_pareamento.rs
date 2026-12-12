//! Vínculo do WhatsApp por QR no Setup (#2091, S08).
//!
//! O pareamento em si é o motor já existente do onboarding (#1636): o sidecar
//! `garra whatsapp link --machine` emite linhas NDJSON, e cada linha já vira
//! uma [`EventoNdjson`]. O que faltava era a **ponte** entre esse fluxo e a
//! [`Situacao`] do canal no Setup — e é só isso que mora aqui.
//!
//! # Regras que valem a pena repetir
//!
//! * Parear **não** é conversa aprovada. O vínculo nasce em
//!   [`Estado::Conectado`]; a aprovação continua exigindo uma [`Prova`] com
//!   recebimento, processamento e resposta no mesmo chat
//!   (ver [`super::canais`]).
//! * O número é normalizado **uma vez**, na construção, pela mesma função do
//!   onboarding — não há segundo critério de telefone.
//! * Um evento só tem efeito enquanto o pareamento está ativo. Depois de
//!   [`Vinculo::cancelar`], de um `done` ou de uma falha, qualquer evento
//!   atrasado é recusado sem tocar no estado (um `done` tardio não pode
//!   parear um aparelho que o usuário já cancelou).
//! * Falha de um pareamento novo **não** desfaz um vínculo anterior: quem já
//!   estava conectado continua conectado, e a tela mostra a falha do passo.
//!
//! [`Prova`]: super::canais::Prova
//! [`Estado::Conectado`]: super::canais::Estado::Conectado

use serde::Serialize;

use crate::onboarding::{EventoNdjson, FaseQr, normalizar_numero};

use super::canais::{Estado, Situacao, WHATSAPP};
use super::canais_vista::codigo_de_estado;

/// A matriz do QR corrente, como o sidecar a entrega (linhas de `0`/`1`).
///
/// O QR nunca é payload de credencial: o sidecar emite só a matriz e a
/// webview a rasteriza num canvas. Guardada aqui apenas para a [`Vista`] da
/// tela não precisar reparsear a linha.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MatrizQr {
    pub tentativa: u32,
    pub max: u32,
    pub largura: u32,
    pub modulos: Vec<String>,
}

/// Snapshot do vínculo para a tela do Setup (#2091, S08/S89).
///
/// Códigos estáveis em snake_case: a tela compara `fase`/`estado`/
/// `codigo_falha`, nunca texto traduzido. `qr` só existe enquanto há um QR na
/// tela; depois de concluir, falhar ou cancelar a matriz sai da vista.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Vista {
    pub fase: &'static str,
    pub codigo_falha: Option<String>,
    pub ativo: bool,
    pub numero: String,
    pub estado: &'static str,
    pub qr: Option<MatrizQr>,
}

/// Código estável da fase do QR. Não depende do serde de [`FaseQr`], para um
/// rename da variante não mudar o contrato da tela em silêncio.
pub fn codigo_de_fase(fase: &FaseQr) -> &'static str {
    match fase {
        FaseQr::Conectando => "conectando",
        FaseQr::AguardandoQr { .. } => "aguardando_qr",
        FaseQr::Autenticado => "autenticado",
        FaseQr::Concluido => "concluido",
        FaseQr::Falhou { .. } => "falhou",
    }
}

/// Por que um evento foi recusado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecusaVinculo {
    /// Nenhum pareamento ativo: o evento é atrasado ou de outro fluxo.
    NaoIniciado,
    /// O canal deste vínculo não está escolhido no Setup (foi pulado).
    CanalNaoEscolhido,
}

/// O vínculo do WhatsApp durante o Setup: situação do canal + fase do QR.
///
/// Puro e determinístico, como o resto do núcleo: nada aqui abre processo,
/// socket ou arquivo. A casca lança o sidecar e entrega as linhas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vinculo {
    situacao: Situacao,
    numero: String,
    fase: FaseQr,
    ativo: bool,
    qr: Option<MatrizQr>,
}

impl Vinculo {
    /// Cria o vínculo a partir do número pessoal informado na tela.
    ///
    /// O número passa pela normalização do onboarding (só dígitos, 6 a 15);
    /// um valor inválido é recusado **antes** de qualquer efeito, para a tela
    /// poder mostrar o erro sem ter iniciado um pareamento.
    pub fn novo(numero: &str) -> Result<Self, String> {
        let numero = normalizar_numero(numero)?;
        Ok(Self {
            situacao: Situacao::escolhido(WHATSAPP),
            numero,
            fase: FaseQr::Conectando,
            ativo: false,
            qr: None,
        })
    }

    /// Começa (ou reinicia) um pareamento. O vínculo anterior, se houver, é
    /// preservado até um novo `done` confirmar o mesmo chat.
    pub fn iniciar(&mut self) {
        self.fase = FaseQr::Conectando;
        self.ativo = true;
        self.qr = None;
    }

    /// Cancela o pareamento em andamento. Um vínculo já concluído permanece.
    ///
    /// A matriz sai da vista: um QR cancelado não pode continuar desenhado.
    pub fn cancelar(&mut self) {
        self.ativo = false;
        self.qr = None;
    }

    /// Aplica uma linha NDJSON do sidecar.
    ///
    /// Devolve [`RecusaVinculo`] sem alterar nada quando não há pareamento
    /// ativo. Eventos sem fase ([`EventoNdjson::Log`], `waiting_qr`,
    /// desconhecidos) mantêm a fase atual — a tela os usa como texto.
    pub fn aplicar(&mut self, evento: &EventoNdjson) -> Result<(), RecusaVinculo> {
        if !self.ativo {
            return Err(RecusaVinculo::NaoIniciado);
        }
        // A matriz só existe no evento `qr`; é guardada antes do ramo de fase
        // para a vista da tela poder desenhar sem reparsear a linha.
        if let EventoNdjson::Qr {
            attempt,
            max_attempts,
            width,
            modules,
            ..
        } = evento
        {
            self.qr = Some(MatrizQr {
                tentativa: *attempt,
                max: *max_attempts,
                largura: *width,
                modulos: modules.clone(),
            });
        }
        let Some(fase) = evento.fase() else {
            return Ok(());
        };
        self.fase = fase;
        match self.fase {
            FaseQr::Concluido => {
                // O pareamento terminou; o `done` é o último evento útil.
                self.ativo = false;
                self.qr = None;
                if !self.situacao.conectar(&self.numero) {
                    return Err(RecusaVinculo::CanalNaoEscolhido);
                }
            }
            FaseQr::Falhou { .. } => {
                // Sem vínculo novo. Um vínculo anterior fica como estava.
                self.ativo = false;
                self.qr = None;
            }
            FaseQr::Conectando | FaseQr::Autenticado => {
                // Fora do QR não há matriz a desenhar.
                self.qr = None;
            }
            FaseQr::AguardandoQr { .. } => {}
        }
        Ok(())
    }

    /// Desfaz o vínculo (troca de conta ou desconexão explícita). Também
    /// encerra qualquer pareamento em andamento, para um evento atrasado não
    /// reconectar por cima da decisão do usuário.
    pub fn desconectar(&mut self) {
        self.situacao.desconectar();
        self.ativo = false;
    }

    /// Fase corrente do QR.
    pub fn fase(&self) -> &FaseQr {
        &self.fase
    }

    /// Snapshot para a tela do Setup: códigos estáveis + matriz do QR, se há.
    pub fn vista(&self) -> Vista {
        let codigo_falha = match &self.fase {
            FaseQr::Falhou { code } => Some(code.clone()),
            _ => None,
        };
        Vista {
            fase: codigo_de_fase(&self.fase),
            codigo_falha,
            ativo: self.ativo,
            numero: self.numero.clone(),
            estado: codigo_de_estado(self.estado()),
            qr: self.qr.clone(),
        }
    }

    /// Há um pareamento em andamento?
    pub fn ativo(&self) -> bool {
        self.ativo
    }

    /// Número normalizado que será vinculado no `done`.
    pub fn numero(&self) -> &str {
        &self.numero
    }

    /// Situação do canal, para o resumo da etapa.
    pub fn situacao(&self) -> &Situacao {
        &self.situacao
    }

    /// Situação mutável — usada pela casca para marcar o canal como pulado e
    /// pelos testes para provar que um `done` não promove canal pulado.
    pub fn situacao_mut(&mut self) -> &mut Situacao {
        &mut self.situacao
    }

    /// Estado do canal segundo o contrato de [`Situacao`].
    pub fn estado(&self) -> Estado {
        self.situacao.estado()
    }
}
