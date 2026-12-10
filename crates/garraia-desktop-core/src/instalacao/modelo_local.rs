//! Jornada do modelo local: do aviso até a resposta real (#2088).
//!
//! Este é o orquestrador entre o adaptador do Ollama ([`super::ollama`]), a
//! recomendação de hardware e a interface. Ele existe para que três regras não
//! dependam da tela:
//!
//! 1. Nada é baixado sem o usuário ver tamanho, espaço livre e licença.
//! 2. Download concluído não é resposta: só [`Jornada::provar`] fecha a etapa.
//! 3. Trocar de modalidade (Local → Online) nunca acontece sozinho.

use super::ollama::{
    Alternativa, EstadoServidor, FalhaInferencia, Passo, Pull, RespostaVerificada,
};

/// Onde o modelo vai rodar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modalidade {
    Local,
    Online,
}

/// O que a tela mostra antes de qualquer download.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Aviso {
    pub modelo: String,
    pub motivo: String,
    pub tamanho_bytes: u64,
    pub disco_livre_bytes: u64,
    pub licenca: String,
}

/// Etapa em que a jornada está.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Etapa {
    /// Aviso emitido; nada foi baixado.
    Aviso,
    /// Download em andamento (ou interrompido, retomável).
    Download,
    /// Modelo baixado; falta a resposta real.
    Prova,
    /// Resposta real recebida e conferida.
    Concluida,
    /// Falhou; as alternativas estão na jornada.
    Falhou,
}

/// Recusas da jornada.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ErroJornada {
    #[error("modelo invalido")]
    ModeloInvalido,
    #[error("licenca do modelo nao informada")]
    LicencaAusente,
    #[error("disco insuficiente: faltam {faltam_bytes} bytes")]
    DiscoInsuficiente { faltam_bytes: u64 },
    #[error("troca de modalidade exige confirmacao explicita")]
    TrocaNaoConfirmada,
    #[error("etapa invalida: esperado {esperado}")]
    EtapaInvalida { esperado: &'static str },
}

/// Jornada de um modelo local até a prova.
#[derive(Debug)]
pub struct Jornada {
    aviso: Aviso,
    modalidade: Modalidade,
    etapa: Etapa,
    pull: Option<Pull>,
    resposta: Option<RespostaVerificada>,
    falha: Option<FalhaInferencia>,
}

impl Jornada {
    /// Valida o aviso antes de baixar.
    ///
    /// Um modelo sem licença declarada não é oferecido: a licença muda o que o
    /// usuário pode fazer com as respostas, então ela antecede o download.
    pub fn anunciar(
        modelo: &str,
        motivo: &str,
        tamanho_bytes: u64,
        disco_livre_bytes: u64,
        licenca: &str,
    ) -> Result<Aviso, ErroJornada> {
        let modelo = modelo.trim();
        if modelo.is_empty() {
            return Err(ErroJornada::ModeloInvalido);
        }
        if licenca.trim().is_empty() {
            return Err(ErroJornada::LicencaAusente);
        }
        if tamanho_bytes > disco_livre_bytes {
            return Err(ErroJornada::DiscoInsuficiente {
                faltam_bytes: tamanho_bytes - disco_livre_bytes,
            });
        }
        Ok(Aviso {
            modelo: modelo.to_owned(),
            motivo: motivo.trim().to_owned(),
            tamanho_bytes,
            disco_livre_bytes,
            licenca: licenca.trim().to_owned(),
        })
    }

    /// Começa a jornada a partir do aviso aceito.
    pub fn iniciar(aviso: Aviso) -> Self {
        Self {
            aviso,
            modalidade: Modalidade::Local,
            etapa: Etapa::Aviso,
            pull: None,
            resposta: None,
            falha: None,
        }
    }

    /// Abre a etapa de download. O plano do adaptador decide se há download:
    /// um modelo já íntegro no servidor vai direto para a prova.
    pub fn preparar_download(&mut self, plano: &[Passo]) -> Etapa {
        let precisa_baixar = plano
            .iter()
            .any(|p| matches!(p, Passo::Baixar { modelo } if mesmo(&self.aviso.modelo, modelo)));
        if precisa_baixar {
            self.pull = Some(Pull::novo());
            self.etapa = Etapa::Download;
        } else {
            // Sem passo de download o modelo é reaproveitado: nada de baixar de novo.
            self.pull = None;
            self.etapa = Etapa::Prova;
        }
        self.etapa
    }

