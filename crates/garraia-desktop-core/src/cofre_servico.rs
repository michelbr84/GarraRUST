//! Adaptador de producao do cofre de credenciais (#2087, S04).
//!
//! O contrato ([`crate::credenciais::Cofre`]) nao sabe onde a credencial mora.
//! Este modulo entrega o primeiro adaptador real: o **Secret Service**
//! (`org.freedesktop.secrets`, o mesmo protocolo usado pelo GNOME Keyring,
//! KWallet e KeePassXC no Linux). A separacao em duas camadas e deliberada:
//!
//! - [`CofreSecretService`] implementa `Cofre` e concentra a regra que importa
//!   para o produto (estado, reaproveitamento do item existente, remocao apenas
//!   do alvo, nunca devolver segredo em diagnostico);
//! - [`Transporte`] e o protocolo cru (D-Bus no Linux). Testes exercitam a
//!   camada de cima com um transporte falso; o transporte real so e usado pelo
//!   binario e pelo teste de integracao com o chaveiro do usuario.
//!
//! Sem queda para texto aberto **em disco**: qualquer falha do backend vira
//! [`ErroCofre`] e a UI mostra o fluxo de recuperacao de
//! [`crate::credenciais::observar`]. Nada e gravado em arquivo ou `.env`.
//!
//! Limite aceito e declarado: a sessao com o Secret Service e aberta com o
//! algoritmo `plain`, entao o valor atravessa o barramento de **sessao** do
//! usuario sem cifra de transporte, na ida (`CreateItem`) e na volta
//! (`GetSecrets`). O barramento de sessao e local e do proprio usuario, e
//! qualquer processo desse usuario ja pode pedir `GetSecrets` de um chaveiro
//! destrancado — a cifra `dh-ietf1024-sha256-aes128-cbc-pkcs7` nao muda quem
//! consegue ler o item, so quem observa o trafego do barramento. Negociar a
//! sessao cifrada fica como endurecimento em aberto na #2087.
//!
//! Windows (Credential Manager) entra por [`credenciais_windows`] e macOS
//! (Keychain) por [`credenciais_macos`] — com a fabrica [`cofre_do_sistema`]
//! escolhendo o backend do alvo e nunca caindo para texto aberto.

use std::cell::RefCell;
use std::path::PathBuf;

use crate::cofre_arquivo::{CofreArquivo, ErroDesbloqueio};
use crate::credenciais::{Alvo, Cofre, ErroCofre, EstadoCofre, EstadoCredencial, Segredo};
use crate::instalacao::credenciais_desbloqueio::{
    PedidoDoCofre, Resposta, ResultadoDesbloqueio, desbloquear_e_reavaliar,
};
use crate::instalacao::credenciais_vista::{vista_com_modo, vista_da_sessao_com};

/// Prefixo de aplicacao gravado nos atributos do item do chaveiro. Nao e
/// segredo: permite listar/apagar so o que e do Garra Setup.
pub const APLICACAO: &str = "garraia-setup";

/// Identificador opaco de item devolvido pelo transporte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemId(String);

impl ItemId {
    /// Embrulha o caminho de objeto (ou id) que o transporte usa.
    pub fn novo(valor: impl Into<String>) -> Self {
        Self(valor.into())
    }

    /// Representacao textual usada pelo transporte.
    pub fn como_texto(&self) -> &str {
        &self.0
    }
}

impl From<String> for ItemId {
    fn from(valor: String) -> Self {
        Self(valor)
    }
}

/// Estado da colecao do chaveiro, como o transporte o observa.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EstadoColecao {
    /// Colecao acessivel sem intervencao do usuario.
    #[default]
    Aberta,
    /// Colecao existe mas esta trancada (o SO pode pedir desbloqueio grafico).
    Trancada,
    /// Nenhum chaveiro atende neste contexto (sem barramento/servico).
    Ausente,
}

