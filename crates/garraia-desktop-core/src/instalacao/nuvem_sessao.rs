//! Sessão Cloud do Setup: uma conexão por vez, com vista pronta para a tela.
//!
//! A casca guarda esta sessão (um `Mutex`) e repassa os comandos IPC. Aqui não
//! há rede, disco nem segredo permanente: só a máquina de estados de
//! [`super::nuvem::Conexao`] e a tradução para [`super::nuvem_vista::Vista`].
//! Assim a regra que o usuário vê — inclusive "incompatível não é conectado" —
//! roda nos gates normais, onde a casca Tauri não é compilada.

use super::nuvem::{Autorizacao, CONTRATO, Conexao, ErroNuvem, Estado, VALIDADE_SEGUNDOS};
use super::nuvem_persistencia::{
    self, ErroSessao, EstadoSessao, Intencao, MOTIVO_CONTA_DIFERENTE, MOTIVO_OUTRA_INSTANCIA,
    SessaoPersistida, decidir,
};
use super::nuvem_vista::Vista;
use crate::credenciais::{Cofre, ErroCofre, EstadoCofre};

/// Login reservado que ainda espera o navegador.
struct LoginPendente {
    geracao: u64,
    /// Vista com o link para abrir à mão, quando o navegador não abriu. Mora
    /// aqui para sair da memória junto com o login, seja qual for o fim dele.
    link: Option<Vista>,
}

/// Uma conexão Cloud por vez.
#[derive(Default)]
pub struct Sessao {
    atual: Option<Conexao>,
    /// Conta/instância da última sessão vinculada (S07/S26): é a guarda que
    /// impede outra conta — ou a mesma conta noutra instância — de substituir
    /// a conexão sem desconectar/confirmar. Vive só em memória; o cofre é da
    /// persistência (#2090, S29).
    autorizada: Option<SessaoPersistida>,
    /// Sobe a cada "cancelar" e a cada login reservado. Um login que esperou o
    /// navegador fora da trava só é adotado se nada disso aconteceu no meio.
    geracao: u64,
    /// Geração do login reservado que ainda espera o navegador. Enquanto
    /// existir, a tela vê "aguardando navegador" e "cancelar" vira
    /// `Cancelada` — não `Desconectado`, como se nada tivesse sido pedido.
    pendente: Option<LoginPendente>,
    /// Último gesto foi cancelar um login que ainda não tinha conexão: a tela
    /// que reabre continua vendo "cancelada" até um login novo começar.
    cancelado_sem_conexao: bool,
    /// Autorização recusada só por ser outra instância da mesma conta: fica
    /// guardada para o gesto explícito de confirmar (`confirmar_pendente`), em
    /// vez de obrigar a tela a recarregar os dados do serviço. Nunca guarda
    /// recusa por outra conta, e qualquer novo login/cancelamento a descarta.
    confirmacao_pendente: Option<Autorizacao>,
}

/// Traduz a recusa de [`decidir`] para o erro que a vista desenha.
fn motivo_de(erro: &ErroSessao) -> ErroNuvem {
    match erro {
        ErroSessao::Recusada(motivo) if *motivo == MOTIVO_CONTA_DIFERENTE => {
            ErroNuvem::ContaDiferente
        }
        ErroSessao::Recusada(motivo) if *motivo == MOTIVO_OUTRA_INSTANCIA => {
            ErroNuvem::OutraInstanciaSemConfirmacao
        }
        // Recusa nova de `decidir` não vira "confirmar outra instância": o
        // botão de confirmar não resolveria. Cai no lado conservador.
        _ => ErroNuvem::ContaDiferente,
    }
}

/// Registro em memória do que foi vinculado: só o que a guarda compara e o
/// que a sessão já autoriza (nunca `state`, código ou token de login).
fn guardar(autorizacao: &Autorizacao, expira_em: u64) -> SessaoPersistida {
    SessaoPersistida {
        contrato: autorizacao.contrato,
        conta: autorizacao.conta.clone(),
        instancia: autorizacao.instancia.clone(),
        modelos: autorizacao.modelos.clone(),
        expira_em,
    }
}

