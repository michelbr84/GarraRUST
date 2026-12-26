//! Transporte de cofre sobre o **Windows Credential Manager** (#2087, S04).
//!
//! O contrato do cofre ([`super::Transporte`]) fala em atributos
//! (`application`, `chave`, `conta`, `campo`) e em um valor opaco. O Credential
//! Manager so entende *target name* + blob, entao este modulo mapeia um no
//! outro sem inventar estado:
//!
//! - **target name** = `garraia-setup/` + pares `chave=valor` ordenados e
//!   percent-escapados ([`nome_alvo`]). Assim `buscar` filtra por prefixo e
//!   revalida os atributos, e `apagar` remove so o alvo — nunca a colecao toda.
//! - **blob** = o valor em UTF-16LE ([`blob_de`]), o formato que o Credential
//!   Manager devolve, com o teto de 2560 bytes documentado pela Microsoft.
//!
//! A parte pura compila e e testada em qualquer alvo; as chamadas Win32 ficam
//! atras de `cfg(target_os = "windows")` e sao validadas por
//! `cargo check --target x86_64-pc-windows-gnu`.
//!
//! Nada aqui cai para texto aberto: qualquer falha vira [`Falha`]/[`ErroCofre`]
//! e a UI mostra o fluxo de recuperacao de [`crate::credenciais::observar`].

use crate::cofre_servico::Falha;
#[cfg(any(target_os = "windows", test))]
use crate::cofre_servico::ItemId;
#[cfg(target_os = "windows")]
use crate::cofre_servico::Transporte;

/// Prefixo dos target names que pertencem ao Garra Setup.
pub const PREFIXO_ALVO: &str = "garraia-setup/";

/// Teto de `CredentialBlob` do Credential Manager (`CRED_MAX_CREDENTIAL_BLOB_SIZE`).
pub const BLOB_MAXIMO: usize = 2560;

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

/// Target name canonico para os atributos dados (ordenados por chave).
///
/// O resultado nunca contem `/`, `;` ou `=` nos valores: eles viram `%2F`,
/// `%3B`, `%3D`, de modo que [`atributos_do_nome`] recupera os pares exatos.
pub fn nome_alvo(atributos: &[(String, String)]) -> String {
    let mut pares: Vec<&(String, String)> = atributos.iter().collect();
    pares.sort();
    let mut nome = String::from(PREFIXO_ALVO);
    for (indice, (chave, valor)) in pares.iter().enumerate() {
        if indice > 0 {
            nome.push(';');
        }
        nome.push_str(&esc(chave));
        nome.push('=');
        nome.push_str(&esc(valor));
    }
    nome
}

/// Atributos de um target name canonico; `None` quando o nome nao e nosso ou
/// nao volta a codificar igual (chave duplicada, `%zz`, separador solto).
pub fn atributos_do_nome(nome: &str) -> Option<Vec<(String, String)>> {
    let corpo = nome.strip_prefix(PREFIXO_ALVO)?;
    if corpo.is_empty() {
        return None;
    }
    let mut pares = Vec::new();
    for par in corpo.split(';') {
        let (chave, valor) = par.split_once('=')?;
        pares.push((des(chave)?, des(valor)?));
    }
    pares.sort();
    if pares.windows(2).any(|janela| janela[0].0 == janela[1].0) {
        return None;
    }
    if nome_alvo(&pares) == nome {
        Some(pares)
    } else {
        None
    }
}

/// O valor como blob UTF-16LE, recusando acima do teto do Credential Manager.
pub fn blob_de(valor: &str) -> Result<Vec<u8>, Falha> {
    let bytes: Vec<u8> = valor.encode_utf16().flat_map(u16::to_le_bytes).collect();
    if bytes.len() > BLOB_MAXIMO {
        return Err(Falha::Recusado);
    }
    Ok(bytes)
}

/// Valor de um blob UTF-16LE; tamanho impar ou surrogate orfao = `Recusado`.
pub fn valor_do_blob(bytes: &[u8]) -> Result<String, Falha> {
    if !bytes.len().is_multiple_of(2) {
        return Err(Falha::Recusado);
    }
    // Tamanho par já conferido acima: o resto de `as_chunks` é vazio.
    let (pares, _resto) = bytes.as_chunks::<2>();
    let unidades: Vec<u16> = pares.iter().map(|par| u16::from_le_bytes(*par)).collect();
    String::from_utf16(&unidades).map_err(|_| Falha::Recusado)
}

/// Codigos Win32 do Credential Manager que mudam a classificacao.
///
/// Sao valores fixos da API (`winerror.h`), repetidos aqui para a funcao pura
/// compilar e ser testada em qualquer plataforma.
pub const ERROR_ACCESS_DENIED: u32 = 5;
pub const ERROR_NOT_FOUND: u32 = 1168;
/// `ERROR_NO_SUCH_LOGON_SESSION`: o processo nao tem sessao de logon do
/// usuario (tipico de servico do sistema). O Credential Manager recusa
/// qualquer leitura/escrita nesse contexto — e ausencia de sessao, nunca
/// "cofre ausente".
pub const ERROR_NO_SUCH_LOGON_SESSION: u32 = 1312;

