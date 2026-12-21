//! Contrato da gravacao da chave de API do provedor escolhido (#2087, S04-an).
//!
//! A prova do provedor (`setup_provedor_testar`) recebe a chave num
//! `Zeroizing` e a descarta: depois de um teste verde a chave sumia, o app
//! seguia sem credencial e o reinicio pedia tudo de novo. Estas guardas fixam
//! a porta que leva a chave aprovada ao cofre:
//!
//! - provedor por chave tem alvo `provedor_api` com o mesmo nome do
//!   `config.yml`; provedor por navegador nao tem alvo (nada a gravar);
//! - a gravacao e a unica do S04-am: valor invalido e cofre trancado recusam
//!   **sem** tocar no cofre;
//! - nenhuma variante devolve o valor.

use std::collections::BTreeMap;

use crate::credenciais::{Alvo, CampoCredencial, Cofre, ErroCofre, EstadoCofre, Segredo};
use crate::instalacao::credenciais_gravacao::RelatoGravacao;
use crate::instalacao::credenciais_provedor::{
    FalhaChaveProvedor, alvo_do_provedor, gravar_chave_do_provedor,
};
use crate::instalacao::provedor_online::{Metodo, Provedor};

/// Cofre em memoria por alvo, com escritas contadas.
struct CofreFalso {
    valores: BTreeMap<String, String>,
    estado: EstadoCofre,
    escritas: usize,
}

impl CofreFalso {
    fn novo() -> Self {
        Self {
            valores: BTreeMap::new(),
            estado: EstadoCofre::Disponivel,
            escritas: 0,
        }
    }

    fn com(par: &[(&Alvo, &str)]) -> Self {
        let mut cofre = Self::novo();
        for (alvo, valor) in par {
            cofre.valores.insert(alvo.chave(), (*valor).to_string());
        }
        cofre
    }

    fn valor_em(&self, alvo: &Alvo) -> Option<&str> {
        self.valores.get(&alvo.chave()).map(String::as_str)
    }
}

impl Cofre for CofreFalso {
    fn estado(&self) -> EstadoCofre {
        self.estado
    }

    fn ler(&self, alvo: &Alvo) -> Result<Option<Segredo>, ErroCofre> {
        if self.estado != EstadoCofre::Disponivel {
            return Err(ErroCofre::Indisponivel {
                estado: self.estado,
            });
        }
        Ok(self.valores.get(&alvo.chave()).map(Segredo::novo))
    }

    fn gravar(&mut self, alvo: &Alvo, valor: Segredo) -> Result<(), ErroCofre> {
        if self.estado != EstadoCofre::Disponivel {
            return Err(ErroCofre::Indisponivel {
                estado: self.estado,
            });
        }
        self.escritas += 1;
        self.valores.insert(alvo.chave(), valor.expor().to_string());
        Ok(())
    }

    fn apagar(&mut self, alvo: &Alvo) -> Result<(), ErroCofre> {
        self.valores.remove(&alvo.chave());
        Ok(())
    }
}

fn alvo_de(provedor: Provedor) -> Alvo {
    alvo_do_provedor(provedor, Metodo::ChaveApi).expect("provedor por chave tem alvo")
}

#[test]
fn provedor_por_chave_tem_alvo_com_o_nome_do_config() {
    assert_eq!(alvo_de(Provedor::OpenAi).conta(), "openai");
    assert_eq!(alvo_de(Provedor::Claude).conta(), "claude");
    assert_eq!(alvo_de(Provedor::OpenRouter).conta(), "openrouter");
    assert_eq!(alvo_de(Provedor::ChatGpt).conta(), "chatgpt");
    assert_eq!(
        alvo_de(Provedor::OpenAi).campo(),
        CampoCredencial::ProvedorApi
    );
}

#[test]
fn provedor_por_navegador_nao_tem_alvo() {
    // Login no navegador nao mora no alvo `provedor_api`: ausente, nao "vazio".
    assert!(alvo_do_provedor(Provedor::OpenRouter, Metodo::NavegadorOficial).is_none());
    assert!(alvo_do_provedor(Provedor::ChatGpt, Metodo::NavegadorOficial).is_none());
}

#[test]
fn chave_aprovada_fica_no_cofre_e_nao_volta() {
    let alvo = alvo_de(Provedor::OpenAi);
    let mut cofre = CofreFalso::novo();

    let relato =
        gravar_chave_do_provedor(&mut cofre, Provedor::OpenAi, Metodo::ChaveApi, "sk-nova")
            .expect("gravacao aceita");

    assert_eq!(relato, RelatoGravacao::Gravado);
    assert_eq!(cofre.valor_em(&alvo), Some("sk-nova"));
    // O relato nao carrega o valor: o tipo nao tem campo para isso.
    assert_eq!(format!("{relato:?}"), "Gravado");
}

#[test]
fn gravar_de_novo_substitui_e_guarda_a_anterior() {
    let alvo = alvo_de(Provedor::OpenRouter);
    let mut cofre = CofreFalso::com(&[(&alvo, "sk-antiga")]);

    let relato = gravar_chave_do_provedor(
        &mut cofre,
        Provedor::OpenRouter,
        Metodo::ChaveApi,
        "sk-nova",
    )
    .expect("gravacao aceita");

    assert_eq!(relato, RelatoGravacao::Substituido);
    assert_eq!(cofre.valor_em(&alvo), Some("sk-nova"));
    assert_eq!(
        cofre.valor_em(&crate::credenciais_backup::alvo_backup(&alvo)),
        Some("sk-antiga"),
        "a chave que saiu continua recuperavel"
    );
}

#[test]
fn valor_invalido_nao_toca_no_cofre() {
    let mut cofre = CofreFalso::novo();

    let falha = gravar_chave_do_provedor(&mut cofre, Provedor::Claude, Metodo::ChaveApi, "   ")
        .expect_err("vazio recusa");

    assert!(matches!(falha, FalhaChaveProvedor::Gravacao(_)));
    assert_eq!(cofre.escritas, 0);
    assert!(cofre.valor_em(&alvo_de(Provedor::Claude)).is_none());
}

#[test]
fn cofre_trancado_recusa_e_nao_escreve() {
    let mut cofre = CofreFalso::novo();
    cofre.estado = EstadoCofre::Bloqueado;

    let falha = gravar_chave_do_provedor(&mut cofre, Provedor::OpenAi, Metodo::ChaveApi, "sk-nova")
        .expect_err("cofre trancado recusa");

    assert!(matches!(falha, FalhaChaveProvedor::Gravacao(_)));
    assert_eq!(cofre.escritas, 0);
}

#[test]
fn provedor_por_navegador_recusa_sem_escrever() {
    let mut cofre = CofreFalso::novo();

    let falha = gravar_chave_do_provedor(
        &mut cofre,
        Provedor::OpenRouter,
        Metodo::NavegadorOficial,
        "sk-nova",
    )
    .expect_err("sem alvo, sem escrita");

    assert_eq!(falha, FalhaChaveProvedor::SemAlvo);
    assert_eq!(cofre.escritas, 0);
}
