//! Avaliação de hardware e recomendação de modelo local (#2088, S05).
//!
//! Responde "meu computador consegue rodar qual modelo?" a partir de dados
//! **já observados** pela casca — este módulo nunca chama `nvidia-smi`, lê
//! `/proc` ou abre `/api/tags`. Mesmo padrão dos irmãos: puro, testável nos
//! três sistemas do CI, e a casca só exibe o resultado.
//!
//! A regra que a issue fixa e os testes travam:
//!
//! * ausência de NVIDIA **não** torna a inferência local impossível — CPU-only
//!   e Apple Silicon (memória unificada) são caminhos primeiro-classe;
//! * sonda inconclusiva vira [`Capacidade::Desconhecida`], nunca zero;
//! * recomendar exige motivo, tamanho, contexto e margem para KV cache;
//! * placa fraca não piora o veredito: se nada cabe na VRAM, a conta é pela RAM;
//! * disco curto reprova **antes** do download: a escolha só considera modelo
//!   que cabe no disco livre, e se nenhum cabe o nível é `Insuficiente`.

use serde::{Deserialize, Serialize};

/// Um gibibyte, unidade das contas de memória/disco da interface.
pub const GIB: u64 = 1024 * 1024 * 1024;

/// Arquitetura do host, como a casca a observou.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Arquitetura {
    X86_64,
    Aarch64,
    Outra,
}

/// O que a sonda de GPU conseguiu provar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "tipo")]
pub enum GpuInformado {
    /// Nenhuma GPU dedicada encontrada.
    SemGpu,
    /// NVIDIA presente; `vram_bytes` é `None` quando a sonda não concluiu.
    Nvidia { vram_bytes: Option<u64> },
    /// AMD presente; a VRAM pode não ser reportada em todos os drivers.
    Amd { vram_bytes: Option<u64> },
    /// Apple Silicon: a memória é unificada com a do sistema.
    AppleUnificada { memoria_bytes: Option<u64> },
    /// Sonda falhou ou não se aplica.
    Desconhecido,
}

/// Runtime de inferência local encontrado.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "estado")]
pub enum RuntimeLocal {
    Nenhum,
    OllamaInstalado,
    OllamaRodando { modelos: Vec<String> },
    Desconhecido,
}

/// Observações do host — respostas, não perguntas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SistemaObservado {
    pub arch: Arquitetura,
    pub cpu_logical: Option<u32>,
    pub ram_bytes: Option<u64>,
    pub gpu: GpuInformado,
    pub disco_livre_bytes: Option<u64>,
    pub runtime: RuntimeLocal,
}

/// Veredito sobre uma dimensão do diagnóstico.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Capacidade {
    Ok,
    Ausente,
    Insuficiente,
    Desconhecida,
}

/// Uma dimensão do diagnóstico com o detalhe exibível.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Campo {
    pub estado: Capacidade,
    pub detalhe: Option<String>,
}

impl Campo {
    fn novo(estado: Capacidade, detalhe: impl Into<Option<String>>) -> Self {
        Self {
            estado,
            detalhe: detalhe.into(),
        }
    }
}

/// Um modelo do catálogo — dados suficientes para decidir antes de baixar.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModeloLocal {
    pub nome: String,
    pub parametros_bilhoes: f32,
    pub quantizacao: String,
    pub tamanho_bytes: u64,
    /// Byte estimado do KV cache no contexto padrão do modelo.
    pub kv_cache_bytes: u64,
    pub contexto_tokens: u32,
    pub licenca: String,
}

/// Catálogo de modelos considerados. Atualizável: a casca pode trazer outro
/// (ex.: lista remota versionada) sem prender a release a um nome fixo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CatalogoModelos {
    pub modelos: Vec<ModeloLocal>,
}

