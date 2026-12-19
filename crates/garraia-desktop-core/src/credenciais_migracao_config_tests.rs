//! Testes da fiacao da migracao: ler o `api_key` legado do texto de um
//! `config.yml` de instalacao antiga, migrar e so entao devolver o texto sem a
//! linha do segredo (#2087, S04-f).
//!
//! O modulo nunca toca no disco: a casca e que grava o texto devolvido, e so
//! quando o relato confirma a credencial no cofre. Por isso os testes afirmam
//! duas coisas em cada falha: o erro e o texto **original** intacto.

use crate::credenciais::{Alvo, CampoCredencial, Cofre, ErroCofre, EstadoCofre, Segredo};
use crate::credenciais_migracao::{
    ErroMigracaoDoTexto, FalhaLegado, FalhaMigracao, RelatoMigracao, legado_da_config,
    migrar_do_texto,
};

/// Cofre em memoria: valor unico, estado programavel e contagem de escritas.
struct CofreFalso {
    valor: Option<String>,
    estado: EstadoCofre,
    escritas: usize,
}

impl CofreFalso {
    fn novo(valor: Option<&str>) -> Self {
        Self {
            valor: valor.map(str::to_string),
            estado: EstadoCofre::Disponivel,
            escritas: 0,
        }
    }
}

impl Cofre for CofreFalso {
    fn estado(&self) -> EstadoCofre {
        self.estado
    }

    fn ler(&self, _alvo: &Alvo) -> Result<Option<Segredo>, ErroCofre> {
        if self.estado != EstadoCofre::Disponivel {
            return Err(ErroCofre::Indisponivel {
                estado: self.estado,
            });
        }
        Ok(self.valor.clone().map(Segredo::novo))
    }

    fn gravar(&mut self, _alvo: &Alvo, segredo: Segredo) -> Result<(), ErroCofre> {
        if self.estado != EstadoCofre::Disponivel {
            return Err(ErroCofre::Indisponivel {
                estado: self.estado,
            });
        }
        self.escritas += 1;
        self.valor = Some(segredo.expor().to_string());
        Ok(())
    }

    fn apagar(&mut self, _alvo: &Alvo) -> Result<(), ErroCofre> {
        self.escritas += 1;
        self.valor = None;
        Ok(())
    }
}

const CONFIG: &str = "\
# configuracao da instalacao antiga
agent:
  system_prompt: null
llm:
  openrouter:
    api_key: sk-or-v1-legado
    model: qwen
  openai:
    api_key: sk-openai-legado
channels:
  telegram:
    api_key: nao-e-esta-chave
";

#[test]
fn le_o_api_key_do_provedor_pedido_e_so_dele() {
    let legado = legado_da_config(CONFIG, "openrouter")
        .expect("leitura sem ambiguidade")
        .expect("ha legado para openrouter");
    // O Debug redige o valor: o teste prova qual entrada foi lida pelo
    // identificador e pelo valor migrado logo abaixo, nunca por impressao.
    assert_eq!(legado.instalacao(), "openrouter", "{legado:?}");

    let mut cofre = CofreFalso::novo(None);
    let (relato, texto) = migrar_do_texto(&mut cofre, CONFIG, "openrouter")
        .expect("migra")
        .expect("ha legado");
    assert_eq!(relato, RelatoMigracao::Migrado);
    assert_eq!(cofre.valor.as_deref(), Some("sk-or-v1-legado"));
    assert!(
        !texto.contains("sk-or-v1-legado"),
        "a linha do segredo saiu"
    );
    assert!(
        texto.contains("api_key: sk-openai-legado"),
        "a chave do outro provedor continua: {texto}"
    );
}

#[test]
fn valor_entre_aspas_duplas_e_sem_o_comentario() {
    let config = "llm:\n  openrouter:\n    api_key: \"sk-or-v1-com-aspas\" # comentario\n";
    let mut cofre = CofreFalso::novo(None);

    let (_, texto) = migrar_do_texto(&mut cofre, config, "openrouter")
        .expect("migra")
        .expect("ha legado");

    assert_eq!(
        cofre.valor.as_deref(),
        Some("sk-or-v1-com-aspas"),
        "aspas e comentario nao entram no valor"
    );
    assert!(!texto.contains("sk-or-v1-com-aspas"));
    assert!(texto.contains("openrouter:"), "o bloco do provedor fica");
}

