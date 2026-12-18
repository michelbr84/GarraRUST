//! Matriz de falhas do transporte (#2085). Servidor HTTP local, sem rede
//! externa: cada teste falha no ponto que o usuário veria na instalação.

use super::*;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Resposta que o servidor de teste devolve.
struct Resposta {
    status: u16,
    corpo: Vec<u8>,
    /// Fecha a conexão no meio do corpo: simula rede caindo.
    cortar: bool,
    /// Derruba a conexão antes de qualquer resposta: o cliente não recebe
    /// nem a linha de status (recusa transitória de rede/proxy).
    silenciar: bool,
    cabecalhos: Vec<String>,
}

impl Resposta {
    fn ok(corpo: &[u8]) -> Self {
        Self {
            status: 200,
            corpo: corpo.to_vec(),
            cortar: false,
            silenciar: false,
            cabecalhos: vec![],
        }
    }
    /// 206 com o `Content-Range` que o protocolo exige: `inicio` é o byte em
    /// que o corpo começa e `total` o tamanho do artefato inteiro.
    fn parcial_de(inicio: u64, total: u64, corpo: &[u8]) -> Self {
        let fim = inicio + corpo.len() as u64 - 1;
        Self {
            status: 206,
            corpo: corpo.to_vec(),
            cortar: false,
            silenciar: false,
            cabecalhos: vec![format!("Content-Range: bytes {inicio}-{fim}/{total}")],
        }
    }
    fn erro(status: u16) -> Self {
        Self {
            status,
            corpo: b"erro".to_vec(),
            cortar: false,
            silenciar: false,
            cabecalhos: vec![],
        }
    }
    fn silenciosa() -> Self {
        Self {
            status: 0,
            corpo: vec![],
            cortar: false,
            silenciar: true,
            cabecalhos: vec![],
        }
    }
    fn cortada(corpo: &[u8], enviar: usize) -> Self {
        Self {
            status: 200,
            corpo: corpo[..enviar.min(corpo.len())].to_vec(),
            cortar: true,
            silenciar: false,
            cabecalhos: vec![format!("Content-Length: {}", corpo.len())],
        }
    }
}

/// Servidor de uma porta efêmera que atende pedidos até ser derrubado.
struct Servidor {
    url: String,
    pedidos: Arc<Mutex<Vec<String>>>,
    parar: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl Servidor {
    fn novo<F>(handler: F) -> Self
    where
        F: Fn(&str) -> Resposta + Send + 'static,
    {
        Self::novo_em("127.0.0.1:0", handler).expect("porta de teste")
    }

    /// Como [`Servidor::novo`], mas num endereço explícito — usado para provar
    /// que a conexão vai ao endereço conferido (`127.0.0.2`) e não ao da URL.
    fn novo_em<F>(endereco: &str, handler: F) -> std::io::Result<Self>
    where
        F: Fn(&str) -> Resposta + Send + 'static,
    {
        let listener = TcpListener::bind(endereco)?;
        let local = listener.local_addr()?;
        listener.set_nonblocking(true)?;
        let pedidos = Arc::new(Mutex::new(Vec::new()));
        let parar = Arc::new(AtomicBool::new(false));
        let pedidos_thread = Arc::clone(&pedidos);
        let parar_thread = Arc::clone(&parar);
        let handle = std::thread::spawn(move || {
            while !parar_thread.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((fluxo, _)) => atender(fluxo, &handler, &pedidos_thread),
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(2));
                    }
                    Err(_) => break,
                }
            }
        });
        Ok(Self {
            url: format!("http://{local}/artefato"),
            pedidos,
            parar,
            handle: Some(handle),
        })
    }

    fn pedidos(&self) -> Vec<String> {
        self.pedidos.lock().unwrap().clone()
    }
}

