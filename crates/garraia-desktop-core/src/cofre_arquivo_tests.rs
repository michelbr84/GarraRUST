//! Testes do cofre criptografado proprio (#2087, S04-h).
//!
//! O cofre de arquivo e a alternativa prometida pela vista quando o SO nao
//! oferece chaveiro. Os testes fixam o que a promessa exige: sem desbloqueio
//! nao ha leitura, senha errada nao recria o cofre, arquivo ilegivel nao e
//! sobrescrito, e nada em diagnostico carrega a senha ou o valor.

use crate::cofre_arquivo::{CofreArquivo, ErroDesbloqueio};
use crate::credenciais::{Alvo, CampoCredencial, Cofre, ErroCofre, EstadoCofre};

const SENHA: &str = "senha-de-teste-9f4c";

fn alvo(conta: &str) -> Alvo {
    Alvo::new(conta, CampoCredencial::ProvedorApi)
}

/// Cria um cofre ja desbloqueado num diretorio temporario.
fn cofre_aberto(dir: &tempfile::TempDir, senha: &str) -> CofreArquivo {
    let mut cofre = CofreArquivo::novo(dir.path().join("cofre.bin"));
    cofre
        .desbloquear(senha)
        .expect("primeiro desbloqueio cria o cofre");
    cofre
}

#[test]
fn cofre_sem_desbloqueio_esta_bloqueado_e_nao_le_nem_grava() {
    let dir = tempfile::tempdir().unwrap();
    let mut cofre = CofreArquivo::novo(dir.path().join("cofre.bin"));

    assert_eq!(cofre.estado(), EstadoCofre::Bloqueado);
    assert_eq!(
        cofre.ler(&alvo("principal")).err(),
        Some(ErroCofre::Indisponivel {
            estado: EstadoCofre::Bloqueado
        })
    );
    assert_eq!(
        cofre.gravar(
            &alvo("principal"),
            crate::credenciais::Segredo::novo("sk-teste")
        ),
        Err(ErroCofre::Indisponivel {
            estado: EstadoCofre::Bloqueado
        })
    );
}

#[test]
fn desbloqueio_com_senha_correta_abre_e_entrega_o_segredo() {
    let dir = tempfile::tempdir().unwrap();
    let mut cofre = cofre_aberto(&dir, SENHA);
    let alvo = alvo("principal");

    cofre
        .gravar(&alvo, crate::credenciais::Segredo::novo("sk-valor-1"))
        .unwrap();
    assert_eq!(cofre.estado(), EstadoCofre::Disponivel);
    assert_eq!(cofre.ler(&alvo).unwrap().unwrap().expor(), "sk-valor-1");

    let bruto = std::fs::read(dir.path().join("cofre.bin")).unwrap();
    let texto = String::from_utf8_lossy(&bruto);
    assert!(
        !texto.contains("sk-valor-1") && !texto.contains(SENHA),
        "o arquivo guarda o cofre cifrado, nunca o valor ou a senha: {texto}"
    );
}

#[test]
fn senha_errada_nao_abre_nem_recria_e_preserva_o_cofre() {
    let dir = tempfile::tempdir().unwrap();
    let mut original = cofre_aberto(&dir, SENHA);
    original
        .gravar(
            &alvo("principal"),
            crate::credenciais::Segredo::novo("sk-valor-1"),
        )
        .unwrap();
    let antes = std::fs::read(dir.path().join("cofre.bin")).unwrap();

    let mut tentativa = CofreArquivo::novo(dir.path().join("cofre.bin"));
    assert_eq!(
        tentativa.desbloquear("senha-errada"),
        Err(ErroDesbloqueio::SenhaIncorreta)
    );
    assert_eq!(tentativa.estado(), EstadoCofre::Bloqueado);
    assert_eq!(
        std::fs::read(dir.path().join("cofre.bin")).unwrap(),
        antes,
        "senha errada nao pode recriar nem reescrever o cofre existente"
    );

    let mut correto = CofreArquivo::novo(dir.path().join("cofre.bin"));
    correto.desbloquear(SENHA).unwrap();
    assert_eq!(
        correto.ler(&alvo("principal")).unwrap().unwrap().expor(),
        "sk-valor-1"
    );
}

#[test]
fn arquivo_ilegivel_exige_nova_tentativa_sem_apagar_o_arquivo() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cofre.bin");
    std::fs::write(&path, b"isto nao e um cofre").unwrap();

    let mut cofre = CofreArquivo::novo(&path);
    assert_eq!(
        cofre.desbloquear(SENHA),
        Err(ErroDesbloqueio::ArquivoIlegivel)
    );
    assert_eq!(cofre.estado(), EstadoCofre::Bloqueado);
    assert_eq!(
        std::fs::read(&path).unwrap(),
        b"isto nao e um cofre",
        "arquivo ilegivel nao pode ser sobrescrito as cegas"
    );
}