/// Reserva de um login cuja espera acontece fora da trava da sessão.
///
/// Obtida por [`Sessao::reservar_login`] **antes** de esperar o navegador e
/// devolvida em [`Sessao::adotar_reservado`]. Cancelar ou reservar outro login
/// no meio invalida a reserva: o retorno que chegar depois é descartado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReservaLogin(u64);

/// A autorização da conexão quando ela já traz conta vinculada e passou da
/// etapa de pedido/espera — primariamente [`Estado::Conectada`], como a
/// restaurada do cofre. Adotá-la troca a conta viva, então passa pela guarda
/// (#2267). Uma conexão ainda em `Iniciada`/`AguardandoConta` não vincula
/// conta e é adotada como antes, sem a guarda.
fn conta_vinculada(conexao: &Conexao) -> Option<&Autorizacao> {
    match conexao.estado() {
        Estado::Iniciada | Estado::AguardandoConta => None,
        _ => conexao.autorizacao(),
    }
}

impl Sessao {
    pub fn nova() -> Self {
        Self::default()
    }

    /// Cria o pedido. `state` e `desafio` vêm da casca (a aleatoriedade é
    /// dela); a URL devolvida é a que o navegador do sistema abre.
    pub fn iniciar(
        &mut self,
        base: &str,
        state: &str,
        desafio: &str,
        agora: u64,
    ) -> Result<String, Vista> {
        match Conexao::iniciar(base, state, desafio, agora) {
            Ok(conexao) => {
                let url = conexao.url_autorizacao();
                // Pedido novo pelo comando da casca supera qualquer login
                // reservado (espera do navegador) e o "cancelada" anterior:
                // retorno antigo não sobrescreve este pedido e a vista não
                // fica presa em "aguardando navegador".
                self.geracao = self.geracao.wrapping_add(1);
                self.pendente = None;
                self.cancelado_sem_conexao = false;
                self.atual = Some(conexao);
                self.confirmacao_pendente = None;
                Ok(url)
            }
            Err(e) => Err(self.erro_de(&e)),
        }
    }

    /// URL do pedido em andamento, se houver.
    pub fn url(&self) -> Option<String> {
        self.atual.as_ref().map(Conexao::url_autorizacao)
    }

    /// Adota uma conexão já concluída na etapa de retorno (o fluxo loopback
    /// termina fora desta sessão). Substitui a anterior — uma conexão por vez
    /// — e devolve a vista do estado que a conexão trouxe, nunca "conectada"
    /// só por ter sido adotada.
    ///
    /// Uma conexão que já traz conta vinculada (além de `Iniciada`/
    /// `AguardandoConta`, como a restaurada do cofre) só substitui a atual se
    /// passar pela mesma guarda de conta/instância de
    /// [`nuvem_persistencia::decidir`] com intenção padrão (#2267): conta
    /// diferente, ou outra instância sem confirmação, é recusa — a conexão
    /// atual fica, a guarda não muda e a vista traz o código da recusa. A
    /// primeira adoção (guarda vazia) conecta e fixa a guarda; é o caminho da
    /// restauração no boot.
    pub fn adotar(&mut self, conexao: Conexao) -> Result<Vista, Vista> {
        if let Some(autorizacao) = conta_vinculada(&conexao) {
            let guarda = match &self.autorizada {
                Some(s) => EstadoSessao::Ativa(s.clone()),
                None => EstadoSessao::SemSessao,
            };
            if let Err(erro) = decidir(
                &guarda,
                &autorizacao.conta,
                &autorizacao.instancia,
                Intencao::Padrao,
            ) {
                // Conta/instância divergente sem gesto: nada muda. A conexão
                // viva e a guarda continuam as de antes — adotar nunca troca
                // de conta em silêncio. A vista traz o mesmo código de recusa
                // de `vincular_com` (S26).
                let erro = motivo_de(&erro);
                let estado = self
                    .atual
                    .as_ref()
                    .map_or(Estado::Desconectado, Conexao::estado);
                return Err(Vista::de(estado, Some(&erro)));
            }
            self.autorizada = Some(guardar(autorizacao, conexao.expira_em()));
        }
        // Adotar é o caminho do fluxo loopback: a conexão chega com a
        // autorização do serviço e é agora que a tela precisa vê-la (#2090, S107).
        let vista = Vista::de_conexao(&conexao);
        self.atual = Some(conexao);
        self.confirmacao_pendente = None;
        Ok(vista)
    }