/// Falha crua do transporte. Nao carrega o valor nem texto do backend (que
/// pode conter dados do item): so a classe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Falha {
    /// O item/colecao nao existe mais no chaveiro.
    Ausente,
    /// A colecao esta trancada.
    Trancada,
    /// O processo nao tem permissao para falar com o chaveiro do usuario.
    SemPermissao,
    /// O backend recusou ou o barramento caiu.
    Recusado,
}

/// Protocolo cru do chaveiro. Implementado pelo D-Bus (`dbus`) no Linux e por
/// um falso nos testes.
pub trait Transporte {
    /// Estado da colecao padrao.
    fn estado_colecao(&mut self) -> Result<EstadoColecao, Falha>;
    /// Itens que casam **todos** os atributos informados.
    fn buscar(&mut self, atributos: &[(String, String)]) -> Result<Vec<ItemId>, Falha>;
    /// Valor do item.
    fn obter(&mut self, item: &ItemId) -> Result<String, Falha>;
    /// Cria o item ou substitui o conteudo de `substituir` quando informado.
    fn criar(
        &mut self,
        atributos: &[(String, String)],
        rotulo: &str,
        valor: &str,
        substituir: Option<&ItemId>,
    ) -> Result<ItemId, Falha>;
    /// Remove o item.
    fn apagar(&mut self, item: &ItemId) -> Result<(), Falha>;
    /// Pede ao SO o desbloqueio grafico da colecao padrao.
    fn desbloquear(&mut self) -> Result<(), Falha>;
}

/// Atributos do item: aplicacao, chave logica, conta e campo. Nenhum deles e a
/// credencial — o valor so viaja em [`Transporte::criar`].
pub fn atributos(alvo: &Alvo) -> Vec<(String, String)> {
    vec![
        ("application".to_string(), APLICACAO.to_string()),
        ("chave".to_string(), alvo.chave()),
        ("conta".to_string(), alvo.conta().to_string()),
        ("campo".to_string(), alvo.to_string()),
    ]
}

/// `Cofre` sobre um [`Transporte`].
///
/// O transporte fica em `RefCell` porque o contrato le/consulta por `&self` e o
/// protocolo cru e mutavel (handles, cursores, prompts). Nunca ha reentrada:
/// cada metodo empresta uma vez e solta antes de chamar o proximo.
pub struct CofreSecretService<T: Transporte> {
    transporte: RefCell<T>,
}

impl<T: Transporte> CofreSecretService<T> {
    /// Monta o cofre com o transporte dado.
    pub fn novo(transporte: T) -> Self {
        Self {
            transporte: RefCell::new(transporte),
        }
    }

    /// Transporte observado (testes e diagnostico; nao expoe segredo).
    pub fn transporte(&self) -> std::cell::Ref<'_, T> {
        self.transporte.borrow()
    }

    /// Pede o desbloqueio grafico. Em caso de sucesso o cofre passa a
    /// responder leitura e escrita; a UI deve reler `estado()` depois.
    pub fn desbloquear(&self) -> Result<(), ErroCofre> {
        self.transporte
            .borrow_mut()
            .desbloquear()
            .map_err(erro_ao_operar)
    }

    fn exigir_disponivel(&self) -> Result<(), ErroCofre> {
        match self.transporte.borrow_mut().estado_colecao() {
            Ok(EstadoColecao::Aberta) => Ok(()),
            Ok(EstadoColecao::Trancada) => Err(ErroCofre::Indisponivel {
                estado: EstadoCofre::Bloqueado,
            }),
            Ok(EstadoColecao::Ausente) => Err(ErroCofre::Indisponivel {
                estado: EstadoCofre::Ausente,
            }),
            // Mesma classificacao de `estado()` e de `erro_ao_operar`: trancada
            // e `Bloqueado` (o usuario destranca), nunca `Ausente`.
            Err(falha) => Err(erro_ao_operar(falha)),
        }
    }
}

