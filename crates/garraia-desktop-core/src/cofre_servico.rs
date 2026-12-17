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

use crate::credenciais::{Alvo, Cofre, ErroCofre, EstadoCofre, Segredo};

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

impl Transporte for Box<dyn Transporte> {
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
pub fn conectar_transporte() -> Option<Box<dyn Transporte>> {
    #[cfg(target_os = "linux")]
    {
        dbus::Dbus::conectar().map(|d| Box::new(d) as Box<dyn Transporte>)
    }
    #[cfg(target_os = "windows")]
    {
        Some(Box::new(credenciais_windows::CredenciaisWindows::novo()) as Box<dyn Transporte>)
    }
    #[cfg(target_os = "macos")]
    {
        Some(Box::new(credenciais_macos::CredenciaisMacos::novo()) as Box<dyn Transporte>)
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
pub fn cofre_com(conector: impl FnOnce() -> Option<Box<dyn Transporte>>) -> Box<dyn Cofre> {
    match conector() {
        Some(transporte) => Box::new(CofreSecretService::novo(transporte)),
        None => Box::new(CofreIndisponivel),
    }
}

/// Cofre do sistema no alvo atual.
///
/// Linux: Secret Service via D-Bus. Windows: Credential Manager. macOS:
/// Keychain. Demais alvos: [`CofreIndisponivel`] (nunca texto aberto).
pub fn cofre_do_sistema() -> Box<dyn Cofre> {
    cofre_com(conectar_transporte)
}

#[cfg(any(target_os = "windows", test))]
pub mod credenciais_windows;

#[cfg(any(target_os = "macos", test))]
pub mod credenciais_macos;

#[cfg(target_os = "linux")]
pub mod dbus;
