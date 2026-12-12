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

use crate::onboarding::{EventoNdjson, FaseQr, normalizar_numero};

use super::canais::{Estado, Situacao, WHATSAPP};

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
        })
    }

    /// Começa (ou reinicia) um pareamento. O vínculo anterior, se houver, é
    /// preservado até um novo `done` confirmar o mesmo chat.
    pub fn iniciar(&mut self) {
        self.fase = FaseQr::Conectando;
        self.ativo = true;
    }

    /// Cancela o pareamento em andamento. Um vínculo já concluído permanece.
    pub fn cancelar(&mut self) {
        self.ativo = false;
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
        let Some(fase) = evento.fase() else {
            return Ok(());
        };
        self.fase = fase;
        match self.fase {
            FaseQr::Concluido => {
                // O pareamento terminou; o `done` é o último evento útil.
                self.ativo = false;
                if !self.situacao.conectar(&self.numero) {
                    return Err(RecusaVinculo::CanalNaoEscolhido);
                }
            }
            FaseQr::Falhou { .. } => {
                // Sem vínculo novo. Um vínculo anterior fica como estava.
                self.ativo = false;
            }
            FaseQr::Conectando | FaseQr::AguardandoQr { .. } | FaseQr::Autenticado => {}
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
