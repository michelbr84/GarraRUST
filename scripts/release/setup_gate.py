#!/usr/bin/env python3
"""Portao verificavel de release do Garra Setup (issue #2096, etapa S13).

A serie 0.5.x publica pelo processo que ja existe. A partir de 0.6.0 a
promessa e o **Garra Setup completo**: pacote grafico em cada formato e
arquitetura anunciados, assinatura verificada, hashes dos pacotes realmente
testados, updater com entrada para cada alvo e evidencias amarradas ao SHA
inteiro do candidato.

O portao nao olha o titulo da release nem uma flag opcional: ele le um
manifesto versionado (`contrato`) e reprova quando qualquer item prometido
falta. Manifesto ausente, ilegivel ou de outro contrato **nao** libera 0.6.0 —
"sem manifesto" nunca e "sem exigencia". Mudanca de binario/pacote invalida a
evidencia que citava o hash antigo.

Uso (no workflow e o caminho real; manifesto gerado no run sobre o staging):
    python3 scripts/release/setup_gate.py --versao 0.6.0 \
        --manifesto release-setup/setup-0.6.0.json --canal stable \
        --artefatos release-setup/artefatos --latest-candidato release/latest.json

Saida 0 quando o gate passa; 1 listando cada bloqueio por codigo.
O relatorio imprime codigos e alvos, nunca identidade de assinatura, token,
caminho privado ou URL com credencial.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from dataclasses import dataclass, field
from pathlib import Path
from typing import cast

sys.path.insert(0, str(Path(__file__).resolve().parent))

from setup_evidence import validar_proveniencia

CONTRATO = "garra-setup/v0.6.0"
VERSAO_MINIMA = (0, 6, 0)

# O escopo prometido vive num arquivo versionado do contrato (Junto ao repo).
# As constantes abaixo sao os defaults usados pela matriz versionada; o portao
# le o arquivo e reprova quando ele falta ou diverge. Constante nao e escopo
# provado: o que vale e o contrato que acompanha o candidato.
RAIZ_REPO = Path(__file__).resolve().parents[2]
MATRIZ_PADRAO = RAIZ_REPO / "release-setup" / "matriz-v0.6.0.json"
# Promessa de escopo que o manifesto REPETE. Sem compara-la com o arquivo
# versionado, encurtar a lista no manifesto (ou omiti-la) reduz o escopo no ar
# sem decisao registrada do dono.
PROMESSAS_PADRAO = RAIZ_REPO / "release-setup" / "promessas-v0.6.0.json"

# Sentinela: "nao informado" usa a matriz do repo; `None` explicito reprova.
_AUTO = object()

# Formato grafico obrigatorio por plataforma/arquitetura prometida.
FORMATOS_OBRIGATORIOS = {
    ("windows", "x86_64"): ("exe-nsis", "msi"),
    ("linux", "x86_64"): ("appimage", "deb", "rpm"),
    ("macos", "aarch64"): ("dmg",),
    ("macos", "x86_64"): ("dmg",),
}

# Alvos que o updater precisa servir para cobrir a matriz prometida.
UPDATER_ALVOS = ("windows-x86_64", "linux-x86_64", "darwin-aarch64", "darwin-x86_64")

# Decisao do dono S13 (25/12/2026, opcao 2): sem certificados Authenticode ou
# Developer ID/notarizacao, o pacote pode ser aceito pela cadeia verificavel
# sha256 medido + proveniencia do job + .sig do updater. A isencao e explicita
# no manifesto e nao substitui a assinatura de SO quando ela existir.
TIPO_ASSINATURA_ALTERNATIVA = "sha256-proveniencia-updater"
ACEITE_ASSINATURA_ALTERNATIVA = "s13-2026-12-25"

EVIDENCIAS_POR_PLATAFORMA = ("instalacao-limpa", "atualizacao")
# Evidencias que provam CADA formato prometido, nao so um pacote por arquitetura:
# `.deb` e `.rpm` sao instaladores distintos. `atualizacao` fica de fora porque
# um formato novo (o `.rpm` grafico) nao tem versao publicada de onde atualizar.
EVIDENCIAS_POR_FORMATO = ("instalacao-limpa",)
EVIDENCIAS_GERAIS = ("idiomas", "modalidades", "canais", "retomada")

# Evidencias gerais que declaram cobertura item a item em `promessas`. A
# `retomada` entra aqui porque o plano (§9) promete restart/reboot,
# cancelamento/retomada e recuperacao: existir uma evidencia do tipo sem
# `cobertura` deixaria a promessa sem prova por cenario.
EVIDENCIAS_COM_PROMESSA = ("idiomas", "modalidades", "canais", "retomada")

# Promessas que so valem com execucao externa real. O plano 0368 (§9) exige
# "comunicacao real pelos caminhos anunciados; fixtures da UI nao substituem
# integracao externa": para `canais`, uma execucao simulada/mock documenta o
# ensaio mas nao cobre a promessa.
EVIDENCIAS_SO_DE_EXECUCAO_REAL = ("canais",)

# Evidencias que declaram a natureza da execucao em `execucao`
# ('real'|'simulado'). `modalidades` entra aqui porque a promessa Cloud nao
# fecha com link ou mock (plano 0368 §4: "link ou mock nao fecha #2090"): a
# ausencia do campo nao pode ser presumida real.
EVIDENCIAS_COM_NATUREZA = ("canais", "modalidades")

# Itens individuais da promessa que exigem execucao real: o Cloud promete
# integracao externa; um ensaio simulado cobre local/online, mas nao `cloud`.
ITENS_SO_DE_EXECUCAO_REAL = (("modalidades", "cloud"),)

# Vocabulario fechado do campo `execucao`. Valor inventado nao vira cobertura.
NATUREZAS_EXECUCAO = ("real", "simulado")
NATUREZA_REAL = "real"


# Status que provam execucao. Qualquer outro (skipped, cancelled, missing,
# erro de API) nao vale como sucesso.
STATUS_EXECUTADO = {"success"}

SHA256_RE = re.compile(r"^[0-9a-f]{64}$")
COMMIT_RE = re.compile(r"^[0-9a-f]{40}$")


@dataclass
class Falha:
    codigo: str
    detalhe: str


@dataclass
class Relatorio:
    falhas: list[Falha] = field(default_factory=list)

    @property
    def ok(self) -> bool:
        return not self.falhas

    def adicionar(self, codigo: str, detalhe: str) -> None:
        self.falhas.append(Falha(codigo, detalhe))

    def render(self) -> str:
        if self.ok:
            return "portao do Setup: OK"
        linhas = ["portao do Setup: BLOQUEADO"]
        for f in self.falhas:
            linhas.append(f"  {f.codigo}: {f.detalhe}")
        return "\n".join(linhas)


VERSAO_RE = re.compile(r"^(\d+)\.(\d+)(?:\.(\d+))?(?:[-+].*)?$")


def _normalizar_versao(versao: str) -> str:
    """Tira o `v` da tag: o `release.yml` deriva VERSION de `refs/tags/v0.6.0`."""
    versao = versao.strip()
    return versao[1:] if versao[:1] in ("v", "V") else versao


def _tupla_versao(versao: str) -> tuple[int, int, int] | None:
    """`None` quando a versao nao e legivel.

    Ilegivel nunca vira `(0, 0, 0)`: isso cairia abaixo de `VERSAO_MINIMA` e
    liberaria a publicacao sem manifesto — o caso de `--versao v0.6.0`.
    """
    m = VERSAO_RE.match(_normalizar_versao(versao))
    if m is None:
        return None
    return (int(m.group(1)), int(m.group(2)), int(m.group(3) or 0))


def _eh_pre_release(versao: str) -> bool:
    return "-" in versao


def carregar_matriz(caminho: Path | str | None) -> tuple[dict | None, Relatorio | None]:
    """Le a matriz versionada do contrato.

    Devolve `(matriz, None)` ou `(None, relatorio)` com o motivo. Matriz
    ausente, ilegivel ou de outro contrato nao libera 0.6.0: escopo implicito
    nunca equivale a escopo provado.
    """
    if caminho is None:
        rel = Relatorio()
        rel.adicionar("MATRIZ_AUSENTE", f"contrato {CONTRATO} exige matriz versionada")
        return None, rel
    p = Path(caminho)
    if not p.is_file():
        rel = Relatorio()
        rel.adicionar("MATRIZ_AUSENTE", f"matriz '{p.name}' nao encontrada")
        return None, rel
    try:
        dados = json.loads(p.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        rel = Relatorio()
        rel.adicionar("MATRIZ_INVALIDA", f"'{p.name}' nao e JSON legivel")
        return None, rel
    if not isinstance(dados, dict):
        rel = Relatorio()
        rel.adicionar("MATRIZ_INVALIDA", f"'{p.name}' nao e um objeto JSON")
        return None, rel
    if dados.get("contrato") != CONTRATO:
        rel = Relatorio()
        rel.adicionar(
            "MATRIZ_INVALIDA",
            f"contrato '{dados.get('contrato')}' nao e o do portao '{CONTRATO}'",
        )
        return None, rel
    formatos = dados.get("formatos")
    if not isinstance(formatos, list) or not formatos:
        rel = Relatorio()
        rel.adicionar("MATRIZ_INVALIDA", "matriz sem lista de formatos obrigatorios")
        return None, rel
    for entrada in formatos:
        if (
            not isinstance(entrada, dict)
            or not entrada.get("plataforma")
            or not entrada.get("arquitetura")
            or not isinstance(entrada.get("formatos"), list)
            or not entrada["formatos"]
        ):
            rel = Relatorio()
            rel.adicionar("MATRIZ_INVALIDA", "entrada de formato incompleta na matriz")
            return None, rel
    atualizador = dados.get("atualizador")
    if not isinstance(atualizador, dict) or not isinstance(atualizador.get("entradas"), list):
        rel = Relatorio()
        rel.adicionar("MATRIZ_INVALIDA", "matriz sem entradas do atualizador")
        return None, rel
    evidencias = dados.get("evidencias")
    if (
        not isinstance(evidencias, dict)
        or not isinstance(evidencias.get("por_plataforma"), list)
        or not isinstance(evidencias.get("gerais"), list)
    ):
        rel = Relatorio()
        rel.adicionar("MATRIZ_INVALIDA", "matriz sem lista de evidencias exigidas")
        return None, rel
    return dados, None


def _indice(artefatos: list[dict]) -> dict[tuple[str, str, str], dict]:
    idx: dict[tuple[str, str, str], dict] = {}
    for a in artefatos:
        chave = (a.get("plataforma", ""), a.get("arquitetura", ""), a.get("formato", ""))
        idx[chave] = a
    return idx


def _chaves_duplicadas(
    artefatos: list[dict],
) -> list[tuple[tuple[str, str, str], list[str]]]:
    """Chaves `(plataforma, arquitetura, formato)` que aparecem mais de uma vez.

    O indice guarda so a ultima entrada da chave: a encoberta sairia publicada
    sem a conferencia de hash/assinatura e o usuario receberia dois pacotes
    para o mesmo alvo. Devolve a chave e TODOS os nomes, para o relatorio
    nomear os dois lados.
    """
    nomes: dict[tuple[str, str, str], list[str]] = {}
    for a in artefatos:
        chave = (str(a.get("plataforma", "")), str(a.get("arquitetura", "")),
                 str(a.get("formato", "")))
        nomes.setdefault(chave, []).append(str(a.get("nome", "")))
    return [(chave, lista) for chave, lista in nomes.items() if len(lista) > 1]


def _updater_assinado(latest_candidato: object, alvos: tuple[str, ...]) -> bool:
    """O `latest.json` do candidato declara `.sig` para todos os alvos."""
    if not isinstance(latest_candidato, dict):
        return False
    plataformas = latest_candidato.get("platforms")
    if not isinstance(plataformas, dict):
        return False
    for alvo in alvos:
        entrada = plataformas.get(alvo)
        if not isinstance(entrada, dict):
            return False
        assinatura = entrada.get("signature")
        if not isinstance(assinatura, str) or not assinatura.strip():
            return False
    return True


def _assinatura_ok(
    artefato: dict,
    *,
    latest_candidato: object = None,
    updater_alvos: tuple[str, ...] = UPDATER_ALVOS,
) -> str | None:
    """Devolve o motivo da reprovacao, ou None quando a assinatura vale."""
    assinatura = artefato.get("assinatura") or {}
    if assinatura.get("verificada") is not True:
        return "assinatura nao verificada"
    if assinatura.get("tipo") == TIPO_ASSINATURA_ALTERNATIVA:
        if assinatura.get("aceite") != ACEITE_ASSINATURA_ALTERNATIVA:
            return "aceite de risco da assinatura alternativa ausente ou divergente"
        if not SHA256_RE.match(str(artefato.get("sha256", ""))):
            return "sha256 invalido para assinatura alternativa"
        if _proveniencia_ok(artefato) is not None:
            return "proveniencia nao verificada para assinatura alternativa"
        if not _updater_assinado(latest_candidato, updater_alvos):
            return "updater sem .sig verificavel para todos os alvos"
        return None
    plataforma = artefato.get("plataforma")
    if plataforma == "macos":
        notarizacao = assinatura.get("notarizacao")
        if notarizacao not in ("stapled", "notarized"):
            return "dmg sem notarizacao/stapling"
    if plataforma == "windows" and assinatura.get("tipo") not in ("authenticode",):
        return "executavel Windows sem Authenticode"
    return None


def _proveniencia_ok(artefato: dict) -> str | None:
    """Devolve o motivo da reprovacao da proveniencia, ou None quando vale.

    Assinatura responde "quem assinou"; o hash responde "que bytes". Faltava
    "de qual build": `gh attestation verify` prova que o arquivo saiu do
    workflow deste repositorio, e o digest atestado e o sha256 medido. Pacote
    sem atestacao, com atestacao de outro digest ou nao verificada reprova.
    """
    prov = artefato.get("proveniencia")
    if not isinstance(prov, dict):
        return "sem proveniencia atestada"
    if prov.get("verificada") is not True:
        return "proveniencia nao verificada"
    if str(prov.get("sujeito_sha256", "")) != str(artefato.get("sha256", "")):
        return "digest atestado difere do sha256 do pacote"
    return None


def _evidencias_de(evidencias: list[dict], tipo: str, plataforma: str | None) -> list[dict]:
    return [
        e for e in evidencias
        if e.get("tipo") == tipo
        and (plataforma is None or e.get("plataforma") == plataforma)
    ]


def _conferir_pacotes_testados(
    rel: Relatorio,
    alvo: str,
    plataforma: str,
    evidencias: list[dict],
    artefatos: list[dict],
    formatos_por_arquitetura: dict[str, tuple[str, ...]],
    *,
    por_formato: bool,
) -> None:
    """Cada arquitetura prometida da plataforma precisa de pacote testado.

    O alvo da matriz e plataforma + arquitetura: o DMG Apple Silicon instalado
    nao prova o DMG Intel. Com `por_formato`, cada formato prometido da
    arquitetura tambem. Vale a uniao das evidencias executadas do tipo.
    Nenhum pacote da plataforma provado ja reprova por outro codigo
    (EVIDENCIA_SEM_ARTEFATO, _PLATAFORMA_DIVERGENTE ou _NAO_EXECUTADA).
    """
    citados: set[str] = set()
    for ev in evidencias:
        if ev.get("status") not in STATUS_EXECUTADO:
            continue
        hashes = ev.get("artefatos_sha256")
        if isinstance(hashes, list):
            citados.update(str(h) for h in hashes)
    provados = {
        (str(a.get("arquitetura", "")), str(a.get("formato", "")))
        for a in artefatos
        if a.get("plataforma") == plataforma and str(a.get("sha256", "")) in citados
    }
    if not provados:
        return
    arquiteturas_provadas = {arquitetura for arquitetura, _ in provados}
    for arquitetura, formatos in formatos_por_arquitetura.items():
        if arquitetura not in arquiteturas_provadas:
            rel.adicionar(
                "EVIDENCIA_ARQUITETURA_AUSENTE",
                f"{alvo}: nenhum pacote de '{plataforma}/{arquitetura}' foi testado",
            )
            continue
        if not por_formato:
            continue
        for formato in formatos:
            if (arquitetura, formato) not in provados:
                rel.adicionar(
                    "EVIDENCIA_FORMATO_AUSENTE",
                    f"{alvo}: o pacote '{plataforma}/{arquitetura} {formato}' nao foi testado",
                )


def carregar_promessas_contrato(
    caminho: Path | str | None,
) -> tuple[dict | None, Relatorio | None]:
    """Le a promessa versionada do contrato (`release-setup/promessas-v0.6.0.json`).

    Devolve `(promessas, None)` ou `(None, relatorio)` com o motivo. Arquivo
    ausente, ilegivel, de outro contrato ou com lista vazia nao libera 0.6.0:
    promessa vazia desligaria a checagem de cobertura que dela depende.
    """
    if caminho is None:
        rel = Relatorio()
        rel.adicionar(
            "PROMESSAS_CONTRATO_AUSENTE",
            f"contrato {CONTRATO} exige promessa versionada",
        )
        return None, rel
    p = Path(caminho)
    if not p.is_file():
        rel = Relatorio()
        rel.adicionar(
            "PROMESSAS_CONTRATO_AUSENTE", f"promessas '{p.name}' nao encontradas"
        )
        return None, rel
    try:
        dados = json.loads(p.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError, UnicodeDecodeError):
        rel = Relatorio()
        rel.adicionar("PROMESSAS_CONTRATO_INVALIDA", f"'{p.name}' nao e JSON legivel")
        return None, rel
    if not isinstance(dados, dict):
        rel = Relatorio()
        rel.adicionar("PROMESSAS_CONTRATO_INVALIDA", f"'{p.name}' nao e um objeto JSON")
        return None, rel
    if dados.get("contrato") != CONTRATO:
        rel = Relatorio()
        rel.adicionar(
            "PROMESSAS_CONTRATO_INVALIDA",
            f"contrato '{dados.get('contrato')}' nao e o do portao '{CONTRATO}'",
        )
        return None, rel
    motivo = _validar_schema_promessas(dados)
    if motivo:
        rel = Relatorio()
        rel.adicionar("PROMESSAS_CONTRATO_INVALIDA", motivo)
        return None, rel
    return dados, None


def _validar_schema_promessas(dados: dict) -> str | None:
    """Listas obrigatorias, nao vazias e com itens nao vazios.

    Ignorar chave ausente ou de tipo errado transformava contrato corrompido
    em contrato sem promessa: o manifesto passava sem comparar o escopo.
    """
    for obrigatoria in EVIDENCIAS_COM_PROMESSA:
        if obrigatoria not in dados:
            return f"promessa obrigatoria '{obrigatoria}' ausente"
    for chave, valor in dados.items():
        if chave in ("contrato", "descricao"):
            continue
        if not isinstance(valor, list):
            return f"promessa '{chave}' deve ser uma lista"
        if not valor:
            return f"promessa '{chave}' vazia desliga a cobertura correspondente"
        if any(not isinstance(item, str) or not item.strip() for item in valor):
            return f"promessa '{chave}' tem item vazio ou que nao e texto"
    return None


def _tipos_de_promessa(dados: dict) -> dict[str, list[str]]:
    """Chaves de promessa (listas) do arquivo, sem os campos de cabecalho."""
    tipos: dict[str, list[str]] = {}
    for chave, valor in dados.items():
        if chave in ("contrato", "descricao"):
            continue
        if isinstance(valor, list):
            tipos[str(chave)] = [str(item) for item in valor]
    return tipos


def _conferir_promessa_do_manifesto(
    rel: Relatorio, promessas_manifesto: object, contrato: dict
) -> None:
    """Manifesto que encurta (ou omite) a promessa versionada reprova.

    O arquivo do contrato e o escopo prometido; o manifesto so pode repetir
    (ou ampliar) a lista. Item ausente significa publicar 0.6.0 sem o que foi
    prometido, e a evidencia de cobertura correspondente nem e exigida.
    """
    declaradas = promessas_manifesto if isinstance(promessas_manifesto, dict) else {}
    for tipo, exigidos in _tipos_de_promessa(contrato).items():
        informados = declaradas.get(tipo)
        informados = {str(i) for i in informados} if isinstance(informados, list) else set()
        faltando = [item for item in exigidos if item not in informados]
        if faltando:
            rel.adicionar(
                "PROMESSA_REDUZIDA",
                f"{tipo}: manifesto nao declara {', '.join(sorted(faltando))} "
                f"(prometido em 'promessas-v0.6.0.json')",
            )


def _validar_latest_candidato(
    rel: Relatorio, latest: dict, versao: str, alvos: tuple[str, ...]
) -> None:
    """Confere o `latest.json` que ESTA release vai publicar.

    Criterio "metadados do updater" da #2096. O manifesto declara as entradas;
    quem serve o pacote e este arquivo. Entrada ausente, sem `signature` (o
    updater recusaria o download) ou sem `url` nao cobre o alvo, mesmo que o
    manifesto liste o nome.

    Nao e o `latest.json` do canal estavel (`latest_estavel`): num corte RC o
    do candidato aponta para a propria RC, e isso e correto.
    """
    if _normalizar_versao(str(latest.get("version", ""))) != versao:
        rel.adicionar(
            "UPDATER_METADADOS_INVALIDOS",
            f"latest.json do candidato e da versao '{latest.get('version')}', "
            f"manifesto '{versao}'",
        )
    plataformas = latest.get("platforms")
    if not isinstance(plataformas, dict):
        plataformas = {}
    # Alvo a MAIS no `latest.json` e promessa quebrada: nao ha pacote,
    # assinatura nem evidencia para ele, mas o updater ofereceria update.
    extras = sorted(set(plataformas) - set(alvos))
    if extras:
        rel.adicionar(
            "UPDATER_ALVO_DESCONHECIDO",
            "latest.json anuncia alvo fora da matriz: " + ", ".join(extras),
        )
    for alvo in alvos:
        entrada = plataformas.get(alvo)
        if not isinstance(entrada, dict):
            rel.adicionar(
                "UPDATER_METADADOS_INVALIDOS",
                f"latest.json sem entrada utilizavel para '{alvo}'",
            )
            continue
        for campo in ("signature", "url"):
            valor = entrada.get(campo)
            if not isinstance(valor, str) or not valor.strip():
                rel.adicionar(
                    "UPDATER_METADADOS_INVALIDOS",
                    f"latest.json alvo '{alvo}' sem '{campo}' verificavel",
                )


def avaliar(
    manifesto: dict,
    *,
    canal: str,
    artefatos_reais: dict[str, str],
    latest_estavel: str | None = None,
    latest_candidato: dict | None = None,
    matriz: dict | None = None,
) -> Relatorio:
    rel = Relatorio()

    if matriz is None:
        matriz, erro = carregar_matriz(MATRIZ_PADRAO)
        if erro is not None:
            return erro
    assert matriz is not None
    formatos_obrigatorios = {
        (e["plataforma"], e["arquitetura"]): tuple(e["formatos"])
        for e in matriz["formatos"]
    }
    updater_alvos = tuple(matriz["atualizador"]["entradas"])
    evidencias_por_plataforma = tuple(matriz["evidencias"]["por_plataforma"])
    evidencias_gerais = tuple(matriz["evidencias"]["gerais"])

    if manifesto.get("contrato") != CONTRATO:
        rel.adicionar(
            "CONTRATO_INVALIDO",
            f"contrato lido '{manifesto.get('contrato')}', esperado '{CONTRATO}'",
        )

    commit = str(manifesto.get("commit", ""))
    if not COMMIT_RE.match(commit):
        rel.adicionar("COMMIT_INVALIDO", "commit do manifesto nao e SHA inteiro de 40 hex")

    versao = str(manifesto.get("versao", ""))
    if canal == "stable" and _eh_pre_release(versao):
        rel.adicionar("CANAL_INCOMPATIVEL", f"versao pre-release '{versao}' no canal stable")
    if canal == "stable" and latest_estavel is not None and latest_estavel != versao:
        rel.adicionar(
            "CANAL_INCOMPATIVEL",
            f"latest.json estavel aponta '{latest_estavel}', candidato '{versao}'",
        )
    # Corte RC tambem confere o canal estavel: o `latest.json` estavel nao pode
    # ter sido contaminado por uma pre-release (o updater dos usuarios estaveis
    # passaria a apontar para ela).
    if (
        canal == "rc"
        and latest_estavel is not None
        and _eh_pre_release(_normalizar_versao(latest_estavel))
    ):
        rel.adicionar(
            "CANAL_INCOMPATIVEL",
            f"latest.json estavel aponta pre-release '{latest_estavel}'",
        )

    artefatos = list(manifesto.get("artefatos") or [])
    idx = _indice(artefatos)
    hashes_atuais = {a.get("sha256", "") for a in artefatos}

    # Chave repetida e ambiguidade de escopo: nao ha como saber qual pacote o
    # usuario recebe, e o indice esconderia um deles sem conferencia.
    for (plataforma, arquitetura, formato), nomes in _chaves_duplicadas(artefatos):
        rel.adicionar(
            "ARTEFATO_DUPLICADO",
            f"{plataforma}/{arquitetura} {formato}: " + ", ".join(nomes),
        )

    for (plataforma, arquitetura), formatos in formatos_obrigatorios.items():
        for formato in formatos:
            artefato = idx.get((plataforma, arquitetura, formato))
            alvo = f"{plataforma}/{arquitetura} {formato}"
            if artefato is None:
                rel.adicionar("ESCOPO_INCOMPLETO", f"falta o pacote grafico {alvo}")
                continue
            nome = str(artefato.get("nome", ""))
            hash_manifesto = str(artefato.get("sha256", ""))
            if not SHA256_RE.match(hash_manifesto):
                rel.adicionar("HASH_DIVERGENTE", f"{alvo}: hash do manifesto invalido")
            if nome not in artefatos_reais:
                rel.adicionar("ARTEFATO_AUSENTE", f"{alvo}: '{nome}' nao esta entre os artefatos")
                continue
            if artefatos_reais[nome] != hash_manifesto:
                rel.adicionar("HASH_DIVERGENTE", f"{alvo}: hash medido difere do manifesto")
            motivo = _assinatura_ok(
                artefato, latest_candidato=latest_candidato, updater_alvos=updater_alvos
            )
            if motivo:
                rel.adicionar("ASSINATURA_NAO_VERIFICADA", f"{alvo}: {motivo}")
            prov = artefato.get("proveniencia")
            rotulo = f"{alvo} ({nome})"
            if not isinstance(prov, dict):
                rel.adicionar("PROVENIENCIA_AUSENTE", f"{rotulo}: sem atestacao do build")
            else:
                motivo_prov = _proveniencia_ok(artefato)
                if motivo_prov:
                    rel.adicionar(
                        "PROVENIENCIA_NAO_VERIFICADA", f"{rotulo}: {motivo_prov}"
                    )

    entradas = set((manifesto.get("atualizador") or {}).get("entradas") or [])
    for alvo_updater in updater_alvos:
        if alvo_updater not in entradas:
            rel.adicionar("UPDATER_INCOMPLETO", f"latest.json sem entrada '{alvo_updater}'")
    if latest_candidato is not None:
        _validar_latest_candidato(rel, latest_candidato, versao, updater_alvos)

    evidencias = list(manifesto.get("evidencias") or [])
    promessas_brutas = manifesto.get("promessas") or {}
    if not isinstance(promessas_brutas, dict):
        rel.adicionar(
            "PROMESSA_INVALIDA", "promessas do manifesto deve ser um objeto JSON"
        )
        promessas: dict = {}
    else:
        promessas = promessas_brutas

    exigidas: list[tuple[str, str | None]] = []
    for plataforma in ("windows", "linux", "macos"):
        for tipo in evidencias_por_plataforma:
            exigidas.append((tipo, plataforma))
    for tipo in evidencias_gerais:
        exigidas.append((tipo, None))

    for tipo, plataforma in exigidas:
        alvo = f"{tipo} ({plataforma or 'geral'})"
        encontradas = _evidencias_de(evidencias, tipo, plataforma)
        if not encontradas:
            rel.adicionar("EVIDENCIA_AUSENTE", f"sem evidencia de {alvo}")
            continue
        if plataforma is not None:
            _conferir_pacotes_testados(
                rel,
                alvo,
                plataforma,
                encontradas,
                artefatos,
                {
                    arq: formatos
                    for (plat, arq), formatos in formatos_obrigatorios.items()
                    if plat == plataforma
                },
                por_formato=tipo in EVIDENCIAS_POR_FORMATO,
            )
        for ev in encontradas:
            if ev.get("status") not in STATUS_EXECUTADO:
                rel.adicionar(
                    "EVIDENCIA_NAO_EXECUTADA",
                    f"{alvo}: status '{ev.get('status')}' nao prova execucao",
                )
            # Proveniencia do ARTEFATO (ateste de build) nao diz quem executou
            # o teste de aceite. Sem o bloco de execucao a evidencia e so JSON
            # com `status: success` — escrito a mao, sem run/job/operador.
            # Fontes somadas (formatos provados por jobs distintos) trazem a
            # proveniencia de CADA execucao; validar so a primeira deixaria a
            # outra sem prova de quem executou.
            provs = ev.get("proveniencias_execucao")
            if not isinstance(provs, list) or not provs:
                provs = [ev.get("proveniencia_execucao")]
            if any(prov is None for prov in provs):
                rel.adicionar(
                    "EVIDENCIA_SEM_PROVENIENCIA",
                    f"{alvo}: evidencia sem proveniencia de execucao "
                    "(run/job do Actions ou operador/maquina do teste manual)",
                )
            else:
                for prov_exec in provs:
                    motivo_prov = validar_proveniencia(prov_exec, commit=commit)
                    if motivo_prov:
                        rel.adicionar(
                            "EVIDENCIA_PROVENIENCIA_INVALIDA",
                            f"{alvo}: {motivo_prov}",
                        )
            if str(ev.get("commit", "")) != commit:
                rel.adicionar("EVIDENCIA_SHA_DIVERGENTE", f"{alvo}: evidencia de outro commit")
            # Evidencia de plataforma prova que *um pacote deste candidato* foi
            # instalado/atualizado. Sem nenhum sha256 citado ela so declara o
            # status: relatorio sem o pacote testado passaria como execucao.
            if plataforma is not None:
                citados = ev.get("artefatos_sha256")
                if not isinstance(citados, list) or not citados:
                    rel.adicionar(
                        "EVIDENCIA_SEM_ARTEFATO",
                        f"{alvo}: evidencia nao cita o pacote testado",
                    )
                else:
                    # Citar QUALQUER hash nao prova ESTE alvo: uma evidencia de
                    # instalacao no Windows que liste so pacotes Linux passava e
                    # o alvo prometido ficava sem prova de execucao. Exige ao
                    # menos um pacote da propria plataforma (citar outros junto
                    # continua valido).
                    do_alvo = {
                        str(a.get("sha256", ""))
                        for a in artefatos
                        if a.get("plataforma") == plataforma
                    }
                    if not ({str(h) for h in citados} & do_alvo):
                        rel.adicionar(
                            "EVIDENCIA_PLATAFORMA_DIVERGENTE",
                            f"{alvo}: evidencia nao cita pacote de '{plataforma}'",
                        )
            antigos = [h for h in ev.get("artefatos_sha256") or [] if h not in hashes_atuais]
            if antigos:
                rel.adicionar(
                    "EVIDENCIA_ANTIGA",
                    f"{alvo}: evidencia cita {len(antigos)} artefato(s) que mudaram",
                )

    for tipo in EVIDENCIAS_COM_PROMESSA:
        prometido = {str(item) for item in (promessas.get(tipo) or [])}
        if not prometido:
            rel.adicionar(
                "PROMESSA_AUSENTE",
                f"promessa '{tipo}' ausente ou vazia: omitir a promessa desliga a "
                "checagem de cobertura correspondente",
            )
            continue
        coberto: set[str] = set()
        so_simulado: set[str] = set()
        for ev in _evidencias_de(evidencias, tipo, None):
            itens = {str(item) for item in (ev.get("cobertura") or [])}
            if tipo in EVIDENCIAS_COM_NATUREZA:
                natureza = ev.get("execucao")
                if natureza is None:
                    rel.adicionar(
                        "EVIDENCIA_NATUREZA_AUSENTE",
                        f"{tipo}: evidencia '{ev.get('id', '?')}' sem campo 'execucao' "
                        "('real' ou 'simulado'): ausencia nao vale como execucao real",
                    )
                elif natureza not in NATUREZAS_EXECUCAO:
                    rel.adicionar(
                        "EVIDENCIA_NATUREZA_INVALIDA",
                        f"{tipo}: evidencia '{ev.get('id', '?')}' declara execucao "
                        f"'{natureza}' fora do contrato (real|simulado)",
                    )
                if natureza != NATUREZA_REAL:
                    if tipo in EVIDENCIAS_SO_DE_EXECUCAO_REAL:
                        so_simulado.update(itens)
                        continue
                    # Modalidade simulada cobre local/online, mas nao o item
                    # que promete integracao externa (`cloud`).
                    bloqueados = {
                        item for item in itens
                        if (tipo, item) in ITENS_SO_DE_EXECUCAO_REAL
                    }
                    so_simulado.update(bloqueados)
                    itens -= bloqueados
            coberto.update(itens)
        faltando = prometido - coberto
        if faltando:
            reais = faltando - so_simulado
            if reais:
                rel.adicionar(
                    "PROMESSA_NAO_COBERTA",
                    f"{tipo} prometido sem evidencia: {', '.join(sorted(reais))}",
                )
            simulados = faltando & so_simulado
            if simulados:
                rel.adicionar(
                    "PROMESSA_SO_SIMULADA",
                    f"{tipo} coberto apenas por execucao simulada: "
                    f"{', '.join(sorted(simulados))}",
                )

    return rel


def portao(
    versao: str,
    manifesto_path: Path | str | None,
    *,
    canal: str,
    artefatos_reais: dict[str, str],
    latest_estavel: str | None = None,
    latest_candidato: dict | None = None,
    matriz_path: Path | str | None | object = _AUTO,
    promessas_path: Path | str | None | object = _AUTO,
) -> Relatorio:
    """Aplica o gate para `versao`; a serie 0.5.x mantem o proprio processo."""
    tupla = _tupla_versao(versao)
    if tupla is None:
        rel = Relatorio()
        rel.adicionar("VERSAO_INVALIDA", "versao pedida nao e MAJOR.MINOR[.PATCH] legivel")
        return rel
    if tupla < VERSAO_MINIMA:
        return Relatorio()

    # A matriz versionada e exigida antes do manifesto: sem o contrato de
    # escopo, um manifesto "completo" nao diz o que a release prometeu.
    caminho_matriz = (
        MATRIZ_PADRAO if matriz_path is _AUTO else cast("Path | str | None", matriz_path)
    )
    matriz, erro_matriz = carregar_matriz(caminho_matriz)
    if erro_matriz is not None:
        return erro_matriz
    assert matriz is not None

    # A promessa versionada e exigida junto da matriz: o manifesto que "passa"
    # precisa declarar o mesmo escopo, nao um recorte dele.
    caminho_promessas = (
        PROMESSAS_PADRAO
        if promessas_path is _AUTO
        else cast("Path | str | None", promessas_path)
    )
    contrato_promessas, erro_promessas = carregar_promessas_contrato(caminho_promessas)
    if erro_promessas is not None:
        return erro_promessas
    assert contrato_promessas is not None

    if manifesto_path is None:
        rel = Relatorio()
        rel.adicionar("MANIFESTO_AUSENTE", f"{versao} exige manifesto do contrato {CONTRATO}")
        return rel
    caminho = Path(manifesto_path)
    if not caminho.is_file():
        rel = Relatorio()
        rel.adicionar("MANIFESTO_AUSENTE", f"arquivo {caminho.name} nao encontrado")
        return rel
    try:
        manifesto = json.loads(caminho.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        rel = Relatorio()
        rel.adicionar("MANIFESTO_INVALIDO", f"{caminho.name} nao e JSON legivel")
        return rel
    if not isinstance(manifesto, dict):
        rel = Relatorio()
        rel.adicionar("MANIFESTO_INVALIDO", f"{caminho.name} nao e um objeto JSON")
        return rel
    rel = avaliar(
        manifesto,
        canal=canal,
        artefatos_reais=artefatos_reais,
        latest_estavel=latest_estavel,
        latest_candidato=latest_candidato,
        matriz=matriz,
    )
    # Manifesto que encurta a promessa versionada nao prova o escopo prometido,
    # mesmo que a cobertura do recorte que ele declarou esteja completa.
    _conferir_promessa_do_manifesto(rel, manifesto.get("promessas"), contrato_promessas)
    # Manifesto valido de OUTRA versao nao prova nada sobre esta.
    if str(manifesto.get("versao", "")) != _normalizar_versao(versao):
        rel.adicionar(
            "VERSAO_DIVERGENTE",
            f"manifesto e da versao '{manifesto.get('versao')}', "
            f"pedida '{_normalizar_versao(versao)}'",
        )
    return rel


def _hashes_do_diretorio(diretorio: Path) -> dict[str, str]:
    import hashlib

    hashes: dict[str, str] = {}
    for p in sorted(diretorio.iterdir()):
        if p.is_file():
            hashes[p.name] = hashlib.sha256(p.read_bytes()).hexdigest()
    return hashes


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="Portao de release do Garra Setup v0.6.0")
    ap.add_argument("--versao", required=True)
    ap.add_argument("--manifesto", default=None)
    ap.add_argument(
        "--matriz",
        default=None,
        help="matriz versionada do contrato (default: release-setup/matriz-v0.6.0.json)",
    )
    ap.add_argument(
        "--promessas",
        default=None,
        help="promessa versionada do contrato (default: release-setup/promessas-v0.6.0.json)",
    )
    ap.add_argument("--canal", default="stable", choices=("stable", "rc"))
    ap.add_argument("--artefatos", default=None, help="diretorio com os pacotes publicados")
    ap.add_argument(
        "--latest-json",
        default=None,
        help="latest.json do canal estavel: confere so a coerencia do canal",
    )
    ap.add_argument(
        "--latest-candidato",
        default=None,
        help="latest.json gerado para esta release: confere versao, signature e url",
    )
    args = ap.parse_args(argv)

    artefatos_reais: dict[str, str] = {}
    if args.artefatos:
        artefatos_reais = _hashes_do_diretorio(Path(args.artefatos))

    latest_estavel = None
    if args.latest_json:
        try:
            dados = json.loads(Path(args.latest_json).read_text(encoding="utf-8"))
            latest_estavel = str(dados.get("version", "")) or None
        except (OSError, json.JSONDecodeError, AttributeError):
            # Pedir a conferencia e nao conseguir ler nao e "sem divergencia".
            rel = Relatorio()
            rel.adicionar("LATEST_JSON_ILEGIVEL", "latest.json informado nao e um objeto JSON legivel")
            print(rel.render())
            return 1

    latest_candidato = None
    if args.latest_candidato:
        try:
            latest_candidato = json.loads(
                Path(args.latest_candidato).read_text(encoding="utf-8")
            )
        except (OSError, ValueError):
            latest_candidato = None
        if not isinstance(latest_candidato, dict):
            rel = Relatorio()
            rel.adicionar(
                "LATEST_JSON_ILEGIVEL",
                "latest.json do candidato nao e um objeto JSON legivel",
            )
            print(rel.render())
            return 1

    rel = portao(
        args.versao,
        args.manifesto,
        canal=args.canal,
        artefatos_reais=artefatos_reais,
        latest_estavel=latest_estavel,
        latest_candidato=latest_candidato,
        matriz_path=_AUTO if args.matriz is None else args.matriz,
        promessas_path=_AUTO if args.promessas is None else args.promessas,
    )
    print(rel.render())
    return 0 if rel.ok else 1


if __name__ == "__main__":
    sys.exit(main())
