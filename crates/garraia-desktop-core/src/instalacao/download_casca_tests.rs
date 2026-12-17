//! A camada que a casca chama: vista de sucesso e de falha do download (#2085).
//!
//! Estes testes rodam o mesmo caminho do comando Tauri — [`super::download_casca::baixar`] —
//! contra um servidor HTTP local, para que a matriz de falhas não fique só na
//! crate de transporte.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use garraia_setup_transport::{ErroTransporte, Pedido};

use super::download_casca::{
    ACAO_ESCOLHER_PASTA, ACAO_LIBERAR_ESPACO, ACAO_TENTAR_DE_NOVO, ErroDownloadVista, baixar,
    baixar_da_release,
};

fn dir(nome: &str) -> std::path::PathBuf {
    let base = std::env::temp_dir().join(format!(
        "garra-download-casca-{nome}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    base
}

/// Servidor mínimo: responde um corpo fixo por conexão e guarda os pedidos.
struct Servidor {
    url: String,
    pedidos: Arc<Mutex<Vec<String>>>,
}

impl Servidor {
    fn novo(corpo: Vec<u8>, status: u16, cortar: bool) -> Self {
        let escuta = TcpListener::bind("127.0.0.1:0").unwrap();
        let endereco = escuta.local_addr().unwrap();
        let pedidos = Arc::new(Mutex::new(Vec::new()));
        let guardados = Arc::clone(&pedidos);
        std::thread::spawn(move || {
            for fluxo in escuta.incoming() {
                let Ok(mut fluxo) = fluxo else { continue };
                let mut leitor = BufReader::new(fluxo.try_clone().unwrap());
                let mut cabecalho = String::new();
                loop {
                    let mut linha = String::new();
                    if leitor.read_line(&mut linha).unwrap_or(0) == 0 {
                        break;
                    }
                    if linha == "\r\n" {
                        break;
                    }
                    cabecalho.push_str(&linha);
                }
                guardados.lock().unwrap().push(cabecalho.clone());

                let motivo = if status == 200 {
                    "OK"
                } else {
                    "Partial Content"
                };
                let corpo: &[u8] = &corpo;
                let _ = write!(
                    fluxo,
                    "HTTP/1.1 {status} {motivo}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    corpo.len()
                );
                let _ = fluxo.write_all(corpo);
                if cortar {
                    let _ = fluxo.flush();
                    let _ = fluxo.shutdown(std::net::Shutdown::Both);
                }
            }
        });
        Self {
            url: format!("http://{endereco}/artefato"),
            pedidos,
        }
    }

    fn pedidos(&self) -> Vec<String> {
        self.pedidos.lock().unwrap().clone()
    }
}

fn sem_cancelar() -> AtomicBool {
    AtomicBool::new(false)
}

fn sha(corpo: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let resumo = Sha256::digest(corpo);
    resumo.iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn download_bem_sucedido_chega_a_tela_como_baixado_e_verificado() {
    let corpo = b"artefato do garra".to_vec();
    let servidor = Servidor::novo(corpo.clone(), 200, false);
    let base = dir("ok");
    let mut pedido = Pedido::novo(
        servidor.url.clone(),
        base.join("a.part"),
        base.join("a"),
        corpo.len() as u64,
    );
    pedido.sha256 = Some(sha(&corpo));

    let vistos = Arc::new(Mutex::new(Vec::new()));
    let registro = Arc::clone(&vistos);
    let vista = baixar(&pedido, &sem_cancelar(), move |feitos, total| {
        registro.lock().unwrap().push((feitos, total));
    })
    .expect("download");

    assert_eq!(vista.codigo, "baixado");
    assert_eq!(vista.bytes, corpo.len() as u64);
    assert!(vista.verificado, "checksum conferido antes do rename");
    assert!(std::fs::read(&pedido.destino).unwrap() == corpo);
    let vistos = vistos.lock().unwrap().clone();
    assert!(vistos.len() >= 2, "progresso reportado: {vistos:?}");
    assert_eq!(
        *vistos.last().unwrap(),
        (corpo.len() as u64, corpo.len() as u64)
    );
}

#[test]
fn espaco_insuficiente_pede_liberar_espaco_e_nao_tenta_de_novo() {
    let base = dir("espaco");
    let mut pedido = Pedido::novo(
        "http://127.0.0.1:9/artefato",
        base.join("a.part"),
        base.join("a"),
        10_000,
    );
    pedido.espaco_livre = Some(10);

    let erro = baixar(&pedido, &sem_cancelar(), |_, _| {}).expect_err("recusa antes do socket");

    assert_eq!(erro.codigo, "sem_espaco");
    assert_eq!(erro.acao, Some(ACAO_LIBERAR_ESPACO));
    assert_ne!(erro.acao, Some(ACAO_TENTAR_DE_NOVO));
    assert!(
        erro.mensagem.contains("espaco insuficiente"),
        "{}",
        erro.mensagem
    );
}

#[test]
fn sem_permissao_manda_escolher_outra_pasta() {
    let erro = ErroDownloadVista::de(
        &ErroTransporte::Permissao("/caminho/protegido".to_string()),
        100,
    );
    assert_eq!(erro.codigo, "sem_permissao");
    assert_eq!(erro.acao, Some(ACAO_ESCOLHER_PASTA));
}

#[test]
fn erro_transitorio_oferece_tentar_de_novo_preservando_o_parcial() {
    let corpo: Vec<u8> = (0..2000u32).map(|i| (i % 251) as u8).collect();
    // Servidor que manda 300 bytes e corta: rede caindo no meio. Primeira
    // tentativa não pede Range, então a resposta é 200; um 206 aqui seria
    // resposta de retomada sem faixa e o transporte a recusa (ver teste da
    // faixa inválida).
    let servidor = Servidor::novo(corpo[..300].to_vec(), 200, true);
    let base = dir("curto");
    let pedido = Pedido::novo(
        servidor.url.clone(),
        base.join("a.part"),
        base.join("a"),
        corpo.len() as u64,
    );

    let erro = baixar(&pedido, &sem_cancelar(), |_, _| {}).expect_err("corpo curto");

    assert_eq!(erro.codigo, "transporte");
    assert_eq!(erro.acao, Some(ACAO_TENTAR_DE_NOVO));
    assert_eq!(erro.total, corpo.len() as u64);
    assert!(erro.bytes > 0, "a vista informa o que ja chegou");
    assert!(pedido.parcial.exists(), "retomar depende do parcial");
    assert!(!pedido.destino.exists(), "nada e entregue pela metade");
}

#[test]
fn faixa_de_retomada_invalida_pede_tentar_de_novo_e_informa_o_parcial() {
    // O transporte recusou um 206 que começava fora do byte pedido. Para a
    // tela isso é transporte, não checksum: nada foi entregue e o parcial
    // continua no disco com os bytes que já tinha.
    let erro = ErroDownloadVista::de(
        &ErroTransporte::FaixaInvalida {
            esperado: 400,
            faixa: "bytes 0-599/1000".to_string(),
        },
        1000,
    );
    assert_eq!(erro.codigo, "faixa_invalida");
    assert_eq!(erro.acao, Some(ACAO_TENTAR_DE_NOVO));
    assert_eq!(
        erro.bytes, 400,
        "a vista informa o que ja estava no parcial"
    );
    assert_eq!(erro.total, 1000);
}

#[test]
fn cancelamento_nao_oferece_repetir_a_mesma_chamada() {
    let corpo: Vec<u8> = (0..1000u32).map(|i| (i % 251) as u8).collect();
    let servidor = Servidor::novo(corpo.clone(), 200, false);
    let base = dir("cancelado");
    let pedido = Pedido::novo(
        servidor.url.clone(),
        base.join("a.part"),
        base.join("a"),
        corpo.len() as u64,
    );
    let cancelado = AtomicBool::new(true);

    let erro = baixar(&pedido, &cancelado, |_, _| {}).expect_err("cancelado");

    assert_eq!(erro.codigo, "cancelado");
    assert_eq!(erro.acao, None, "cancelar foi escolha do usuario");
    assert!(
        pedido.parcial.exists(),
        "o parcial fica para a proxima tentativa"
    );
    assert_eq!(std::fs::metadata(&pedido.parcial).unwrap().len(), 0);
}

#[test]
fn checksum_divergente_oferece_tentar_de_novo_e_apaga_o_parcial() {
    let corpo = b"conteudo".to_vec();
    let servidor = Servidor::novo(corpo.clone(), 200, false);
    let base = dir("checksum");
    let mut pedido = Pedido::novo(
        servidor.url.clone(),
        base.join("a.part"),
        base.join("a"),
        corpo.len() as u64,
    );
    pedido.sha256 = Some(sha(b"outra coisa"));

    let erro = baixar(&pedido, &sem_cancelar(), |_, _| {}).expect_err("checksum");

    assert_eq!(erro.codigo, "checksum_invalido");
    assert_eq!(erro.acao, Some(ACAO_TENTAR_DE_NOVO));
    assert!(
        !pedido.parcial.exists(),
        "parcial corrompido nao serve para retomar"
    );
    assert!(!pedido.destino.exists());
    assert!(!servidor.pedidos().is_empty());
}

#[test]
fn http_de_erro_nao_entrega_arquivo_nem_esconde_o_status() {
    let servidor = Servidor::novo(b"nao".to_vec(), 503, false);
    let base = dir("http-erro");
    let pedido = Pedido::novo(
        servidor.url.clone(),
        base.join("a.part"),
        base.join("a"),
        100,
    );

    let erro = baixar(&pedido, &sem_cancelar(), |_, _| {}).expect_err("http 503");

    assert_eq!(erro.codigo, "transporte");
    assert!(erro.mensagem.contains("503"), "{}", erro.mensagem);
    assert!(!pedido.destino.exists());
}

/// Revisão de segurança do #2191: a URL do comando vem da tela. Fora da
/// release oficial nada é baixado — nem do servidor local que responderia.
#[test]
fn url_fora_da_release_oficial_e_recusada_antes_do_socket() {
    let servidor = Servidor::novo(b"qualquer coisa".to_vec(), 200, false);
    let base = dir("fora-da-release");
    let pedido = Pedido::novo(
        servidor.url.clone(),
        base.join("a.part"),
        base.join("a"),
        14,
    );
    let erro = baixar_da_release(&pedido, &AtomicBool::new(false), |_, _| {})
        .expect_err("loopback nao e a release oficial");
    assert_eq!(erro.codigo, "url_invalida");
    assert!(
        servidor.pedidos().is_empty(),
        "nenhum pedido chegou ao servidor"
    );
    assert!(!pedido.parcial.exists());
    assert!(!pedido.destino.exists());
}

/// Alvo cujo DNS resolve para rede interna (achado 3 do #2191) tem código
/// próprio e **não** oferece "tentar de novo": repetir a mesma URL só repete a
/// recusa.
#[test]
fn alvo_interno_tem_codigo_proprio_e_nao_oferece_repetir() {
    let erro = ErroDownloadVista::de(
        &ErroTransporte::AlvoInterno("artefato.exemplo -> 169.254.169.254:443".to_string()),
        1024,
    );
    assert_eq!(erro.codigo, "alvo_interno");
    assert_eq!(erro.acao, None);
    assert!(
        erro.mensagem.contains("169.254.169.254"),
        "a tela precisa dizer qual endereco foi recusado: {}",
        erro.mensagem
    );
}

// ── Pedido amarrado ao resolver (#2085, revisão do #2191, achado 5) ─────────

mod pedido_da_tela {
    use std::path::{Path, PathBuf};

    use crate::instalacao::download_casca::pedido_da_tela;
    use crate::instalacao::resolver::{DownloadDaTela, PedidoOficial};

    const ASSET: &str = "garraia-linux-x86_64";
    const HASH: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    fn oficial() -> PedidoOficial {
        PedidoOficial {
            asset: ASSET.to_owned(),
            url: format!(
                "https://github.com/michelbr84/GarraRUST/releases/download/v0.6.0/{ASSET}"
            ),
            sha256: HASH.to_owned(),
            total: 12_345,
            assinatura_url: None,
        }
    }

    fn programa() -> PathBuf {
        if cfg!(windows) {
            PathBuf::from(r"C:\Garra")
        } else {
            PathBuf::from("/opt/garra")
        }
    }

    fn tela<'a>(p: &'a PedidoOficial, parcial: &'a Path, destino: &'a Path) -> DownloadDaTela<'a> {
        DownloadDaTela {
            url: &p.url,
            parcial,
            destino,
            total: p.total,
            sha256: None,
        }
    }

    #[test]
    fn pedido_conferido_sai_com_checksum_e_espaco_mesmo_sem_a_tela_mandar() {
        let p = oficial();
        let destino = programa().join(ASSET);
        let parcial = programa().join(format!("{ASSET}.part"));
        let pedido = pedido_da_tela(
            Some(&p),
            Some(&programa()),
            &tela(&p, &parcial, &destino),
            Some(99),
        )
        .expect("o proprio pedido passa");
        assert_eq!(pedido.url, p.url);
        assert_eq!(pedido.destino, destino);
        assert_eq!(pedido.parcial, parcial);
        assert_eq!(pedido.total, 12_345);
        assert_eq!(pedido.sha256.as_deref(), Some(HASH));
        assert_eq!(pedido.espaco_livre, Some(99));
    }

    #[test]
    fn sem_pedido_resolvido_nada_e_baixado() {
        let p = oficial();
        let destino = programa().join(ASSET);
        let parcial = programa().join(format!("{ASSET}.part"));
        let erro = pedido_da_tela(None, Some(&programa()), &tela(&p, &parcial, &destino), None)
            .expect_err("a tela nao inventa pedido");
        assert_eq!(erro.codigo, "pedido_ausente");
        assert_eq!(erro.acao, None);
    }

    #[test]
    fn sem_destino_gravado_nada_e_baixado() {
        let p = oficial();
        let destino = programa().join(ASSET);
        let parcial = programa().join(format!("{ASSET}.part"));
        let erro = pedido_da_tela(Some(&p), None, &tela(&p, &parcial, &destino), None)
            .expect_err("destino vem das escolhas gravadas");
        assert_eq!(erro.codigo, "destino_ausente");
    }

    #[test]
    fn destino_escolhido_pela_tela_e_recusado_sem_oferecer_repetir() {
        let p = oficial();
        let fora = std::env::temp_dir().join("autostart");
        let destino = fora.join("garra.desktop");
        let parcial = fora.join("garra.desktop.part");
        let erro = pedido_da_tela(
            Some(&p),
            Some(&programa()),
            &tela(&p, &parcial, &destino),
            None,
        )
        .expect_err("destino arbitrario nao vira pedido");
        assert_eq!(erro.codigo, "pedido_divergente");
        assert_eq!(erro.acao, None);
        assert_eq!(erro.total, 12_345);
        assert!(erro.mensagem.contains("destino"), "{}", erro.mensagem);
    }
}
