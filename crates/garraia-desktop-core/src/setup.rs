//! Estados, dependencias e checkpoint do **Garra Setup** (#2084, S01 do plano
//! 0368 / epico #2083).
//!
//! # O que este modulo resolve
//!
//! O onboarding atual ([`crate::onboarding`]) grava `concluido: true` assim que
//! o modo do WhatsApp e aplicado, antes do restart e de qualquer prova de que
//! uma resposta voltou ao chat. A jornada do Setup completo tem mais etapas
//! (idioma, destino, preparacao, inteligencia, identidade, canal e teste de
//! conversa), e cada uma pode estar em andamento, esperando o usuario, validada,
//! falha, cancelada ou deliberadamente pulada. Este modulo e o contrato desses
//! estados, com tres regras que a casca nao consegue burlar:
//!
//! 1. **Dependencias explicitas.** Uma etapa so comeca quando as etapas de que
//!    ela depende estao validadas (ou, se opcionais, deliberadamente puladas).
//! 2. **Invalidacao seletiva.** Mudar diretorio, provedor, modelo, credencial,
//!    identidade ou canal reabre a etapa afetada e **so** as que dependem dela;
//!    o resto da evidencia continua valendo.
//! 3. **Conclusao so depois do aceite final.** [`Setup::concluir`] recusa
//!    enquanto o [`EstadoGlobal`] nao for [`EstadoGlobal::Pronto`] — e isso
//!    exige a etapa [`Etapa::TesteConversa`] (S09) validada. Qualquer mudanca
//!    posterior derruba o `concluido`.
//!
//! # Forma
//!
//! A maquina ([`Setup`]) e pura, no padrao do [`crate::state`] e do
//! [`crate::onboarding`]: sem relogio, sem rede, sem processo. O unico I/O do
//! modulo e o par [`gravar_checkpoint`] / [`ler_checkpoint`], que persiste o
//! [`CheckpointSetup`] com troca atomica (arquivo temporario no mesmo
//! diretorio + `rename`), para uma queda no meio da gravacao nunca deixar um
//! checkpoint pela metade.
//!
//! # Segredos
//!
//! O checkpoint **nao tem onde guardar segredo**: e feito so de enums e de um
//! `bool`, e o formato recusa campo desconhecido (`deny_unknown_fields`).
//! Token de bot, chave de API e sessao do WhatsApp vivem no cofre (S04), nunca
//! aqui.
//!
//! # Retomada
//!
//! Depois de um crash ou de reabrir o app, [`Setup::retomar`] aceita o
//! checkpoint lido mas nao confia nele as cegas: etapa que estava em andamento
//! ou esperando acao volta a nao iniciada (o desfecho e desconhecido), etapa
//! validada cuja dependencia nao esta satisfeita e reaberta, e `concluido` so
//! sobrevive se o estado reconstruido continuar pronto. Conferir o checkpoint
//! contra a versao, o processo e os arquivos realmente encontrados no disco e
//! papel da casca, que reabre ([`Setup::reabrir`]) o que nao bater.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

/// Versao do formato persistido do checkpoint. Sobe quando o formato muda de
/// forma incompativel; [`Setup::retomar`] recusa qualquer outra.
pub const VERSAO_CHECKPOINT: u32 = 1;

/// Nome do arquivo de checkpoint do Setup, dentro do diretorio de
/// configuracao do app (a casca passa o `app_config_dir()`).
pub const ARQUIVO_CHECKPOINT: &str = "setup-checkpoint.json";

/// O que a pessoa veio fazer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Intencao {
    /// Primeira instalacao.
    Instalar,
    /// Ja existe uma instalacao; preservar escolhas e revalidar.
    Atualizar,
    /// Instalacao presente mas quebrada; corrigir sem refazer tudo.
    Reparar,
}

/// As etapas da jornada (plano 0368 §3). A ordem de [`Etapa::TODAS`] e
/// topologica: toda etapa aparece depois das suas dependencias.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Etapa {
    /// Idioma da interface (EN, PT-BR, ES, FR).
    Idioma,
    /// Instalacao nova ou existente e diretorios de programa/dados/modelos.
    Destino,
    /// Requisitos verificados e dependencias preparadas.
    Preparacao,
    /// Local, Online ou Garra Cloud escolhido e validado.
    Inteligencia,
    /// Nome do assistente e prompt de sistema opcional.
    Identidade,
    /// Canal externo (Telegram, WhatsApp, ...) configurado. Opcional: o chat
    /// do app funciona sozinho.
    Canal,
    /// Mensagem entrou, o modelo respondeu e a resposta voltou ao chat certo
    /// (S09). E o aceite final.
    TesteConversa,
}

impl Etapa {
    /// Todas as etapas, em ordem topologica.
    pub const TODAS: [Etapa; 7] = [
        Etapa::Idioma,
        Etapa::Destino,
        Etapa::Preparacao,
        Etapa::Inteligencia,
        Etapa::Identidade,
        Etapa::Canal,
        Etapa::TesteConversa,
    ];

    /// De quem esta etapa depende diretamente.
    ///
    /// O idioma da interface nao condiciona nenhuma evidencia: trocar a lingua
    /// das telas nao invalida a instalacao nem o teste de conversa.
    pub fn dependencias(self) -> &'static [Etapa] {
        match self {
            Etapa::Idioma | Etapa::Destino => &[],
            Etapa::Preparacao => &[Etapa::Destino],
            Etapa::Inteligencia | Etapa::Identidade | Etapa::Canal => &[Etapa::Preparacao],
            Etapa::TesteConversa => &[Etapa::Inteligencia, Etapa::Identidade, Etapa::Canal],
        }
    }

    /// Pode ser deliberadamente pulada ([`EstadoEtapa::NaoSelecionado`])?
    /// So o canal externo: o chat do app funciona sem ele.
    pub fn opcional(self) -> bool {
        matches!(self, Etapa::Canal)
    }

    /// Todas as etapas que dependem desta, direta ou transitivamente, em ordem
    /// topologica. Nao inclui a propria etapa.
    pub fn dependentes(self) -> Vec<Etapa> {
        let mut alcancadas = vec![self];
        let mut saida = Vec::new();
        for e in Etapa::TODAS {
            if e.dependencias().iter().any(|d| alcancadas.contains(d)) {
                alcancadas.push(e);
                saida.push(e);
            }
        }
        saida
    }
}

