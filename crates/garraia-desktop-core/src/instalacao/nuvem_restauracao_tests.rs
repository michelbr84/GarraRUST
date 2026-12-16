//! Restauração da sessão Cloud a partir do cofre ao abrir o aplicativo (#2090).
//!
//! O que os testes travam:
//!
//! 1. cofre vazio devolve `Desconectado` — primeira abertura não finge sessão;
//! 2. sessão persistida e dentro do prazo volta `Conectada` **e** a conexão
//!    restaurada autoriza exatamente o modelo e a instância gravados;
//! 3. sessão vencida não vira conexão: `Expirada`, sem autorização;
//! 4. contrato de outro cliente não vira conexão utilizável: `Incompativel`;
//! 5. conteúdo corrompido é erro (`Ilegivel`), não `Desconectado` — pareamento
//!    novo não pode ser oferecido como primeira vez;
//! 6. cofre indisponível propaga o erro do cofre, nunca cai para sem sessão.

use std::collections::BTreeMap;

use super::nuvem::CONTRATO;
use super::nuvem_persistencia::{self, ErroSessao, SessaoPersistida, gravar};
use super::nuvem_restauracao::restaurar;
use super::nuvem_vista::Vista;
use crate::credenciais::{Alvo, CampoCredencial, Cofre, ErroCofre, EstadoCofre, Segredo};

#[derive(Default)]
struct CofreEmMemoria {
    estado: Option<EstadoCofre>,
    valores: BTreeMap<String, String>,
}

impl CofreEmMemoria {
    fn disponivel() -> Self {
        Self {
            estado: None,
            valores: BTreeMap::new(),
        }
    }

    fn com(estado: EstadoCofre) -> Self {
        Self {
            estado: Some(estado),
            valores: BTreeMap::new(),
        }
    }

    fn alvo() -> Alvo {
        Alvo::new("garra-cloud", CampoCredencial::NuvemSessao)
    }

    fn semear(&mut self, texto: &str) {
        self.valores.insert(Self::alvo().chave(), texto.to_owned());
    }
}

impl Cofre for CofreEmMemoria {
    fn estado(&self) -> EstadoCofre {
        self.estado.unwrap_or(EstadoCofre::Disponivel)
    }

    fn ler(&self, alvo: &Alvo) -> Result<Option<Segredo>, ErroCofre> {
        if self.estado() != EstadoCofre::Disponivel {
            return Err(ErroCofre::Indisponivel {
                estado: self.estado(),
            });
        }
        Ok(self.valores.get(&alvo.chave()).map(Segredo::novo))
    }

    fn gravar(&mut self, alvo: &Alvo, segredo: Segredo) -> Result<(), ErroCofre> {
        if self.estado() != EstadoCofre::Disponivel {
            return Err(ErroCofre::Indisponivel {
                estado: self.estado(),
            });
        }
        self.valores
            .insert(alvo.chave(), segredo.expor().to_owned());
        Ok(())
    }

    fn apagar(&mut self, alvo: &Alvo) -> Result<(), ErroCofre> {
        if self.estado() != EstadoCofre::Disponivel {
            return Err(ErroCofre::Indisponivel {
                estado: self.estado(),
            });
        }
        self.valores.remove(&alvo.chave());
        Ok(())
    }
}

fn sessao(expira_em: u64) -> SessaoPersistida {
    SessaoPersistida {
        contrato: CONTRATO,
        conta: "alice@example.com".to_owned(),
        instancia: "inst-1".to_owned(),
        modelos: vec!["m1".to_owned()],
        expira_em,
    }
}

const AGORA: u64 = 2_000_000_000;

#[test]
fn cofre_vazio_devolve_desconectado_sem_conexao() {
    let cofre = CofreEmMemoria::disponivel();
    let r = restaurar(&cofre, AGORA).expect("cofre vazio nao e erro");
    assert!(!r.conexao.is_some(), "sem sessao gravada nao ha conexao");
    assert_eq!(r.vista, Vista::de(super::nuvem::Estado::Desconectado, None));
}

#[test]
fn sessao_ativa_volta_conectada_e_autoriza_so_o_persistido() {
    let mut cofre = CofreEmMemoria::disponivel();
    gravar(&mut cofre, &sessao(AGORA + 100)).unwrap();

    let r = restaurar(&cofre, AGORA).expect("sessao ativa restaura");
    assert_eq!(r.vista.codigo, "conectada");
    let conexao = r.conexao.expect("sessao ativa devolve conexao");
    assert_eq!(conexao.estado(), super::nuvem::Estado::Conectada);
    assert_eq!(conexao.conta(), Some("alice@example.com"));
    assert_eq!(conexao.expira_em(), AGORA + 100);
    assert!(conexao.autoriza("m1", "inst-1"));
    assert!(!conexao.autoriza("m2", "inst-1"));
    assert!(!conexao.autoriza("m1", "inst-2"));
}

#[test]
fn sessao_vencida_nao_vira_conexao() {
    let mut cofre = CofreEmMemoria::disponivel();
    gravar(&mut cofre, &sessao(AGORA)).unwrap();

    let r = restaurar(&cofre, AGORA).expect("vencida ainda e leitura valida");
    assert!(r.conexao.is_none(), "vencida nao conecta");
    assert_eq!(r.vista.codigo, "expirado");
}

#[test]
fn contrato_de_outro_cliente_e_incompativel() {
    let mut cofre = CofreEmMemoria::disponivel();
    let mut s = sessao(AGORA + 100);
    s.contrato = CONTRATO + 1;
    gravar(&mut cofre, &s).unwrap();

    let r = restaurar(&cofre, AGORA).expect("contrato diferente e estado, nao erro");
    assert!(r.conexao.is_none(), "contrato desconhecido nao conecta");
    assert_eq!(r.vista.codigo, "contrato_incompativel");
    assert_eq!(r.vista.estado, super::nuvem::Estado::Incompativel);
}

#[test]
fn payload_corrompido_propaga_ilegivel() {
    let mut cofre = CofreEmMemoria::disponivel();
    cofre.semear("nao e json");

    match restaurar(&cofre, AGORA) {
        Err(ErroSessao::Ilegivel { .. }) => {}
        outro => panic!("corrompido tinha de ser Ilegivel, veio {outro:?}"),
    }
    // A sonda não apaga o que não entendeu.
    assert!(cofre.valores.contains_key(&CofreEmMemoria::alvo().chave()));
}

#[test]
fn cofre_indisponivel_propaga_erro() {
    let cofre = CofreEmMemoria::com(EstadoCofre::Bloqueado);
    match restaurar(&cofre, AGORA) {
        Err(ErroSessao::Cofre(_)) => {}
        outro => panic!("cofre bloqueado tinha de propagar erro, veio {outro:?}"),
    }
}

#[test]
fn restauracao_nao_altera_o_cofre() {
    let mut cofre = CofreEmMemoria::disponivel();
    gravar(&mut cofre, &sessao(AGORA + 100)).unwrap();
    let antes = nuvem_persistencia::ler(&cofre, AGORA).unwrap();
    let _ = restaurar(&cofre, AGORA).unwrap();
    let depois = nuvem_persistencia::ler(&cofre, AGORA).unwrap();
    assert_eq!(antes, depois, "restaurar e somente leitura");
}