impl CatalogoModelos {
    /// Catálogo embutido, conservador e só com famílias com licença aberta.
    pub fn embutido() -> Self {
        let m =
            |nome: &str, params: f32, q: &str, gb: f64, ctx: u32, kv: u64, lic: &str| ModeloLocal {
                nome: nome.into(),
                parametros_bilhoes: params,
                quantizacao: q.into(),
                tamanho_bytes: (gb * GIB as f64) as u64,
                kv_cache_bytes: kv * GIB,
                contexto_tokens: ctx,
                licenca: lic.into(),
            };
        Self {
            modelos: vec![
                m(
                    "qwen2.5:1.5b-instruct-q4_K_M",
                    1.5,
                    "Q4_K_M",
                    1.1,
                    32768,
                    1,
                    "Apache-2.0",
                ),
                m(
                    "llama3.2:3b-instruct-q4_K_M",
                    3.0,
                    "Q4_K_M",
                    2.0,
                    8192,
                    1,
                    "Llama 3.2 Community",
                ),
                m(
                    "qwen2.5:7b-instruct-q4_K_M",
                    7.0,
                    "Q4_K_M",
                    4.7,
                    32768,
                    2,
                    "Apache-2.0",
                ),
                m(
                    "llama3.1:8b-instruct-q4_K_M",
                    8.0,
                    "Q4_K_M",
                    4.9,
                    8192,
                    2,
                    "Llama 3.1 Community",
                ),
                m(
                    "qwen2.5:14b-instruct-q4_K_M",
                    14.0,
                    "Q4_K_M",
                    9.0,
                    32768,
                    3,
                    "Apache-2.0",
                ),
                m(
                    "qwen2.5:32b-instruct-q4_K_M",
                    32.0,
                    "Q4_K_M",
                    20.0,
                    32768,
                    4,
                    "Apache-2.0",
                ),
            ],
        }
    }

    /// O modelo do catálogo com este nome, para "outro compatível".
    pub fn por_nome(&self, nome: &str) -> Option<&ModeloLocal> {
        self.modelos.iter().find(|m| m.nome == nome)
    }
}

/// Quão bem o modelo cabe na máquina.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Nivel {
    /// Cabe com a margem reservada para KV cache e sobrecarga.
    Recomendado,
    /// Cabe, mas sem margem confortável.
    Possivel,
    /// Não cabe na memória disponível.
    Insuficiente,
    /// Não se sabe: falta sondagem de memória.
    Desconhecido,
}

/// Modelo sugerido com o porquê — estimativa, nunca benchmark.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Recomendacao {
    pub modelo: ModeloLocal,
    pub nivel: Nivel,
    /// Reserva acima de `tamanho + kv_cache`.
    pub margem_bytes: u64,
    pub motivos: Vec<String>,
}

/// Diagnóstico completo exibido na tela "Verificar meu computador".
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Diagnostico {
    pub cpu: Campo,
    pub gpu: Campo,
    pub disco: Campo,
    pub runtime: RuntimeLocal,
    /// Memória que limita o modelo (VRAM, unificada ou RAM).
    pub memoria_bytes: Option<u64>,
    pub recomendacao: Option<Recomendacao>,
}

impl Diagnostico {
    /// A memória usada na conta: VRAM ou unificada quando algum modelo cabe
    /// nela; RAM sem placa ou quando nada cabe na VRAM; `None` se nada foi
    /// sondado.
    pub fn memoria_disponivel(&self) -> Option<u64> {
        self.memoria_bytes
    }

    /// Já existe runtime local utilizável (não reinstalar nem rebaixar).
    pub fn reaproveita_runtime(&self) -> bool {
        matches!(
            self.runtime,
            RuntimeLocal::OllamaInstalado | RuntimeLocal::OllamaRodando { .. }
        )
    }
}

/// Sobrecarga fixa do sistema acima do modelo (driver, alocador, contexto).
const SOBRECARGA_BYTES: u64 = GIB;
/// Reserva mínima para 1 GiB, usada no disco.
const RESERVA_DISCO_BYTES: u64 = GIB;

