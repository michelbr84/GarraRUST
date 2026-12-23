//! Leitura real dos pacotes do host, antes de a interface depender deles (#2094, S11).
//!
//! Separação igual à de [`super::sonda_host`]: a **decisão** já vive em
//! [`super::pacotes_linux`] (pura e coberta em qualquer host); aqui mora a
//! **obtenção** — ler `/etc/os-release` e executar o comando de listagem que o
//! core declara —, atrás de [`LeitorDePacotes`], para que os testes injetem um
//! host falso e nenhuma leitura real esconda caminho não testado.
//!
//! # Regras
//!
//! - Leitura que não concluiu é [`Leitura::NaoMedido`], nunca [`Preparo`]: um
//!   `dpkg-query` que falhou, ou que respondeu em branco, não prova ausência de
//!   pacote e não pode mandar o usuário instalar o que já tem.
//! - O programa e os argumentos vêm de [`comando_de_listagem`]; esta camada não
//!   monta shell e não interpola texto — não há `sudo` nem `sh -c` aqui.
//! - Execução tem prazo: um gerenciador travado (lock de outro `apt`) não pode
//!   segurar a abertura da janela indefinidamente.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use super::pacotes_linux::{
    Alvo, Gerenciador, Preparo, comando_de_listagem, gerenciador_do_os_release, preparo_do_sistema,
    presentes_da_listagem,
};

/// Prazo da consulta de pacotes. `dpkg-query -W` num sistema comum responde em
/// menos de um segundo; o teto existe para lock alheio e host lento.
pub const PRAZO_LISTAGEM: Duration = Duration::from_secs(10);

/// O que a leitura precisa do host. Implementado de verdade por [`LeitorReal`]
/// e por um host falso nos testes.
pub trait LeitorDePacotes {
    /// Conteúdo de `/etc/os-release`, ou `None` quando ilegível.
    fn os_release(&self) -> Option<String>;

    /// Saída da listagem "um nome por linha" para o gerenciador identificado.
    fn listagem(&self, gerenciador: &Gerenciador) -> Option<String>;
}

/// Por que a leitura não concluiu. Cada motivo vira texto distinto na tela:
/// "não consegui identificar sua distribuição" não é "faltam pacotes".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotivoNaoMedido {
    /// `/etc/os-release` ilegível ou fora das famílias anunciadas.
    GerenciadorNaoIdentificado,
    /// O comando declarado não rodou, saiu diferente de zero, estourou o prazo
    /// ou devolveu bytes que não são UTF-8.
    ListagemFalhou,
    /// O comando respondeu em branco: coleta incompleta, não sistema vazio.
    ListagemVazia,
}

/// Resultado da leitura: preparo medido, ou o motivo de não ter sido medido.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Leitura {
    Medido(Preparo),
    NaoMedido(MotivoNaoMedido),
}

/// Mede o preparo de dependências nativas a partir do host.
///
/// A ordem importa: sem gerenciador identificado nenhuma listagem é executada —
/// rodar `dpkg-query` num sistema cujo gerenciador não foi reconhecido mediria
/// outra coisa e o relatório sairia como "faltam pacotes".
pub fn preparo_da_maquina<L: LeitorDePacotes + ?Sized>(alvo: Alvo, leitor: &L) -> Leitura {
    let Some(os_release) = leitor.os_release() else {
        return Leitura::NaoMedido(MotivoNaoMedido::GerenciadorNaoIdentificado);
    };
    let gerenciador = gerenciador_do_os_release(&os_release);
    if comando_de_listagem(gerenciador).is_none() {
        return Leitura::NaoMedido(MotivoNaoMedido::GerenciadorNaoIdentificado);
    }
    let Some(listagem) = leitor.listagem(&gerenciador) else {
        return Leitura::NaoMedido(MotivoNaoMedido::ListagemFalhou);
    };
    if presentes_da_listagem(&listagem).is_empty() {
        return Leitura::NaoMedido(MotivoNaoMedido::ListagemVazia);
    }
    Leitura::Medido(preparo_do_sistema(alvo, &os_release, &listagem))
}

/// Leitor do host de verdade: `/etc/os-release` e o comando declarado.
#[derive(Debug, Clone, Copy, Default)]
pub struct LeitorReal;

impl LeitorDePacotes for LeitorReal {
    fn os_release(&self) -> Option<String> {
        ler_arquivo(Path::new("/etc/os-release"))
    }

    fn listagem(&self, gerenciador: &Gerenciador) -> Option<String> {
        let comando = comando_de_listagem(*gerenciador)?;
        executar_com_prazo(comando.programa, comando.argumentos, PRAZO_LISTAGEM)
    }
}

fn ler_arquivo(caminho: &Path) -> Option<String> {
    std::fs::read_to_string(caminho).ok()
}

/// Executa o par declarado sem shell e devolve a saída quando sai em zero.
///
/// O stdout é drenado por uma thread **enquanto** o filho roda: a listagem de
/// um desktop passa do buffer do pipe (64 KiB no Linux), e ler só depois da
/// saída travaria o filho na escrita até o prazo matá-lo.
///
/// `try_wait` em laço em vez de `wait`: o prazo precisa valer também para o
/// processo que não termina, e `shell`/`sudo` nunca entram na linha. A thread
/// não é aguardada com `join`: um neto que herdou o pipe o manteria aberto, e o
/// prazo tem de valer também nesse caso.
pub(super) fn executar_com_prazo(
    programa: &str,
    argumentos: &[&str],
    prazo: Duration,
) -> Option<String> {
    let limite = Instant::now() + prazo;
    let mut filho = Command::new(programa)
        .args(argumentos)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let (envia, recebe) = mpsc::channel();
    if let Some(mut stdout) = filho.stdout.take() {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let lido = stdout.read_to_end(&mut bytes).map(|_| bytes);
            // Quem esperava pode ter desistido no prazo; não há o que fazer.
            let _ = envia.send(lido);
        });
    }
    loop {
        match filho.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    return None;
                }
                break;
            }
            Ok(None) if Instant::now() < limite => {
                std::thread::sleep(Duration::from_millis(25));
            }
            Ok(None) | Err(_) => {
                let _ = filho.kill();
                let _ = filho.wait();
                return None;
            }
        }
    }
    let resta = limite.saturating_duration_since(Instant::now());
    let bytes = recebe.recv_timeout(resta).ok()?.ok()?;
    String::from_utf8(bytes).ok()
}
