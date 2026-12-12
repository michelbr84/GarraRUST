//! Testes do selo da instalacao e da revisao da configuracao (#2092, S09).
//!
//! A evidencia da conversa e amarrada a identidade da instalacao e a revisao
//! da configuracao efetiva: sem esses dois valores estaveis, trocar de conta,
//! de modelo ou de diretorio passaria como "mesma instalacao" e o teste antigo
//! continuaria valendo.

use super::selo::*;
use super::*;
use crate::setup::Intencao;

fn destino() -> Destino {
    let raiz = if cfg!(windows) {
        "C:\\garra"
    } else {
        "/tmp/garra"
    };
    Destino::novo(
        format!("{raiz}/prog"),
        format!("{raiz}/dados"),
        format!("{raiz}/modelos"),
    )
    .expect("destino de teste valido")
}

fn escolhas() -> Escolhas {
    Escolhas::nova(Intencao::Instalar, destino())
}

const ID: &str = "0123456789abcdef0123456789abcdef";

#[test]
fn identidade_cria_uma_vez_e_reusa_o_mesmo_id() {
    let dir = tempfile::tempdir().unwrap();
    let primeiro = identidade_com(dir.path(), ID).expect("primeira identidade");
    assert_eq!(primeiro, ID);
    assert!(
        dir.path().join(ARQUIVO_SELO).is_file(),
        "o selo tem de existir no disco"
    );

    // Outro candidato nao troca a identidade de uma instalacao existente.
    let outro = identidade_com(dir.path(), "ffffffffffffffffffffffffffffffff")
        .expect("identidade existente");
    assert_eq!(
        outro, ID,
        "a identidade da instalacao nao pode mudar depois de criada"
    );
}

#[test]
fn candidato_invalido_e_recusado_sem_gravar_nada() {
    let dir = tempfile::tempdir().unwrap();
    for ruim in [
        "",
        "curto",
        "0123456789ABCDEF0123456789ABCDEF",
        &"g".repeat(32),
    ] {
        assert!(
            identidade_com(dir.path(), ruim).is_err(),
            "identidade {ruim:?} nao pode ser aceita"
        );
    }
    assert!(
        !dir.path().join(ARQUIVO_SELO).exists(),
        "recusa nao pode deixar selo pela metade"
    );
}

#[test]
fn selo_ilegivel_e_erro_e_nao_identidade_nova() {
    let dir = tempfile::tempdir().unwrap();
    let arquivo = dir.path().join(ARQUIVO_SELO);
    std::fs::write(
        &arquivo,
        br#"{"versao":1,"id":"0123456789abcdef0123456789abcdef","extra":1}"#,
    )
    .unwrap();
    assert!(
        identidade_com(dir.path(), "ffffffffffffffffffffffffffffffff").is_err(),
        "campo desconhecido no selo tem de ser erro, nunca reinstalacao silenciosa"
    );
    let texto = std::fs::read_to_string(&arquivo).unwrap();
    assert!(
        texto.contains("extra"),
        "o arquivo existente nao pode ser sobrescrito quando a leitura falha"
    );
}

#[test]
fn revisao_da_configuracao_muda_com_as_escolhas_e_e_estavel() {
    let base = escolhas();
    let r1 = revisao_das_escolhas(&base);
    let r2 = revisao_das_escolhas(&base);
    assert_eq!(r1, r2, "mesma configuracao tem de dar a mesma revisao");
    assert_eq!(r1.len(), 32);
    assert!(r1.bytes().all(|b| b.is_ascii_hexdigit()));

    let mut outro_modelo = base.clone();
    outro_modelo.backend = Backend::Online {
        modelo: "gpt-5".to_string(),
    };
    assert_ne!(
        r1,
        revisao_das_escolhas(&outro_modelo),
        "trocar o modelo tem de mudar a revisao da configuracao"
    );

    let mut outro_canal = base.clone();
    outro_canal.canal = Canal::Telegram;
    assert_ne!(
        r1,
        revisao_das_escolhas(&outro_canal),
        "trocar o canal tem de mudar a revisao da configuracao"
    );
}

#[test]
fn contexto_do_teste_usa_a_revisao_e_a_identidade_atuais() {
    let e = escolhas();
    let ctx = super::conversa::contexto_para_teste(&e, ID, "0.6.0", "chat-1", 1_000);
    assert_eq!(ctx.canal, e.canal);
    assert_eq!(ctx.instalacao, ID);
    assert_eq!(ctx.versao_programa, "0.6.0");
    assert_eq!(ctx.chat, "chat-1");
    assert_eq!(ctx.revisao_config, revisao_das_escolhas(&e));
    assert_eq!(ctx.agora, 1_000);
}