fn campo_cpu(s: &SistemaObservado) -> Campo {
    match (s.cpu_logical, s.ram_bytes) {
        (Some(n), Some(ram)) => Campo::novo(
            Capacidade::Ok,
            Some(format!(
                "{n} threads logicas, {:.1} GiB de RAM, {:?}",
                ram as f64 / GIB as f64,
                s.arch
            )),
        ),
        (n, ram) => Campo::novo(
            Capacidade::Desconhecida,
            Some(format!("sonda incompleta: cpu={n:?}, ram={ram:?}")),
        ),
    }
}

fn campo_gpu(s: &SistemaObservado) -> (Campo, Option<u64>) {
    match &s.gpu {
        GpuInformado::SemGpu => (
            Campo::novo(Capacidade::Ausente, Some("sem GPU dedicada".into())),
            None,
        ),
        GpuInformado::Nvidia {
            vram_bytes: Some(v),
        } => (
            Campo::novo(
                Capacidade::Ok,
                Some(format!(
                    "NVIDIA com {:.1} GiB de VRAM",
                    *v as f64 / GIB as f64
                )),
            ),
            Some(*v),
        ),
        GpuInformado::Nvidia { vram_bytes: None } => (
            Campo::novo(
                Capacidade::Desconhecida,
                Some("NVIDIA sem VRAM reportada".into()),
            ),
            None,
        ),
        GpuInformado::Amd {
            vram_bytes: Some(v),
        } => (
            Campo::novo(
                Capacidade::Ok,
                Some(format!("AMD com {:.1} GiB de VRAM", *v as f64 / GIB as f64)),
            ),
            Some(*v),
        ),
        GpuInformado::Amd { vram_bytes: None } => (
            Campo::novo(
                Capacidade::Desconhecida,
                Some("AMD presente; VRAM nao reportada pelo driver".into()),
            ),
            None,
        ),
        GpuInformado::AppleUnificada {
            memoria_bytes: Some(v),
        } => (
            Campo::novo(
                Capacidade::Ok,
                Some(format!(
                    "Apple Silicon, {:.1} GiB de memoria unificada",
                    *v as f64 / GIB as f64
                )),
            ),
            Some(*v),
        ),
        GpuInformado::AppleUnificada {
            memoria_bytes: None,
        } => (
            Campo::novo(
                Capacidade::Desconhecida,
                Some("Apple Silicon sem memoria reportada".into()),
            ),
            None,
        ),
        GpuInformado::Desconhecido => (
            Campo::novo(
                Capacidade::Desconhecida,
                Some("sonda de GPU inconclusiva".into()),
            ),
            None,
        ),
    }
}

/// De onde veio a memória usada na conta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Caminho {
    /// VRAM dedicada ou memória unificada da Apple.
    Gpu,
    /// RAM do sistema, execução em CPU.
    Ram,
}

/// Memórias contra as quais o catálogo é medido, na ordem de preferência.
///
/// Placa dedicada **soma** um caminho, não tira o da CPU: uma VRAM pequena não
/// pode deixar a máquina pior do que ela seria sem placa nenhuma. Na Apple a
/// memória unificada já é a RAM, então há um caminho só.
fn caminhos(s: &SistemaObservado, da_gpu: Option<u64>) -> Vec<(Caminho, u64)> {
    let mut v = Vec::with_capacity(2);
    if let Some(mem) = da_gpu {
        v.push((Caminho::Gpu, mem));
    }
    let unificada = matches!(s.gpu, GpuInformado::AppleUnificada { .. });
    if let Some(ram) = s.ram_bytes
        && !(unificada && da_gpu.is_some())
    {
        v.push((Caminho::Ram, ram));
    }
    v
}

fn ordem_do_nivel(n: Nivel) -> u8 {
    match n {
        Nivel::Recomendado => 3,
        Nivel::Possivel => 2,
        Nivel::Insuficiente => 1,
        Nivel::Desconhecido => 0,
    }
}

