//! Plano concreto de instalação/atualização do Garra Setup (#2085, S02).
//!
//! O pré-voo ([`super`]) diz **se** a operação pode acontecer; este módulo diz
//! **o que** vai acontecer, em que ordem, onde a elevação é pedida e quanto se
//! baixa e se grava. A interface mostra o plano antes de qualquer mudança e o
//! executor só aceita um plano já validado.
//!
//! # Três invariantes
//!
//! 1. **Elevação só no passo que precisa.** Baixar, verificar e criar atalho
//!    nunca elevam; instalar por gerenciador nativo sempre eleva; substituir
//!    binário eleva apenas quando o destino é diretório do sistema.
//! 2. **Remoção prévia é explícita e destrutiva.** Trocar de formato
//!    (deb → AppImage) inclui [`Etapa::RemoverAnterior`] antes da instalação,
//!    marcada como destrutiva — a interface precisa da confirmação do usuário,
//!    não de uma remoção silenciosa.
//! 3. **Diretórios não se sobrepõem.** Configuração dentro do diretório do
//!    programa seria apagada no upgrade; programa dentro dos dados seria
//!    copiado no backup e apagado na restauração. O plano recusa os dois.
//!
//! # Somente leitura
//!
//! Nada aqui executa processo, baixa ou grava: os tamanhos e a plataforma
//! entram como dados. Quem executa é a casca, passo a passo, consultando o
//! plano.

use crate::instalacao::{
    Classe, Estrategia, Gerenciador, Origem, Situacao, Verificacao, estrategia, troca_de_formato,
};
use std::path::{Path, PathBuf};
use thiserror::Error;

/// Diretórios que o Setup administra, separados por finalidade.
///
/// Programa, dados/configuração e modelos têm ciclos de vida diferentes: o
/// upgrade substitui o primeiro, preserva o segundo e pode reusar o terceiro.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diretorios {
    /// Onde o binário/aplicativo é instalado.
    pub programa: PathBuf,
    /// Configuração, credenciais, sessões e banco de dados.
    pub dados: PathBuf,
    /// Pesos de modelos locais.
    pub modelos: PathBuf,
}

impl Diretorios {
    /// Os três diretórios que o assistente gravou nas escolhas.
    ///
    /// A tela decide o destino uma vez ([`crate::setup::Destino`]); o plano
    /// parte **dessas** escolhas para não planejar uma escrita num diretório
    /// que o passo de instalação não vai usar.
    pub fn de_escolhas(destino: &crate::setup::Destino) -> Self {
        Self {
            programa: destino.programa.clone(),
            dados: destino.dados.clone(),
            modelos: destino.modelos.clone(),
        }
    }
}

