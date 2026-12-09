//! DMG macOS do Garra Setup (#2095, S12).
//!
//! A release publica hoje um DMG de Apple Silicon. O Setup promete instalação
//! sem terminal em **Intel e Apple Silicon**, com assinatura Developer ID,
//! hardened runtime, notarização e stapling — e sem ensinar o usuário a
//! desativar o Gatekeeper. Este módulo responde, só com dados de entrada, se a
//! matriz de artefatos cobre os dois alvos, se cada DMG está distribuível e o
//! que impede a instalação numa máquina concreta.
//!
//! # Somente leitura
//!
//! Não executa `codesign`, `spctl`, `hdiutil` nem lê o `.app`: assinatura,
//! notarização e stapling entram como fatos observados pela casca. A decisão é
//! pura para poder ser testada sem uma máquina macOS.

use std::fmt;

/// Arquitetura endereçada por um DMG.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arch {
    AppleSilicon,
    Intel,
}

impl Arch {
    /// Alvos exigidos pela entrega; o teste falha se algum sair da lista.
    pub const TODOS: [Arch; 2] = [Arch::AppleSilicon, Arch::Intel];
}

impl fmt::Display for Arch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Arch::AppleSilicon => f.write_str("arm64"),
            Arch::Intel => f.write_str("x86_64"),
        }
    }
}

/// Versão do macOS no formato `maior.menor`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Versao {
    pub maior: u16,
    pub menor: u16,
}

impl Versao {
    pub const fn new(maior: u16, menor: u16) -> Self {
        Versao { maior, menor }
    }

    /// Lê `13`, `13.5` ou `14.2.1`. Texto fora desse formato é `None` — e um
    /// sistema ilegível não pode virar "compatível".
    pub fn parse(texto: &str) -> Option<Self> {
        let texto = texto.trim();
        if texto.is_empty() {
            return None;
        }
        let mut partes = texto.split('.');
        let maior = partes.next()?.parse::<u16>().ok()?;
        let menor = match partes.next() {
            Some(m) => m.parse::<u16>().ok()?,
            None => 0,
        };
        // Segmento extra (patch) precisa ser numérico; `13.5.beta` é ilegível.
        for extra in partes {
            extra.parse::<u16>().ok()?;
        }
        Some(Versao { maior, menor })
    }
}

/// Versão mínima de macOS por arquitetura.
///
/// arm64 só existe a partir do macOS 11; Intel acompanha o mínimo do runtime
/// (10.15). Anunciar 10.15 para Apple Silicon entrega um app que não abre.
pub fn versao_minima(arch: Arch) -> Versao {
    match arch {
        Arch::AppleSilicon => Versao::new(11, 0),
        Arch::Intel => Versao::new(10, 15),
    }
}

/// A máquina informada roda este alvo?
pub fn suporta(arch: Arch, versao_maquina: &str) -> bool {
    match Versao::parse(versao_maquina) {
        Some(v) => v >= versao_minima(arch),
        None => false,
    }
}

/// Um DMG "universal" só vale com as duas fatias dentro.
pub fn universal_valido(slices: &[Arch]) -> bool {
    slices.contains(&Arch::AppleSilicon) && slices.contains(&Arch::Intel)
}

/// Fatos observados de um DMG publicado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Artefato {
    /// Arquitetura nominal do arquivo (`arm64`, `x86_64` ou o rótulo universal).
    pub arch: Arch,
    /// O arquivo se anuncia como universal?
    pub universal: bool,
    /// Fatias realmente contidas no binário.
    pub slices: Vec<Arch>,
    pub assinado: bool,
    /// Quem assinou, classificado por [`assinatura_aceita`]. Assinatura que
    /// não é Developer ID Application existe, mas não é entrega.
    pub identidade: Identidade,
    pub notarizado: bool,
    pub stapleado: bool,
}

impl Artefato {
    fn cobre(&self, arch: Arch) -> bool {
        if self.universal {
            universal_valido(&self.slices) && self.slices.contains(&arch)
        } else {
            self.arch == arch
        }
    }
}