/// Classifica o codigo de erro do Credential Manager no contrato do cofre.
///
/// `ERROR_NOT_FOUND` e o unico "ausente" honesto. `ERROR_ACCESS_DENIED` (ACL da
/// credencial do usuario, perfil trancado) e `SemPermissao`: a recuperacao e
/// corrigir a permissao, nunca oferecer o cofre alternativo como se nao
/// houvesse credencial. `ERROR_NO_SUCH_LOGON_SESSION` (servico sem sessao do
/// usuario) tambem e `SemPermissao` pelo mesmo motivo: mapeado para `Recusado`
/// viraria `EstadoCofre::Ausente` e a tela ofereceria o cofre alternativo,
/// criando uma credencial paralela em vez de exigir a sessao do usuario.
/// Qualquer outro codigo segue recusa comum.
pub fn falha_de_codigo(codigo: u32) -> Falha {
    match codigo {
        ERROR_NOT_FOUND => Falha::Ausente,
        ERROR_ACCESS_DENIED | ERROR_NO_SUCH_LOGON_SESSION => Falha::SemPermissao,
        _ => Falha::Recusado,
    }
}

/// Itens do Credential Manager que casam os atributos, a partir do resultado
/// da listagem.
///
/// `Falha::Ausente` **na listagem** significa "nenhuma credencial casa o
/// filtro" -- `CredEnumerateW` devolve `ERROR_NOT_FOUND` nesse caso, que e o
/// estado de toda instalacao nova. Isso e conjunto vazio, nao cofre ausente:
/// propagar a falha fazia a primeira gravacao de qualquer conta falhar como
/// `Indisponivel`, reprovado no runner `windows-latest` em 2026-12-21. O
/// adaptador do macOS ja traduzia assim; aqui a regra fica em funcao pura,
/// exercitada nos testes de todas as plataformas.
pub fn itens_de(
    resultado: Result<Vec<String>, Falha>,
    atributos: &[(String, String)],
) -> Result<Vec<ItemId>, Falha> {
    let nomes = match resultado {
        Ok(nomes) => nomes,
        Err(Falha::Ausente) => return Ok(Vec::new()),
        Err(outra) => return Err(outra),
    };
    Ok(nomes
        .into_iter()
        .filter(|nome| {
            atributos_do_nome(nome).is_some_and(|do_item| {
                atributos
                    .iter()
                    .all(|(chave, valor)| do_item.iter().any(|(k, v)| k == chave && v == valor))
            })
        })
        .map(ItemId::novo)
        .collect())
}

#[cfg(target_os = "windows")]
mod win32 {
    use super::*;
    use std::ffi::c_void;
    use std::ptr;
    use windows_sys::Win32::Foundation::GetLastError;
    use windows_sys::Win32::Security::Credentials::{
        CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredEnumerateW,
        CredFree, CredReadW, CredWriteW,
    };

    /// Credential Manager do usuario atual. O servico esta sempre presente no
    /// Windows (nao ha colecao trancavel como no Secret Service), entao a
    /// construcao nao tem estado.
    pub struct CredenciaisWindows;

    impl CredenciaisWindows {
        /// Construtor sem estado (o backend e o proprio SO).
        pub fn novo() -> Self {
            Self
        }
    }

    /// Erro do Win32 para a classe do contrato; a tabela mora em
    /// [`super::falha_de_codigo`], testada em todas as plataformas.
    fn falha(codigo: u32) -> Falha {
        super::falha_de_codigo(codigo)
    }

    fn ultimo_erro() -> Falha {
        falha(unsafe { GetLastError() })
    }

