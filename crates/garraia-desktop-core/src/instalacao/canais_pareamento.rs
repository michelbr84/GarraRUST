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

use crate::onboarding::{EventoNdjson, FaseQr, Modo, normalizar_numero};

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
    pub modo: &'static str,
    pub qr_expirou: bool,
    pub qr: Option<MatrizQr>,
}

/// Código estável do modo escolhido na tela (próprio/dedicado).
///
/// A tela do Setup pede ao usuário a mesma decisão da tela
/// [`crate::onboarding::Tela::ModoWhatsApp`] do assistente; o código é o que
/// trafega entre a tela e a casca, e por isso não muda com rename da variante.
///
/// No Setup o modo é, por enquanto, **só vista**: este caminho não aplica a
/// política de acesso (quem a grava é `onboarding::args_aplicar_modo`, que o
/// pareamento do Setup não chama). O canal segue na política padrão,
/// fail-closed, até uma fatia aplicar o modo depois do `done`.
pub fn codigo_de_modo(modo: Modo) -> &'static str {
    match modo {
        Modo::Proprio => "proprio",
        Modo::Dedicado => "dedicado",
    }
}

/// O inverso de [`codigo_de_modo`]: o modo que a tela mandou.
///
/// Mora aqui, e não na casca, para ser testado no CI junto do código que ele
/// espelha. Valor desconhecido devolve `None` — a casca recusa o pedido em
/// vez de escolher um modo em silêncio. Sem `trim` e sem dobra de caixa: o
/// código é contrato, não texto digitado.
pub fn modo_de_codigo(codigo: &str) -> Option<Modo> {
    [Modo::Proprio, Modo::Dedicado]
        .into_iter()
        .find(|modo| codigo_de_modo(*modo) == codigo)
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
    /// A linha veio de um processo de pareamento que já não é o corrente.
    DeOutraGeracao,
}

/// O vínculo do WhatsApp durante o Setup: situação do canal + fase do QR.
///
/// Puro e determinístico, como o resto do núcleo: nada aqui abre processo,
/// socket ou arquivo. A casca lança o sidecar e entrega as linhas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vinculo {
    situacao: Situacao,
    numero: String,
    modo: Modo,
    fase: FaseQr,
    ativo: bool,
    qr: Option<MatrizQr>,
    qr_expirou: bool,
    /// Qual processo de pareamento é o corrente (ver [`Self::iniciar_geracao`]).
    geracao: u64,
}

impl Vinculo {
    /// Cria o vínculo a partir do número informado na tela e do modo escolhido
    /// ([`Modo::Proprio`] ou [`Modo::Dedicado`]).
    ///
    /// O número passa pela normalização do onboarding (só dígitos, 6 a 15); um
    /// valor inválido é recusado **antes** de qualquer efeito, para a tela
    /// poder mostrar o erro sem ter iniciado um pareamento.
    pub fn novo(numero: &str, modo: Modo) -> Result<Self, String> {
        let numero = normalizar_numero(numero)?;
        Ok(Self {
            situacao: Situacao::escolhido(WHATSAPP),
            numero,
            modo,
            fase: FaseQr::Conectando,
            ativo: false,
            qr: None,
            qr_expirou: false,
            geracao: 0,
        })
    }

    /// Modo escolhido na tela (próprio/dedicado).
    pub fn modo(&self) -> Modo {
        self.modo
    }

    /// Troca o modo na tela. O número passa a ter outro papel (próprio x
    /// dedicado) e a política de acesso que o acompanha é outra: o vínculo e a
    /// prova anteriores **não** valem para o modo novo.
    ///
    /// Repetir o mesmo modo não desfaz nada. Em qualquer troca efetiva o
    /// pareamento em andamento termina **neste contrato** (`ativo = false`):
    /// enquanto ninguém chamar [`Self::iniciar`], evento atrasado do modo
    /// antigo não reconecta por cima da escolha do usuário.
    ///
    /// O que isto **não** cobre: quem chama `trocar_modo` e `iniciar` em
    /// seguida (é o que `setup_canais_whatsapp_iniciar` faz) reabre a janela,
    /// e um `done` ainda no buffer do processo anterior seria aplicado ao
    /// pareamento novo. Quem separa é a geração do processo: a casca reabre
    /// com [`Self::iniciar_geracao`] e entrega cada linha por
    /// [`Self::aplicar_da_geracao`], e vale igual para troca de número.
    pub fn trocar_modo(&mut self, modo: Modo) {
        if self.modo == modo {
            return;
        }
        self.modo = modo;
        self.situacao.desconectar();
        self.ativo = false;
        self.fase = FaseQr::Conectando;
        self.qr = None;
        self.qr_expirou = false;
    }