/// Estado de uma etapa.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EstadoEtapa {
    /// Ainda nao comecou (ou foi reaberta por uma mudanca).
    NaoIniciado,
    /// Uma operacao esta rodando.
    EmAndamento,
    /// Esperando o usuario: ler um QR, autorizar no navegador, elevar.
    AguardandoAcao,
    /// Concluida com evidencia.
    Validado,
    /// A operacao falhou; precisa de correcao.
    Falhou,
    /// O usuario cancelou a operacao em curso.
    Cancelado,
    /// Etapa opcional deliberadamente pulada.
    NaoSelecionado,
}

impl EstadoEtapa {
    /// A etapa satisfaz quem depende dela?
    pub fn satisfaz(self) -> bool {
        matches!(self, EstadoEtapa::Validado | EstadoEtapa::NaoSelecionado)
    }

    /// Ha uma operacao em curso nesta etapa?
    pub fn em_curso(self) -> bool {
        matches!(self, EstadoEtapa::EmAndamento | EstadoEtapa::AguardandoAcao)
    }
}

/// Uma mudanca de configuracao que derruba evidencia ja coletada.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mudanca {
    /// Diretorio de programa, dados ou modelos.
    Diretorio,
    /// Provedor de inteligencia (local, online, Cloud, ou outro dentro deles).
    Provedor,
    /// Modelo escolhido.
    Modelo,
    /// Credencial do provedor de inteligencia.
    CredencialDoProvedor,
    /// Nome do assistente ou prompt de sistema.
    Identidade,
    /// Canal escolhido ou sua configuracao.
    Canal,
    /// Credencial do canal (token do bot, sessao do WhatsApp).
    CredencialDoCanal,
}

impl Mudanca {
    /// A etapa cuja evidencia esta mudanca derruba diretamente.
    pub fn etapa(self) -> Etapa {
        match self {
            Mudanca::Diretorio => Etapa::Destino,
            Mudanca::Provedor | Mudanca::Modelo | Mudanca::CredencialDoProvedor => {
                Etapa::Inteligencia
            }
            Mudanca::Identidade => Etapa::Identidade,
            Mudanca::Canal | Mudanca::CredencialDoCanal => Etapa::Canal,
        }
    }
}

/// O estado da jornada inteira, como a tela de conclusao o exibe (plano 0368
/// §6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EstadoGlobal {
    /// Todas as etapas necessarias validadas, inclusive o teste de conversa.
    Pronto,
    /// Falta etapa por fazer, em curso ou cancelada; nada falhou.
    Incompleto,
    /// Alguma etapa falhou.
    PrecisaCorrecao,
}

/// Transicao recusada pela maquina.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ErroTransicao {
    /// A etapa nao esta num estado de onde essa transicao parte.
    #[error("etapa {etapa:?} em {estado:?} nao aceita esta transicao")]
    EstadoInvalido {
        /// A etapa.
        etapa: Etapa,
        /// O estado em que ela estava.
        estado: EstadoEtapa,
    },
    /// Alguma dependencia ainda nao esta satisfeita.
    #[error("etapa {etapa:?} depende de {pendentes:?}")]
    DependenciasPendentes {
        /// A etapa.
        etapa: Etapa,
        /// As dependencias que faltam.
        pendentes: Vec<Etapa>,
    },
    /// So etapa opcional pode ser pulada.
    #[error("etapa {0:?} e obrigatoria e nao pode ser pulada")]
    NaoOpcional(Etapa),
    /// [`Setup::concluir`] antes de tudo estar pronto.
    #[error("setup ainda nao esta pronto ({estado:?}); pendentes: {pendentes:?}")]
    NaoPronto {
        /// O estado global no momento.
        estado: EstadoGlobal,
        /// As etapas que impedem a conclusao.
        pendentes: Vec<Etapa>,
    },
}

/// Erro ao ler, gravar ou retomar um checkpoint.
#[derive(Debug, thiserror::Error)]
pub enum ErroCheckpoint {
    /// Falha de disco.
    #[error("falha de E/S no checkpoint do setup: {0}")]
    Io(#[from] std::io::Error),
    /// O arquivo nao e um checkpoint valido.
    #[error("checkpoint do setup ilegivel: {0}")]
    Formato(#[from] serde_json::Error),
    /// Formato de outra versao.
    #[error("checkpoint do setup na versao {encontrada}, esperada {VERSAO_CHECKPOINT}")]
    VersaoIncompativel {
        /// A versao encontrada no arquivo.
        encontrada: u32,
    },
}

/// O que persiste entre execucoes. Sem segredo por construcao: so enums e um
/// `bool`, e campo desconhecido e recusado na leitura.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CheckpointSetup {
    /// Versao do formato ([`VERSAO_CHECKPOINT`]).
    pub versao: u32,
    /// Instalar, atualizar ou reparar.
    pub intencao: Intencao,
    /// Estado de cada etapa.
    pub etapas: BTreeMap<Etapa, EstadoEtapa>,
    /// O aceite final foi gravado?
    pub concluido: bool,
}

/// A maquina de estados do Setup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Setup {
    intencao: Intencao,
    etapas: BTreeMap<Etapa, EstadoEtapa>,
    concluido: bool,
}

impl Setup {
    /// Jornada nova: todas as etapas nao iniciadas.
    pub fn novo(intencao: Intencao) -> Self {
        Self {
            intencao,
            etapas: Etapa::TODAS
                .iter()
                .map(|e| (*e, EstadoEtapa::NaoIniciado))
                .collect(),
            concluido: false,
        }
    }