#[test]
fn cofre_novo_e_restrito_ao_dono_quando_criado() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cofre.bin");
    let mut cofre = CofreArquivo::novo(&path);
    cofre.desbloquear(SENHA).unwrap();
    cofre
        .gravar(
            &alvo("principal"),
            crate::credenciais::Segredo::novo("sk-valor-1"),
        )
        .unwrap();

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let modo = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(
            modo, 0o600,
            "o cofre nasce e permanece legivel so pelo dono"
        );
    }
}

#[test]
#[cfg(unix)]
fn diretorio_gravavel_por_outros_e_restrito_antes_de_abrir_o_cofre() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o777)).unwrap();
    let path = dir.path().join("cofre.bin");
    let mut cofre = CofreArquivo::novo(&path);
    cofre
        .desbloquear(SENHA)
        .expect("diretorio do proprio dono pode ser restringido");

    let modo = std::fs::metadata(dir.path()).unwrap().permissions().mode() & 0o777;
    assert_eq!(
        modo, 0o700,
        "outro usuario local nao pode renomear/trocar o arquivo do cofre"
    );

    // Segundo desbloqueio sobre o cofre existente continua valendo.
    let mut relido = CofreArquivo::novo(&path);
    relido
        .desbloquear(SENHA)
        .expect("cofre existente abre apos a restricao");
    cofre
        .gravar(
            &alvo("principal"),
            crate::credenciais::Segredo::novo("sk-1"),
        )
        .unwrap();
}

/// O diretorio apenas LEGIVEL por grupo/outros (0755, o que uma umask 022
/// produz) tambem precisa ser apertado antes de abrir o cofre: group/other
/// `r` deixa outro usuario local listar e copiar o arquivo cifrado para
/// tentar a senha offline. Apertar so o bit de escrita deixava esse caso
/// passar e o contrato de ACL restrita (#2087) caia em silencio.
#[test]
#[cfg(unix)]
fn diretorio_legivel_por_outros_e_restrito_antes_de_abrir_o_cofre() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = dir.path().join("cofre.bin");
    let mut cofre = CofreArquivo::novo(&path);
    cofre
        .desbloquear(SENHA)
        .expect("diretorio legivel por outros pode ser restringido");

    let modo = std::fs::metadata(dir.path()).unwrap().permissions().mode() & 0o777;
    assert_eq!(
        modo, 0o700,
        "outro usuario local nao pode listar/copiar o arquivo do cofre"
    );
}

#[test]
fn caminho_de_cofre_dentro_de_arquivo_regular_e_recusado() {
    let dir = tempfile::tempdir().unwrap();
    let arquivo = dir.path().join("nao-e-diretorio");
    std::fs::write(&arquivo, b"conteudo").unwrap();

    let mut cofre = CofreArquivo::novo(arquivo.join("cofre.bin"));
    assert_eq!(
        cofre.desbloquear(SENHA),
        Err(ErroDesbloqueio::DiretorioInvalido)
    );
    assert_eq!(cofre.estado(), EstadoCofre::Bloqueado);
    assert_eq!(
        std::fs::read(&arquivo).unwrap(),
        b"conteudo",
        "o arquivo comum no lugar do diretorio nao pode ser tocado"
    );
}

#[test]
fn apagar_remove_apenas_o_alvo_escolhido() {
    let dir = tempfile::tempdir().unwrap();
    let mut cofre = cofre_aberto(&dir, SENHA);
    cofre
        .gravar(&alvo("um"), crate::credenciais::Segredo::novo("sk-um"))
        .unwrap();
    cofre
        .gravar(&alvo("dois"), crate::credenciais::Segredo::novo("sk-dois"))
        .unwrap();

    cofre.apagar(&alvo("um")).unwrap();

    let mut relido = CofreArquivo::novo(dir.path().join("cofre.bin"));
    relido.desbloquear(SENHA).unwrap();
    assert!(relido.ler(&alvo("um")).unwrap().is_none());
    assert_eq!(
        relido.ler(&alvo("dois")).unwrap().unwrap().expor(),
        "sk-dois"
    );
}

#[test]
fn diagnostico_nunca_mostra_a_senha_nem_o_valor() {
    let dir = tempfile::tempdir().unwrap();
    let mut original = cofre_aberto(&dir, SENHA);
    original
        .gravar(
            &alvo("principal"),
            crate::credenciais::Segredo::novo("sk-segredo-cru"),
        )
        .unwrap();

    let mut tentativa = CofreArquivo::novo(dir.path().join("cofre.bin"));
    let erro = tentativa.desbloquear("senha-errada").unwrap_err();
    let texto = format!("{erro} {erro:?} {tentativa:?}");
    assert!(
        !texto.contains(SENHA),
        "diagnostico nao repete a senha: {texto}"
    );
    assert!(
        !texto.contains("sk-segredo-cru"),
        "diagnostico nao repete o valor guardado: {texto}"
    );
}