fn erro_ao_operar(falha: Falha) -> ErroCofre {
    match falha {
        Falha::Trancada => ErroCofre::Indisponivel {
            estado: EstadoCofre::Bloqueado,
        },
        Falha::Ausente => ErroCofre::Indisponivel {
            estado: EstadoCofre::Ausente,
        },
        Falha::SemPermissao => ErroCofre::Indisponivel {
            estado: EstadoCofre::SemPermissao,
        },
        Falha::Recusado => ErroCofre::Recusado,
    }
}

impl<T: Transporte> Cofre for CofreSecretService<T> {
    fn estado(&self) -> EstadoCofre {
        match self.transporte.borrow_mut().estado_colecao() {
            Ok(EstadoColecao::Aberta) => EstadoCofre::Disponivel,
            Ok(EstadoColecao::Trancada) => EstadoCofre::Bloqueado,
            Ok(EstadoColecao::Ausente) => EstadoCofre::Ausente,
            Err(Falha::Trancada) => EstadoCofre::Bloqueado,
            // Acesso negado nao e "sem cofre": a recuperacao e corrigir a
            // permissao, nao oferecer a alternativa criptografada.
            Err(Falha::SemPermissao) => EstadoCofre::SemPermissao,
            Err(Falha::Ausente | Falha::Recusado) => EstadoCofre::Ausente,
        }
    }

    fn ler(&self, alvo: &Alvo) -> Result<Option<Segredo>, ErroCofre> {
        self.exigir_disponivel()?;
        let mut transporte = self.transporte.borrow_mut();
        let itens = transporte
            .buscar(&atributos(alvo))
            .map_err(erro_ao_operar)?;
        match itens.first() {
            None => Ok(None),
            // Item sem valor nao e credencial configurada: um item que ficou
            // so com os atributos tem de aparecer como ausente, nunca como
            // `Some("")`.
            Some(item) => transporte
                .obter(item)
                .map(|valor| (!valor.is_empty()).then(|| Segredo::novo(valor)))
                .map_err(erro_ao_operar),
        }
    }

    fn gravar(&mut self, alvo: &Alvo, segredo: Segredo) -> Result<(), ErroCofre> {
        self.exigir_disponivel()?;
        let attrs = atributos(alvo);
        let mut transporte = self.transporte.borrow_mut();
        let existente = transporte
            .buscar(&attrs)
            .map_err(erro_ao_operar)?
            .into_iter()
            .next();
        transporte
            .criar(
                &attrs,
                &alvo.to_string(),
                segredo.expor(),
                existente.as_ref(),
            )
            .map(|_| ())
            .map_err(erro_ao_operar)
    }

    fn apagar(&mut self, alvo: &Alvo) -> Result<(), ErroCofre> {
        self.exigir_disponivel()?;
        let attrs = atributos(alvo);
        let mut transporte = self.transporte.borrow_mut();
        let itens = transporte.buscar(&attrs).map_err(erro_ao_operar)?;
        for item in itens {
            match transporte.apagar(&item) {
                Ok(()) | Err(Falha::Ausente) => {}
                Err(falha) => return Err(erro_ao_operar(falha)),
            }
        }
        Ok(())
    }

    /// O chaveiro do SO e o unico cofre com dialogo grafico (#2087, S04-y).
    fn desbloquear_grafico(&self) -> Result<(), ErroCofre> {
        self.desbloquear()
    }
}

/// Cofre de plataforma sem adaptador: responde `Ausente` e recusa tudo, sem
/// simular sucesso nem cair para arquivo.
pub struct CofreIndisponivel;

impl Cofre for CofreIndisponivel {
    fn estado(&self) -> EstadoCofre {
        EstadoCofre::Ausente
    }

    fn ler(&self, _alvo: &Alvo) -> Result<Option<Segredo>, ErroCofre> {
        Err(ErroCofre::Indisponivel {
            estado: EstadoCofre::Ausente,
        })
    }

    fn gravar(&mut self, _alvo: &Alvo, _segredo: Segredo) -> Result<(), ErroCofre> {
        Err(ErroCofre::Indisponivel {
            estado: EstadoCofre::Ausente,
        })
    }

