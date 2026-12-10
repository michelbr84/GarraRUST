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

Uso:
    python3 scripts/release/setup_gate.py --versao 0.6.0 \
        --manifesto release/setup-0.6.0.json --canal stable \
        --artefatos release --latest-json release/latest.json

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

CONTRATO = "garra-setup/v0.6.0"
VERSAO_MINIMA = (0, 6, 0)

# Formato grafico obrigatorio por plataforma/arquitetura prometida.
FORMATOS_OBRIGATORIOS = {
    ("windows", "x86_64"): ("exe-nsis", "msi"),
    ("linux", "x86_64"): ("appimage", "deb", "rpm"),
    ("macos", "aarch64"): ("dmg",),
    ("macos", "x86_64"): ("dmg",),
}

# Alvos que o updater precisa servir para cobrir a matriz prometida.
UPDATER_ALVOS = ("windows-x86_64", "linux-x86_64", "darwin-aarch64", "darwin-x86_64")

EVIDENCIAS_POR_PLATAFORMA = ("instalacao-limpa", "atualizacao")
EVIDENCIAS_GERAIS = ("idiomas", "modalidades", "canais", "retomada")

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


def _indice(artefatos: list[dict]) -> dict[tuple[str, str, str], dict]:
    idx: dict[tuple[str, str, str], dict] = {}
    for a in artefatos:
        chave = (a.get("plataforma", ""), a.get("arquitetura", ""), a.get("formato", ""))
        idx[chave] = a
    return idx


def _assinatura_ok(artefato: dict) -> str | None:
    """Devolve o motivo da reprovacao, ou None quando a assinatura vale."""
    assinatura = artefato.get("assinatura") or {}
    if assinatura.get("verificada") is not True:
        return "assinatura nao verificada"
    plataforma = artefato.get("plataforma")
    if plataforma == "macos":
        notarizacao = assinatura.get("notarizacao")
        if notarizacao not in ("stapled", "notarized"):
            return "dmg sem notarizacao/stapling"
    if plataforma == "windows" and assinatura.get("tipo") not in ("authenticode",):
        return "executavel Windows sem Authenticode"
    return None


def _evidencias_de(evidencias: list[dict], tipo: str, plataforma: str | None) -> list[dict]:
    return [
        e for e in evidencias
        if e.get("tipo") == tipo
        and (plataforma is None or e.get("plataforma") == plataforma)
    ]


def avaliar(
    manifesto: dict,
    *,
    canal: str,
    artefatos_reais: dict[str, str],
    latest_estavel: str | None = None,
) -> Relatorio:
    rel = Relatorio()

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

    artefatos = list(manifesto.get("artefatos") or [])
    idx = _indice(artefatos)
    hashes_atuais = {a.get("sha256", "") for a in artefatos}

    for (plataforma, arquitetura), formatos in FORMATOS_OBRIGATORIOS.items():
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
            motivo = _assinatura_ok(artefato)
            if motivo:
                rel.adicionar("ASSINATURA_NAO_VERIFICADA", f"{alvo}: {motivo}")

    entradas = set((manifesto.get("atualizador") or {}).get("entradas") or [])
    for alvo_updater in UPDATER_ALVOS:
        if alvo_updater not in entradas:
            rel.adicionar("UPDATER_INCOMPLETO", f"latest.json sem entrada '{alvo_updater}'")

    evidencias = list(manifesto.get("evidencias") or [])
    promessas = manifesto.get("promessas") or {}

    exigidas: list[tuple[str, str | None]] = []
    for plataforma in ("windows", "linux", "macos"):
        for tipo in EVIDENCIAS_POR_PLATAFORMA:
            exigidas.append((tipo, plataforma))
    for tipo in EVIDENCIAS_GERAIS:
        exigidas.append((tipo, None))

    for tipo, plataforma in exigidas:
        alvo = f"{tipo} ({plataforma or 'geral'})"
        encontradas = _evidencias_de(evidencias, tipo, plataforma)
        if not encontradas:
            rel.adicionar("EVIDENCIA_AUSENTE", f"sem evidencia de {alvo}")
            continue
        for ev in encontradas:
            if ev.get("status") not in STATUS_EXECUTADO:
                rel.adicionar(
                    "EVIDENCIA_NAO_EXECUTADA",
                    f"{alvo}: status '{ev.get('status')}' nao prova execucao",
                )
            if str(ev.get("commit", "")) != commit:
                rel.adicionar("EVIDENCIA_SHA_DIVERGENTE", f"{alvo}: evidencia de outro commit")
            antigos = [h for h in ev.get("artefatos_sha256") or [] if h not in hashes_atuais]
            if antigos:
                rel.adicionar(
                    "EVIDENCIA_ANTIGA",
                    f"{alvo}: evidencia cita {len(antigos)} artefato(s) que mudaram",
                )

    for tipo in ("idiomas", "modalidades", "canais"):
        prometido = set(promessas.get(tipo) or [])
        coberto: set[str] = set()
        for ev in _evidencias_de(evidencias, tipo, None):
            coberto.update(ev.get("cobertura") or [])
        faltando = prometido - coberto
        if faltando:
            rel.adicionar(
                "PROMESSA_NAO_COBERTA",
                f"{tipo} prometido sem evidencia: {', '.join(sorted(faltando))}",
            )

    return rel


def portao(
    versao: str,
    manifesto_path: Path | str | None,
    *,
    canal: str,
    artefatos_reais: dict[str, str],
    latest_estavel: str | None = None,
) -> Relatorio:
    """Aplica o gate para `versao`; a serie 0.5.x mantem o proprio processo."""
    tupla = _tupla_versao(versao)
    if tupla is None:
        rel = Relatorio()
        rel.adicionar("VERSAO_INVALIDA", "versao pedida nao e MAJOR.MINOR[.PATCH] legivel")
        return rel
    if tupla < VERSAO_MINIMA:
        return Relatorio()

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
    )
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
    ap.add_argument("--canal", default="stable", choices=("stable", "rc"))
    ap.add_argument("--artefatos", default=None, help="diretorio com os pacotes publicados")
    ap.add_argument("--latest-json", default=None)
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

    rel = portao(
        args.versao,
        args.manifesto,
        canal=args.canal,
        artefatos_reais=artefatos_reais,
        latest_estavel=latest_estavel,
    )
    print(rel.render())
    return 0 if rel.ok else 1


if __name__ == "__main__":
    sys.exit(main())
