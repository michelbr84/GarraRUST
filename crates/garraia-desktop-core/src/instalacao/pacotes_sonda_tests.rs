//! Testes da leitura de pacotes do host (#2094, S11).
//!
//! O que se testa aqui é a **decisão sobre a leitura**, não a máquina: cada
//! caso injeta um leitor falso e afirma o estado resultante. Um host que o
//! leitor não conseguiu medir não pode virar "faltam pacotes" — isso mandaria o
//! usuário instalar o que já tem.

use super::pacotes_linux::{Alvo, Gerenciador, Preparo, comando_de_listagem};
#[cfg(unix)]
use super::pacotes_sonda::executar_com_prazo;
use super::pacotes_sonda::{LeitorDePacotes, Leitura, MotivoNaoMedido, preparo_da_maquina};
#[cfg(unix)]
use std::time::{Duration, Instant};

const OS_RELEASE_UBUNTU: &str = "NAME=\"Ubuntu\"\nID=ubuntu\nID_LIKE=debian\n";
const OS_RELEASE_FEDORA: &str = "NAME=\"Fedora Linux\"\nID=fedora\n";

struct LeitorFalso {
    os_release: Option<String>,
    listagem: Option<String>,
    chamado: std::cell::RefCell<Vec<Gerenciador>>,
}

impl LeitorFalso {
    fn novo(os_release: Option<&str>, listagem: Option<&str>) -> Self {
        Self {
            os_release: os_release.map(str::to_string),
            listagem: listagem.map(str::to_string),
            chamado: std::cell::RefCell::new(Vec::new()),
        }
    }
}

impl LeitorDePacotes for LeitorFalso {
    fn os_release(&self) -> Option<String> {
        self.os_release.clone()
    }

    fn listagem(&self, gerenciador: &Gerenciador) -> Option<String> {
        self.chamado.borrow_mut().push(*gerenciador);
        self.listagem.clone()
    }
}

#[test]
fn ubuntu_com_as_obrigatorias_instaladas_mede_preparo_completo() {
    let leitor = LeitorFalso::novo(
        Some(OS_RELEASE_UBUNTU),
        Some("libwebkit2gtk-4.1-0\nlibgtk-3-0\nlibayatana-appindicator3-1\n"),
    );

    let leitura = preparo_da_maquina(Alvo::Deb, &leitor);

    assert_eq!(
        leitura,
        Leitura::Medido(Preparo::Completo {
            opcionais_faltando: Vec::new()
        }),
        "todas as dependencias do .deb presentes deveriam medir preparo completo"
    );
    assert_eq!(*leitor.chamado.borrow(), vec![Gerenciador::Apt]);
}

#[test]
fn fedora_sem_webkit_mede_bloqueio_com_comando_dnf() {
    let leitor = LeitorFalso::novo(
        Some(OS_RELEASE_FEDORA),
        Some("gtk3\nlibappindicator-gtk3\n"),
    );

    let leitura = preparo_da_maquina(Alvo::Rpm, &leitor);

    match leitura {
        Leitura::Medido(Preparo::Bloqueado {
            faltando, comando, ..
        }) => {
            assert_eq!(faltando, vec!["webkit2gtk4.1"]);
            assert_eq!(comando, "sudo dnf install -y webkit2gtk4.1");
        }
        outro => panic!("esperava bloqueio medido, veio {outro:?}"),
    }
    assert_eq!(*leitor.chamado.borrow(), vec![Gerenciador::Dnf]);
}

#[test]
fn os_release_ilegivel_nao_vira_falta_de_pacotes() {
    // Sem identificar o gerenciador não existe listagem declarada, e inventar
    // uma faria o relatório acusar ausência de tudo. O estado honesto é não
    // medido, com o motivo que a tela pode mostrar.
    let leitor = LeitorFalso::novo(None, Some("libwebkit2gtk-4.1-0\n"));

    let leitura = preparo_da_maquina(Alvo::Deb, &leitor);

    assert_eq!(
        leitura,
        Leitura::NaoMedido(MotivoNaoMedido::GerenciadorNaoIdentificado)
    );
    assert!(
        leitor.chamado.borrow().is_empty(),
        "sem gerenciador identificado nenhuma listagem pode ser executada"
    );
}