    fn apagar(&mut self, _alvo: &Alvo) -> Result<(), ErroCofre> {
        Err(ErroCofre::Indisponivel {
            estado: EstadoCofre::Ausente,
        })
    }
}

impl Transporte for Box<dyn Transporte + Send> {
    fn estado_colecao(&mut self) -> Result<EstadoColecao, Falha> {
        (**self).estado_colecao()
    }

    fn buscar(&mut self, atributos: &[(String, String)]) -> Result<Vec<ItemId>, Falha> {
        (**self).buscar(atributos)
    }

    fn obter(&mut self, item: &ItemId) -> Result<String, Falha> {
        (**self).obter(item)
    }

    fn criar(
        &mut self,
        atributos: &[(String, String)],
        rotulo: &str,
        valor: &str,
        substituir: Option<&ItemId>,
    ) -> Result<ItemId, Falha> {
        (**self).criar(atributos, rotulo, valor, substituir)
    }

    fn apagar(&mut self, item: &ItemId) -> Result<(), Falha> {
        (**self).apagar(item)
    }

    fn desbloquear(&mut self) -> Result<(), Falha> {
        (**self).desbloquear()
    }
}

/// Conector do transporte do alvo atual: `Some` quando existe backend de
/// chaveiro, `None` quando nao ha sessao D-Bus/servico.
///
/// O transporte e `Send`: o cofre do alvo mora numa guarda de processo
/// (casca tauri) e precisa poder mudar de thread sob o mutex.
pub fn conectar_transporte() -> Option<Box<dyn Transporte + Send>> {
    #[cfg(target_os = "linux")]
    {
        dbus::Dbus::conectar().map(|d| Box::new(d) as Box<dyn Transporte + Send>)
    }
    #[cfg(target_os = "windows")]
    {
        Some(Box::new(credenciais_windows::CredenciaisWindows::novo()) as Box<dyn Transporte + Send>)
    }
    #[cfg(target_os = "macos")]
    {
        Some(Box::new(credenciais_macos::CredenciaisMacos::novo()) as Box<dyn Transporte + Send>)
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
    {
        None
    }
}

/// Monta o cofre do alvo a partir de um conector de transporte.
///
/// O binario usa [`conectar_transporte`]; os testes injetam um transporte falso
/// ou `None` para provar que a fabrica (a) escolhe o cofre do servico quando o
/// backend responde e (b) devolve [`CofreIndisponivel`] — nunca texto aberto —
/// quando ele falta.
pub fn cofre_com(
    conector: impl FnOnce() -> Option<Box<dyn Transporte + Send>>,
) -> Box<dyn Cofre + Send> {
    match conector() {
        Some(transporte) => Box::new(CofreSecretService::novo(transporte)),
        None => Box::new(CofreIndisponivel),
    }
}

/// Cofre do sistema no alvo atual.
///
/// Linux: Secret Service via D-Bus. Windows: Credential Manager. macOS:
/// Keychain. Demais alvos: [`CofreIndisponivel`] (nunca texto aberto).
pub fn cofre_do_sistema() -> Box<dyn Cofre + Send> {
    cofre_com(conectar_transporte)
}

/// De onde o cofre do alvo veio (#2087, S04-h).
///
/// A tela precisa saber a origem para oferecer o fluxo certo: chaveiro do SO
/// ja disponivel, ou alternativa criptografada propria com desbloqueio por
/// senha. Nunca existe uma terceira origem "texto aberto".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrigemCofre {
    /// Chaveiro do sistema operacional.
    Servico,
    /// Cofre criptografado proprio, aberto por senha do usuario.
    AlternativaPropria,
}

/// Resultado de desbloquear a alternativa quando a origem nao e ela.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesbloqueioDaAlternativa {
    /// O alvo usa o chaveiro do SO; a senha do cofre proprio nao se aplica.
    NaoSeAplica,
    /// A senha nao abre o arquivo existente; o arquivo ficou intacto.
    SenhaIncorreta,
    /// O arquivo existe mas nao e um cofre legivel; nada foi escrito.
    ArquivoIlegivel,
    /// O diretorio do cofre nao pode ser restrito ao dono; abrir ali
    /// permitiria que outro usuario local trocasse o arquivo.
    DiretorioInvalido,
}