/// Por que um conjunto de diretórios não serve.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ErroDiretorios {
    /// Um dos diretórios não foi escolhido.
    #[error("diretorio {0} nao definido")]
    Vazio(&'static str),
    /// Caminho relativo: depende do diretório de trabalho de quem executa.
    #[error("diretorio {0} precisa ser absoluto")]
    Relativo(&'static str),
    /// Caminho contém `..`: o alvo real difere do que a checagem de
    /// sobreposição compara por componente.
    #[error("diretorio {0} contem '..' e precisa ser normalizado")]
    NaoNormalizado(&'static str),
    /// Dois papéis apontam para o mesmo lugar.
    #[error("diretorios {a} e {b} sao o mesmo caminho")]
    Iguais { a: &'static str, b: &'static str },
    /// Um papel está contido no outro.
    #[error("diretorio {interno} esta dentro de {externo}")]
    Sobreposto {
        interno: &'static str,
        externo: &'static str,
    },
}

/// Valida os três diretórios antes de qualquer plano.
///
/// A checagem de sobreposição é por componente de caminho (`Path::starts_with`)
/// e não por prefixo de texto: `/opt/garra` não contém `/opt/garraia`. Caminhos
/// com `..` são recusados porque o alvo real deixaria de corresponder aos
/// componentes comparados; no Windows a comparação dobra a caixa, porque o
/// filesystem não distingue `C:\Garra` de `c:\garra`.
pub fn validar_diretorios(d: &Diretorios) -> Result<(), ErroDiretorios> {
    let papeis = [
        ("programa", &d.programa),
        ("dados", &d.dados),
        ("modelos", &d.modelos),
    ];
    for (nome, caminho) in papeis {
        if caminho.as_os_str().is_empty() {
            return Err(ErroDiretorios::Vazio(nome));
        }
        if !caminho.is_absolute() {
            return Err(ErroDiretorios::Relativo(nome));
        }
        if caminho
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            return Err(ErroDiretorios::NaoNormalizado(nome));
        }
    }
    let chaves: Vec<PathBuf> = papeis.iter().map(|(_, p)| chave(p)).collect();
    for (i, (a, _)) in papeis.iter().enumerate() {
        for (j, (b, _)) in papeis.iter().enumerate().skip(i + 1) {
            let (pa, pb) = (&chaves[i], &chaves[j]);
            if pa == pb {
                return Err(ErroDiretorios::Iguais { a, b });
            }
            // Aninhamento só é perigoso quando envolve o **programa**: apagar
            // ou restaurar a raiz do programa alcançaria dados/modelos junto.
            // Dados e modelos podem estar um dentro do outro — o destino do
            // assistente guarda os modelos sob os dados, e os dois são
            // apagados juntos de propósito ([`crate::setup::Destino`]).
            if *a != "programa" && *b != "programa" {
                continue;
            }
            if contem(pa, pb) {
                return Err(ErroDiretorios::Sobreposto {
                    interno: b,
                    externo: a,
                });
            }
            if contem(pb, pa) {
                return Err(ErroDiretorios::Sobreposto {
                    interno: a,
                    externo: b,
                });
            }
        }
    }
    Ok(())
}

/// Caminho na forma em que o filesystem compara.
///
/// No Windows a caixa não distingue arquivos: `C:\Garra` e `c:\garra` são o
/// mesmo diretório. No Unix são diretórios distintos e a chave preserva a caixa.
#[cfg(windows)]
fn chave(caminho: &Path) -> PathBuf {
    match caminho.to_str() {
        Some(s) => PathBuf::from(s.to_lowercase()),
        // Caminho não-UTF-8: compara como veio, sem inventar equivalência.
        None => caminho.to_path_buf(),
    }
}

#[cfg(not(windows))]
fn chave(caminho: &Path) -> PathBuf {
    caminho.to_path_buf()
}

/// `interno` está contido em `externo` (e não é o próprio `externo`)?
fn contem(externo: &Path, interno: &Path) -> bool {
    interno != externo && interno.starts_with(externo)
}

/// Uma etapa do plano, na ordem executável.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Etapa {
    /// Remover a instalação anterior (troca de formato). Destrutiva.
    RemoverAnterior,
    /// Baixar o artefato oficial para um arquivo temporário.
    Baixar,
    /// Conferir digest e assinatura antes de executar.
    VerificarArtefato,
    /// Instalar pelo gerenciador nativo (apt, rpm, MSI, NSIS).
    InstalarPacoteNativo,
    /// Substituir o binário/aplicativo de uma instalação não administrada.
    SubstituirBinario,
    /// Criar atalho/inicialização no escopo escolhido.
    CriarAtalho,
}

/// Quem escolhe o diretório do programa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EscolhaPrograma {
    /// Instalação não administrada: o usuário pode escolher.
    Escolhivel,
    /// Pacote nativo: o caminho é do gerenciador e não se promete outro.
    Fixo(Gerenciador),
}

/// Um passo do plano com o seu custo e o seu requisito de elevação.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Passo {
    pub etapa: Etapa,
    /// Precisa de privilégio elevado para este passo.
    pub elevacao: bool,
    /// Remove algo existente; a interface exige confirmação explícita.
    pub destrutivo: bool,
    /// Bytes baixados neste passo.
    pub download_bytes: u64,
    /// Bytes gravados em disco neste passo.
    pub disco_bytes: u64,
}

/// Tamanhos conhecidos da release.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tamanhos {
    /// Tamanho do artefato a baixar.
    pub download: u64,
    /// Tamanho ocupado depois de instalado.
    pub instalado: u64,
}

/// Entrada do planejamento — tudo o que o plano precisa saber.
pub struct EntradaPlano {
    pub instalada: Option<Origem>,
    pub nova: Origem,
    pub dirs: Diretorios,
    /// O diretório do programa é do sistema (`/usr`, `/opt`, `Program Files`)?
    pub programa_do_sistema: bool,
    pub tamanhos: Tamanhos,
}

/// Por que não há plano.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ErroPlano {
    /// Diretórios inválidos.
    #[error(transparent)]
    Diretorios(#[from] ErroDiretorios),
    /// Origem desconhecida: não se promete sobrescrita segura nem remoção.
    #[error("origem desconhecida: sem plano de instalacao seguro")]
    EstrategiaIndefinida,
}

/// Plano validado, pronto para a interface exibir e o executor seguir.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plano {
    passos: Vec<Passo>,
    escolha_programa: EscolhaPrograma,
    estrategia: Estrategia,
}

impl Plano {
    /// Passos na ordem de execução.
    pub fn passos(&self) -> &[Passo] {
        &self.passos
    }

    /// Como a instalação existente é atualizada.
    pub fn estrategia(&self) -> Estrategia {
        self.estrategia
    }

    /// Quem escolhe o diretório do programa.
    pub fn escolha_programa(&self) -> EscolhaPrograma {
        self.escolha_programa
    }