    /// Reserva um login que vai esperar o navegador fora da trava.
    ///
    /// Invalida qualquer reserva anterior: só o pedido mais recente pode ser
    /// adotado.
    pub fn reservar_login(&mut self) -> ReservaLogin {
        self.geracao = self.geracao.wrapping_add(1);
        self.pendente = Some(LoginPendente {
            geracao: self.geracao,
            link: None,
        });
        self.cancelado_sem_conexao = false;
        self.confirmacao_pendente = None;
        ReservaLogin(self.geracao)
    }

    /// Devolve a reserva de um login que terminou sem retorno adotável
    /// (prazo, navegador que não abriu, porta local, tarefa interrompida).
    ///
    /// Só libera se a reserva ainda é a pendente: um login mais novo em
    /// andamento continua aparecendo como tal.
    pub fn liberar_reserva(&mut self, reserva: ReservaLogin) {
        if self
            .pendente
            .as_ref()
            .is_some_and(|p| p.geracao == reserva.0)
        {
            self.pendente = None;
        }
    }

    /// O navegador do login reservado não abriu: enquanto ele esperar, a tela
    /// vê `vista` (com o link) em vez de "aguardando navegador".
    ///
    /// Ignorado se a reserva já não é a pendente: o link de um pedido
    /// cancelado ou substituído não pode voltar à tela.
    pub fn oferecer_link(&mut self, reserva: ReservaLogin, vista: Vista) {
        if let Some(pendente) = self.pendente.as_mut()
            && pendente.geracao == reserva.0
        {
            pendente.link = Some(vista);
        }
    }

    /// Adota o retorno de um login reservado, se a reserva ainda vale.
    ///
    /// Cancelado (ou substituído por outro login) durante a espera, o retorno
    /// é descartado e a tela recebe o estado atual — o "cancelar" do usuário
    /// nunca é desfeito por um navegador que respondeu depois.
    pub fn adotar_reservado(
        &mut self,
        reserva: ReservaLogin,
        conexao: Conexao,
    ) -> Result<Vista, Vista> {
        if reserva != ReservaLogin(self.geracao) {
            return Err(self.vista());
        }
        self.pendente = None;
        self.adotar(conexao)
    }

    /// Processa o retorno do navegador.
    pub fn retorno(&mut self, consulta: &str, agora: u64) -> Result<Vista, Vista> {
        let Some(conexao) = self.atual.as_mut() else {
            return Err(Vista::de(Estado::Desconectado, None));
        };
        match conexao.retorno(consulta, agora) {
            Ok(()) => Ok(Vista::de_conexao(conexao)),
            Err(e) => Err(self.erro_de(&e)),
        }
    }

    /// Vincula a conta/instância/modelos autorizados pelo serviço.
    ///
    /// Contrato diferente não vincula: a sessão fica `Incompativel` e a vista
    /// manda atualizar o aplicativo — nunca "conectado". Com uma sessão já
    /// vinculada, é o caminho de [`Self::vincular_com`] com `Intencao::Padrao`:
    /// outra conta exige desconectar e outra instância da mesma conta exige
    /// confirmação explícita.
    pub fn vincular(&mut self, autorizacao: Autorizacao) -> Result<Vista, Vista> {
        self.vincular_com(autorizacao, Intencao::Padrao)
    }