    /// Consome uma linha NDJSON do pull.
    pub fn alimentar(&mut self, linha: &str) -> Result<(), super::ollama::ErroOllama> {
        match self.pull.as_mut() {
            Some(pull) => pull.alimentar(linha),
            None => Err(super::ollama::ErroOllama::ModeloInvalido),
        }
    }

    /// Fecha o stream do download. Só `success` leva à prova.
    pub fn fechar_download(&mut self) -> Etapa {
        if let Some(pull) = self.pull.as_mut() {
            pull.finalizar();
            if pull.concluido() {
                self.etapa = Etapa::Prova;
            }
        }
        self.etapa
    }

    /// Percentual exibível; `None` quando ainda não há medição.
    pub fn percentual(&self) -> Option<u8> {
        self.pull.as_ref().and_then(Pull::percentual)
    }

    /// Download interrompido volta para a mesma jornada com o parcial mantido.
    pub fn retomar(&mut self) -> Result<Etapa, ErroJornada> {
        let pull = self.pull.as_mut().ok_or(ErroJornada::EtapaInvalida {
            esperado: "download iniciado",
        })?;
        if !pull.retomavel() {
            return Err(ErroJornada::EtapaInvalida {
                esperado: "download interrompido",
            });
        }
        pull.retomar();
        self.etapa = Etapa::Download;
        Ok(self.etapa)
    }

    /// Prova com a resposta real do modelo escolhido.
    pub fn provar(
        &mut self,
        modelo_pedido: &str,
        status: u16,
        corpo: &str,
    ) -> Result<&RespostaVerificada, FalhaInferencia> {
        match super::ollama::verificar_resposta(modelo_pedido, status, corpo) {
            Ok(resposta) => {
                self.resposta = Some(resposta);
                self.falha = None;
                self.etapa = Etapa::Concluida;
                Ok(self.resposta.as_ref().expect("acabou de ser gravada"))
            }
            Err(falha) => {
                self.falha = Some(falha);
                self.etapa = Etapa::Falhou;
                Err(falha)
            }
        }
    }

    /// Alternativas oferecidas depois da falha; vazio fora da falha.
    pub fn alternativas(&self) -> Vec<Alternativa> {
        match self.falha {
            Some(falha) => super::ollama::alternativas(falha),
            None => Vec::new(),
        }
    }

    /// Troca para Online. Sem `confirmado`, recusa: a modalidade não muda
    /// silenciosamente, nem por consequência de uma falha de memória.
    pub fn trocar_para_online(&mut self, confirmado: bool) -> Result<(), ErroJornada> {
        if !confirmado {
            return Err(ErroJornada::TrocaNaoConfirmada);
        }
        self.modalidade = Modalidade::Online;
        self.pull = None;
        self.resposta = None;
        self.falha = None;
        self.etapa = Etapa::Aviso;
        Ok(())
    }

    pub fn etapa(&self) -> Etapa {
        self.etapa
    }

    pub fn modalidade(&self) -> Modalidade {
        self.modalidade
    }

    pub fn aviso(&self) -> &Aviso {
        &self.aviso
    }

    pub fn resposta(&self) -> Option<&RespostaVerificada> {
        self.resposta.as_ref()
    }

    pub fn falha(&self) -> Option<FalhaInferencia> {
        self.falha
    }
}

/// Mesma comparação de nome do adaptador, sem expor o helper privado.
fn mesmo(a: &str, b: &str) -> bool {
    let canon = |m: &str| {
        let m = m.trim().to_ascii_lowercase();
        let ultimo = m.rsplit('/').next().unwrap_or(&m).to_owned();
        if ultimo.contains(':') {
            m
        } else {
            format!("{m}:latest")
        }
    };
    canon(a) == canon(b)
}

/// Conveniência para a interface: o servidor observado vira plano.
///
/// O erro do adaptador **não** é engolido: um servidor incompatível precisa
/// chegar à tela como erro, porque um plano vazio é indistinguível de "nada a
/// fazer" e deixaria o Setup seguir para a prova contra um servidor que não
/// fala o protocolo suportado.
pub fn plano_para(
    sistema: super::ollama::Sistema,
    estado: &EstadoServidor,
    modelo: &str,
) -> Result<Vec<Passo>, super::ollama::ErroOllama> {
    super::ollama::planejar(sistema, estado, modelo)
}