    /// Algum passo remove conteúdo existente?
    pub fn tem_passo_destrutivo(&self) -> bool {
        self.passos.iter().any(|p| p.destrutivo)
    }

    /// Algum passo exige elevação?
    pub fn requer_elevacao(&self) -> bool {
        self.passos.iter().any(|p| p.elevacao)
    }

    /// Total a baixar.
    pub fn download_total(&self) -> u64 {
        self.passos.iter().map(|p| p.download_bytes).sum()
    }

    /// Total a gravar em disco durante a operação.
    pub fn disco_total(&self) -> u64 {
        self.passos.iter().map(|p| p.disco_bytes).sum()
    }

    /// Pico de espaço que a operação ocupa, contando a cópia de backup.
    ///
    /// [`Self::disco_total`] já soma o download (temporário, ainda presente na
    /// hora de instalar) ao conteúdo instalado. Numa **atualização**, os dados
    /// do usuário são copiados para um backup protegido antes da troca, e essa
    /// cópia coexiste com o original: o pico soma `dados_em_uso`. Instalação
    /// limpa não tem o que preservar.
    pub fn espaco_necessario(&self, dados_em_uso: u64) -> u64 {
        if self.estrategia == Estrategia::NaoInstalado {
            self.disco_total()
        } else {
            self.disco_total() + dados_em_uso
        }
    }

    /// Verificação de espaço do pré-voo para **este** plano.
    ///
    /// A casca não recalcula o tamanho: se esquecesse o backup, aprovaria uma
    /// atualização que estoura o disco no meio da troca.
    pub fn verificar_espaco(&self, disponivel: u64, dados_em_uso: u64) -> Verificacao {
        let necessario = self.espaco_necessario(dados_em_uso);
        if disponivel >= necessario {
            Verificacao {
                nome: "espaco_em_disco",
                classe: Classe::Obrigatorio,
                situacao: Situacao::Ok,
            }
        } else {
            let backup = self.espaco_necessario(dados_em_uso) - self.disco_total();
            let detalhe = if backup > 0 {
                format!(
                    "espaco insuficiente: precisa de {necessario} bytes \
                     (sendo {backup} para o backup dos dados), ha {disponivel}"
                )
            } else {
                format!("espaco insuficiente: precisa de {necessario} bytes, ha {disponivel}")
            };
            Verificacao {
                nome: "espaco_em_disco",
                classe: Classe::Obrigatorio,
                situacao: Situacao::Falha(detalhe),
            }
        }
    }
}

/// Monta o plano concreto para instalar ou atualizar.
pub fn planejar(e: EntradaPlano) -> Result<Plano, ErroPlano> {
    validar_diretorios(&e.dirs)?;

    let est = estrategia(e.instalada);
    if est == Estrategia::Indefinida || e.nova == Origem::Desconhecida {
        return Err(ErroPlano::EstrategiaIndefinida);
    }

    let escolha_programa = match e.nova.gerenciador() {
        Some(g) => EscolhaPrograma::Fixo(g),
        None => EscolhaPrograma::Escolhivel,
    };

    let mut passos = Vec::new();

    // Troca de formato precisa remover a instalação anterior antes de instalar
    // a nova; remover pacote nativo é operação privilegiada e destrutiva.
    if troca_de_formato(e.instalada, e.nova).exige_remocao_previa() {
        passos.push(Passo {
            etapa: Etapa::RemoverAnterior,
            elevacao: true,
            destrutivo: true,
            download_bytes: 0,
            disco_bytes: 0,
        });
    }

    passos.push(Passo {
        etapa: Etapa::Baixar,
        elevacao: false,
        destrutivo: false,
        download_bytes: e.tamanhos.download,
        disco_bytes: e.tamanhos.download,
    });
    passos.push(Passo {
        etapa: Etapa::VerificarArtefato,
        elevacao: false,
        destrutivo: false,
        download_bytes: 0,
        disco_bytes: 0,
    });

    match e.nova.gerenciador() {
        Some(_) => passos.push(Passo {
            etapa: Etapa::InstalarPacoteNativo,
            elevacao: true,
            destrutivo: false,
            download_bytes: 0,
            disco_bytes: e.tamanhos.instalado,
        }),
        None => passos.push(Passo {
            etapa: Etapa::SubstituirBinario,
            elevacao: e.programa_do_sistema,
            destrutivo: false,
            download_bytes: 0,
            disco_bytes: e.tamanhos.instalado,
        }),
    }

    passos.push(Passo {
        etapa: Etapa::CriarAtalho,
        elevacao: false,
        destrutivo: false,
        download_bytes: 0,
        disco_bytes: 0,
    });

    Ok(Plano {
        passos,
        escolha_programa,
        estrategia: est,
    })
}