#[test]
fn valor_com_cerquilha_sem_espaco_antes_nao_e_comentario() {
    let config = "llm:\n  openrouter:\n    api_key: abc#def\n";
    let mut cofre = CofreFalso::novo(None);

    migrar_do_texto(&mut cofre, config, "openrouter")
        .expect("migra")
        .expect("ha legado");

    assert_eq!(cofre.valor.as_deref(), Some("abc#def"));
}

#[test]
fn provedor_sem_api_key_nao_e_erro_nem_migracao() {
    let config = "llm:\n  openrouter:\n    model: qwen\n";
    let mut cofre = CofreFalso::novo(None);

    assert!(
        legado_da_config(config, "openrouter")
            .expect("sem ambiguidade")
            .is_none()
    );
    assert_eq!(
        migrar_do_texto(&mut cofre, config, "openrouter").expect("nada a migrar nao e falha"),
        None,
        "sem legado nao ha relato nem texto novo para gravar"
    );
    assert_eq!(cofre.escritas, 0);
}

#[test]
fn chave_repetida_no_mesmo_provedor_e_ambigua_e_nada_e_escrito() {
    let config = "llm:\n  openrouter:\n    api_key: primeiro\n    api_key: segundo\n";
    let mut cofre = CofreFalso::novo(None);

    assert_eq!(
        legado_da_config(config, "openrouter"),
        Err(FalhaLegado::Ambiguo {
            provedor: "openrouter".to_string()
        })
    );
    assert_eq!(
        migrar_do_texto(&mut cofre, config, "openrouter"),
        Err(ErroMigracaoDoTexto::Legado(FalhaLegado::Ambiguo {
            provedor: "openrouter".to_string()
        }))
    );
    assert_eq!(cofre.escritas, 0);
}

#[test]
fn valor_vazio_nao_migra_e_nao_autoriza_remover() {
    let config = "llm:\n  openrouter:\n    api_key:\n";
    let mut cofre = CofreFalso::novo(None);

    assert_eq!(
        legado_da_config(config, "openrouter"),
        Err(FalhaLegado::ValorVazio {
            provedor: "openrouter".to_string()
        })
    );
    assert_eq!(
        migrar_do_texto(&mut cofre, config, "openrouter").map(|_| ()),
        Err(ErroMigracaoDoTexto::Legado(FalhaLegado::ValorVazio {
            provedor: "openrouter".to_string()
        }))
    );
    assert_eq!(cofre.escritas, 0);
}

#[test]
fn valor_em_bloco_ou_flow_e_recusado_como_formato() {
    for config in [
        "llm:\n  openrouter:\n    api_key: |\n      sk-or-v1-bloco\n",
        "llm:\n  openrouter:\n    api_key: {valor: x}\n",
        "llm:\n  openrouter:\n    api_key: [x]\n",
        "llm:\n  openrouter:\n    api_key: &ancora x\n",
        "llm:\n  openrouter:\n    api_key: *ancora\n",
    ] {
        assert_eq!(
            legado_da_config(config, "openrouter"),
            Err(FalhaLegado::Formato {
                provedor: "openrouter".to_string()
            }),
            "{config:?}"
        );
    }
}

#[test]
fn api_key_em_outra_secao_nao_e_lida_nem_removida() {
    // `channels.telegram.api_key` nao e a credencial de provedor: uma varredura
    // por linha sem limites de secao a pegaria.
    let config = "\
llm:
  openrouter:
    api_key: sk-or-v1-legado
channels:
  telegram:
    api_key: nao-e-esta-chave
";
    let mut cofre = CofreFalso::novo(None);

    let (_, texto) = migrar_do_texto(&mut cofre, config, "openrouter")
        .expect("migra")
        .expect("ha legado");

    assert_eq!(cofre.valor.as_deref(), Some("sk-or-v1-legado"));
    assert!(
        texto.contains("    api_key: nao-e-esta-chave"),
        "a chave de outra secao continua: {texto}"
    );
}