/// Impedimento encontrado na matriz de artefatos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problema {
    AlvoAusente(Arch),
    UniversalIncompleto(Arch),
    NaoAssinado(Arch),
    /// Assinado, mas não com Developer ID Application.
    IdentidadeNaoDistribuivel(Arch),
    NaoNotarizado(Arch),
    SemStaple(Arch),
}

/// Lista de impedimentos da entrega; vazia significa matriz íntegra.
pub fn problemas(artefatos: &[Artefato]) -> Vec<Problema> {
    let mut achados = Vec::new();

    for alvo in Arch::TODOS {
        if !artefatos.iter().any(|a| a.cobre(alvo)) {
            achados.push(Problema::AlvoAusente(alvo));
        }
    }

    for artefato in artefatos {
        if artefato.universal && !universal_valido(&artefato.slices) {
            achados.push(Problema::UniversalIncompleto(artefato.arch));
        }
        if !artefato.assinado {
            achados.push(Problema::NaoAssinado(artefato.arch));
        } else if !artefato.identidade.distribuivel() {
            achados.push(Problema::IdentidadeNaoDistribuivel(artefato.arch));
        }
        if !artefato.notarizado {
            achados.push(Problema::NaoNotarizado(artefato.arch));
        }
        if !artefato.stapleado {
            achados.push(Problema::SemStaple(artefato.arch));
        }
    }

    achados
}

/// A entrega S13 fica bloqueada enquanto houver qualquer impedimento.
pub fn entrega_bloqueada(artefatos: &[Artefato]) -> bool {
    !problemas(artefatos).is_empty()
}

/// Identidade que assinou o artefato, lida de `codesign -dv`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Identidade {
    DeveloperIdApplication,
    AppleDevelopment,
    AdHoc,
    Desconhecida,
    Ausente,
}

impl Identidade {
    /// Só Developer ID Application notariza e abre no Gatekeeper do usuário.
    pub fn distribuivel(&self) -> bool {
        matches!(self, Identidade::DeveloperIdApplication)
    }
}

/// Classifica a identidade relatada pelo `codesign`.
pub fn assinatura_aceita(identidade: &str) -> Identidade {
    let t = identidade.trim();
    if t.is_empty() {
        return Identidade::Ausente;
    }
    // O tipo do certificado vem antes do teste de ad-hoc: o nome da empresa
    // faz parte do texto, e "Developer ID Application: Adhoc Labs" é legítimo.
    if t.starts_with("Developer ID Application:") {
        return Identidade::DeveloperIdApplication;
    }
    if t.starts_with("Apple Development:") {
        return Identidade::AppleDevelopment;
    }
    let minusculo = t.to_ascii_lowercase();
    if t == "-" || minusculo.contains("ad-hoc") || minusculo.contains("adhoc") {
        return Identidade::AdHoc;
    }
    Identidade::Desconhecida
}

/// Comandos que contornam o Gatekeeper em vez de assinar. A busca é feita
/// no texto em minúscula e com o espaço em branco colapsado.
const PROIBIDAS: [(&str, &str); 8] = [
    ("spctl --master-disable", "spctl --master-disable"),
    ("spctl --global-disable", "spctl --global-disable"),
    ("spctl --disable", "spctl --disable"),
    (
        "com.apple.quarantine",
        "remocao manual do atributo com.apple.quarantine",
    ),
    // `xattr -c` e `xattr -cr` apagam todos os atributos, quarentena inclusa,
    // sem citar o nome dela.
    ("xattr -c", "xattr -c apaga a quarentena"),
    ("xattr -rc", "xattr -c apaga a quarentena"),
    ("csrutil disable", "csrutil disable"),
    (
        "csrutil authenticated-root disable",
        "csrutil authenticated-root disable",
    ),
];

/// Verbos que, na mesma frase que "gatekeeper", ensinam a desligá-lo.
const VERBOS_DESLIGAR: [&str; 9] = [
    "desativ",
    "desabilit",
    "deslig",
    "contorn",
    "burl",
    "disabl",
    "turn off",
    "turning off",
    "bypass",
];

/// Negações que, antes do verbo, fazem da frase um aviso e não uma
/// instrução ("nunca desative o Gatekeeper").
const NEGACOES: [&str; 9] = [
    "nao ", "não ", "nunca ", "jamais ", "sem ", "never ", "not ", "don't ", "dont ",
];

