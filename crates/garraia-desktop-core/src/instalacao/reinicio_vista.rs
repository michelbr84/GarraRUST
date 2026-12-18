//! Vista da retomada depois do restart (#2085, S02).
//!
//! [`super::reinicio::decidir`] escolhe **uma** ação por caso, mas a tela não
//! consome enums com `Debug`: precisa de código estável, texto curto, o motivo
//! da recusa e a resposta a duas perguntas que mudam o desenho do botão:
//!
//! * a retomada terminou? (`terminal`) — só a confirmação encerra a jornada;
//! * o passo é da própria tela ou exige o dono? (`exige_usuario`) — reiniciar
//!   o próprio serviço e iniciar serviço parado são passos automáticos;
//!   corrigir registro e corrigir instância mexem em estado que a tela não
//!   pode reescrever nem em processo alheio, então pedem decisão humana.
//!
//! # Somente leitura
//!
//! Nada aqui toca disco, processo ou rede: esperado e observado entram como
//! dados e a decisão é a mesma [`super::reinicio::decidir`] que a casca usa —
//! a vista não decide por conta própria nem suaviza recusa em sucesso.
//!
//! # Motivo em nome estável
//!
//! O `recusa` expõe um código (`sem_resposta`, `versao_divergente`, …) para a
//! interface traduzir; o texto da recusa vai em `detalhe`. Inventar código
//! novo em cada tela faria duas telas explicarem o mesmo caso de formas
//! diferentes.

use serde::{Deserialize, Serialize};

use super::conferencia_execucao::{Esperado, Observado, Recusa};
use super::reinicio::{Acao, decidir};

/// Ação que a tela deve executar, em nome estável.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AcaoVista {
    /// Versão e instância confirmadas: a atualização terminou.
    Concluida,
    /// O processo não relatou nada: iniciar o serviço e conferir de novo.
    IniciarServico,
    /// Fato relatado pela metade: reler o processo vivo.
    LerProcessoVivo,
    /// Binário já trocado com processo antigo no ar: reiniciar.
    Reiniciar,
    /// Registro da transação não descreve o disco: corrigir o registro.
    CorrigirRegistro,
    /// Outra instalação respondendo: confirmar qual deve rodar.
    CorrigirInstancia,
}

impl AcaoVista {
    /// Código estável para a tela.
    pub fn codigo(self) -> &'static str {
        match self {
            AcaoVista::Concluida => "concluida",
            AcaoVista::IniciarServico => "iniciar_servico",
            AcaoVista::LerProcessoVivo => "ler_processo_vivo",
            AcaoVista::Reiniciar => "reiniciar",
            AcaoVista::CorrigirRegistro => "corrigir_registro",
            AcaoVista::CorrigirInstancia => "corrigir_instancia",
        }
    }

    /// Texto curto em português para o botão/título da tela.
    pub fn titulo(self) -> &'static str {
        match self {
            AcaoVista::Concluida => "atualizacao concluida",
            AcaoVista::IniciarServico => "iniciar o servico",
            AcaoVista::LerProcessoVivo => "ler o processo vivo",
            AcaoVista::Reiniciar => "reiniciar o servico",
            AcaoVista::CorrigirRegistro => "corrigir o registro da atualizacao",
            AcaoVista::CorrigirInstancia => "confirmar qual instalacao deve rodar",
        }
    }

    /// A tela pode executar sem perguntar ao dono: iniciar, reler e reiniciar
    /// o próprio serviço. Corrigir registro/instância exige decisão humana.
    pub fn e_passo_automatico(self) -> bool {
        matches!(
            self,
            AcaoVista::IniciarServico | AcaoVista::LerProcessoVivo | AcaoVista::Reiniciar
        )
    }
}

/// Código estável do motivo da recusa.
fn codigo_da_recusa(recusa: &Recusa) -> &'static str {
    match recusa {
        Recusa::EsperadoInvalido => "esperado_invalido",
        Recusa::SemResposta => "sem_resposta",
        Recusa::VersaoNaoRelatada => "versao_nao_relatada",
        Recusa::IdentidadeNaoRelatada => "identidade_nao_relatada",
        Recusa::VersaoDivergente { .. } => "versao_divergente",
        Recusa::InstanciaDivergente { .. } => "instancia_divergente",
    }
}

/// Contrato que a tela consome para desenhar a retomada.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Vista {
    /// Passo único a executar.
    pub acao: AcaoVista,
    /// Código estável do motivo, ausente quando a instância foi confirmada.
    pub recusa: Option<String>,
    /// Título curto para a tela.
    pub titulo: String,
    /// Texto do motivo (mensagem da recusa) ou a confirmação.
    pub detalhe: String,
    /// A jornada terminou (só a confirmação é terminal).
    pub terminal: bool,
    /// O passo exige decisão do dono, não da tela.
    pub exige_usuario: bool,
}

/// Monta a vista a partir dos mesmos dados que a casca entrega a
/// [`super::reinicio::decidir`].
pub fn vista(esperado: &Esperado, observado: &Observado, versao_anterior: Option<&str>) -> Vista {
    let decisao = decidir(esperado, observado, versao_anterior);
    let acao = match decisao.acao {
        Acao::Concluida => AcaoVista::Concluida,
        Acao::IniciarServico => AcaoVista::IniciarServico,
        Acao::LerProcessoVivo => AcaoVista::LerProcessoVivo,
        Acao::Reiniciar => AcaoVista::Reiniciar,
        Acao::CorrigirRegistro => AcaoVista::CorrigirRegistro,
        Acao::CorrigirInstancia => AcaoVista::CorrigirInstancia,
    };
    let (recusa, detalhe) = match &decisao.recusa {
        Some(recusa) => (
            Some(codigo_da_recusa(recusa).to_owned()),
            recusa.to_string(),
        ),
        None => (
            None,
            format!(
                "versao {} e instalacao {} confirmadas",
                esperado.versao.trim(),
                esperado.id.trim()
            ),
        ),
    };
    Vista {
        acao,
        recusa,
        titulo: acao.titulo().to_owned(),
        detalhe,
        terminal: acao == AcaoVista::Concluida,
        exige_usuario: !acao.e_passo_automatico() && acao != AcaoVista::Concluida,
    }
}

#[cfg(test)]
mod testes_internos {
    use super::*;

    #[test]
    fn codigos_das_acoes_sao_unicos() {
        let acoes = [
            AcaoVista::Concluida,
            AcaoVista::IniciarServico,
            AcaoVista::LerProcessoVivo,
            AcaoVista::Reiniciar,
            AcaoVista::CorrigirRegistro,
            AcaoVista::CorrigirInstancia,
        ];
        let mut codigos: Vec<&str> = acoes.iter().map(|a| a.codigo()).collect();
        codigos.sort_unstable();
        codigos.dedup();
        assert_eq!(codigos.len(), acoes.len());
    }
}