fn cabe_no_disco(m: &ModeloLocal, livre: Option<u64>) -> bool {
    match livre {
        // Sonda inconclusiva não reprova: o campo de disco sai `Desconhecida`.
        None => true,
        Some(l) => l >= m.tamanho_bytes.saturating_add(RESERVA_DISCO_BYTES),
    }
}

/// Maior modelo Recomendado que cabe no disco; senão o maior Possível que
/// cabe; senão o menor do catálogo, marcado pelo nível real.
fn escolher<'a>(
    ordenados: &[&'a ModeloLocal],
    memoria: Option<u64>,
    disco_livre: Option<u64>,
) -> Option<&'a ModeloLocal> {
    let com_nivel = |alvo: Nivel| {
        ordenados
            .iter()
            .rev()
            .find(|m| cabe_no_disco(m, disco_livre) && classificar_modelo(m, memoria) == alvo)
            .copied()
    };
    com_nivel(Nivel::Recomendado)
        .or_else(|| com_nivel(Nivel::Possivel))
        .or_else(|| ordenados.first().copied())
}

fn disponivel_util(memoria: u64) -> u64 {
    memoria.saturating_sub(SOBRECARGA_BYTES)
}

fn requisito(m: &ModeloLocal) -> u64 {
    m.tamanho_bytes.saturating_add(m.kv_cache_bytes)
}

fn margem(m: &ModeloLocal) -> u64 {
    // 15% do requisito, no mínimo 1 GiB: sem isso "cabe" é só não estourar.
    let proporcional = requisito(m).saturating_mul(15) / 100;
    proporcional.max(GIB)
}

/// Classificação pública de um modelo contra uma memória, para a casca
/// permitir "outro compatível" sem repetir a conta.
pub fn classificar(m: &ModeloLocal, memoria_bytes: Option<u64>) -> Nivel {
    classificar_modelo(m, memoria_bytes)
}

fn classificar_modelo(m: &ModeloLocal, memoria: Option<u64>) -> Nivel {
    match memoria {
        None => Nivel::Desconhecido,
        Some(mem) => {
            let util = disponivel_util(mem);
            if util >= requisito(m).saturating_add(margem(m)) {
                Nivel::Recomendado
            } else if util >= requisito(m) {
                Nivel::Possivel
            } else {
                Nivel::Insuficiente
            }
        }
    }
}

fn campo_disco(s: &SistemaObservado, necessario: u64) -> Campo {
    match s.disco_livre_bytes {
        None => Campo::novo(
            Capacidade::Desconhecida,
            Some("espaco livre nao sondado".into()),
        ),
        Some(livre) if livre >= necessario => campo_disco_ok(livre),
        Some(livre) => Campo::novo(
            Capacidade::Insuficiente,
            Some(format!(
                "disco insuficiente: precisa de {:.1} GiB, ha {:.1} GiB",
                necessario as f64 / GIB as f64,
                livre as f64 / GIB as f64
            )),
        ),
    }
}

fn campo_disco_ok(livre: u64) -> Campo {
    Campo::novo(
        Capacidade::Ok,
        Some(format!("{:.1} GiB livres", livre as f64 / GIB as f64)),
    )
}

