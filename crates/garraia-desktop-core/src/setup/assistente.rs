//! Assistente visual do **Garra Setup** (#2086, S03): trilha de etapas,
//! textos de interface e preservacao das escolhas ao navegar.
//!
//! # O que este modulo resolve
//!
//! A maquina de estados do [`Setup`] decide *o que* foi validado; este modulo
//! decide *o que a pessoa ve e em que ordem percorre*. Ele existe para
//! que a casca Tauri nao reinvente a jornada em JavaScript:
//!
//! 1. **Trilha derivada do estado real.** [`Assistente::etapas`] mostra as
//!    etapas na ordem topologica, escondendo a etapa deliberadamente pulada
//!    ([`EstadoEtapa::NaoSelecionado`]) sem apagar a decisao — a variante
//!    [`Assistente::novo_com_trilha_completa`] a reapresenta para quem quiser
//!    reabrir.
//! 2. **Navegacao sem perda.** Voltar e avancar movem o indice apenas; as
//!    [`Escolhas`] preenchidas continuam as mesmas. Mudar uma escolha passa
//!    por [`Assistente::atualizar_escolhas`], que invalida so as etapas
//!    dependentes na maquina e reposiciona a trilha.
//! 3. **Textos em EN, PT-BR, ES e FR com paridade garantida pelo compilador.**
//!    [`Textos`] e uma struct, nao um mapa: um idioma novo so compila quando
//!    todas as chaves existem, e nao ha chave faltando em tempo de execucao.
//!
//! # Limites
//!
//! Nada aqui desenha HTML, toca disco ou decide evidencia: a conclusao continua
//! sendo [`Setup::concluir`]. Testes de DOM e teclado pertencem ao job
//! Desktop; este modulo e a parte pura e testavel sem Tauri.

use super::{Escolhas, EstadoEtapa, Etapa, Mudanca, Setup};
use crate::onboarding::Idioma;

/// Rótulos de interface de um idioma.
///
/// Struct (nao mapa) de proposito: idioma novo sem uma das chaves nao compila.
#[derive(Debug, Clone, Copy)]
pub struct Textos {
    /// Nome do produto, exibido no titulo.
    pub app: &'static str,
    /// Titulo de cada etapa, na ordem de [`Etapa::TODAS`].
    pub passo: [&'static str; Etapa::TODAS.len()],
    /// Rotulo do botao de voltar.
    pub voltar: &'static str,
    /// Rotulo do botao de avancar.
    pub avancar: &'static str,
    /// Rotulo do botao de revisar/aplicar a configuracao.
    pub aplicar: &'static str,
    /// Titulo do resumo antes de aplicar.
    pub resumo: &'static str,
    /// Rotulo do botao de conclusao.
    pub concluir: &'static str,
    /// Marca de etapa opcional que o usuario decidiu nao configurar.
    pub nao_se_aplica: &'static str,
}

const EN: Textos = Textos {
    app: "Garra",
    passo: [
        "Language",
        "Install or update location",
        "System preparation",
        "Intelligence",
        "Name and prompt",
        "Channel",
        "Conversation test",
    ],
    voltar: "Back",
    avancar: "Next",
    aplicar: "Apply",
    resumo: "Review",
    concluir: "Finish",
    nao_se_aplica: "Not selected",
};

const PT_BR: Textos = Textos {
    app: "Garra",
    passo: [
        "Idioma",
        "Instalação ou atualização e destino",
        "Preparação do sistema",
        "Inteligência",
        "Nome e prompt",
        "Canal",
        "Teste de conversa",
    ],
    voltar: "Voltar",
    avancar: "Avançar",
    aplicar: "Aplicar",
    resumo: "Revisar",
    concluir: "Concluir",
    nao_se_aplica: "Não selecionado",
};

const ES: Textos = Textos {
    app: "Garra",
    passo: [
        "Idioma",
        "Instalación o actualización y destino",
        "Preparación del sistema",
        "Inteligencia",
        "Nombre y prompt",
        "Canal",
        "Prueba de conversación",
    ],
    voltar: "Atrás",
    avancar: "Continuar",
    aplicar: "Aplicar",
    resumo: "Revisar",
    concluir: "Finalizar",
    nao_se_aplica: "No seleccionado",
};

const FR: Textos = Textos {
    app: "Garra",
    passo: [
        "Langue",
        "Installation ou mise à jour et destination",
        "Préparation du système",
        "Intelligence",
        "Nom et prompt",
        "Canal",
        "Test de conversation",
    ],
    voltar: "Retour",
    avancar: "Suivant",
    aplicar: "Appliquer",
    resumo: "Vérifier",
    concluir: "Terminer",
    nao_se_aplica: "Non sélectionné",
};

impl Idioma {
    /// Rótulos deste idioma.
    pub fn textos(self) -> &'static Textos {
        match self {
            Idioma::En => &EN,
            Idioma::PtBr => &PT_BR,
            Idioma::Es => &ES,
            Idioma::Fr => &FR,
        }
    }
}

