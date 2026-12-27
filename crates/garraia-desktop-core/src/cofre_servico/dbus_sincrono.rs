//! Fachada sincrona do `zbus`, que desde a versao 6 so tem API assincrona.
//!
//! O cofre e sincrono de ponta a ponta. Cada operacao roda em
//! `zbus::block_on`, na thread de quem chama; entre duas chamadas, o proprio
//! `zbus` mantem a conexao viva numa thread auxiliar.

use std::pin::Pin;

use futures::StreamExt;
use zbus::message::Message;
use zbus::{OwnedObjectPath, Result, block_on};

pub(super) struct Connection(zbus::Connection);

impl Connection {
    pub(super) fn session() -> Result<Self> {
        block_on(zbus::Connection::session()).map(Self)
    }
}

pub(super) struct Proxy(zbus::Proxy<'static>);

impl Proxy {
    pub(super) fn new(
        conexao: &Connection,
        servico: &'static str,
        caminho: OwnedObjectPath,
        interface: &'static str,
    ) -> Result<Self> {
        block_on(zbus::Proxy::new(&conexao.0, servico, caminho, interface)).map(Self)
    }

    pub(super) fn call<B, R>(&self, metodo: &'static str, corpo: &B) -> Result<R>
    where
        B: serde::Serialize + zbus::DynamicType,
        R: for<'d> zbus::wire::DynamicDeserialize<'d>,
    {
        block_on(self.0.call(metodo, corpo))
    }

    pub(super) fn get_property<T>(&self, nome: &str) -> Result<T>
    where
        T: serde::de::DeserializeOwned + zbus::Type,
    {
        block_on(self.0.get_property(nome))
    }

    pub(super) fn receive_signal(&self, nome: &'static str) -> Result<Sinais> {
        block_on(self.0.receive_signal(nome)).map(|s| Sinais(Box::pin(s)))
    }
}

pub(super) struct Sinais(Pin<Box<zbus::proxy::SignalStream<'static>>>);

impl Sinais {
    /// Bloqueia ate o proximo sinal; `None` quando a conexao fecha.
    pub(super) fn next(&mut self) -> Option<Message> {
        block_on(self.0.next())
    }
}