const ROTULO_GATEKEEPER: &str = "instrucao para desativar o Gatekeeper";

/// A frase manda desligar o Gatekeeper? Verbo de desligar e "gatekeeper" na
/// mesma frase, sem negação antes do verbo.
fn manda_desligar_gatekeeper(frase: &str) -> bool {
    if !frase.contains("gatekeeper") {
        return false;
    }
    VERBOS_DESLIGAR.iter().any(|verbo| {
        frase.match_indices(verbo).any(|(posicao, _)| {
            let antes = frase.get(..posicao).unwrap_or_default();
            !NEGACOES.iter().any(|negacao| antes.contains(negacao))
        })
    })
}

/// Instruções proibidas presentes num texto do fluxo de instalação.
///
/// O aceite proíbe tratar "desligue a proteção" como solução; a lista devolve
/// os rótulos encontrados para a UI recusar o texto antes de publicá-lo.
///
/// Os comandos valem em qualquer contexto. A regra de frase é uma lista de
/// formas conhecidas, não uma prova: texto aprovado aqui ainda passa por
/// revisão humana antes de publicar.
pub fn instrucoes_proibidas(texto: &str) -> Vec<&'static str> {
    // Espaço repetido é colapsado dentro de cada linha; a quebra de linha
    // continua separando frases (itens de lista não viram uma frase só).
    let linhas: Vec<String> = texto
        .to_lowercase()
        .lines()
        .map(|linha| linha.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect();

    let mut achados: Vec<&'static str> = Vec::new();
    for (agulha, rotulo) in PROIBIDAS {
        if linhas.iter().any(|linha| linha.contains(agulha)) && !achados.contains(&rotulo) {
            achados.push(rotulo);
        }
    }
    let ensina_a_desligar = linhas
        .iter()
        .flat_map(|linha| linha.split(['.', '!', '?', ';']))
        .any(manda_desligar_gatekeeper);
    if ensina_a_desligar {
        achados.push(ROTULO_GATEKEEPER);
    }
    achados
}

/// Motivo pelo qual este DMG não instala nesta máquina.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bloqueio {
    Nenhum,
    SistemaAntigo,
    ArtefatoDeOutraArquitetura,
    QuarentenaSemNotarizacao,
}

/// Decide a instalação a partir da versão da máquina, da arquitetura e dos
/// fatos do artefato.
///
/// A ordem importa para a mensagem que o usuário lê: arquitetura errada é o
/// erro mais provável de quem baixou o DMG do vizinho; sistema antigo vem
/// antes de assinatura porque não há o que assinar resolva.
///
/// DMG Intel em Apple Silicon é recusado de propósito. Ele abriria pelo
/// Rosetta 2, mas o Rosetta não vem instalado e o Setup promete o artefato
/// nativo de cada arquitetura; oferecer o da outra seria degradação calada.
pub fn bloqueio_instalacao(versao_maquina: &str, arm64: bool, artefato: &Artefato) -> Bloqueio {
    let alvo = if arm64 {
        Arch::AppleSilicon
    } else {
        Arch::Intel
    };

    if !artefato.cobre(alvo) {
        return Bloqueio::ArtefatoDeOutraArquitetura;
    }
    if !suporta(alvo, versao_maquina) {
        return Bloqueio::SistemaAntigo;
    }
    // Download real chega com quarentena: sem assinatura, notarização e
    // staple o sistema recusa a primeira abertura.
    if !(artefato.assinado
        && artefato.identidade.distribuivel()
        && artefato.notarizado
        && artefato.stapleado)
    {
        return Bloqueio::QuarentenaSemNotarizacao;
    }
    Bloqueio::Nenhum
}

/// Forma de empacotamento escolhida para a matriz.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Estrategia {
    Universal,
    PorArquitetura,
    Recusada,
}

/// Decide entre um DMG universal e dois DMGs por arquitetura.
pub fn estrategia(slices: &[Arch], universal: bool) -> Estrategia {
    if !universal_valido(slices) {
        return Estrategia::Recusada;
    }
    if universal {
        Estrategia::Universal
    } else {
        Estrategia::PorArquitetura
    }
}