    /// Igual a [`Self::vincular`], com a intenção declarada pelo usuário.
    ///
    /// A guarda roda pela mesma [`decidir`] da persistência (S07/S26): recusa
    /// não toca na conexão em andamento — a autorização recusada não vincula
    /// nada e o login continua em `AguardandoConta`.
    pub fn vincular_com(
        &mut self,
        autorizacao: Autorizacao,
        intencao: Intencao,
    ) -> Result<Vista, Vista> {
        let Some(conexao) = self.atual.as_mut() else {
            return Err(Vista::de(Estado::Desconectado, None));
        };
        // A guarda roda para qualquer contrato: um contrato estranho também não
        // vincula, e pular a guarda aqui não protege nada.
        if let Some(guardada) = self.autorizada.as_ref() {
            let estado = EstadoSessao::Ativa(guardada.clone());
            if let Err(erro) = decidir(
                &estado,
                &autorizacao.conta,
                &autorizacao.instancia,
                intencao,
            ) {
                let erro = motivo_de(&erro);
                self.confirmacao_pendente = if erro == ErroNuvem::OutraInstanciaSemConfirmacao {
                    Some(autorizacao)
                } else {
                    None
                };
                return Err(Vista::de(conexao.estado(), Some(&erro)));
            }
        }
        // `Conexao::vincular` é no-op fora de `AguardandoConta`: só nessa etapa a
        // autorização de entrada é a que a conexão aceitou. Sem isso, uma
        // chamada ignorada reescreveria a guarda com outra conta/instância.
        let aceita_etapa = conexao.estado() == Estado::AguardandoConta;
        let resultado = conexao.vincular(autorizacao.clone());
        let estado = conexao.estado();
        let expira_em = conexao.expira_em();
        let vinculada = aceita_etapa
            && autorizacao.contrato == CONTRATO
            && conexao.conta().is_some()
            && estado != Estado::Incompativel;
        match resultado {
            Ok(()) => {
                if vinculada {
                    self.autorizada = Some(guardar(&autorizacao, expira_em));
                }
                self.confirmacao_pendente = None;
                Ok(Vista::de_conexao(conexao))
            }
            Err(e) => Err(self.erro_de(&e)),
        }
    }

    /// Confirma a troca para outra instância da mesma conta usando a
    /// autorização que [`Self::vincular`] acabou de recusar — o usuário já vê
    /// a conta e a instância na tela, então a casca não precisa dos dados de
    /// novo. Sem recusa pendente devolve a vista atual como erro.
    pub fn confirmar_pendente(&mut self) -> Result<Vista, Vista> {
        let Some(autorizacao) = self.confirmacao_pendente.take() else {
            return Err(self.vista());
        };
        self.vincular_com(autorizacao, Intencao::OutraInstanciaConfirmada)
    }

    /// Prova de sessão obtida pela casca. Só conecta com modelo e instância
    /// vinculados; sem isso continua em `AguardandoConta`.
    pub fn testar_sessao(&mut self, modelo: &str, instancia: &str) -> Vista {
        let Some(conexao) = self.atual.as_mut() else {
            return Vista::de(Estado::Desconectado, None);
        };
        conexao.testar_sessao(modelo, instancia);
        Vista::de_conexao(conexao)
    }

    /// Desconecta e oferece troca de conta.
    ///
    /// Diferente de `cancelar` (que desfaz um pedido em andamento), aqui a
    /// conexão já existente é encerrada: a conta some, um login pendente é
    /// invalidado e o retorno do navegador que chegar depois é descartado.
    /// A tela volta a `Desconectado` e um login novo começa do zero.
    pub fn desconectar(&mut self) -> Vista {
        self.geracao = self.geracao.wrapping_add(1);
        self.pendente = None;
        self.cancelado_sem_conexao = false;
        self.confirmacao_pendente = None;
        // Logout é o gesto que troca de conta: a guarda cai junto, senão a
        // próxima conta legítima seria recusada por divergir da anterior.
        self.autorizada = None;
        if let Some(conexao) = self.atual.as_mut() {
            conexao.desconectar();
        }
        self.atual = None;
        Vista::de(Estado::Desconectado, None)
    }