    /// Instalar, atualizar ou reparar.
    pub fn intencao(&self) -> Intencao {
        self.intencao
    }

    /// Estado de uma etapa.
    pub fn estado(&self, etapa: Etapa) -> EstadoEtapa {
        self.etapas
            .get(&etapa)
            .copied()
            .unwrap_or(EstadoEtapa::NaoIniciado)
    }

    /// O aceite final ja foi gravado (e nada mudou depois)?
    pub fn concluido(&self) -> bool {
        self.concluido
    }

    /// Dependencias de `etapa` ainda nao satisfeitas.
    pub fn dependencias_pendentes(&self, etapa: Etapa) -> Vec<Etapa> {
        etapa
            .dependencias()
            .iter()
            .copied()
            .filter(|d| !self.estado(*d).satisfaz())
            .collect()
    }

    /// Comeca (ou recomeca) uma etapa. Parte de nao iniciada, falha,
    /// cancelada ou — numa opcional — pulada. Etapa validada nao recomeca por
    /// aqui: use [`Setup::reabrir`], que tambem derruba os dependentes.
    pub fn iniciar(&mut self, etapa: Etapa) -> Result<(), ErroTransicao> {
        let estado = self.estado(etapa);
        if !matches!(
            estado,
            EstadoEtapa::NaoIniciado
                | EstadoEtapa::Falhou
                | EstadoEtapa::Cancelado
                | EstadoEtapa::NaoSelecionado
        ) {
            return Err(ErroTransicao::EstadoInvalido { etapa, estado });
        }
        let pendentes = self.dependencias_pendentes(etapa);
        if !pendentes.is_empty() {
            return Err(ErroTransicao::DependenciasPendentes { etapa, pendentes });
        }
        if estado == EstadoEtapa::NaoSelecionado {
            // Quem dependia do "pulado" passa a depender de uma escolha nova.
            self.reabrir_dependentes(etapa);
        }
        self.definir(etapa, EstadoEtapa::EmAndamento);
        Ok(())
    }

    /// A operacao em curso parou para esperar o usuario.
    pub fn aguardar_acao(&mut self, etapa: Etapa) -> Result<(), ErroTransicao> {
        self.exigir(etapa, &[EstadoEtapa::EmAndamento])?;
        self.definir(etapa, EstadoEtapa::AguardandoAcao);
        Ok(())
    }

    /// O usuario agiu; a operacao continua.
    pub fn acao_recebida(&mut self, etapa: Etapa) -> Result<(), ErroTransicao> {
        self.exigir(etapa, &[EstadoEtapa::AguardandoAcao])?;
        self.definir(etapa, EstadoEtapa::EmAndamento);
        Ok(())
    }

    /// A etapa terminou com evidencia.
    pub fn validar(&mut self, etapa: Etapa) -> Result<(), ErroTransicao> {
        self.exigir(
            etapa,
            &[EstadoEtapa::EmAndamento, EstadoEtapa::AguardandoAcao],
        )?;
        self.definir(etapa, EstadoEtapa::Validado);
        Ok(())
    }

    /// A operacao em curso falhou.
    pub fn falhar(&mut self, etapa: Etapa) -> Result<(), ErroTransicao> {
        self.exigir(
            etapa,
            &[EstadoEtapa::EmAndamento, EstadoEtapa::AguardandoAcao],
        )?;
        self.definir(etapa, EstadoEtapa::Falhou);
        Ok(())
    }

    /// O usuario cancelou a operacao em curso.
    pub fn cancelar(&mut self, etapa: Etapa) -> Result<(), ErroTransicao> {
        self.exigir(
            etapa,
            &[EstadoEtapa::EmAndamento, EstadoEtapa::AguardandoAcao],
        )?;
        self.definir(etapa, EstadoEtapa::Cancelado);
        Ok(())
    }

    /// Pula deliberadamente uma etapa opcional. Nao vale com operacao em
    /// curso (cancele antes). Se a etapa estava validada, quem dependia dela
    /// perde a evidencia — o teste de conversa feito com um canal externo nao
    /// prova a configuracao sem ele.
    pub fn pular(&mut self, etapa: Etapa) -> Result<(), ErroTransicao> {
        if !etapa.opcional() {
            return Err(ErroTransicao::NaoOpcional(etapa));
        }
        let estado = self.estado(etapa);
        if estado.em_curso() {
            return Err(ErroTransicao::EstadoInvalido { etapa, estado });
        }
        if estado == EstadoEtapa::NaoSelecionado {
            // Reaplicar a mesma escolha nao e mudanca: o aceite continua.
            return Ok(());
        }
        self.reabrir_dependentes(etapa);
        self.definir(etapa, EstadoEtapa::NaoSelecionado);
        Ok(())
    }

    /// Reabre uma etapa e tudo que depende dela, transitivamente. Devolve as
    /// etapas que perderam estado, em ordem topologica.
    ///
    /// A propria etapa volta a nao iniciada sempre (a pessoa quer refaze-la).
    /// Nos dependentes, so quem tinha estado a perder volta a nao iniciado:
    /// uma etapa opcional deliberadamente pulada continua pulada.
    pub fn reabrir(&mut self, etapa: Etapa) -> Vec<Etapa> {
        let mut reabertas = Vec::new();
        if self.estado(etapa) != EstadoEtapa::NaoIniciado {
            reabertas.push(etapa);
        }
        self.definir(etapa, EstadoEtapa::NaoIniciado);
        reabertas.extend(self.reabrir_dependentes(etapa));
        self.concluido = false;
        reabertas
    }

    /// Aplica uma mudanca de configuracao: reabre a etapa afetada e so os seus
    /// dependentes. Devolve as etapas que perderam estado.
    pub fn invalidar(&mut self, mudanca: Mudanca) -> Vec<Etapa> {
        self.reabrir(mudanca.etapa())
    }