/// Avalia o host observado e recomenda um modelo do catálogo.
///
/// Sempre devolve recomendação quando o catálogo não é vazio: o pior caso é
/// [`Nivel::Desconhecido`] com o motivo — nunca "sem opinião" nem queda para
/// Online sem o usuário escolher.
pub fn avaliar(s: &SistemaObservado, catalogo: &CatalogoModelos) -> Diagnostico {
    let (gpu, da_gpu) = campo_gpu(s);

    let ordenados: Vec<&ModeloLocal> = {
        let mut v: Vec<&ModeloLocal> = catalogo.modelos.iter().collect();
        v.sort_by_key(|a| a.requisito_ordem());
        v
    };

    // A GPU vem primeiro e fica sempre que comporta algum modelo (Possível ou
    // melhor). A RAM só assume quando nada cabe na VRAM: comparar nível entre
    // caminhos faria uma placa de 4 GiB recomendar modelo maior que uma de
    // 24 GiB, porque o nível é relativo à memória de cada caminho.
    let mut caminho = None;
    let mut memoria = None;
    let mut escolhido = escolher(&ordenados, None, s.disco_livre_bytes);
    let mut melhor = 0u8;
    for (origem, mem) in caminhos(s, da_gpu) {
        let candidato = escolher(&ordenados, Some(mem), s.disco_livre_bytes);
        let ordem = candidato.map_or(0, |m| ordem_do_nivel(classificar_modelo(m, Some(mem))));
        let gpu_serve = melhor >= ordem_do_nivel(Nivel::Possivel);
        if memoria.is_none() || (!gpu_serve && ordem > melhor) {
            caminho = Some(origem);
            memoria = Some(mem);
            escolhido = candidato;
            melhor = ordem;
        }
    }

    let mut motivos = Vec::new();
    let mut recomendacao = None;
    // Sem modelo escolhido ainda vale o que a sonda de disco viu.
    let mut disco_estado = campo_disco(s, 0);

    if let Some(modelo) = escolhido {
        let mut nivel = classificar_modelo(modelo, memoria);
        let necessario = modelo.tamanho_bytes.saturating_add(RESERVA_DISCO_BYTES);
        disco_estado = campo_disco(s, necessario);
        if disco_estado.estado == Capacidade::Insuficiente {
            // Nem o menor modelo cabe: o download falharia, entao o nivel nao
            // pode continuar dizendo "recomendado".
            nivel = Nivel::Insuficiente;
            motivos.push(format!(
                "disco insuficiente para baixar e verificar {}; libere espaco ou use Online",
                modelo.nome
            ));
        } else if escolher(&ordenados, memoria, None).is_some_and(|m| m.nome != modelo.nome) {
            motivos.push(
                "um modelo maior caberia na memoria, mas nao no disco livre; libere espaco para usa-lo"
                    .into(),
            );
        }
        let pela_ram_com_gpu = caminho == Some(Caminho::Ram) && da_gpu.is_some();
        if pela_ram_com_gpu {
            motivos.push(
                "nenhum modelo cabe na VRAM da placa; conta feita pela RAM, com execucao em CPU"
                    .into(),
            );
        }

        match nivel {
            Nivel::Recomendado => motivos.push(format!(
                "cabe com {:.1} GiB de margem para KV cache",
                margem(modelo) as f64 / GIB as f64
            )),
            Nivel::Possivel => {
                motivos.push("cabe no limite, sem reserva confortavel; feche outros apps".into())
            }
            Nivel::Insuficiente if disco_estado.estado == Capacidade::Insuficiente => {}
            Nivel::Insuficiente => {
                motivos.push("nao cabe nesta memoria; escolha um modelo menor ou use Online".into())
            }
            Nivel::Desconhecido => {
                motivos.push("memoria nao sondada; estimativa indisponivel".into())
            }
        }
        if let Some(mem) = memoria {
            motivos.push(format!(
                "memoria considerada: {:.1} GiB",
                mem as f64 / GIB as f64
            ));
        }

        recomendacao = Some(Recomendacao {
            modelo: (*modelo).clone(),
            nivel,
            margem_bytes: margem(modelo),
            motivos,
        });
    }

    Diagnostico {
        cpu: campo_cpu(s),
        gpu,
        disco: disco_estado,
        runtime: s.runtime.clone(),
        memoria_bytes: memoria,
        recomendacao,
    }
}

// ── Sondagem do host (#2088, S05) ─────────────────────────────────────────
//
// A leitura de `/proc`, do sysfs e do alvo do build e I/O e mora na casca.
// Aqui so entra a interpretacao: texto cru -> dado tipado, recusando o que
// nao da para provar. Um numero inventado aqui viraria recomendacao de modelo
// errada, que e pior do que "desconhecido".

