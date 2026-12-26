//! Transporte de cofre sobre o **Keychain do macOS** (#2087, S04).
//!
//! O contrato do cofre ([`super::Transporte`]) fala em atributos
//! (`application`, `chave`, `conta`, `campo`) e em um valor opaco. O Keychain
//! so entende atributos nativos de item *generic password* (`kSecAttrService`,
//! `kSecAttrAccount`, `kSecAttrLabel`), entao este modulo mapeia um no outro
//! sem inventar estado:
//!
//! - **servico** = `garraia-setup/` + a `chave` logica percent-escapada
//!   ([`servico_do_alvo`]). A `chave` ja carrega campo e conta
//!   (`credenciais::Alvo::chave`), entao um item por alvo;
//! - **conta** = a `conta` do alvo, tambem escapada ([`conta_do_alvo`]);
//! - **valor** = os bytes UTF-8 do segredo ([`valor_de`]/[`valor_do_bytes`]),
//!   com o teto de 2560 bytes (o mesmo [`super::cofre_servico`] usa para o
//!   Credential Manager: a UI nunca oferece campo maior).
//!
//! A parte pura compila e e testada em qualquer alvo; as chamadas ao Security
//! Framework ficam atras de `cfg(target_os = "macos")` e sao validadas por
//! `cargo check --target x86_64-apple-darwin`.
//!
//! Nada aqui cai para texto aberto: qualquer falha vira [`Falha`]/[`ErroCofre`]
//! e a UI mostra o fluxo de recuperacao de [`crate::credenciais::observar`].
//! O desbloqueio de um chaveiro fechado e o prompt grafico do proprio macOS
//! ([`Transporte::desbloquear`]), nunca senha digitada dentro do Garra.

#[cfg(target_os = "macos")]
use crate::cofre_servico::Transporte;
use crate::cofre_servico::{EstadoColecao, Falha, ItemId};

/// Prefixo dos servicos que pertencem ao Garra Setup.
pub const SERVICO_PREFIXO: &str = "garraia-setup/";

/// Separador interno do id opaco (nunca aparece nos valores: [`esc`] o
/// percent-escapa). U+001F (unit separator) nao e digitavel na UI.
const SEPARADOR: char = '\u{1f}';

/// Teto do segredo guardado no item (o mesmo da UI e do Credential Manager).
pub const PREDIO_SEGREDO_MAXIMO: usize = 2560;

/// Codifica um byte fora do conjunto seguro como `%XX`.
fn esc(entrada: &str) -> String {
    let mut saida = String::with_capacity(entrada.len());
    for byte in entrada.as_bytes() {
        let seguro = byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-');
        if seguro {
            saida.push(*byte as char);
        } else {
            saida.push('%');
            saida.push_str(&format!("{byte:02X}"));
        }
    }
    saida
}

/// Decodifica `%XX` e exige a forma canonica (o mesmo texto re-escapa igual).
fn des(entrada: &str) -> Option<String> {
    let bytes = entrada.as_bytes();
    let mut saida = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' => {
                let hex = entrada.get(i + 1..i + 3)?;
                let valor = u8::from_str_radix(hex, 16).ok()?;
                saida.push(valor);
                i += 3;
            }
            outro => {
                saida.push(outro);
                i += 1;
            }
        }
    }
    let texto = String::from_utf8(saida).ok()?;
    if esc(&texto) == entrada {
        Some(texto)
    } else {
        None
    }
}

/// Valor de um atributo logico, se presente.
fn valor_do_atributo(atributos: &[(String, String)], chave: &str) -> Option<String> {
    atributos
        .iter()
        .find(|(k, _)| k == chave)
        .map(|(_, v)| v.clone())
}

/// `kSecAttrService` do alvo: prefixo da aplicacao + `chave` escapada.
pub fn servico_do_alvo(atributos: &[(String, String)]) -> Option<String> {
    valor_do_atributo(atributos, "chave").map(|chave| format!("{SERVICO_PREFIXO}{}", esc(&chave)))
}

/// `kSecAttrAccount` do alvo: a conta escapada.
pub fn conta_do_alvo(atributos: &[(String, String)]) -> Option<String> {
    valor_do_atributo(atributos, "conta").map(|conta| esc(&conta))
}

/// Par (servico, conta) do item: a identidade que o Keychain usa para casar.
///
/// `None` quando faltam `chave` ou `conta` — um item sem os dois nao e nosso e
/// jamais deve casar por prefixo solto.
pub fn identidade(atributos: &[(String, String)]) -> Option<(String, String)> {
    Some((servico_do_alvo(atributos)?, conta_do_alvo(atributos)?))
}

/// Id opaco do item (servico + conta). O Keychain nao expoe um handle estavel
/// por item, entao o par nativo e o identificador.
pub fn item_de(servico: &str, conta: &str) -> ItemId {
    ItemId::novo(format!("{servico}{SEPARADOR}{conta}"))
}