    /// Começa (ou reinicia) um pareamento. O vínculo anterior, se houver, é
    /// preservado até um novo `done` confirmar o mesmo chat.
    pub fn iniciar(&mut self) {
        self.fase = FaseQr::Conectando;
        self.ativo = true;
        self.qr = None;
        self.qr_expirou = false;
    }

    /// Começa (ou reinicia) um pareamento **de um processo específico**.
    ///
    /// A casca pode ter dois sidecars vivos ao mesmo tempo: o "Iniciar" de
    /// novo sobe o processo novo antes de o antigo terminar, e o vínculo é um
    /// só. `geracao` é o número que a casca dá a cada processo lançado; daqui
    /// em diante só as linhas e o fim **dessa** geração valem
    /// ([`Self::aplicar_da_geracao`], [`Self::encerrar`]).
    ///
    /// O número é opaco para o núcleo: basta a casca nunca repetir um valor
    /// entre dois processos que possam coexistir.
    pub fn iniciar_geracao(&mut self, geracao: u64) {
        self.geracao = geracao;
        self.iniciar();
    }

    /// `geracao` é a do pareamento corrente?
    ///
    /// Vale também depois de o pareamento terminar: a casca usa para decidir
    /// se o fim de um processo ainda interessa à tela.
    pub fn da_geracao(&self, geracao: u64) -> bool {
        self.geracao == geracao
    }

    /// Aplica uma linha NDJSON vinda do processo da `geracao` dada.
    ///
    /// Linha de processo que já não é o corrente devolve
    /// [`RecusaVinculo::DeOutraGeracao`] sem alterar nada: o `done` (ou o
    /// `error`) ainda no buffer de um processo substituído não conclui nem
    /// derruba o pareamento novo.
    pub fn aplicar_da_geracao(
        &mut self,
        geracao: u64,
        evento: &EventoNdjson,
    ) -> Result<(), RecusaVinculo> {
        if !self.da_geracao(geracao) {
            return Err(RecusaVinculo::DeOutraGeracao);
        }
        self.aplicar(evento)
    }

    /// O processo da `geracao` dada terminou.
    ///
    /// Devolve `true` quando isso mudou a vista: era o processo corrente e o
    /// pareamento ainda estava em andamento — ele morreu sem `done` e sem
    /// `error`. O pareamento para (`ativo = false`) e a matriz sai; a fase
    /// fica onde estava, sem código de falha inventado. É o mesmo retrato de
    /// [`Self::cancelar`], e quem sabe se a pessoa pediu o cancelamento é a
    /// tela. Um vínculo já concluído permanece.
    ///
    /// Devolve `false`, sem alterar nada, para o fim de um processo antigo e
    /// para o fim que chega depois de `done`, `error` ou cancelamento.
    pub fn encerrar(&mut self, geracao: u64) -> bool {
        if !self.da_geracao(geracao) || !self.ativo {
            return false;
        }
        self.cancelar();
        true
    }

    /// Cancela o pareamento em andamento. Um vínculo já concluído permanece.
    ///
    /// A matriz sai da vista: um QR cancelado não pode continuar desenhado.
    pub fn cancelar(&mut self) {
        self.ativo = false;
        self.qr = None;
        self.qr_expirou = false;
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
            previous_expired,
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
            // Marca da tentativa anterior; o QR novo (`previous_expired:
            // false`) limpa a marca para a tela não avisar de uma expiração
            // que já foi resolvida.
            self.qr_expirou = *previous_expired;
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
                self.qr_expirou = false;
                if !self.situacao.conectar(&self.numero) {
                    return Err(RecusaVinculo::CanalNaoEscolhido);
                }
            }
            FaseQr::Falhou { .. } => {
                // Sem vínculo novo. Um vínculo anterior fica como estava.
                self.ativo = false;
                self.qr = None;
                self.qr_expirou = false;
            }
            FaseQr::Conectando | FaseQr::Autenticado => {
                // Fora do QR não há matriz a desenhar.
                self.qr = None;
                self.qr_expirou = false;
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
        self.qr = None;
        self.qr_expirou = false;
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
            modo: codigo_de_modo(self.modo),
            qr_expirou: self.qr_expirou,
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