/// Revisao recalculada a partir de cada campo das escolhas, para provar que
/// nenhum deles e ignorado pela derivacao explicita.
#[test]
fn revisao_muda_com_cada_campo_das_escolhas() {
    let base = escolhas();
    let r = revisao_das_escolhas(&base);

    let mut variantes: Vec<(&str, Escolhas)> = Vec::new();
    let mut e = base.clone();
    e.versao += 1;
    variantes.push(("versao", e));
    let mut e = base.clone();
    e.intencao = Intencao::Atualizar;
    variantes.push(("intencao", e));
    let mut e = base.clone();
    e.destino.programa = e.destino.programa.with_file_name("prog-2");
    variantes.push(("destino.programa", e));
    let mut e = base.clone();
    e.destino.dados = e.destino.dados.with_file_name("dados-2");
    variantes.push(("destino.dados", e));
    let mut e = base.clone();
    e.canal = Canal::Whatsapp;
    variantes.push(("canal", e));
    let mut e = base.clone();
    e.idioma = Idioma::En;
    variantes.push(("idioma", e));
    let mut e = base.clone();
    e.destino.modelos = e.destino.dados.join("modelos-2");
    variantes.push(("destino.modelos", e));
    let mut e = base.clone();
    e.backend = Backend::Local {
        modelo: "gpt-5".to_string(),
    };
    variantes.push(("backend local", e));
    let mut e = base.clone();
    e.identidade.nome = "Garrinha".to_string();
    variantes.push(("identidade.nome", e));
    let mut e = base.clone();
    e.identidade.prompt = Some("seja breve".to_string());
    variantes.push(("identidade.prompt", e));
    let mut e = base.clone();
    e.identidade.prompt_padrao = true;
    variantes.push(("identidade.prompt_padrao", e));
    let mut e = base.clone();
    e.credencial_provedor = true;
    variantes.push(("credencial_provedor", e));
    let mut e = base.clone();
    e.credencial_canal = true;
    variantes.push(("credencial_canal", e));

    for (campo, v) in &variantes {
        assert_ne!(
            r,
            revisao_das_escolhas(v),
            "trocar {campo} tem de mudar a revisao da configuracao"
        );
    }
}

/// O mesmo modelo em backends diferentes e outra configuracao: a fronteira
/// entre os campos nao pode ser ambigua.
#[test]
fn revisao_distingue_backend_com_o_mesmo_modelo() {
    let mut online = escolhas();
    online.backend = Backend::Online {
        modelo: "m".to_string(),
    };
    let mut local = online.clone();
    local.backend = Backend::Local {
        modelo: "m".to_string(),
    };
    assert_ne!(revisao_das_escolhas(&online), revisao_das_escolhas(&local));

    // Nome "ab" sem prompt vs nome "a" com prompt "b": prefixo de tamanho
    // impede que dois documentos diferentes produzam os mesmos bytes.
    let mut a = escolhas();
    a.identidade.nome = "ab".to_string();
    let mut b = escolhas();
    b.identidade.nome = "a".to_string();
    b.identidade.prompt = Some("b".to_string());
    assert_ne!(revisao_das_escolhas(&a), revisao_das_escolhas(&b));
}

/// Regressao da revisao do #2199: com `serde_json` + `unwrap_or_default`, um
/// destino com bytes fora de UTF-8 (aceito por `Destino::validar` no Unix)
/// fazia toda configuracao virar o hash do vazio, e `ConfiguracaoMovida`
/// nunca disparava.
#[cfg(unix)]
#[test]
fn revisao_com_destino_fora_de_utf8_ainda_distingue_configuracoes() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    let raiz = std::path::Path::new(OsStr::from_bytes(b"/tmp/garra-\xff"));
    let destino = Destino::novo(raiz.join("prog"), raiz.join("dados"), raiz.join("modelos"))
        .expect("caminho absoluto fora de UTF-8 e destino valido no Unix");
    let base = Escolhas::nova(Intencao::Instalar, destino);
    base.validar().expect("escolhas validas");

    let mut outro_modelo = base.clone();
    outro_modelo.backend = Backend::Online {
        modelo: "gpt-5".to_string(),
    };
    assert_ne!(
        revisao_das_escolhas(&base),
        revisao_das_escolhas(&outro_modelo),
        "destino fora de UTF-8 nao pode apagar a diferenca entre configuracoes"
    );

    let vazio: String = {
        let d = <sha2::Sha256 as sha2::Digest>::digest(b"");
        d.iter().map(|b| format!("{b:02x}")).collect::<String>()[..32].to_string()
    };
    assert_ne!(
        revisao_das_escolhas(&base),
        vazio,
        "a revisao nunca pode cair no hash do documento vazio"
    );
}

/// Contrato do idioma (#2092, item 3 da revisao do #2199): o idioma nao
/// reabre etapa do Setup, mas entra na revisao porque vira
/// `agent.persona_lang`, e a persona muda o prompt que respondeu.
#[test]
fn idioma_nao_reabre_etapa_mas_muda_a_revisao() {
    let base = escolhas();
    let mut outro = base.clone();
    outro.idioma = Idioma::Fr;
    assert!(
        outro.divergencias(&base).is_empty(),
        "trocar so o idioma nao reabre etapa nenhuma"
    );
    assert_ne!(
        outro.config_efetiva().idioma,
        base.config_efetiva().idioma,
        "o idioma chega ao config efetivo como persona_lang"
    );
    assert_ne!(
        revisao_das_escolhas(&base),
        revisao_das_escolhas(&outro),
        "a prova coletada com outra persona nao descreve a configuracao atual"
    );
}