/// Situacao de cada etapa para o resumo final.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resumo {
    /// Etapas com evidencia valida (ou deliberadamente puladas).
    pub concluidas: Vec<Etapa>,
    /// Etapas que ainda faltam, na ordem da trilha.
    pub pendentes: Vec<Etapa>,
}

impl Resumo {
    /// Tudo pronto para a tela de conclusao?
    pub fn completo(&self) -> bool {
        self.pendentes.is_empty()
    }
}

/// Navegacao da jornada sobre um [`Setup`] e um conjunto de [`Escolhas`].
#[derive(Debug, Clone)]
pub struct Assistente {
    /// O idioma da tela mora **so** em `escolhas.idioma`: um segundo campo
    /// deixaria os rotulos num idioma e o arquivo gravado em outro.
    escolhas: Escolhas,
    setup: Setup,
    /// Mostra a etapa de canal mesmo quando foi deliberadamente pulada.
    trilha_completa: bool,
    indice: usize,
}

impl Assistente {
    /// Posiciona a trilha na primeira etapa ainda pendente.
    ///
    /// A ordem de leitura e a topologica ([`Etapa::TODAS`]). A etapa de canal
    /// pulada sai da trilha; se todas estiverem satisfeitas, o cursor fica na
    /// ultima etapa (revisao do teste de conversa).
    ///
    /// `idioma` e o idioma em que a tela esta agora e passa a ser o das
    /// escolhas (ver [`Assistente::definir_idioma`]).
    pub fn novo(idioma: Idioma, mut escolhas: Escolhas, setup: Setup) -> Self {
        escolhas.idioma = idioma;
        let mut a = Self {
            escolhas,
            setup,
            trilha_completa: false,
            indice: 0,
        };
        a.posicionar_na_primeira_pendente();
        a
    }

    /// Igual a [`Assistente::novo`], mas mantendo na trilha as etapas
    /// deliberadamente puladas (para a tela oferecer reabri-las).
    pub fn novo_com_trilha_completa(idioma: Idioma, mut escolhas: Escolhas, setup: Setup) -> Self {
        escolhas.idioma = idioma;
        let mut a = Self {
            escolhas,
            setup,
            trilha_completa: true,
            indice: 0,
        };
        a.posicionar_na_primeira_pendente();
        a
    }

    /// Idioma atual dos rotulos.
    pub fn idioma(&self) -> Idioma {
        self.escolhas.idioma
    }

    /// Troca o idioma da interface. Nao invalida evidencia nenhuma.
    pub fn definir_idioma(&mut self, idioma: Idioma) {
        self.escolhas.idioma = idioma;
    }

    /// Escolhas preenchidas ate agora.
    pub fn escolhas(&self) -> &Escolhas {
        &self.escolhas
    }

    /// A maquina de estados por tras da trilha.
    pub fn setup(&self) -> &Setup {
        &self.setup
    }

    /// Etapas desta trilha, em ordem topologica.
    pub fn etapas(&self) -> Vec<Etapa> {
        Etapa::TODAS
            .iter()
            .copied()
            .filter(|e| {
                self.trilha_completa || self.setup.estado(*e) != EstadoEtapa::NaoSelecionado
            })
            .collect()
    }

    /// Posicao atual dentro de [`Assistente::etapas`].
    pub fn indice(&self) -> usize {
        self.indice
    }

    /// Etapa em foco, se a trilha nao estiver vazia.
    pub fn atual(&self) -> Option<Etapa> {
        self.etapas().get(self.indice).copied()
    }