    /// O estado da jornada inteira.
    pub fn estado_global(&self) -> EstadoGlobal {
        if self
            .etapas
            .values()
            .any(|e| matches!(e, EstadoEtapa::Falhou))
        {
            return EstadoGlobal::PrecisaCorrecao;
        }
        if self.pendentes_para_concluir().is_empty() {
            EstadoGlobal::Pronto
        } else {
            EstadoGlobal::Incompleto
        }
    }

    /// Etapas que ainda impedem a conclusao, em ordem topologica.
    pub fn pendentes_para_concluir(&self) -> Vec<Etapa> {
        Etapa::TODAS
            .iter()
            .copied()
            .filter(|e| {
                let estado = self.estado(*e);
                let ok = if e.opcional() {
                    estado.satisfaz()
                } else {
                    estado == EstadoEtapa::Validado
                };
                !ok
            })
            .collect()
    }

    /// Grava o aceite final. Recusa enquanto o estado global nao for
    /// [`EstadoGlobal::Pronto`] — o que exige o teste de conversa validado.
    pub fn concluir(&mut self) -> Result<(), ErroTransicao> {
        let estado = self.estado_global();
        if estado != EstadoGlobal::Pronto {
            return Err(ErroTransicao::NaoPronto {
                estado,
                pendentes: self.pendentes_para_concluir(),
            });
        }
        self.concluido = true;
        Ok(())
    }

    /// O checkpoint a persistir.
    pub fn checkpoint(&self) -> CheckpointSetup {
        CheckpointSetup {
            versao: VERSAO_CHECKPOINT,
            intencao: self.intencao,
            etapas: self.etapas.clone(),
            concluido: self.concluido,
        }
    }

    /// Reconstroi a maquina a partir de um checkpoint lido do disco.
    ///
    /// Normaliza em vez de confiar: etapa em curso volta a nao iniciada (a
    /// operacao foi interrompida e o desfecho e desconhecido); etapa
    /// obrigatoria marcada como pulada volta a nao iniciada; etapa
    /// validada/pulada cujas dependencias nao estao satisfeitas e reaberta;
    /// etapa ausente comeca nao iniciada; e `concluido` so sobrevive se o
    /// resultado continuar pronto.
    pub fn retomar(cp: CheckpointSetup) -> Result<Self, ErroCheckpoint> {
        if cp.versao != VERSAO_CHECKPOINT {
            return Err(ErroCheckpoint::VersaoIncompativel {
                encontrada: cp.versao,
            });
        }
        let mut setup = Setup::novo(cp.intencao);
        for etapa in Etapa::TODAS {
            let lido = cp
                .etapas
                .get(&etapa)
                .copied()
                .unwrap_or(EstadoEtapa::NaoIniciado);
            let mut estado = match lido {
                e if e.em_curso() => EstadoEtapa::NaoIniciado,
                EstadoEtapa::NaoSelecionado if !etapa.opcional() => EstadoEtapa::NaoIniciado,
                e => e,
            };
            // TODAS e topologica: as dependencias ja foram normalizadas.
            // Pular continua sendo a escolha (nao e evidencia), e nao
            // iniciada nao tem o que perder. Validada, falha ou cancelada
            // pendurada numa dependencia nao satisfeita so chega aqui por
            // checkpoint editado ou corrompido: reabre.
            if !matches!(
                estado,
                EstadoEtapa::NaoSelecionado | EstadoEtapa::NaoIniciado
            ) && !setup.dependencias_pendentes(etapa).is_empty()
            {
                estado = EstadoEtapa::NaoIniciado;
            }
            setup.etapas.insert(etapa, estado);
        }
        setup.concluido = cp.concluido && setup.estado_global() == EstadoGlobal::Pronto;
        Ok(setup)
    }

    fn exigir(&self, etapa: Etapa, aceitos: &[EstadoEtapa]) -> Result<(), ErroTransicao> {
        let estado = self.estado(etapa);
        if aceitos.contains(&estado) {
            Ok(())
        } else {
            Err(ErroTransicao::EstadoInvalido { etapa, estado })
        }
    }

    /// Toda mudanca de estado derruba o aceite final: ele vale para o
    /// conjunto de evidencias de quando foi gravado, nao para o seguinte.
    fn definir(&mut self, etapa: Etapa, estado: EstadoEtapa) {
        self.etapas.insert(etapa, estado);
        self.concluido = false;
    }

    fn reabrir_dependentes(&mut self, etapa: Etapa) -> Vec<Etapa> {
        let mut reabertas = Vec::new();
        for dep in etapa.dependentes() {
            match self.estado(dep) {
                EstadoEtapa::NaoIniciado | EstadoEtapa::NaoSelecionado => {}
                _ => {
                    self.definir(dep, EstadoEtapa::NaoIniciado);
                    reabertas.push(dep);
                }
            }
        }
        self.concluido = false;
        reabertas
    }
}

/// O caminho do checkpoint dentro de `config_dir`.
pub fn arquivo_checkpoint(config_dir: &Path) -> PathBuf {
    config_dir.join(ARQUIVO_CHECKPOINT)
}

/// Contador para o nome do temporario: duas gravacoes concorrentes no mesmo
/// processo nunca disputam o mesmo arquivo.
static SEQUENCIA_TMP: AtomicU64 = AtomicU64::new(0);

/// Quantos nomes de temporario ocupados [`gravar_checkpoint`] pula antes de
/// desistir.
const TENTATIVAS_TMP: u32 = 16;

/// Grava o checkpoint em `config_dir` com troca atomica: escreve um temporario
/// no mesmo diretorio (criado com `create_new`, para nunca reaproveitar o
/// arquivo de outro escritor), forca para o disco e so entao o renomeia por
/// cima do checkpoint. Uma queda no meio deixa o checkpoint anterior intacto.
pub fn gravar_checkpoint(config_dir: &Path, cp: &CheckpointSetup) -> Result<(), ErroCheckpoint> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    gravar_checkpoint_com(config_dir, cp, nanos)
}