/// Cofre escolhido para o alvo, com a origem explícita.
///
/// A fabrica nunca devolve "sem cofre" quando ha alternativa possivel:
/// quando o SO nao oferece chaveiro, o produto entrega
/// [`CofreArquivo`](crate::cofre_arquivo::CofreArquivo) — criptografado e
/// bloqueado ate a senha — em vez de cair para texto aberto ou `.env`.
pub enum CofreDoAlvo {
    /// Chaveiro do sistema operacional.
    Servico(Box<dyn Cofre + Send>),
    /// Alternativa criptografada propria, bloqueada ate a senha.
    Alternativa(CofreArquivo),
}

/// O alvo e guardado por um `Mutex` estatico na casca (um cofre por processo).
/// `Mutex<T>` so e `Sync` com `T: Send`; sem esta prova o `src-tauri` nao
/// compila (E0277) e o erro so aparece no job desktop do CI.
const _: fn() = || {
    fn exige_send<T: Send>() {}
    exige_send::<CofreDoAlvo>();
};

impl CofreDoAlvo {
    /// Origem escolhida, para a tela decidir o fluxo.
    pub fn origem(&self) -> OrigemCofre {
        match self {
            CofreDoAlvo::Servico(_) => OrigemCofre::Servico,
            CofreDoAlvo::Alternativa(_) => OrigemCofre::AlternativaPropria,
        }
    }

    /// Cofre escolhido, para leitura e diagnostico.
    pub fn cofre(&self) -> &dyn Cofre {
        match self {
            CofreDoAlvo::Servico(cofre) => cofre.as_ref(),
            CofreDoAlvo::Alternativa(cofre) => cofre,
        }
    }

    /// Cofre escolhido, para gravar, revogar, backup e migracao.
    pub fn cofre_mut(&mut self) -> &mut dyn Cofre {
        match self {
            CofreDoAlvo::Servico(cofre) => cofre.as_mut(),
            CofreDoAlvo::Alternativa(cofre) => cofre,
        }
    }

    /// Abre a alternativa criptografada com a senha do usuario.
    ///
    /// No chaveiro do SO a senha nao se aplica e nada e alterado. Na
    /// alternativa, senha errada e arquivo ilegivel devolvem recusa sem
    /// escrita — o cofre ja aberto neste processo nao e descartado.
    pub fn desbloquear_com_senha(&mut self, senha: &str) -> Result<(), DesbloqueioDaAlternativa> {
        match self {
            CofreDoAlvo::Servico(_) => Err(DesbloqueioDaAlternativa::NaoSeAplica),
            CofreDoAlvo::Alternativa(cofre) => {
                cofre.desbloquear(senha).map_err(|erro| match erro {
                    ErroDesbloqueio::SenhaIncorreta => DesbloqueioDaAlternativa::SenhaIncorreta,
                    ErroDesbloqueio::ArquivoIlegivel => DesbloqueioDaAlternativa::ArquivoIlegivel,
                    ErroDesbloqueio::DiretorioInvalido => {
                        DesbloqueioDaAlternativa::DiretorioInvalido
                    }
                })
            }
        }
    }

    /// Executa o desbloqueio grafico do alvo e devolve a vista pos-tentativa
    /// (#2087, S04-y).
    ///
    /// So o chaveiro do SO tem dialogo. Na alternativa propria nada e pedido:
    /// o desbloqueio dela e por senha, e a tela recebe a vista com
    /// `alternativa = true` para oferecer o campo. Nenhum segredo atravessa.
    pub fn desbloquear_grafico(&self, alvo: &crate::credenciais::Alvo, agora: u64) -> Resposta {
        self.desbloquear_grafico_com_modo(alvo, agora, None)
    }