    pub fn cancelar(&mut self) -> Vista {
        self.geracao = self.geracao.wrapping_add(1);
        self.confirmacao_pendente = None;
        let havia_login = self.pendente.take().is_some();
        match self.atual.as_mut() {
            Some(conexao) => {
                conexao.cancelar();
                Vista::de(conexao.estado(), None)
            }
            None if havia_login => {
                self.cancelado_sem_conexao = true;
                Vista::de(Estado::Cancelada, None)
            }
            None => Vista::de(Estado::Desconectado, None),
        }
    }

    /// Há conexão adotada ou pedido em andamento nesta sessão?
    ///
    /// É a pergunta que a restauração do boot faz antes de ler o cofre: com
    /// sessão viva (conectada ou aguardando o navegador), adotar a cópia
    /// gravada **sobrescreveria** o estado em memória — inclusive um login que
    /// começou antes da primeira consulta da tela.
    pub fn tem_conexao(&self) -> bool {
        self.atual.is_some() || self.pendente.is_some()
    }

    /// Estado atual para a tela abrir já sabendo onde parou.
    pub fn vista(&self) -> Vista {
        if let Some(pendente) = &self.pendente {
            return pendente
                .link
                .clone()
                .unwrap_or_else(|| Vista::de(Estado::Iniciada, None));
        }
        if self.atual.is_none() && self.cancelado_sem_conexao {
            return Vista::de(Estado::Cancelada, None);
        }
        match self.atual.as_ref() {
            Some(conexao) => Vista::de_conexao(conexao),
            None => Vista::de(Estado::Desconectado, None),
        }
    }

    /// Grava no cofre a sessão **provada** para a reabertura não pedir novo
    /// pareamento (#2090, S29).
    ///
    /// Só estado [`Estado::Conectada`]: pedido em andamento, conta apenas
    /// autorizada ou recusa de contrato não sobrescrevem o cofre. O payload
    /// sai da autorização vinculada e do prazo atual da conexão — nada vem da
    /// tela.
    pub fn gravar_no_cofre(&self, cofre: &mut dyn Cofre) -> Result<(), ErroSessao> {
        let conexao = self
            .atual
            .as_ref()
            .ok_or(ErroSessao::Recusada("sessao nao conectada"))?;
        if conexao.estado() != Estado::Conectada {
            return Err(ErroSessao::Recusada("sessao nao conectada"));
        }
        let autorizacao = conexao
            .autorizacao()
            .ok_or(ErroSessao::Recusada("sessao nao conectada"))?;
        let sessao = SessaoPersistida {
            contrato: autorizacao.contrato,
            conta: autorizacao.conta.clone(),
            instancia: autorizacao.instancia.clone(),
            modelos: autorizacao.modelos.clone(),
            expira_em: conexao.expira_em(),
        };
        nuvem_persistencia::gravar(cofre, &sessao)
    }

    /// Renova o prazo da conexão em memória (#2090, S07).
    ///
    /// Só sessão [`Estado::Conectada`] renova; expirada vira
    /// [`Estado::Expirada`] e a vista devolvida diz isso, nunca um "falhou"
    /// genérico. Sem conexão, o estado é `Desconectado`.
    pub fn renovar(&mut self, agora: u64) -> Result<Vista, Vista> {
        let Some(conexao) = self.atual.as_mut() else {
            return Err(Vista::de(Estado::Desconectado, None));
        };
        match conexao.renovar(agora) {
            Ok(()) => Ok(Vista::de_conexao(conexao)),
            Err(e) => Err(self.erro_de(&e)),
        }
    }