/// Partes de um id canonico; `None` para id alheio, nao canonico ou sem o
/// prefixo do Garra Setup.
pub fn partes_do_item(item: &str) -> Option<(String, String)> {
    let (servico, conta) = item.split_once(SEPARADOR)?;
    let chave = servico.strip_prefix(SERVICO_PREFIXO)?;
    if chave.is_empty() || conta.is_empty() {
        return None;
    }
    // Forma canonica: o texto tem de re-codificar exatamente igual.
    des(chave)?;
    des(conta)?;
    if item_de(servico, conta).como_texto() != item {
        return None;
    }
    Some((servico.to_string(), conta.to_string()))
}

/// O valor como bytes UTF-8, recusando acima do teto.
pub fn valor_de(valor: &str) -> Result<Vec<u8>, Falha> {
    if valor.len() > PREDIO_SEGREDO_MAXIMO {
        return Err(Falha::Recusado);
    }
    Ok(valor.as_bytes().to_vec())
}

/// Valor a partir dos bytes do item; UTF-8 invalido = `Recusado`.
pub fn valor_do_bytes(bytes: &[u8]) -> Result<String, Falha> {
    std::str::from_utf8(bytes)
        .map(str::to_string)
        .map_err(|_| Falha::Recusado)
}

/// Codigos do `SecBase.h` em que o chaveiro do usuario **existe** e o processo
/// e que nao pode falar com ele (servico do sistema sem sessao de login,
/// backend indisponivel no contexto, interacao exigida). Mesma classe do
/// `ERROR_NO_SUCH_LOGON_SESSION` (1312) no Windows (#2399).
const ERR_NO_DEFAULT_KEYCHAIN: i32 = -25307;
const ERR_NOT_AVAILABLE: i32 = -25291;
const ERR_INTERACTION_NOT_ALLOWED: i32 = -25308;

/// Estado da colecao a partir do codigo de erro do Security Framework.
///
/// Codigo desconhecido continua sendo `Ok(EstadoColecao::Ausente)`: e o que o
/// macOS sempre respondeu para "sem chaveiro" e nao cabe inventar permissao
/// onde o sistema recusou por outro motivo. A parte pura compila e e testada
/// em qualquer alvo, como [`credenciais_windows::falha_de_codigo`].
pub fn estado_de_codigo(codigo: i32) -> Result<EstadoColecao, Falha> {
    match codigo {
        ERR_NO_DEFAULT_KEYCHAIN | ERR_NOT_AVAILABLE | ERR_INTERACTION_NOT_ALLOWED => {
            Err(Falha::SemPermissao)
        }
        _ => Ok(EstadoColecao::Ausente),
    }
}

/// `errSecItemNotFound` e o unico "ausente" honesto na **operacao**.
const ERR_ITEM_NOT_FOUND: i32 = -25300;
/// `errSecAuthFailed` como senha recusada e `errSecUserCanceled` como prompt
/// cancelado: ambos pedem o dialogo do SO outra vez, nunca "sem cofre".
const ERR_AUTH_FAILED: i32 = -25293;
const ERR_USER_CANCELED: i32 = -128;

/// Classe de contrato para o codigo de erro do Security Framework em uma
/// **operacao** (ler/gravar/apagar/desbloquear).
///
/// Mesma tabela do [`credenciais_windows::falha_de_codigo`]: sem sessao do
/// usuario (`errSecNoDefaultKeychain`/`errSecNotAvailable`) e `SemPermissao`,
/// de modo que o erro genérico de operacao diga a mesma classe que
/// [`estado_de_codigo`] — antes esses dois codigos caiam em `Recusado` e
/// escondiam a causa. Interacao exigida/prompt cancelado seguem `Trancada`
/// (o caminho e o dialogo grafico), e o resto e recusa comum.
pub fn falha_de_codigo(codigo: i32) -> Falha {
    match codigo {
        ERR_ITEM_NOT_FOUND => Falha::Ausente,
        ERR_NO_DEFAULT_KEYCHAIN | ERR_NOT_AVAILABLE => Falha::SemPermissao,
        ERR_INTERACTION_NOT_ALLOWED | ERR_AUTH_FAILED | ERR_USER_CANCELED => Falha::Trancada,
        _ => Falha::Recusado,
    }
}

#[cfg(target_os = "macos")]
pub use macos::CredenciaisMacos;

#[cfg(target_os = "macos")]
mod macos {
    use super::*;
    use core_foundation::data::CFData;
    use security_framework::base::Error;
    use security_framework::item::{
        ItemAddOptions, ItemAddValue, ItemClass, ItemSearchOptions, ItemUpdateOptions,
        ItemUpdateValue, SearchResult,
    };
    use security_framework::os::macos::keychain::SecKeychain;

    /// Keychain do usuario atual. Sem estado: nao ha colecao configuravel.
    pub struct CredenciaisMacos;

    impl CredenciaisMacos {
        /// Construtor sem estado (o backend e o proprio SO).
        pub fn novo() -> Self {
            Self
        }
    }

    /// Erro do Security Framework para a classe do contrato (tabela pura
    /// [`super::falha_de_codigo`], exercitada nos testes de todas as
    /// plataformas; aqui só o adaptador ao tipo do crate).
    fn falha(erro: Error) -> Falha {
        super::falha_de_codigo(erro.code())
    }