#[test]
fn listagem_que_falhou_nao_vira_falta_de_pacotes() {
    let leitor = LeitorFalso::novo(Some(OS_RELEASE_UBUNTU), None);

    let leitura = preparo_da_maquina(Alvo::Deb, &leitor);

    assert_eq!(leitura, Leitura::NaoMedido(MotivoNaoMedido::ListagemFalhou));
    assert_eq!(*leitor.chamado.borrow(), vec![Gerenciador::Apt]);
}

#[test]
fn listagem_vazia_nao_vira_falta_de_pacotes() {
    // `dpkg-query` que responde em branco é coleta incompleta (caminho errado,
    // sandbox, wrapper), não um sistema sem pacote nenhum.
    let leitor = LeitorFalso::novo(Some(OS_RELEASE_UBUNTU), Some("\n  \n"));

    let leitura = preparo_da_maquina(Alvo::Deb, &leitor);

    assert_eq!(leitura, Leitura::NaoMedido(MotivoNaoMedido::ListagemVazia));
}

#[test]
fn comando_de_listagem_declarado_para_cada_gerenciador_conhecido() {
    // O leitor real executa exatamente o par publicado pelo core; aqui só se
    // afirma que a porta de entrada dele (o gerenciador) tem comando.
    assert!(comando_de_listagem(Gerenciador::Apt).is_some());
    assert!(comando_de_listagem(Gerenciador::Dnf).is_some());
    assert!(comando_de_listagem(Gerenciador::Desconhecido).is_none());
}

/// Listagem maior que o buffer do pipe (64 KiB no Linux) volta inteira.
///
/// Um desktop comum passa disso com ~3500 pacotes. Ler o stdout só depois de o
/// filho sair trava os dois: ele bloqueia na escrita, o prazo o mata e a tela
/// diria "listagem falhou" justamente na máquina com mais pacotes.
#[cfg(unix)]
#[test]
fn listagem_maior_que_o_buffer_do_pipe_volta_inteira() {
    let saida = executar_com_prazo("seq", &["1", "50000"], Duration::from_secs(10))
        .expect("listagem grande nao pode estourar o prazo");

    assert!(saida.len() > 64 * 1024, "a amostra precisa passar do pipe");
    assert_eq!(saida.lines().count(), 50_000);
    assert_eq!(saida.lines().last(), Some("50000"));
}

#[cfg(unix)]
#[test]
fn comando_que_nao_termina_e_encerrado_no_prazo() {
    let inicio = Instant::now();

    assert_eq!(
        executar_com_prazo("sleep", &["30"], Duration::from_millis(200)),
        None
    );
    assert!(
        inicio.elapsed() < Duration::from_secs(10),
        "o prazo tem de valer para o processo que nao termina"
    );
}

#[cfg(unix)]
#[test]
fn comando_que_falha_nao_devolve_a_saida_parcial() {
    // Listagem parcial de um comando que saiu != 0 acusaria pacotes ausentes.
    assert_eq!(
        executar_com_prazo("sh", &["-c", "echo gtk3; exit 1"], Duration::from_secs(10)),
        None
    );
}

/// Sonda de host real: executa a consulta declarada nesta máquina.
///
/// `#[ignore]` porque depende do host. Reprova quando a coleta volta vazia —
/// um leitor que "funciona" sem ler nada seria verde falso no gate.
#[test]
#[ignore = "executa a consulta real de pacotes do host (rodar com --ignored)"]
fn sonda_real_le_pacotes_deste_host() {
    let leitor = super::pacotes_sonda::LeitorReal;
    let os_release = leitor.os_release().expect("os-release legivel no host");
    let gerenciador = super::pacotes_linux::gerenciador_do_os_release(&os_release);
    if gerenciador == Gerenciador::Desconhecido {
        eprintln!("host fora das familias anunciadas nesta entrega: leitura honesta");
        return;
    }
    let listagem = leitor
        .listagem(&gerenciador)
        .expect("listagem legivel no host");
    let presentes = super::pacotes_linux::presentes_da_listagem(&listagem);
    assert!(
        !presentes.is_empty(),
        "coleta vazia nao prova nada: o gerenciador respondeu sem pacotes"
    );
    eprintln!(
        "host real: {gerenciador:?}, {} pacotes lidos",
        presentes.len()
    );
}