/// O nome do temporario de uma tentativa de gravacao.
fn nome_tmp(config_dir: &Path, nanos: u128, sequencia: u64) -> PathBuf {
    config_dir.join(format!(
        ".{ARQUIVO_CHECKPOINT}.{}.{nanos}.{sequencia}.tmp",
        std::process::id()
    ))
}

/// [`gravar_checkpoint`] com o relogio injetado (teste).
fn gravar_checkpoint_com(
    config_dir: &Path,
    cp: &CheckpointSetup,
    nanos: u128,
) -> Result<(), ErroCheckpoint> {
    let bytes = serde_json::to_vec_pretty(cp)?;
    let destino = arquivo_checkpoint(config_dir);
    // O nome leva pid, sequencia e relogio; mesmo assim um temporario orfao
    // de um processo morto (crash entre o `create_new` e o `rename`) pode
    // ocupar o nome se o pid for reciclado. `create_new` recusado so prova que
    // o caminho existe — tenta o proximo nome em vez de desistir, e nunca
    // apaga o que nao criou.
    let mut tentativa = 0;
    let tmp = loop {
        let tmp = nome_tmp(
            config_dir,
            nanos,
            SEQUENCIA_TMP.fetch_add(1, Ordering::Relaxed),
        );
        let aberto = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp);
        match aberto {
            Ok(mut f) => {
                // Daqui em diante o temporario e nosso: erro o apaga.
                let escrito = f.write_all(&bytes).and_then(|()| f.sync_all());
                drop(f);
                if let Err(e) = escrito {
                    let _ = std::fs::remove_file(&tmp);
                    return Err(e.into());
                }
                break tmp;
            }
            Err(e)
                if e.kind() == std::io::ErrorKind::AlreadyExists && tentativa < TENTATIVAS_TMP =>
            {
                tentativa += 1;
            }
            Err(e) => return Err(e.into()),
        }
    };
    if let Err(e) = std::fs::rename(&tmp, &destino) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.into());
    }
    // Best-effort: torna o rename duravel em queda de energia (Unix). Falhar
    // aqui nao desfaz a troca, que ja aconteceu.
    #[cfg(unix)]
    if let Ok(dir) = std::fs::File::open(config_dir) {
        let _ = dir.sync_all();
    }
    Ok(())
}

