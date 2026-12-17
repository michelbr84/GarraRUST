//! Decisão de rollback do Garra Setup (#2085, S02).
//!
//! O plano ([`super::plano`]) decide o que instalar; este módulo decide se dá
//! para **voltar** depois de uma troca que já rodou. A regra central é a que a
//! issue #2085 exige: rollback nunca restaura apenas um binário incompatível
//! com os dados que a versão nova já migrou.
//!
//! A entrada é factual e vem de quem executa: qual esquema de dados está no
//! disco agora, qual esquema o binário anterior espera, se o binário anterior
//! está disponível e se existe um backup dos dados cujo digest confere com o
//! manifesto. Nada aqui lê disco, executa processo ou pede elevação — a
//! decisão é uma função pura e a casca executa os passos devolvidos.
//!
//! # Três respostas possíveis
//!
//! - [`Rollback::SomenteBinario`] — dados no mesmo esquema do binário anterior:
//!   parar, trocar o binário, validar a versão que subiu. É o rollback barato.
//! - [`Rollback::RestaurarDadosEBinario`] — a versão nova migrou os dados, mas
//!   há backup **verificado**: restaurar os dados primeiro e só então o
//!   binário. A ordem importa: subir o binário anterior sobre dados migrados o
//!   faria falhar na primeira consulta.
//! - [`Rollback::Recusado`] — não há rollback honesto. Sem binário anterior não
//!   há o que restaurar; com dados migrados e sem backup verificado, trocar o
//!   binário quebraria a instalação. Nesse caso a saída é corrig/reinstalar a
//!   versão nova, não fingir um rollback.
//!
//! Um backup presente mas **não verificado** conta como ausente: a flag é
//! explícita em [`PedidoRollback`] justamente para que a casca não transforme
//! "existe uma pasta" em "os dados são restauráveis".

/// Pedido de rollback, montado pela casca a partir do estado observado.
///
/// Todos os campos são fatos medidos, não intenções: `esquema_instalado` é o
/// esquema que o banco/config declaram agora; `esquema_anterior` é o que o
/// binário anterior aceita; `backup_dados_verificado` só é `true` quando o
/// backup existe **e** o digest confere com o manifesto gravado antes da
/// migração.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PedidoRollback {
    /// Versão do esquema de dados em uso (banco/config) neste momento.
    pub esquema_instalado: u32,
    /// Versão do esquema de dados que o binário anterior espera.
    pub esquema_anterior: u32,
    /// O binário da versão anterior está disponível para restauração?
    pub binario_anterior: bool,
    /// Existe backup dos dados com digest conferido?
    pub backup_dados_verificado: bool,
}

/// Por que não há rollback.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotivoRecusa {
    /// A versão anterior não está mais disponível: não há o que restaurar.
    SemBinarioAnterior,
    /// Os dados já estão num esquema mais novo e não há backup verificado.
    DadosNovosSemBackup,
    /// Os dados estão num esquema mais **antigo** que o esperado pelo binário
    /// anterior: o estado não é o de uma atualização normal, então restaurar
    /// seria adivinhar.
    EsquemaInesperado,
}

impl MotivoRecusa {
    /// Explicação curta, para a interface.
    pub fn describe(self) -> &'static str {
        match self {
            MotivoRecusa::SemBinarioAnterior => {
                "a versão anterior não está mais disponível para restauração"
            }
            MotivoRecusa::DadosNovosSemBackup => {
                "os dados já foram migrados e não há backup verificado para restaurá-los"
            }
            MotivoRecusa::EsquemaInesperado => {
                "os dados estão num esquema mais antigo do que o esperado; reinstale em vez de supor"
            }
        }
    }
}

impl std::fmt::Display for MotivoRecusa {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.describe())
    }
}

/// Um passo do rollback, na ordem em que deve ser executado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PassoRollback {
    /// Encerrar o processo da versão que está rodando.
    PararVersaoAtual,
    /// Restaurar o backup de dados verificado, antes de trocar o binário.
    RestaurarDados,
    /// Repor o binário da versão anterior.
    RestaurarBinario,
    /// Confirmar que a versão restaurada é a que subiu e responde.
    ValidarVersao,
}

/// Decisão de rollback.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rollback {
    /// Dados compatíveis: só o binário volta.
    SomenteBinario,
    /// Dados migrados com backup verificado: dados primeiro, binário depois.
    RestaurarDadosEBinario,
    /// Não há rollback seguro.
    Recusado(MotivoRecusa),
}

impl Rollback {
    /// O rollback pode ser executado?
    pub fn viavel(self) -> bool {
        !matches!(self, Rollback::Recusado(_))
    }

    /// Passos na ordem executável; vazio quando recusado.
    pub fn passos(self) -> Vec<PassoRollback> {
        match self {
            Rollback::SomenteBinario => vec![
                PassoRollback::PararVersaoAtual,
                PassoRollback::RestaurarBinario,
                PassoRollback::ValidarVersao,
            ],
            Rollback::RestaurarDadosEBinario => vec![
                PassoRollback::PararVersaoAtual,
                PassoRollback::RestaurarDados,
                PassoRollback::RestaurarBinario,
                PassoRollback::ValidarVersao,
            ],
            Rollback::Recusado(_) => Vec::new(),
        }
    }
}

/// Decide o rollback a partir do estado observado.
///
/// A ordem das checagens é a da segurança: primeiro "existe binário anterior?",
/// depois "o estado dos dados bate com uma atualização normal?", por último
/// "há backup verificado para os dados migrados?".
pub fn decidir(p: PedidoRollback) -> Rollback {
    if !p.binario_anterior {
        return Rollback::Recusado(MotivoRecusa::SemBinarioAnterior);
    }
    if p.esquema_instalado < p.esquema_anterior {
        return Rollback::Recusado(MotivoRecusa::EsquemaInesperado);
    }
    if p.esquema_instalado == p.esquema_anterior {
        return Rollback::SomenteBinario;
    }
    if p.backup_dados_verificado {
        Rollback::RestaurarDadosEBinario
    } else {
        Rollback::Recusado(MotivoRecusa::DadosNovosSemBackup)
    }
}
