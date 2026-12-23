//! Testes da leitura de pacotes do host (#2094, S11).
//!
//! O que se testa aqui é a **decisão sobre a leitura**, não a máquina: cada
//! caso injeta um leitor falso e afirma o estado resultante. Um host que o
//! leitor não conseguiu medir não pode virar "faltam pacotes" — isso mandaria o
//! usuário instalar o que já tem.

use super::pacotes_linux::{Alvo, Gerenciador, Preparo, comando_de_listagem};
use super::pacotes_sonda::{LeitorDePacotes, Leitura, MotivoNaoMedido, preparo_da_maquina};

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