    /// Igual a [`Self::desbloquear_grafico`], mas conhece o modo de inicio do
    /// processo (#2087, S04-ai estendida ao comando de acao).
    ///
    /// Rodando como **servico do sistema** nao existe sessao grafica: pedir o
    /// dialogo do chaveiro ali nao abre nada e a vista devolvida ofereceria de
    /// novo o mesmo dialogo — um beco sem saida, irmão do que a leitura da
    /// credencial ja recusa. Nesse modo o comando nao solicita nada ao SO e
    /// devolve a vista que encaminha para a sessao do usuario. Cofre ja
    /// disponivel ou alternativa propria seguem o caminho normal.
    pub fn desbloquear_grafico_com_modo(
        &self,
        alvo: &crate::credenciais::Alvo,
        agora: u64,
        modo_inicio: Option<crate::setup::ModoInicio>,
    ) -> Resposta {
        match self {
            CofreDoAlvo::Servico(_) => {
                let cofre = self.cofre();
                if modo_inicio == Some(crate::setup::ModoInicio::ServicoSistema)
                    && cofre.estado() == EstadoCofre::Bloqueado
                {
                    return Resposta {
                        resultado: ResultadoDesbloqueio::NaoSolicitado,
                        vista: vista_com_modo(
                            cofre.estado(),
                            EstadoCredencial::Bloqueado,
                            modo_inicio,
                        ),
                    };
                }
                desbloquear_e_reavaliar(cofre, &PedidoDoCofre(cofre), alvo, agora)
            }
            CofreDoAlvo::Alternativa(_) => Resposta {
                resultado: ResultadoDesbloqueio::NaoSolicitado,
                vista: vista_da_sessao_com(self.cofre(), true, agora),
            },
        }
    }
}

/// Monta o cofre do alvo a partir de um conector de transporte e do caminho da
/// alternativa criptografada.
///
/// Chaveiro do SO disponivel -> [`CofreDoAlvo::Servico`]; sem backend ->
/// [`CofreDoAlvo::Alternativa`] bloqueada no caminho dado (nada e criado antes
/// do desbloqueio). Nao existe caminho para texto aberto.
///
/// O conector so prova que o **barramento** do SO abriu; nao prova que exista
/// chaveiro na sessao. Quando o proprio cofre do servico observa
/// [`EstadoCofre::Ausente`] — o mesmo estado em que a tela promete
/// `oferecer_alternativa_criptografada` — fixar o alvo no servico deixaria
/// essa promessa sem caminho: a alternativa nunca seria escolhida e a senha do
/// cofre proprio responderia `nao_se_aplica` para sempre. Por isso a fabrica
/// cai para a alternativa apenas nesse estado; trancado (o SO destranca) e sem
/// permissao (a ACL se corrige) continuam no chaveiro do sistema.
pub fn cofre_do_alvo_com(
    conector: impl FnOnce() -> Option<Box<dyn Transporte + Send>>,
    caminho_alternativa: impl Into<PathBuf>,
) -> CofreDoAlvo {
    let caminho_alternativa = caminho_alternativa.into();
    match conector() {
        Some(transporte) => {
            let servico = CofreSecretService::novo(transporte);
            if servico.estado() == EstadoCofre::Ausente {
                CofreDoAlvo::Alternativa(CofreArquivo::novo(caminho_alternativa))
            } else {
                CofreDoAlvo::Servico(Box::new(servico))
            }
        }
        None => CofreDoAlvo::Alternativa(CofreArquivo::novo(caminho_alternativa)),
    }
}

/// Cofre do alvo no alvo atual, com a alternativa criptografada em
/// `caminho_alternativa` quando o SO nao oferece chaveiro.
pub fn cofre_do_alvo(caminho_alternativa: impl Into<PathBuf>) -> CofreDoAlvo {
    cofre_do_alvo_com(conectar_transporte, caminho_alternativa)
}

#[cfg(any(target_os = "windows", test))]
pub mod credenciais_windows;

#[cfg(any(target_os = "macos", test))]
pub mod credenciais_macos;

#[cfg(target_os = "linux")]
pub mod dbus;
#[cfg(target_os = "linux")]
mod dbus_sincrono;