/// `MemTotal` de `/proc/meminfo`, em bytes. Outra unidade, linha ausente ou
/// valor ilegivel devolvem `None` — converter as cegas erraria por 1024x.
pub fn ram_de_meminfo(texto: &str) -> Option<u64> {
    let linha = texto.lines().find(|l| l.starts_with("MemTotal:"))?;
    let mut partes = linha["MemTotal:".len()..].split_whitespace();
    let valor: u64 = partes.next()?.parse().ok()?;
    if partes.next()? != "kB" || valor == 0 {
        return None;
    }
    valor.checked_mul(1024)
}

/// RAM total reportada por `sysctl -n hw.memsize` no macOS, em **bytes**.
///
/// O comando imprime so o inteiro, sem unidade; qualquer outro formato
/// (nome do MIB junto, unidade, texto) devolve `None` em vez de um numero
/// que nao e byte. Zero tambem, pela mesma regra do `meminfo`: 0 significa
/// "a sonda nao concluiu", nao "maquina sem RAM".
pub fn ram_de_sysctl(saida: &str) -> Option<u64> {
    match saida.trim().parse::<u64>().ok()? {
        0 => None,
        bytes => Some(bytes),
    }
}

/// VRAM reportada em `mem_info_vram_total`. `0` e "o driver nao reporta",
/// nao "zero byte de VRAM".
pub fn vram_de_sysfs(texto: &str) -> Option<u64> {
    match texto.trim().parse::<u64>().ok()? {
        0 => None,
        bytes => Some(bytes),
    }
}

/// VRAM do arquivo `information` de `/proc/driver/nvidia/gpus/<bus>`.
///
/// Formato da linha: `Video Memory: 12288 MiB`. A unidade e conferida: um
/// valor sem ela, ou em unidade desconhecida, devolve `None` em vez de um
/// numero 1024x errado.
pub fn vram_de_informacao_nvidia(texto: &str) -> Option<u64> {
    let linha = texto
        .lines()
        .find(|l| l.trim_start().starts_with("Video Memory:"))?;
    let resto = &linha[linha.find("Video Memory:").unwrap() + "Video Memory:".len()..];
    let mut partes = resto.split_whitespace();
    let valor: u64 = partes.next()?.parse().ok()?;
    if valor == 0 {
        return None;
    }
    match partes.next()? {
        "MiB" => valor.checked_mul(1024 * 1024),
        "GiB" => valor.checked_mul(GIB),
        _ => None,
    }
}

/// Vendor PCI do sysfs -> familia da GPU. Desconhecido nao vira `SemGpu`:
/// a placa integrada do host nao prova ausencia de GPU dedicada.
pub fn gpu_de_vendor(vendor: &str, vram_bytes: Option<u64>) -> GpuInformado {
    match vendor.trim() {
        "0x10de" => GpuInformado::Nvidia { vram_bytes },
        "0x1002" => GpuInformado::Amd { vram_bytes },
        _ => GpuInformado::Desconhecido,
    }
}

/// Tripla de alvo do build -> arquitetura do host.
pub fn arquitetura_do_alvo(alvo: &str) -> Arquitetura {
    let alvo = alvo.trim();
    if alvo.starts_with("x86_64") {
        Arquitetura::X86_64
    } else if alvo.starts_with("aarch64") {
        Arquitetura::Aarch64
    } else {
        Arquitetura::Outra
    }
}

/// Monta o retrato do host a partir do que a casca conseguiu ler. O runtime
/// entra como desconhecido: quem pergunta ao Ollama e a casca, nao o nucleo.
pub fn compor(
    arch: Arquitetura,
    cpu_logical: Option<u32>,
    ram_bytes: Option<u64>,
    gpu: GpuInformado,
    disco_livre_bytes: Option<u64>,
) -> SistemaObservado {
    SistemaObservado {
        arch,
        cpu_logical,
        ram_bytes,
        gpu,
        disco_livre_bytes,
        runtime: RuntimeLocal::Desconhecido,
    }
}

impl ModeloLocal {
    fn requisito_ordem(&self) -> u64 {
        requisito(self)
    }
}