    /// Renova a sessão **e** regrava o prazo novo no cofre.
    ///
    /// O cofre é exigido disponível antes de mexer na memória: uma renovação
    /// que não pode ser persistida não estende o prazo em memória, senão a
    /// reabertura encontraria o prazo velho (ou nenhum) enquanto a tela
    /// mostrasse a sessão estendida. Recusa (não conectada, vencida) acontece
    /// antes de qualquer escrita, e o que estava no cofre permanece intacto.
    pub fn renovar_no_cofre(
        &mut self,
        agora: u64,
        cofre: &mut dyn Cofre,
    ) -> Result<Vista, ErroSessao> {
        if cofre.estado() != EstadoCofre::Disponivel {
            return Err(ErroSessao::Cofre(ErroCofre::Indisponivel {
                estado: cofre.estado(),
            }));
        }
        // Confere e persiste **antes** de mexer na memória: uma escrita
        // recusada ou não confirmada não pode deixar a tela com o prazo novo
        // enquanto a reabertura leria o antigo.
        let prazo = {
            let estado = self.atual.as_ref().map(|c| (c.estado(), c.expira_em()));
            match estado {
                Some((Estado::Conectada, expira)) if agora <= expira => {
                    agora.saturating_add(VALIDADE_SEGUNDOS)
                }
                Some((Estado::Conectada, _)) => {
                    // Expirada: o estado em memória reflete o vencimento.
                    let _ = self.renovar(agora);
                    return Err(ErroSessao::Recusada("sessao nao renovavel"));
                }
                _ => return Err(ErroSessao::Recusada("sessao nao renovavel")),
            }
        };
        let sessao = {
            let conexao = self
                .atual
                .as_ref()
                .ok_or(ErroSessao::Recusada("sessao nao renovavel"))?;
            let autorizacao = conexao
                .autorizacao()
                .ok_or(ErroSessao::Recusada("sessao nao renovavel"))?;
            SessaoPersistida {
                contrato: autorizacao.contrato,
                conta: autorizacao.conta.clone(),
                instancia: autorizacao.instancia.clone(),
                modelos: autorizacao.modelos.clone(),
                expira_em: prazo,
            }
        };
        nuvem_persistencia::gravar(cofre, &sessao)?;
        self.renovar(agora)
            .map_err(|_| ErroSessao::Recusada("sessao nao renovavel"))
    }

    /// Conclui o vínculo num gesto só: prova a sessão e grava no cofre
    /// (#2090, S105).
    ///
    /// A casca só tinha `vincular` (que nunca conecta) e `gravar_no_cofre`
    /// (sem chamador de produção): com isso a conta ficava `AguardandoConta`
    /// para sempre e nada era persistido, então reiniciar o aplicativo perdia
    /// o vínculo mesmo com o serviço tendo autorizado. Provar sem gravar é o
    /// mesmo defeito por outro caminho, por isso os dois passos moram aqui,
    /// juntos e testados.
    ///
    /// Cofre indisponível **não** desfaz a conexão: a prova veio do serviço, e
    /// negá-la por causa do chaveiro tiraria do usuário uma sessão válida. O
    /// que a vista não pode fazer é dizer que a sessão sobrevive ao reinício —
    /// ela sai com `conectada_nao_persistida` e a ação de resolver o cofre.
    /// Na próxima abertura, a restauração continua mandando: sem cópia no
    /// cofre, a tela volta a "desconectado".
    pub fn concluir_e_gravar(
        &mut self,
        modelo: &str,
        instancia: &str,
        cofre: &mut dyn Cofre,
    ) -> Vista {
        let vista = self.testar_sessao(modelo, instancia);
        if vista.estado != Estado::Conectada {
            return vista;
        }
        match self.gravar_no_cofre(cofre) {
            Ok(()) => vista,
            Err(erro) => {
                // Mesmo padrão do logout: o que a mensagem cita é o estado do
                // cofre, nunca o valor guardado.
                let estado = match &erro {
                    ErroSessao::Cofre(ErroCofre::Indisponivel { estado }) => *estado,
                    _ => cofre.estado(),
                };
                Vista::conectada_nao_persistida(&estado.to_string())
            }
        }
    }