    /// Avanca uma etapa. `None` no fim da trilha.
    pub fn avancar(&mut self) -> Option<Etapa> {
        let n = self.etapas().len();
        if n == 0 || self.indice + 1 >= n {
            self.indice = n.saturating_sub(1);
            return None;
        }
        self.indice += 1;
        self.atual()
    }

    /// Volta uma etapa. `None` no inicio da trilha.
    pub fn voltar(&mut self) -> Option<Etapa> {
        if self.indice == 0 {
            return None;
        }
        self.indice -= 1;
        self.atual()
    }

    /// Titulo localizado da etapa (independe da trilha).
    pub fn rotulo(&self, etapa: Etapa) -> &'static str {
        // `match` total e indices constantes: etapa nova sem titulo, ou
        // indice fora do catalogo, nao compila — em vez de panicar na tela.
        let passo = &self.idioma().textos().passo;
        match etapa {
            Etapa::Idioma => passo[0],
            Etapa::Destino => passo[1],
            Etapa::Preparacao => passo[2],
            Etapa::Inteligencia => passo[3],
            Etapa::Identidade => passo[4],
            Etapa::Canal => passo[5],
            Etapa::TesteConversa => passo[6],
        }
    }

    /// Rotulos deste assistente.
    pub fn textos(&self) -> &'static Textos {
        self.idioma().textos()
    }

    /// Resumo por estado real da maquina, na ordem da trilha.
    pub fn resumo(&self) -> Resumo {
        let (mut concluidas, mut pendentes) = (Vec::new(), Vec::new());
        for e in self.etapas() {
            if self.setup.estado(e).satisfaz() {
                concluidas.push(e);
            } else {
                pendentes.push(e);
            }
        }
        Resumo {
            concluidas,
            pendentes,
        }
    }

    /// A maquina ja registrou a conclusao (aceite final S09)?
    pub fn concluido(&self) -> bool {
        self.setup.concluido()
    }

    /// Aplica escolhas novas ao contrato e a maquina.
    ///
    /// Devolve as etapas reabertas, em ordem topologica e sem repeticao. A
    /// trilha e reposicionada na primeira pendente — mudar a identidade, por
    /// exemplo, nunca obriga a refazer a instalacao.
    pub fn atualizar_escolhas(&mut self, novas: Escolhas) -> Vec<Etapa> {
        let mut mudancas = Vec::new();
        if novas.destino != self.escolhas.destino {
            mudancas.push(Mudanca::Diretorio);
        }
        if novas.backend != self.escolhas.backend {
            mudancas.push(Mudanca::Provedor);
        }
        if novas.identidade != self.escolhas.identidade {
            mudancas.push(Mudanca::Identidade);
        }
        if novas.canal != self.escolhas.canal {
            mudancas.push(Mudanca::Canal);
        }
        // Credencial que some (ou aparece) derruba a evidencia de quem a
        // usou: sem isso a tela ofereceria "concluir" sem credencial.
        if novas.credencial_provedor != self.escolhas.credencial_provedor {
            mudancas.push(Mudanca::CredencialDoProvedor);
        }
        if novas.credencial_canal != self.escolhas.credencial_canal {
            mudancas.push(Mudanca::CredencialDoCanal);
        }
        // Idioma de interface nao invalida evidencia (ver `Mudanca`); ele
        // acompanha as escolhas novas, que sao a unica fonte do idioma.

        self.escolhas = novas;
        let mut reabertas = Vec::new();
        for m in mudancas {
            for e in self.setup.invalidar(m) {
                if !reabertas.contains(&e) {
                    reabertas.push(e);
                }
            }
        }
        reabertas.sort();
        self.posicionar_na_primeira_pendente();
        reabertas
    }

    /// Move o cursor para a primeira etapa nao satisfeita (ou a ultima).
    fn posicionar_na_primeira_pendente(&mut self) {
        let etapas = self.etapas();
        if etapas.is_empty() {
            self.indice = 0;
            return;
        }
        self.indice = etapas
            .iter()
            .position(|e| !self.setup.estado(*e).satisfaz())
            .unwrap_or(etapas.len() - 1);
    }
}