/// Le o checkpoint de `config_dir`. `Ok(None)` quando ainda nao existe
/// (primeira execucao). Arquivo ilegivel, com campo desconhecido ou de outra
/// versao e erro — a casca decide recomecar, nunca adivinha o conteudo.
pub fn ler_checkpoint(config_dir: &Path) -> Result<Option<CheckpointSetup>, ErroCheckpoint> {
    let bytes = match std::fs::read(arquivo_checkpoint(config_dir)) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let cp: CheckpointSetup = serde_json::from_slice(&bytes)?;
    if cp.versao != VERSAO_CHECKPOINT {
        return Err(ErroCheckpoint::VersaoIncompativel {
            encontrada: cp.versao,
        });
    }
    Ok(Some(cp))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Leva uma etapa de nao iniciada a validada.
    fn validar(s: &mut Setup, e: Etapa) {
        s.iniciar(e).unwrap();
        s.validar(e).unwrap();
    }

    /// Jornada completa com canal externo validado.
    fn pronto() -> Setup {
        let mut s = Setup::novo(Intencao::Instalar);
        for e in Etapa::TODAS {
            validar(&mut s, e);
        }
        s
    }

    #[test]
    fn todas_e_topologica_e_sem_repeticao() {
        for (i, e) in Etapa::TODAS.iter().enumerate() {
            for d in e.dependencias() {
                let pos = Etapa::TODAS.iter().position(|x| x == d).unwrap();
                assert!(pos < i, "{d:?} tem de vir antes de {e:?}");
            }
            assert_eq!(Etapa::TODAS.iter().filter(|x| *x == e).count(), 1);
        }
    }

    #[test]
    fn dependentes_sao_transitivos() {
        assert_eq!(
            Etapa::Destino.dependentes(),
            vec![
                Etapa::Preparacao,
                Etapa::Inteligencia,
                Etapa::Identidade,
                Etapa::Canal,
                Etapa::TesteConversa,
            ]
        );
        assert_eq!(
            Etapa::Inteligencia.dependentes(),
            vec![Etapa::TesteConversa]
        );
        assert!(Etapa::Idioma.dependentes().is_empty());
        assert!(Etapa::TesteConversa.dependentes().is_empty());
    }

    #[test]
    fn novo_comeca_tudo_nao_iniciado_e_incompleto() {
        let s = Setup::novo(Intencao::Atualizar);
        assert_eq!(s.intencao(), Intencao::Atualizar);
        for e in Etapa::TODAS {
            assert_eq!(s.estado(e), EstadoEtapa::NaoIniciado);
        }
        assert_eq!(s.estado_global(), EstadoGlobal::Incompleto);
        assert!(!s.concluido());
    }

    #[test]
    fn etapa_nao_comeca_com_dependencia_pendente() {
        let mut s = Setup::novo(Intencao::Instalar);
        assert_eq!(
            s.iniciar(Etapa::Preparacao),
            Err(ErroTransicao::DependenciasPendentes {
                etapa: Etapa::Preparacao,
                pendentes: vec![Etapa::Destino],
            })
        );
        // Dependencia em curso tambem nao satisfaz.
        s.iniciar(Etapa::Destino).unwrap();
        assert!(s.iniciar(Etapa::Preparacao).is_err());
        s.validar(Etapa::Destino).unwrap();
        s.iniciar(Etapa::Preparacao).unwrap();
        assert_eq!(s.estado(Etapa::Preparacao), EstadoEtapa::EmAndamento);
    }

    #[test]
    fn ciclo_aguardando_acao() {
        let mut s = Setup::novo(Intencao::Instalar);
        validar(&mut s, Etapa::Destino);
        validar(&mut s, Etapa::Preparacao);
        s.iniciar(Etapa::Canal).unwrap();
        s.aguardar_acao(Etapa::Canal).unwrap();
        assert_eq!(s.estado(Etapa::Canal), EstadoEtapa::AguardandoAcao);
        // Nao se espera duas vezes.
        assert!(s.aguardar_acao(Etapa::Canal).is_err());
        s.acao_recebida(Etapa::Canal).unwrap();
        s.aguardar_acao(Etapa::Canal).unwrap();
        // O evento que conclui pode chegar enquanto ainda se espera (QR lido).
        s.validar(Etapa::Canal).unwrap();
        assert_eq!(s.estado(Etapa::Canal), EstadoEtapa::Validado);
    }

    #[test]
    fn falha_e_cancelamento_so_com_operacao_em_curso_e_permitem_recomecar() {
        let mut s = Setup::novo(Intencao::Instalar);
        assert!(s.falhar(Etapa::Destino).is_err());
        assert!(s.cancelar(Etapa::Destino).is_err());
        assert!(s.validar(Etapa::Destino).is_err());

        s.iniciar(Etapa::Destino).unwrap();
        s.falhar(Etapa::Destino).unwrap();
        assert_eq!(s.estado_global(), EstadoGlobal::PrecisaCorrecao);
        s.iniciar(Etapa::Destino).unwrap();
        s.cancelar(Etapa::Destino).unwrap();
        assert_eq!(s.estado(Etapa::Destino), EstadoEtapa::Cancelado);
        // Cancelar nao e falha.
        assert_eq!(s.estado_global(), EstadoGlobal::Incompleto);
        s.iniciar(Etapa::Destino).unwrap();
        s.validar(Etapa::Destino).unwrap();
    }

    #[test]
    fn validada_nao_recomeca_sem_reabrir() {
        let mut s = Setup::novo(Intencao::Instalar);
        validar(&mut s, Etapa::Idioma);
        assert_eq!(
            s.iniciar(Etapa::Idioma),
            Err(ErroTransicao::EstadoInvalido {
                etapa: Etapa::Idioma,
                estado: EstadoEtapa::Validado,
            })
        );
        assert_eq!(s.reabrir(Etapa::Idioma), vec![Etapa::Idioma]);
        s.iniciar(Etapa::Idioma).unwrap();
    }

    #[test]
    fn so_pronto_conclui_e_exige_teste_de_conversa() {
        let mut s = Setup::novo(Intencao::Instalar);
        for e in Etapa::TODAS {
            if e != Etapa::TesteConversa {
                validar(&mut s, e);
            }
        }
        // Provedor e canal validados nao bastam (QR lido / health verde).
        assert_eq!(
            s.concluir(),
            Err(ErroTransicao::NaoPronto {
                estado: EstadoGlobal::Incompleto,
                pendentes: vec![Etapa::TesteConversa],
            })
        );
        assert!(!s.concluido());
        validar(&mut s, Etapa::TesteConversa);
        assert_eq!(s.estado_global(), EstadoGlobal::Pronto);
        s.concluir().unwrap();
        assert!(s.concluido());
    }

    #[test]
    fn falha_bloqueia_conclusao_com_precisa_de_correcao() {
        let mut s = pronto();
        s.reabrir(Etapa::TesteConversa);
        s.iniciar(Etapa::TesteConversa).unwrap();
        s.falhar(Etapa::TesteConversa).unwrap();
        assert_eq!(
            s.concluir(),
            Err(ErroTransicao::NaoPronto {
                estado: EstadoGlobal::PrecisaCorrecao,
                pendentes: vec![Etapa::TesteConversa],
            })
        );
    }

    #[test]
    fn canal_externo_pode_ser_pulado_e_o_resto_nao() {
        let mut s = Setup::novo(Intencao::Instalar);
        for e in Etapa::TODAS {
            if e != Etapa::Canal {
                assert_eq!(s.pular(e), Err(ErroTransicao::NaoOpcional(e)));
            }
        }
        s.pular(Etapa::Canal).unwrap();
        assert_eq!(s.estado(Etapa::Canal), EstadoEtapa::NaoSelecionado);
        for e in Etapa::TODAS {
            if e != Etapa::Canal {
                validar(&mut s, e);
            }
        }
        // Chat do app sozinho: pronto.
        assert_eq!(s.estado_global(), EstadoGlobal::Pronto);
        s.concluir().unwrap();
    }

    #[test]
    fn pular_com_operacao_em_curso_e_recusado() {
        let mut s = Setup::novo(Intencao::Instalar);
        validar(&mut s, Etapa::Destino);
        validar(&mut s, Etapa::Preparacao);
        s.iniciar(Etapa::Canal).unwrap();
        s.aguardar_acao(Etapa::Canal).unwrap();
        assert!(s.pular(Etapa::Canal).is_err());
        s.cancelar(Etapa::Canal).unwrap();
        s.pular(Etapa::Canal).unwrap();
    }

    #[test]
    fn pular_canal_validado_derruba_o_teste() {
        let mut s = pronto();
        s.concluir().unwrap();
        s.pular(Etapa::Canal).unwrap();
        assert_eq!(s.estado(Etapa::TesteConversa), EstadoEtapa::NaoIniciado);
        assert!(!s.concluido());
    }

    #[test]
    fn escolher_canal_depois_de_pular_derruba_o_teste() {
        let mut s = Setup::novo(Intencao::Instalar);
        s.pular(Etapa::Canal).unwrap();
        for e in Etapa::TODAS {
            if e != Etapa::Canal {
                validar(&mut s, e);
            }
        }
        s.concluir().unwrap();
        s.iniciar(Etapa::Canal).unwrap();
        assert_eq!(s.estado(Etapa::TesteConversa), EstadoEtapa::NaoIniciado);
        assert!(!s.concluido());
    }

    #[test]
    fn mudanca_invalida_so_a_evidencia_dependente() {
        let casos: [(Mudanca, &[Etapa]); 7] = [
            (
                Mudanca::Diretorio,
                &[
                    Etapa::Destino,
                    Etapa::Preparacao,
                    Etapa::Inteligencia,
                    Etapa::Identidade,
                    Etapa::Canal,
                    Etapa::TesteConversa,
                ],
            ),
            (
                Mudanca::Provedor,
                &[Etapa::Inteligencia, Etapa::TesteConversa],
            ),
            (
                Mudanca::Modelo,
                &[Etapa::Inteligencia, Etapa::TesteConversa],
            ),
            (
                Mudanca::CredencialDoProvedor,
                &[Etapa::Inteligencia, Etapa::TesteConversa],
            ),
            (
                Mudanca::Identidade,
                &[Etapa::Identidade, Etapa::TesteConversa],
            ),
            (Mudanca::Canal, &[Etapa::Canal, Etapa::TesteConversa]),
            (
                Mudanca::CredencialDoCanal,
                &[Etapa::Canal, Etapa::TesteConversa],
            ),
        ];
        for (mudanca, esperadas) in casos {
            let mut s = pronto();
            s.concluir().unwrap();
            let reabertas = s.invalidar(mudanca);
            assert_eq!(reabertas, esperadas, "{mudanca:?}");
            assert!(!s.concluido(), "{mudanca:?} tem de derrubar o concluido");
            for e in Etapa::TODAS {
                let esperado = if esperadas.contains(&e) {
                    EstadoEtapa::NaoIniciado
                } else {
                    EstadoEtapa::Validado
                };
                assert_eq!(s.estado(e), esperado, "{mudanca:?} / {e:?}");
            }
        }
    }

    #[test]
    fn mudanca_a_montante_preserva_canal_pulado() {
        let mut s = Setup::novo(Intencao::Instalar);
        s.pular(Etapa::Canal).unwrap();
        for e in Etapa::TODAS {
            if e != Etapa::Canal {
                validar(&mut s, e);
            }
        }
        s.invalidar(Mudanca::Diretorio);
        assert_eq!(s.estado(Etapa::Canal), EstadoEtapa::NaoSelecionado);
        assert_eq!(s.estado(Etapa::Preparacao), EstadoEtapa::NaoIniciado);
    }

    #[test]
    fn reabrir_derruba_operacao_dependente_em_curso() {
        let mut s = Setup::novo(Intencao::Instalar);
        validar(&mut s, Etapa::Destino);
        validar(&mut s, Etapa::Preparacao);
        s.iniciar(Etapa::Inteligencia).unwrap();
        s.aguardar_acao(Etapa::Inteligencia).unwrap();
        let reabertas = s.invalidar(Mudanca::Diretorio);
        assert!(reabertas.contains(&Etapa::Inteligencia));
        assert_eq!(s.estado(Etapa::Inteligencia), EstadoEtapa::NaoIniciado);
    }

    #[test]
    fn checkpoint_roundtrip_preserva_estado() {
        let mut s = pronto();
        s.concluir().unwrap();
        let cp = s.checkpoint();
        assert_eq!(cp.versao, VERSAO_CHECKPOINT);
        let json = serde_json::to_string(&cp).unwrap();
        let volta: CheckpointSetup = serde_json::from_str(&json).unwrap();
        assert_eq!(Setup::retomar(volta).unwrap(), s);
    }

    #[test]
    fn checkpoint_so_tem_campos_conhecidos_e_recusa_extra() {
        let json = serde_json::to_value(pronto().checkpoint()).unwrap();
        let mut chaves: Vec<_> = json.as_object().unwrap().keys().cloned().collect();
        chaves.sort();
        assert_eq!(chaves, ["concluido", "etapas", "intencao", "versao"]);

        let mut com_segredo = json.clone();
        com_segredo["api_key"] = serde_json::json!("sk-nao-pode");
        assert!(serde_json::from_value::<CheckpointSetup>(com_segredo).is_err());

        // Estado desconhecido tambem e recusado.
        let mut estado_novo = json;
        estado_novo["etapas"]["canal"] = serde_json::json!("talvez");
        assert!(serde_json::from_value::<CheckpointSetup>(estado_novo).is_err());
    }

    #[test]
    fn retomar_recusa_outra_versao() {
        let mut cp = pronto().checkpoint();
        cp.versao = VERSAO_CHECKPOINT + 1;
        assert!(matches!(
            Setup::retomar(cp),
            Err(ErroCheckpoint::VersaoIncompativel { .. })
        ));
    }

    #[test]
    fn retomar_depois_de_crash_em_cada_ponto_da_jornada() {
        // Para cada etapa, um crash com ela em andamento ou esperando acao:
        // a retomada a devolve a nao iniciada e preserva o que ja foi feito.
        for (i, etapa) in Etapa::TODAS.iter().copied().enumerate() {
            for aguardando in [false, true] {
                let mut s = Setup::novo(Intencao::Instalar);
                for anterior in &Etapa::TODAS[..i] {
                    validar(&mut s, *anterior);
                }
                s.iniciar(etapa).unwrap();
                if aguardando {
                    s.aguardar_acao(etapa).unwrap();
                }
                let r = Setup::retomar(s.checkpoint()).unwrap();
                assert_eq!(r.estado(etapa), EstadoEtapa::NaoIniciado, "{etapa:?}");
                for anterior in &Etapa::TODAS[..i] {
                    assert_eq!(r.estado(*anterior), EstadoEtapa::Validado);
                }
                assert!(!r.concluido());
                // E da para seguir de onde parou.
                let mut r = r;
                r.iniciar(etapa).unwrap();
            }
        }
    }

    #[test]
    fn retomar_nao_confia_em_checkpoint_inconsistente() {
        let mut cp = Setup::novo(Intencao::Reparar).checkpoint();
        // Editado a mao: teste validado e concluido, sem nada antes.
        cp.etapas
            .insert(Etapa::TesteConversa, EstadoEtapa::Validado);
        cp.etapas
            .insert(Etapa::Identidade, EstadoEtapa::NaoSelecionado);
        cp.etapas.remove(&Etapa::Idioma);
        cp.concluido = true;
        let r = Setup::retomar(cp).unwrap();
        assert_eq!(r.estado(Etapa::TesteConversa), EstadoEtapa::NaoIniciado);
        assert_eq!(r.estado(Etapa::Identidade), EstadoEtapa::NaoIniciado);
        assert_eq!(r.estado(Etapa::Idioma), EstadoEtapa::NaoIniciado);
        assert!(!r.concluido());
        assert_eq!(r.intencao(), Intencao::Reparar);
    }

    #[test]
    fn retomar_mantem_canal_pulado_mesmo_com_dependencia_reaberta() {
        let mut cp = Setup::novo(Intencao::Instalar).checkpoint();
        cp.etapas.insert(Etapa::Canal, EstadoEtapa::NaoSelecionado);
        let r = Setup::retomar(cp).unwrap();
        assert_eq!(r.estado(Etapa::Canal), EstadoEtapa::NaoSelecionado);
    }

    #[test]
    fn gravar_e_ler_checkpoint_no_disco() {
        let dir = tempfile::tempdir().unwrap();
        assert!(ler_checkpoint(dir.path()).unwrap().is_none());

        let mut s = Setup::novo(Intencao::Instalar);
        validar(&mut s, Etapa::Idioma);
        gravar_checkpoint(dir.path(), &s.checkpoint()).unwrap();
        let lido = ler_checkpoint(dir.path()).unwrap().unwrap();
        assert_eq!(Setup::retomar(lido).unwrap(), s);

        // Sobrescreve; nenhum temporario fica para tras.
        validar(&mut s, Etapa::Destino);
        gravar_checkpoint(dir.path(), &s.checkpoint()).unwrap();
        let lido = ler_checkpoint(dir.path()).unwrap().unwrap();
        assert_eq!(lido.etapas[&Etapa::Destino], EstadoEtapa::Validado);
        let nomes: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(nomes, [ARQUIVO_CHECKPOINT]);
    }

    #[test]
    fn ler_checkpoint_corrompido_ou_de_outra_versao_e_erro() {
        let dir = tempfile::tempdir().unwrap();
        let arq = arquivo_checkpoint(dir.path());
        std::fs::write(&arq, b"{\"versao\":1,").unwrap();
        assert!(matches!(
            ler_checkpoint(dir.path()),
            Err(ErroCheckpoint::Formato(_))
        ));

        let mut cp = Setup::novo(Intencao::Instalar).checkpoint();
        cp.versao = 99;
        std::fs::write(&arq, serde_json::to_vec(&cp).unwrap()).unwrap();
        assert!(matches!(
            ler_checkpoint(dir.path()),
            Err(ErroCheckpoint::VersaoIncompativel { encontrada: 99 })
        ));
    }

    #[test]
    fn falha_na_gravacao_preserva_checkpoint_anterior() {
        let dir = tempfile::tempdir().unwrap();
        let s = Setup::novo(Intencao::Instalar);
        gravar_checkpoint(dir.path(), &s.checkpoint()).unwrap();
        // Diretorio inexistente: a gravacao falha sem tocar no checkpoint
        // que ja existe em outro lugar, e sem deixar lixo.
        let ausente = dir.path().join("nao-existe");
        assert!(matches!(
            gravar_checkpoint(&ausente, &s.checkpoint()),
            Err(ErroCheckpoint::Io(_))
        ));
        assert!(ler_checkpoint(dir.path()).unwrap().is_some());
    }

    #[test]
    fn pular_de_novo_nao_derruba_o_concluido() {
        let mut s = Setup::novo(Intencao::Instalar);
        s.pular(Etapa::Canal).unwrap();
        for e in Etapa::TODAS {
            if e != Etapa::Canal {
                validar(&mut s, e);
            }
        }
        s.concluir().unwrap();
        s.pular(Etapa::Canal).unwrap();
        assert!(s.concluido());
        assert_eq!(s.estado(Etapa::TesteConversa), EstadoEtapa::Validado);
    }

    #[test]
    fn retomar_reabre_falha_ou_cancelamento_sem_dependencia() {
        for lido in [EstadoEtapa::Falhou, EstadoEtapa::Cancelado] {
            let mut cp = Setup::novo(Intencao::Instalar).checkpoint();
            cp.etapas.insert(Etapa::Preparacao, lido);
            let mut r = Setup::retomar(cp).unwrap();
            assert_eq!(r.estado(Etapa::Preparacao), EstadoEtapa::NaoIniciado);
            assert_eq!(r.estado_global(), EstadoGlobal::Incompleto);
            validar(&mut r, Etapa::Destino);
            r.iniciar(Etapa::Preparacao).unwrap();
        }
    }

    #[test]
    fn temporario_orfao_nao_trava_a_gravacao() {
        let dir = tempfile::tempdir().unwrap();
        // Orfaos de um processo morto com o mesmo pid ocupam os proximos
        // nomes que esta gravacao tentaria; ela tem de pular para o seguinte.
        let nanos = 42;
        let base = SEQUENCIA_TMP.load(Ordering::Relaxed);
        let orfaos: Vec<_> = (base..base + 4)
            .map(|seq| nome_tmp(dir.path(), nanos, seq))
            .collect();
        for o in &orfaos {
            std::fs::write(o, b"lixo").unwrap();
        }
        let s = Setup::novo(Intencao::Instalar);
        gravar_checkpoint_com(dir.path(), &s.checkpoint(), nanos).unwrap();
        assert!(ler_checkpoint(dir.path()).unwrap().is_some());
        // Os orfaos alheios nao sao apagados: nao fomos nos que os criamos.
        for o in &orfaos {
            assert!(o.exists());
        }
    }

    #[test]
    fn arquivo_checkpoint_junta_o_nome() {
        assert_eq!(
            arquivo_checkpoint(Path::new("cfg")),
            Path::new("cfg").join(ARQUIVO_CHECKPOINT)
        );
    }
}