    /// Conclui o vínculo usando a identidade que **o serviço** autorizou
    /// (#2090, S106).
    ///
    /// [`Self::concluir_e_gravar`] exige modelo e instância de quem chama. A
    /// casca não tem esses dados: eles vêm no retorno do navegador, não de um
    /// formulário da webview. Pedi-los à tela deixaria a tela escolher o que
    /// "prova" a sessão — e o dado correto não está lá. Aqui instância e
    /// modelo saem da própria autorização vinculada; sem autorização (ou sem
    /// modelo autorizado) nada é provado nem gravado.
    pub fn concluir_da_autorizacao(&mut self, cofre: &mut dyn Cofre) -> Vista {
        let identidade = {
            let Some(conexao) = self.atual.as_ref() else {
                return Vista::de(Estado::Desconectado, None);
            };
            let Some(autorizacao) = conexao.autorizacao() else {
                return Vista::de(conexao.estado(), None);
            };
            let Some(modelo) = autorizacao.modelos.first() else {
                return Vista::de(conexao.estado(), None);
            };
            (modelo.clone(), autorizacao.instancia.clone())
        };
        self.concluir_e_gravar(&identidade.0, &identidade.1, cofre)
    }

    /// Logout: encerra a conexão em memória e apaga a sessão do cofre.
    ///
    /// A memória é limpa mesmo quando o cofre recusa a remoção; o erro sobe
    /// para a tela não dar o logout como persistido. Repetir é idempotente.
    pub fn desconectar_apagando(&mut self, cofre: &mut dyn Cofre) -> Result<Vista, ErroSessao> {
        let vista = self.desconectar();
        nuvem_persistencia::apagar(cofre)?;
        Ok(vista)
    }

    /// Logout completo, com o cofre na mão (#2087, S04-l).
    ///
    /// Diferente de [`Self::desconectar_apagando`], nunca falha: a memória é
    /// limpa primeiro (a sessão para de valer neste processo mesmo com cofre
    /// travado) e o resultado diz à tela se a cópia persistida **também** saiu.
    ///
    /// - cofre disponível: apaga só o alvo `nuvem_sessao` desta conta; chave de
    ///   provedor, token de bot e material de canal ficam intactos;
    /// - cofre bloqueado/ausente/sem permissão ou recusa: devolve
    ///   [`crate::instalacao::nuvem_vista::CODIGO_LOGOUT_NAO_PERSISTIDO`] com a
    ///   ação de resolver o cofre — reabrir o app ainda restauraria a sessão;
    /// - sem sessão persistida: idempotente, devolve `desconectado`.
    pub fn logout(&mut self, cofre: &mut dyn Cofre) -> Vista {
        let vista = self.desconectar();
        match nuvem_persistencia::apagar(cofre) {
            Ok(_) => vista,
            Err(erro) => {
                // O estado que a tela mostra é o do cofre agora; a mensagem
                // nunca cita o valor, só o estado.
                let estado = match &erro {
                    ErroSessao::Cofre(ErroCofre::Indisponivel { estado }) => *estado,
                    _ => cofre.estado(),
                };
                Vista::logout_nao_persistido(&estado.to_string())
            }
        }
    }

    /// Erro sempre acompanhado do estado **depois** da recusa: é o estado que
    /// a tela desenha, não um "falhou" genérico.
    fn erro_de(&self, erro: &ErroNuvem) -> Vista {
        let estado = match erro {
            ErroNuvem::ContratoIncompativel { .. } => Estado::Incompativel,
            _ => self
                .atual
                .as_ref()
                .map(Conexao::estado)
                .unwrap_or(Estado::Desconectado),
        };
        Vista::de(estado, Some(erro))
    }
}