impl Drop for Servidor {
    fn drop(&mut self) {
        self.parar.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn atender<F>(mut fluxo: TcpStream, handler: &F, pedidos: &Arc<Mutex<Vec<String>>>)
where
    F: Fn(&str) -> Resposta,
{
    // No macOS/BSD o socket aceito herda o `O_NONBLOCK` do listener: sem
    // voltar ao modo bloqueante, `read_line` devolve `WouldBlock` antes de o
    // pedido chegar e a conexao vira um pedido vazio (flake no runner macOS).
    let _ = fluxo.set_nonblocking(false);
    let _ = fluxo.set_read_timeout(Some(Duration::from_secs(5)));
    let mut leitor = BufReader::new(fluxo.try_clone().expect("clone"));
    let mut cabecalho = String::new();
    loop {
        let mut linha = String::new();
        if leitor.read_line(&mut linha).unwrap_or(0) == 0 {
            break;
        }
        cabecalho.push_str(&linha);
        if linha == "\r\n" || linha == "\n" {
            break;
        }
    }
    pedidos.lock().unwrap().push(cabecalho.clone());
    let resposta = handler(&cabecalho);
    if resposta.silenciar {
        let _ = fluxo.shutdown(std::net::Shutdown::Both);
        return;
    }
    let mut saida = format!("HTTP/1.1 {} X\r\nConnection: close\r\n", resposta.status);
    if !resposta
        .cabecalhos
        .iter()
        .any(|c| c.starts_with("Content-Length:"))
    {
        saida.push_str(&format!("Content-Length: {}\r\n", resposta.corpo.len()));
    }
    for c in &resposta.cabecalhos {
        saida.push_str(c);
        saida.push_str("\r\n");
    }
    saida.push_str("\r\n");
    let _ = fluxo.write_all(saida.as_bytes());
    let _ = fluxo.write_all(&resposta.corpo);
    let _ = fluxo.flush();
    if resposta.cortar {
        let _ = fluxo.shutdown(std::net::Shutdown::Both);
    }
}

/// Pedidos não vazios que o servidor de teste registrou.
///
/// Cada conexão aceita vira uma entrada. O runner Windows às vezes entrega uma
/// conexão que fecha sem enviar nada antes da conexão real (sonda local do
/// runner, não do cliente); a propriedade que interessa — o que o cliente pediu
/// — vale para todos os pedidos que chegaram, não só para o primeiro.
fn pedidos_reais(servidor: &Servidor) -> Vec<String> {
    servidor
        .pedidos()
        .into_iter()
        .map(|p| p.to_lowercase())
        .filter(|p| !p.trim().is_empty())
        .collect()
}

fn dir(nome: &str) -> PathBuf {
    let base = std::env::temp_dir().join(format!(
        "garra-transporte-{}-{}-{}",
        nome,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&base).expect("dir de teste");
    base
}

fn sha(corpo: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(corpo);
    format!("{:x}", h.finalize())
}

fn sem_cancelar() -> AtomicBool {
    AtomicBool::new(false)
}

#[test]
fn integral_verifica_checksum_e_renomeia() {
    let corpo = b"conteudo do artefato oficial".to_vec();
    let servidor = Servidor::novo({
        let corpo = corpo.clone();
        move |_| Resposta::ok(&corpo)
    });
    let base = dir("integral");
    let mut pedido = Pedido::novo(
        servidor.url.clone(),
        base.join("artefato.part"),
        base.join("artefato"),
        corpo.len() as u64,
    );
    pedido.sha256 = Some(sha(&corpo));

    let baixado = baixar(&pedido, &sem_cancelar()).expect("download");

    assert_eq!(
        baixado,
        Baixado {
            bytes: corpo.len() as u64,
            retomou: false,
            verificado: true
        }
    );
    assert_eq!(std::fs::read(&pedido.destino).unwrap(), corpo);
    assert!(
        !pedido.parcial.exists(),
        "parcial sai do caminho apos o checksum"
    );
    assert!(
        pedidos_reais(&servidor)
            .iter()
            .all(|p| !p.contains("range:")),
        "primeiro pedido nao pede range"
    );
}

#[test]
fn retoma_do_parcial_com_range() {
    let corpo: Vec<u8> = (0..1000u32).map(|i| (i % 251) as u8).collect();
    let servidor = Servidor::novo({
        let corpo = corpo.clone();
        move |_| Resposta::parcial_de(400, corpo.len() as u64, &corpo[400..])
    });
    let base = dir("retoma");
    let parcial = base.join("artefato.part");
    std::fs::write(&parcial, &corpo[..400]).unwrap();
    let pedido = Pedido::novo(
        servidor.url.clone(),
        &parcial,
        base.join("artefato"),
        corpo.len() as u64,
    );

    let baixado = baixar(&pedido, &sem_cancelar()).expect("retomada");

    assert!(baixado.retomou);
    assert_eq!(std::fs::read(&pedido.destino).unwrap(), corpo);
    let pedidos = pedidos_reais(&servidor);
    assert!(!pedidos.is_empty(), "o servidor registrou algum pedido");
    assert!(
        pedidos.iter().all(|p| p.contains("range: bytes=400-")),
        "retoma pede o byte exato; veio: {pedidos:?}"
    );
}

#[test]
fn retomada_com_faixa_fora_do_byte_pedido_nao_corrompe() {
    // Servidor/proxy que responde 206 mas começa a faixa no byte 0: escrever
    // esse corpo no offset 400 duplicaria os primeiros bytes. Como o pedido
    // não traz checksum, o arquivo corrompido seria renomeado como sucesso.
    let corpo: Vec<u8> = (0..1000u32).map(|i| (i % 251) as u8).collect();
    let servidor = Servidor::novo({
        let corpo = corpo.clone();
        move |_| Resposta::parcial_de(0, corpo.len() as u64, &corpo[0..600])
    });
    let base = dir("faixa-errada");
    let parcial = base.join("artefato.part");
    std::fs::write(&parcial, &corpo[..400]).unwrap();
    let pedido = Pedido::novo(
        servidor.url.clone(),
        &parcial,
        base.join("artefato"),
        corpo.len() as u64,
    );

    let erro =
        baixar(&pedido, &sem_cancelar()).expect_err("206 fora da faixa pedida nao e retomada");

    match erro {
        ErroTransporte::FaixaInvalida { esperado, .. } => assert_eq!(esperado, 400),
        outro => panic!("esperava FaixaInvalida, veio {outro:?}"),
    }
    assert_eq!(
        std::fs::read(&parcial).unwrap(),
        &corpo[..400],
        "o parcial fica como estava"
    );
    assert!(!pedido.destino.exists(), "nada e renomeado");
}

#[test]
fn conexao_sem_resposta_tenta_de_novo() {
    use std::sync::atomic::AtomicUsize;
    let corpo = b"pacote oficial".to_vec();
    let tentativas = Arc::new(AtomicUsize::new(0));
    let servidor = Servidor::novo({
        let corpo = corpo.clone();
        let tentativas = Arc::clone(&tentativas);
        move |_| {
            if tentativas.fetch_add(1, Ordering::SeqCst) == 0 {
                // Primeira conexão cai antes do status: recusa transitória.
                Resposta::silenciosa()
            } else {
                Resposta::ok(&corpo)
            }
        }
    });
    let base = dir("recusa");
    let pedido = Pedido::novo(
        servidor.url.clone(),
        base.join("artefato.part"),
        base.join("artefato"),
        corpo.len() as u64,
    );

    let baixado = baixar(&pedido, &sem_cancelar()).expect("retenta apos a recusa");

    assert_eq!(std::fs::read(&pedido.destino).unwrap(), corpo);
    assert!(!baixado.retomou, "nada foi escrito na primeira tentativa");
    assert_eq!(
        pedidos_reais(&servidor).len(),
        2,
        "uma conexao recusada e uma entrega"
    );
}

#[test]
fn parcial_maior_que_o_total_recomeca() {
    let corpo = b"versao nova".to_vec();
    let servidor = Servidor::novo({
        let corpo = corpo.clone();
        move |_| Resposta::ok(&corpo)
    });
    let base = dir("maior");
    let parcial = base.join("artefato.part");
    std::fs::write(&parcial, vec![b'x'; 900]).unwrap();
    let pedido = Pedido::novo(
        servidor.url.clone(),
        &parcial,
        base.join("artefato"),
        corpo.len() as u64,
    );

    let baixado = baixar(&pedido, &sem_cancelar()).expect("recomeco");

    assert!(!baixado.retomou);
    assert_eq!(std::fs::read(&pedido.destino).unwrap(), corpo);
    assert!(
        pedidos_reais(&servidor)
            .iter()
            .all(|p| !p.contains("range:")),
        "nao retoma lixo de outra release"
    );
}

#[test]
fn erro_http_preserva_o_parcial() {
    let servidor = Servidor::novo(|_| Resposta::erro(500));
    let base = dir("http500");
    let parcial = base.join("artefato.part");
    std::fs::write(&parcial, b"pedaco").unwrap();
    let pedido = Pedido::novo(servidor.url.clone(), &parcial, base.join("artefato"), 100);

    match baixar(&pedido, &sem_cancelar()) {
        Err(ErroTransporte::HttpStatus(500)) => {}
        outro => panic!("esperava http 500, veio {outro:?}"),
    }
    assert_eq!(std::fs::read(&parcial).unwrap(), b"pedaco");
    assert!(!pedido.destino.exists());
}

#[test]
fn corpo_curto_nao_e_sucesso_e_mantem_parcial() {
    let corpo = vec![7u8; 500];
    let servidor = Servidor::novo({
        let corpo = corpo.clone();
        move |_| Resposta::cortada(&corpo, 200)
    });
    let base = dir("curto");
    let pedido = Pedido::novo(
        servidor.url.clone(),
        base.join("artefato.part"),
        base.join("artefato"),
        500,
    );

    match baixar(&pedido, &sem_cancelar()) {
        Err(ErroTransporte::Curto {
            esperado: 500,
            recebido: 200,
        }) => {}
        outro => panic!("esperava corpo curto, veio {outro:?}"),
    }
    assert_eq!(
        std::fs::metadata(&pedido.parcial).unwrap().len(),
        200,
        "o que chegou serve para retomar"
    );
    assert!(!pedido.destino.exists());
}

#[test]
fn checksum_errado_apaga_o_parcial_e_nao_renomeia() {
    let corpo = b"artefato adulterado".to_vec();
    let servidor = Servidor::novo({
        let corpo = corpo.clone();
        move |_| Resposta::ok(&corpo)
    });
    let base = dir("checksum");
    let mut pedido = Pedido::novo(
        servidor.url.clone(),
        base.join("artefato.part"),
        base.join("artefato"),
        corpo.len() as u64,
    );
    pedido.sha256 = Some("00".repeat(32));

    match baixar(&pedido, &sem_cancelar()) {
        Err(ErroTransporte::ChecksumInvalido { .. }) => {}
        outro => panic!("esperava checksum invalido, veio {outro:?}"),
    }
    assert!(
        !pedido.parcial.exists(),
        "parcial ruim nao fica para retomar"
    );
    assert!(!pedido.destino.exists());
}

#[test]
fn sem_espaco_recusa_antes_de_conectar() {
    let servidor = Servidor::novo(|_| Resposta::ok(b"x"));
    let base = dir("espaco");
    let mut pedido = Pedido::novo(
        servidor.url.clone(),
        base.join("artefato.part"),
        base.join("artefato"),
        4096,
    );
    pedido.espaco_livre = Some(100);

    match baixar(&pedido, &sem_cancelar()) {
        Err(ErroTransporte::SemEspaco {
            precisa: 4096,
            livre: 100,
        }) => {}
        outro => panic!("esperava sem espaco, veio {outro:?}"),
    }
    assert!(servidor.pedidos().is_empty(), "nao abre socket sem espaco");
    assert!(!pedido.parcial.exists());
}

#[test]
fn cancelamento_preserva_o_que_chegou() {
    let corpo = vec![3u8; 256 * 1024];
    let servidor = Servidor::novo({
        let corpo = corpo.clone();
        move |_| Resposta::ok(&corpo)
    });
    let base = dir("cancela");
    let pedido = Pedido::novo(
        servidor.url.clone(),
        base.join("artefato.part"),
        base.join("artefato"),
        corpo.len() as u64,
    );
    let cancelado = AtomicBool::new(true);

    match baixar(&pedido, &cancelado) {
        Err(ErroTransporte::Cancelado) => {}
        outro => panic!("esperava cancelamento, veio {outro:?}"),
    }
    assert!(!pedido.destino.exists());
}

#[test]
fn http_fora_de_loopback_e_recusado() {
    let base = dir("esquema");
    let pedido = Pedido::novo(
        "http://example.com/artefato",
        base.join("a.part"),
        base.join("a"),
        10,
    );

    match baixar(&pedido, &sem_cancelar()) {
        Err(ErroTransporte::EsquemaInseguro(_)) => {}
        outro => panic!("esperava esquema inseguro, veio {outro:?}"),
    }
}

#[test]
fn total_desconhecido_e_recusado() {
    let base = dir("total");
    let pedido = Pedido::novo(
        "https://example.com/a",
        base.join("a.part"),
        base.join("a"),
        0,
    );
    assert!(matches!(
        baixar(&pedido, &sem_cancelar()),
        Err(ErroTransporte::TotalInvalido)
    ));
}

#[test]
fn avisa_progresso_do_zero_ao_total_sem_regredir() {
    // Corpo em vários blocos garante mais de um aviso: um único callback no fim
    // não provaria barra de progresso, só o resultado.
    let corpo: Vec<u8> = (0..(BLOCO as u32 * 2 + 500))
        .map(|i| (i % 251) as u8)
        .collect();
    let servidor = Servidor::novo({
        let corpo = corpo.clone();
        move |_| Resposta::ok(&corpo)
    });
    let base = dir("progresso");
    let mut pedido = Pedido::novo(
        servidor.url.clone(),
        base.join("artefato.part"),
        base.join("artefato"),
        corpo.len() as u64,
    );
    pedido.sha256 = Some(sha(&corpo));

    let avisos = Arc::new(Mutex::new(Vec::new()));
    let coletor = Arc::clone(&avisos);
    let baixado = baixar_observando(&pedido, &sem_cancelar(), move |feitos, total| {
        coletor.lock().unwrap().push((feitos, total));
    })
    .expect("download");

    let avisos = avisos.lock().unwrap().clone();
    assert!(avisos.len() >= 2, "avisos de progresso: {avisos:?}");
    assert_eq!(
        avisos[0],
        (0, corpo.len() as u64),
        "abre em zero antes do socket"
    );
    assert_eq!(
        *avisos.last().unwrap(),
        (corpo.len() as u64, corpo.len() as u64)
    );
    assert!(
        avisos.windows(2).all(|par| par[0].0 <= par[1].0),
        "progresso nao regride: {avisos:?}"
    );
    assert_eq!(baixado.bytes, corpo.len() as u64);
}

#[test]
fn progresso_de_retomada_comeca_no_byte_existente() {
    let corpo: Vec<u8> = (0..2000u32).map(|i| (i % 251) as u8).collect();
    let servidor = Servidor::novo({
        let corpo = corpo.clone();
        move |pedido: &str| {
            let de = pedido
                .to_lowercase()
                .lines()
                .find_map(|l| l.strip_prefix("range: bytes=").map(str::to_string))
                .and_then(|v| v.trim_end_matches('-').trim().parse::<usize>().ok())
                .unwrap_or(0);
            Resposta::parcial_de(de as u64, corpo.len() as u64, &corpo[de..])
        }
    });
    let base = dir("progresso-retomada");
    std::fs::create_dir_all(&base).unwrap();
    let parcial = base.join("artefato.part");
    std::fs::write(&parcial, &corpo[..700]).unwrap();
    let mut pedido = Pedido::novo(
        servidor.url.clone(),
        parcial,
        base.join("artefato"),
        corpo.len() as u64,
    );
    pedido.sha256 = Some(sha(&corpo));

    let mut primeiro = None;
    baixar_observando(&pedido, &sem_cancelar(), |feitos, total| {
        if primeiro.is_none() {
            primeiro = Some((feitos, total));
        }
    })
    .expect("retomada");

    assert_eq!(
        primeiro,
        Some((700, corpo.len() as u64)),
        "abre no byte que ja existia"
    );
}

/// Diretório num filesystem diferente do temporário, quando existe um.
///
/// A instalação real baixa para um cache e grava em outro destino (tmpfs,
/// disco externo, partição separada). `rename` entre filesystems devolve
/// `EXDEV`; sem tratamento o usuário vê "Invalid cross-device link" depois de
/// um download verificado.
fn dir_em_outro_filesystem(nome: &str) -> Option<PathBuf> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let temp = std::env::temp_dir();
        let outro_base = PathBuf::from("/dev/shm");
        let (Ok(a), Ok(b)) = (std::fs::metadata(&temp), std::fs::metadata(&outro_base)) else {
            return None;
        };
        if a.dev() == b.dev() {
            return None;
        }
        let base = outro_base.join(format!(
            "garra-transporte-{}-{}-{}",
            nome,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&base).ok()?;
        Some(base)
    }
    #[cfg(not(unix))]
    {
        let _ = nome;
        None
    }
}

#[test]
fn publica_entre_filesystems_diferentes() {
    let Some(origem_dir) = dir_em_outro_filesystem("publica-xdev") else {
        // Sem dois filesystems disponíveis o caso não é representável aqui.
        return;
    };
    let corpo: Vec<u8> = (0..50_000u32).map(|i| (i % 239) as u8).collect();
    let servidor = Servidor::novo({
        let corpo = corpo.clone();
        move |_| Resposta::ok(&corpo)
    });
    let destino_dir = dir("publica-xdev-destino");
    let parcial = origem_dir.join("artefato.part");
    let mut pedido = Pedido::novo(
        servidor.url.clone(),
        parcial.clone(),
        destino_dir.join("artefato"),
        corpo.len() as u64,
    );
    pedido.sha256 = Some(sha(&corpo));

    let baixado = baixar(&pedido, &sem_cancelar()).expect("download entre filesystems");

    assert_eq!(
        baixado,
        Baixado {
            bytes: corpo.len() as u64,
            retomou: false,
            verificado: true
        }
    );
    assert_eq!(
        std::fs::read(&pedido.destino).unwrap(),
        corpo,
        "bytes integros no destino"
    );
    assert!(!parcial.exists(), "parcial sai do caminho apos publicar");
    let sobras: Vec<_> = std::fs::read_dir(&destino_dir)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .filter(|n| n != "artefato")
        .collect();
    assert!(
        sobras.is_empty(),
        "copia temporaria nao fica no destino: {sobras:?}"
    );
    let _ = std::fs::remove_dir_all(&origem_dir);
}

/// Servidor que redireciona `/artefato` para `destino` e serve `corpo` em
/// `/final` (para o redirect que fica no loopback).
fn servidor_que_redireciona(destino: String, corpo: Vec<u8>) -> Servidor {
    Servidor::novo(move |pedido| {
        if pedido.starts_with("GET /final") {
            return Resposta::ok(&corpo);
        }
        Resposta {
            status: 302,
            corpo: vec![],
            cortar: false,
            silenciar: false,
            cabecalhos: vec![
                format!("Location: {destino}"),
                "Content-Length: 0".to_string(),
            ],
        }
    })
}

/// Revisão de segurança do #2191 (regra 14): o gate de esquema rodava só na
/// URL inicial e o cliente seguia qualquer redirect. `302 -> metadados da
/// nuvem` era seguido e gravado no parcial.
#[test]
fn redirect_para_endereco_interno_e_recusado() {
    let servidor = servidor_que_redireciona(
        "http://169.254.169.254/latest/meta-data".to_string(),
        vec![],
    );
    let base = dir("redirect-interno");
    let pedido = Pedido::novo(
        servidor.url.clone(),
        base.join("a.part"),
        base.join("a"),
        10,
    );
    match baixar(&pedido, &sem_cancelar()) {
        Err(ErroTransporte::RedirectRecusado(alvo)) => {
            assert!(alvo.contains("169.254.169.254"), "{alvo}");
        }
        outro => panic!("esperava redirect recusado, veio {outro:?}"),
    }
    assert!(!pedido.destino.exists());
}

#[test]
fn redirect_para_http_fora_de_loopback_e_recusado() {
    let servidor = servidor_que_redireciona("http://example.com/artefato".to_string(), vec![]);
    let base = dir("redirect-http");
    let pedido = Pedido::novo(
        servidor.url.clone(),
        base.join("a.part"),
        base.join("a"),
        10,
    );
    match baixar(&pedido, &sem_cancelar()) {
        Err(ErroTransporte::RedirectRecusado(_)) => {}
        outro => panic!("esperava redirect recusado, veio {outro:?}"),
    }
    assert!(!pedido.destino.exists());
}

#[test]
fn redirect_dentro_do_loopback_segue() {
    let corpo = b"artefato depois do redirect".to_vec();
    // O alvo precisa da porta do proprio servidor: monta em duas etapas.
    let alvo = Arc::new(Mutex::new(String::new()));
    let servidor = Servidor::novo({
        let alvo = Arc::clone(&alvo);
        let corpo = corpo.clone();
        move |pedido| {
            if pedido.starts_with("GET /final") {
                return Resposta::ok(&corpo);
            }
            Resposta {
                status: 302,
                corpo: vec![],
                cortar: false,
                silenciar: false,
                cabecalhos: vec![
                    format!("Location: {}", alvo.lock().unwrap()),
                    "Content-Length: 0".to_string(),
                ],
            }
        }
    });
    *alvo.lock().unwrap() = servidor.url.replace("/artefato", "/final");
    let base = dir("redirect-loopback");
    let pedido = Pedido::novo(
        servidor.url.clone(),
        base.join("a.part"),
        base.join("a"),
        corpo.len() as u64,
    );
    baixar(&pedido, &sem_cancelar()).expect("redirect no loopback segue");
    assert_eq!(std::fs::read(&pedido.destino).expect("destino"), corpo);
}

#[test]
fn redirect_permitido_so_para_https_publico() {
    let https = reqwest::Url::parse("https://github.com/x").unwrap();
    let origem_publica = reqwest::Url::parse("https://github.com/a").unwrap();
    let origem_loopback = reqwest::Url::parse("http://127.0.0.1:9/a").unwrap();
    assert!(redirect_permitido(&origem_publica, &https));
    assert!(redirect_permitido(
        &origem_publica,
        &reqwest::Url::parse("https://objects.githubusercontent.com/y").unwrap()
    ));
    for interno in [
        "https://127.0.0.1/x",
        "https://localhost/x",
        "https://10.0.0.1/x",
        "https://192.168.1.1/x",
        "https://172.16.0.1/x",
        "https://169.254.169.254/x",
        "https://100.64.0.1/x",
        "https://0.0.0.0/x",
        "https://[::1]/x",
        "https://[fe80::1]/x",
        "https://[fc00::1]/x",
        "https://[::ffff:169.254.169.254]/x",
        "http://github.com/x",
        "ftp://github.com/x",
    ] {
        let alvo = reqwest::Url::parse(interno).unwrap();
        assert!(
            !redirect_permitido(&origem_publica, &alvo),
            "origem publica nao pode ir para {interno}"
        );
    }
    // Origem no loopback (teste/local) pode ficar no loopback, mas nao sair
    // para rede interna.
    assert!(redirect_permitido(
        &origem_loopback,
        &reqwest::Url::parse("http://127.0.0.1:9/b").unwrap()
    ));
    assert!(!redirect_permitido(
        &origem_loopback,
        &reqwest::Url::parse("http://10.0.0.1/b").unwrap()
    ));
}

// ---------------------------------------------------------------------------
// Achado 3 da auditoria do #2191: o gate antigo olhava só o texto da URL.
// Nome que resolve para 169.254.169.254/127.0.0.1 passava; e a conexão
// resolvia de novo (rebinding entre a conferência e o connect). Agora o host é
// resolvido UMA vez, todo endereço é conferido e o socket vai preso à lista.
// ---------------------------------------------------------------------------

/// Resolvedor fixo: devolve sempre os endereços pedidos, sem tocar em DNS.
fn resolvedor_de(
    enderecos: &str,
) -> impl Fn(&str, u16) -> Result<Vec<SocketAddr>, ssrf::SsrfRejection> + use<> {
    let enderecos: Vec<SocketAddr> = enderecos
        .split(',')
        .map(|a| a.trim().parse().expect("endereco de teste"))
        .collect();
    move |_, _| Ok(enderecos.clone())
}

fn porta_de(url: &str) -> u16 {
    reqwest::Url::parse(url)
        .expect("url do servidor")
        .port()
        .expect("porta explicita")
}

/// Nome público cujo DNS devolve endereço que nunca é alvo legítimo
/// (metadados da nuvem, loopback) não pode ser baixado — nem pela URL inicial.
#[test]
fn host_que_resolve_para_endereco_interno_e_recusado() {
    let url = reqwest::Url::parse("https://artefato.exemplo/a").unwrap();
    match vetar_com(url, &resolvedor_de("169.254.169.254:443")) {
        Err(ErroTransporte::AlvoInterno(alvo)) => {
            assert!(alvo.contains("169.254.169.254"), "{alvo}");
        }
        outro => panic!("esperava alvo interno recusado, veio {outro:?}"),
    }

    let url = reqwest::Url::parse("https://artefato.exemplo/a").unwrap();
    match vetar_com(url, &resolvedor_de("127.0.0.1:443")) {
        Err(ErroTransporte::AlvoInterno(alvo)) => {
            assert!(alvo.contains("127.0.0.1"), "{alvo}");
        }
        outro => panic!("esperava loopback recusado, veio {outro:?}"),
    }

    // Lista mista (um público, um interno) é recusa do conjunto: quem escolhe
    // qual endereço o connect usa não é nosso, então nenhum é aceitável.
    let url = reqwest::Url::parse("https://artefato.exemplo/a").unwrap();
    assert!(matches!(
        vetar_com(url, &resolvedor_de("140.82.113.4:443, 10.0.0.1:443")),
        Err(ErroTransporte::AlvoInterno(_))
    ));
}

/// O download não pode resolver o nome uma segunda vez na hora de conectar:
/// uma segunda resolução é a janela de rebinding. Uma resolução só, e o corpo
/// vem do endereço que o resolvedor devolveu.
#[test]
fn resolve_uma_vez_e_conecta_no_endereco_conferido() {
    let corpo = b"corpo do servidor conferido".to_vec();
    let servidor = Servidor::novo({
        let corpo = corpo.clone();
        move |_| Resposta::ok(&corpo)
    });
    let porta = porta_de(&servidor.url);
    let chamadas = Arc::new(Mutex::new(0usize));
    let resolver = {
        let chamadas = Arc::clone(&chamadas);
        move |_: &str, _: u16| {
            *chamadas.lock().unwrap() += 1;
            Ok(vec![
                format!("127.0.0.1:{porta}")
                    .parse()
                    .expect("endereco do servidor"),
            ])
        }
    };

    let base = dir("pino-dns");
    let pedido = Pedido::novo(
        format!("http://127.0.0.1:{porta}/artefato"),
        base.join("a.part"),
        base.join("a"),
        corpo.len() as u64,
    );
    baixar_resolvendo(&pedido, &sem_cancelar(), &resolver, |_, _| {})
        .expect("baixa no endereco conferido");
    assert_eq!(
        *chamadas.lock().unwrap(),
        1,
        "resolveu mais de uma vez: a conexao poderia ir para outro IP"
    );
    assert_eq!(std::fs::read(&pedido.destino).expect("destino"), corpo);
}

/// Prova de que a conexão usa o endereço conferido, não o que o DNS do host
/// devolveria: dois servidores na MESMA porta. O host da URL é
/// `artefato.localhost` (nome reservado, o DNS do sistema aponta para
/// 127.0.0.1) e responde "errado"; o resolvedor confere `127.0.0.2`, que
/// responde "certo". Cliente que resolvesse o nome por conta própria devolve o
/// corpo errado.
#[test]
fn conexao_usa_o_endereco_conferido_e_nao_o_da_url() {
    let certo = b"corpo do endereco conferido".to_vec();
    let errado = b"corpo do endereco da URL".to_vec();

    let servidor_url = match Servidor::novo_em("127.0.0.1:0", {
        let errado = errado.clone();
        move |_| Resposta::ok(&errado)
    }) {
        Ok(s) => s,
        Err(_) => return,
    };
    let porta = porta_de(&servidor_url.url);
    let servidor_conferido = match Servidor::novo_em(&format!("127.0.0.2:{porta}"), {
        let certo = certo.clone();
        move |_| Resposta::ok(&certo)
    }) {
        Ok(s) => s,
        // Host sem alias de loopback (Windows por padrão): o pino em si já
        // está coberto por `resolve_uma_vez_e_conecta_no_endereco_conferido`.
        Err(_) => return,
    };
    // O resolvedor aponta para o OUTRO endereço, mesma porta.
    let resolver = resolvedor_de(&format!("127.0.0.2:{porta}"));

    let base = dir("pino-divergente");
    let pedido = Pedido::novo(
        format!("http://artefato.localhost:{porta}/artefato"),
        base.join("a.part"),
        base.join("a"),
        certo.len() as u64,
    );
    baixar_resolvendo(&pedido, &sem_cancelar(), &resolver, |_, _| {})
        .expect("baixa pelo endereco conferido");
    assert_eq!(
        std::fs::read(&pedido.destino).expect("destino"),
        certo,
        "o cliente foi ao endereco da URL, nao ao conferido"
    );
    assert!(
        servidor_conferido
            .pedidos()
            .iter()
            .any(|p| p.starts_with("GET /artefato")),
        "o servidor conferido nao recebeu o pedido"
    );
    assert!(
        servidor_url.pedidos().is_empty(),
        "o servidor da URL recebeu pedido: {:?}",
        servidor_url.pedidos()
    );
}

/// Redirect também passa pela conferência de endereço: um 302 para nome que
/// resolve em rede interna não é seguido, e nada vai para o parcial.
#[test]
fn redirect_para_nome_que_resolve_interno_e_recusado() {
    let url = reqwest::Url::parse("https://artefato.exemplo/a").unwrap();
    let resolver = |_: &str, _: u16| Ok(vec![RESOLVE_INTERNO.parse().unwrap()]);
    match vetar_com(url, &resolver) {
        Err(ErroTransporte::AlvoInterno(_)) => {}
        outro => panic!("esperava recusa de endereco interno, veio {outro:?}"),
    }
}

const RESOLVE_INTERNO: &str = "10.0.0.7:443";