    /// Busca por servico+conta (casamento exato do proprio Keychain) com o
    /// valor carregado. Nunca enumera a colecao inteira.
    fn buscar_item(servico: &str, conta: &str) -> Result<Vec<SearchResult>, Falha> {
        let mut opcoes = ItemSearchOptions::new();
        opcoes.class(ItemClass::generic_password());
        opcoes.service(servico);
        opcoes.account(conta);
        opcoes.load_data(true);
        opcoes.limit(1i64);
        opcoes.search().map_err(falha)
    }

    impl Transporte for CredenciaisMacos {
        fn estado_colecao(&mut self) -> Result<EstadoColecao, Falha> {
            // Chaveiro do usuario localizado = aberto. Sem chaveiro o macOS
            // responde `errSecNoDefaultKeychain`/`errSecNotAvailable` quando o
            // processo (servico do sistema) nao tem a sessao do usuario: isso
            // e `SemPermissao`, nao "sem cofre" — `estado_de_codigo` decide.
            match SecKeychain::default() {
                Ok(_) => Ok(EstadoColecao::Aberta),
                Err(erro) => estado_de_codigo(erro.code()),
            }
        }

        fn buscar(&mut self, atributos: &[(String, String)]) -> Result<Vec<ItemId>, Falha> {
            let Some((servico, conta)) = identidade(atributos) else {
                // Sem chave/conta nao ha item nosso a casar: vazio, nunca a
                // colecao inteira.
                return Ok(Vec::new());
            };
            match buscar_item(&servico, &conta) {
                Ok(resultados) => Ok(resultados
                    .into_iter()
                    .filter(|r| matches!(r, SearchResult::Data(_)))
                    .map(|_| item_de(&servico, &conta))
                    .collect()),
                Err(Falha::Ausente) => Ok(Vec::new()),
                Err(outra) => Err(outra),
            }
        }

        fn obter(&mut self, item: &ItemId) -> Result<String, Falha> {
            let (servico, conta) = partes_do_item(item.como_texto()).ok_or(Falha::Recusado)?;
            let resultados = buscar_item(&servico, &conta)?;
            match resultados.into_iter().find_map(|r| match r {
                SearchResult::Data(bytes) => Some(bytes),
                _ => None,
            }) {
                Some(bytes) => valor_do_bytes(&bytes),
                None => Err(Falha::Ausente),
            }
        }

        fn criar(
            &mut self,
            atributos: &[(String, String)],
            rotulo: &str,
            valor: &str,
            substituir: Option<&ItemId>,
        ) -> Result<ItemId, Falha> {
            let (servico, conta) = identidade(atributos).ok_or(Falha::Recusado)?;
            let bytes = valor_de(valor)?;
            let dados = CFData::from_buffer(&bytes);
            match substituir {
                Some(existente) => {
                    let (servico_antigo, conta_antiga) =
                        partes_do_item(existente.como_texto()).ok_or(Falha::Recusado)?;
                    let mut busca = ItemSearchOptions::new();
                    busca.class(ItemClass::generic_password());
                    busca.service(&servico_antigo);
                    busca.account(&conta_antiga);
                    let mut atualizacao = ItemUpdateOptions::new();
                    atualizacao.set_value(ItemUpdateValue::Data(dados.clone()));
                    atualizacao.set_class(ItemClass::generic_password());
                    // Troca de conta/servico junto com o valor: o item deixa
                    // de casar o alvo antigo e passa a casar o novo.
                    atualizacao.set_service(&servico);
                    atualizacao.set_account_name(&conta);
                    atualizacao.set_label(rotulo);
                    security_framework::item::update_item(&busca, &atualizacao).map_err(falha)?;
                }
                None => {
                    let mut opcoes = ItemAddOptions::new(ItemAddValue::Data {
                        class: ItemClass::generic_password(),
                        data: dados.clone(),
                    });
                    opcoes.set_service(&servico);
                    opcoes.set_account_name(&conta);
                    opcoes.set_label(rotulo);
                    opcoes.add().map_err(falha)?;
                }
            }
            Ok(item_de(&servico, &conta))
        }

        fn apagar(&mut self, item: &ItemId) -> Result<(), Falha> {
            let (servico, conta) = partes_do_item(item.como_texto()).ok_or(Falha::Recusado)?;
            let mut opcoes = ItemSearchOptions::new();
            opcoes.class(ItemClass::generic_password());
            opcoes.service(&servico);
            opcoes.account(&conta);
            match opcoes.delete() {
                Ok(()) => Ok(()),
                Err(erro) => match falha(erro) {
                    Falha::Ausente => Ok(()),
                    outra => Err(outra),
                },
            }
        }

        fn desbloquear(&mut self) -> Result<(), Falha> {
            // Prompt grafico do proprio macOS (`SecKeychainUnlock` com senha
            // NULL): o usuario reabre o chaveiro no dialogo do sistema.
            let mut chaveiro = SecKeychain::default().map_err(falha)?;
            chaveiro.unlock(None).map_err(falha)
        }
    }
}