    /// String UTF-16 terminada em NUL, viva enquanto o ponteiro for usado.
    fn larga(texto: &str) -> Vec<u16> {
        texto.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Le um `PWSTR` do SO (NUL-terminado) sem assumir o tamanho.
    ///
    /// # Safety
    /// `ponteiro` tem de ser nul-terminado e valido durante a leitura.
    unsafe fn de_larga(ponteiro: *const u16) -> String {
        let mut tamanho = 0usize;
        while unsafe { *ponteiro.add(tamanho) } != 0 {
            tamanho += 1;
        }
        let fatia = unsafe { std::slice::from_raw_parts(ponteiro, tamanho) };
        String::from_utf16_lossy(fatia)
    }

    /// Target names que casam o filtro do Credential Manager, sem valores.
    fn listar(filtro: &str) -> Result<Vec<String>, Falha> {
        let filtro_largo = larga(filtro);
        let mut contagem: u32 = 0;
        let mut lista: *mut *mut CREDENTIALW = ptr::null_mut();
        let ok = unsafe { CredEnumerateW(filtro_largo.as_ptr(), 0, &mut contagem, &mut lista) };
        if ok == 0 {
            return Err(ultimo_erro());
        }
        let mut nomes = Vec::with_capacity(contagem as usize);
        for indice in 0..contagem as usize {
            let credencial = unsafe { *lista.add(indice) };
            if credencial.is_null() {
                continue;
            }
            let nome = unsafe { de_larga((*credencial).TargetName) };
            nomes.push(nome);
        }
        unsafe { CredFree(lista as *const c_void) };
        Ok(nomes)
    }

    impl Transporte for CredenciaisWindows {
        fn estado_colecao(&mut self) -> Result<crate::cofre_servico::EstadoColecao, Falha> {
            // Sem colecao trancavel: a API responder (mesmo sem itens) e o
            // "aberta". Um backend inacessivel continua sendo falha.
            match listar(PREFIXO_ALVO) {
                Ok(_) | Err(Falha::Ausente) => Ok(crate::cofre_servico::EstadoColecao::Aberta),
                Err(outra) => Err(outra),
            }
        }

        fn buscar(&mut self, atributos: &[(String, String)]) -> Result<Vec<ItemId>, Falha> {
            // `Ausente` da listagem = nenhuma credencial casa o filtro, nao
            // cofre ausente: `itens_de` traduz para conjunto vazio.
            itens_de(listar(&format!("{PREFIXO_ALVO}*")), atributos)
        }

        fn obter(&mut self, item: &ItemId) -> Result<String, Falha> {
            let alvo = larga(item.como_texto());
            let mut credencial: *mut CREDENTIALW = ptr::null_mut();
            let ok = unsafe { CredReadW(alvo.as_ptr(), CRED_TYPE_GENERIC, 0, &mut credencial) };
            if ok == 0 {
                return Err(ultimo_erro());
            }
            // `CredReadW` com sucesso devolve um ponteiro alocado pela API;
            // nulo aqui seria backend quebrado, nunca "credencial vazia".
            if credencial.is_null() {
                return Err(Falha::Recusado);
            }
            // SAFETY: não nulo e vindo de `CredReadW` bem-sucedido; vale até o
            // `CredFree` abaixo, e nada dele sobrevive a essa liberação.
            let registro = unsafe { &*credencial };
            // Credencial vazia vem com `CredentialBlob` nulo e tamanho 0, e
            // `from_raw_parts` exige ponteiro não nulo mesmo com tamanho 0.
            let blob: &[u8] =
                if registro.CredentialBlob.is_null() || registro.CredentialBlobSize == 0 {
                    &[]
                } else {
                    // SAFETY: ponteiro não nulo e tamanho informados pela API para
                    // o mesmo registro, válidos até o `CredFree`.
                    unsafe {
                        std::slice::from_raw_parts(
                            registro.CredentialBlob,
                            registro.CredentialBlobSize as usize,
                        )
                    }
                };
            let valor = valor_do_blob(blob);
            unsafe { CredFree(credencial as *const c_void) };
            valor
        }

        fn criar(
            &mut self,
            atributos: &[(String, String)],
            rotulo: &str,
            valor: &str,
            substituir: Option<&ItemId>,
        ) -> Result<ItemId, Falha> {
            let destino = match substituir {
                Some(item) => item.como_texto().to_string(),
                None => nome_alvo(atributos),
            };
            let blob = blob_de(valor)?;
            let mut alvo = larga(&destino);
            let mut comentario = larga(rotulo);
            let credencial = CREDENTIALW {
                Type: CRED_TYPE_GENERIC,
                TargetName: alvo.as_mut_ptr(),
                Comment: comentario.as_mut_ptr(),
                CredentialBlobSize: blob.len() as u32,
                CredentialBlob: blob.as_ptr() as *mut u8,
                Persist: CRED_PERSIST_LOCAL_MACHINE,
                ..Default::default()
            };
            let ok = unsafe { CredWriteW(&credencial, 0) };
            if ok == 0 {
                return Err(ultimo_erro());
            }
            Ok(ItemId::novo(destino))
        }

        fn apagar(&mut self, item: &ItemId) -> Result<(), Falha> {
            let alvo = larga(item.como_texto());
            let ok = unsafe { CredDeleteW(alvo.as_ptr(), CRED_TYPE_GENERIC, 0) };
            if ok == 0 {
                return Err(ultimo_erro());
            }
            Ok(())
        }

        fn desbloquear(&mut self) -> Result<(), Falha> {
            // O Credential Manager nao tem colecao trancavel: nao ha o que
            // desbloquear. Responder `Ok` aqui e o estado real do alvo, nao um
            // no-op disfarcado de sucesso em plataforma que exige desbloqueio.
            Ok(())
        }
    }
}

#[cfg(target_os = "windows")]
pub use win32::CredenciaisWindows;