#[test]
fn provedor_aninhado_em_outra_secao_nao_e_lido() {
    let config = "outros:\n  llm:\n    openrouter:\n      api_key: alheia\n";
    assert!(
        legado_da_config(config, "openrouter")
            .expect("sem ambiguidade")
            .is_none(),
        "so o bloco llm: do topo vale"
    );
}

#[test]
fn cofre_bloqueado_recusa_e_devolve_o_texto_intacto() {
    let mut cofre = CofreFalso::novo(None);
    cofre.estado = EstadoCofre::Bloqueado;

    let erro = migrar_do_texto(&mut cofre, CONFIG, "openrouter").unwrap_err();

    assert_eq!(
        erro,
        ErroMigracaoDoTexto::Migracao(FalhaMigracao::Cofre(ErroCofre::Indisponivel {
            estado: EstadoCofre::Bloqueado,
        }))
    );
    assert_eq!(cofre.escritas, 0);
    // Sem `Ok`, a migracao nao devolve texto novo: a casca recebe so o erro e
    // fica proibida de reescrever o arquivo legado.
    assert_eq!(cofre.valor, None);
}

#[test]
fn cofre_com_valor_divergente_recusa_sem_sobrescrever_nem_remover() {
    let mut cofre = CofreFalso::novo(Some("token-valido"));

    assert_eq!(
        migrar_do_texto(&mut cofre, CONFIG, "openrouter"),
        Err(ErroMigracaoDoTexto::Migracao(FalhaMigracao::Divergente))
    );
    assert_eq!(cofre.valor.as_deref(), Some("token-valido"));
    assert_eq!(cofre.escritas, 0);
}

#[test]
fn valor_ja_no_cofre_autoriza_remover_o_legado_sem_reescrever() {
    let mut cofre = CofreFalso::novo(Some("sk-or-v1-legado"));

    let (relato, texto) = migrar_do_texto(&mut cofre, CONFIG, "openrouter")
        .expect("migra")
        .expect("ha legado");

    assert_eq!(relato, RelatoMigracao::JaPresente);
    assert_eq!(cofre.escritas, 0);
    assert!(!texto.contains("sk-or-v1-legado"));
}

#[test]
fn remocao_preserva_o_resto_do_arquivo_inclusive_crlf() {
    let original =
        "# topo\r\nllm:\r\n  openrouter:\r\n    api_key: sk-legado\r\n    model: qwen\r\n";
    let esperado = "# topo\r\nllm:\r\n  openrouter:\r\n    model: qwen\r\n";
    let mut cofre = CofreFalso::novo(None);

    let (_, texto) = migrar_do_texto(&mut cofre, original, "openrouter")
        .expect("migra")
        .expect("ha legado");

    assert_eq!(texto, esperado);
}

#[test]
fn indentacao_por_tab_nao_e_interpretada_como_o_bloco_do_provedor() {
    // YAML nao aceita tab para indentar; aceitar aqui migraria uma chave de um
    // arquivo que o runtime nunca leu assim.
    let config = "llm:\n\topenrouter:\n\t\tapi_key: alheia\n";
    assert!(
        legado_da_config(config, "openrouter")
            .expect("sem ambiguidade")
            .is_none(),
        "bloco indentado por tab nao casa"
    );
}

#[test]
fn provedor_diferente_do_pedido_nao_e_lido() {
    assert!(
        legado_da_config(CONFIG, "anthropic")
            .expect("sem ambiguidade")
            .is_none()
    );
    assert!(
        legado_da_config(CONFIG, "openai")
            .expect("sem ambiguidade")
            .is_some(),
        "openai existe no arquivo de teste"
    );
}

#[test]
fn alvo_do_provedor_segue_o_nome_da_entrada() {
    // O cofre guarda a chave do provedor sob o nome da entrada `llm.<provedor>`;
    // a migracao usa exatamente esse alvo.
    let alvo = Alvo::new("openrouter", CampoCredencial::ProvedorApi);
    assert_eq!(alvo.conta(), "openrouter");
}
