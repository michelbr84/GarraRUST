#!/usr/bin/env python3
"""Gerador do manifesto de release do Garra Setup (issue #2096, etapa S13).

O portao `scripts/release/setup_gate.py` reprova 0.6.0 com `MANIFESTO_AUSENTE`
quando nao existe `release-setup/setup-<versao>.json`. Este script produz esse
arquivo a partir de **evidencia medida**, nunca de texto escrito a mao:

- `sha256` de cada pacote e calculado dos bytes do diretorio de artefatos;
- assinatura e copiada do arquivo de verificacao (jarsigner/Authenticode/
  notarizacao) — ausencia de entrada vira `verificada: false`, jamais `true`;
- evidencias (instalacao, atualizacao, idiomas, canais, retomada) vem do
  arquivo de evidencias com `commit` e `status` preservados; evidencia de outro
  commit ou que cita hash que nao existe mais no diretorio reprova;
- entradas do updater saem do `latest.json` real da release;
- promessas (`idiomas`/`modalidades`/`canais`/`retomada`) sao obrigatorias:
  manifesto que omite a promessa desliga a checagem do portao, entao omitir
  reprova. Em `retomada` a lista nomeia os cenarios prometidos (reinicio,
  reboot, cancelamento, recuperacao), cobrados um a um pela cobertura da
  evidencia.

Uso:
    python3 scripts/release/setup_manifest.py --versao 0.6.0 \
        --commit <sha40> --artefatos release \
        --assinaturas release/assinaturas.json \
        --proveniencia release/proveniencia.json \
        --evidencias release/evidencias.json \
        --promessas release/promessas.json \
        --latest-json release/latest.json \
        --saida release-setup/setup-0.6.0.json

Saida 0 com manifesto escrito; 1 quando a entrada nao sustenta o manifesto
(o motivo vai para stderr, sem token nem caminho privado); 2 quando nem se
conseguiu medir (diretorio ausente etc.).
"""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import sys
from pathlib import Path

CONTRATO = "garra-setup/v0.6.0"
COMMIT_RE = re.compile(r"^[0-9a-f]{40}$")
PROMESSAS_OBRIGATORIAS = ("idiomas", "modalidades", "canais", "retomada")

# Matriz versionada do contrato: define quais alvos o updater pode anunciar.
# O gerador LE o arquivo do candidato, nunca uma constante que possa divergir.
RAIZ_REPO = Path(__file__).resolve().parents[2]
MATRIZ_PADRAO = RAIZ_REPO / "release-setup" / "matriz-v0.6.0.json"


class ErroManifesto(Exception):
    """Entrada nao sustenta o manifesto; nada e escrito."""


# Nomes reais produzidos pelo bundle Tauri (v0.6.0). Ordem importa: o padrao
# mais especifico vem antes. Nome fora desta tabela NAO e adivinhado.
_PADROES: tuple[tuple[re.Pattern[str], str, str, str], ...] = (
    (re.compile(r"_x64-setup\.exe$"), "windows", "x86_64", "exe-nsis"),
    (re.compile(r"_x64_[A-Za-z]{2}(?:-[A-Za-z]{2})?\.msi$"), "windows", "x86_64", "msi"),
    (re.compile(r"_amd64\.AppImage$"), "linux", "x86_64", "appimage"),
    (re.compile(r"_amd64\.deb$"), "linux", "x86_64", "deb"),
    (re.compile(r"[-]1\.x86_64\.rpm$"), "linux", "x86_64", "rpm"),
    (re.compile(r"_aarch64\.dmg$"), "macos", "aarch64", "dmg"),
    (re.compile(r"_x64\.dmg$"), "macos", "x86_64", "dmg"),
    # Nomes ESTAVEIS do staging do desktop (build-installer.ps1 /
    # build-desktop-linux.sh): o release.yml copia para release/ com o nome sem
    # versao para a URL /releases/latest/download/ ser permanente, e o
    # manifesto e gerado sobre release/. Sem estas linhas todo pacote real da
    # release levantava ErroManifesto e o corte 0.6.0 morria na geracao.
    (re.compile(r"^garraia-desktop-windows-x86_64-setup\.exe$"), "windows", "x86_64", "exe-nsis"),
    (re.compile(r"^garraia-desktop-windows-x86_64\.msi$"), "windows", "x86_64", "msi"),
    (re.compile(r"^garraia-desktop-linux-x86_64\.AppImage$"), "linux", "x86_64", "appimage"),
    (re.compile(r"^garraia-desktop-linux-x86_64\.deb$"), "linux", "x86_64", "deb"),
    (re.compile(r"^garraia-desktop-linux-x86_64\.rpm$"), "linux", "x86_64", "rpm"),
    # DMGs com o nome ESTAVEL do staging do macOS (#2095): o bundler Tauri usa
    # `garraia-desktop_<ver>_<arch>.dmg`, que muda a cada versao e nao serve a
    # URL permanente; o job de build publica com este nome fixo.
    (re.compile(r"^garraia-desktop-macos-x86_64\.dmg$"), "macos", "x86_64", "dmg"),
    (re.compile(r"^garraia-desktop-macos-aarch64\.dmg$"), "macos", "aarch64", "dmg"),
)

# Pacotes da CLI (assets `garraia-linux-*`, `garraia-windows-*`,
# `garraia-macos-*`): NAO sao o Setup grafico, mesmo no mesmo formato da
# matriz (#2094/#2136). Conferido antes da tabela de formatos porque o nome da
# CLI tambem termina em .deb/.rpm/.AppImage — aceitar poria a CLI no lugar do
# produto que o portao promete.
_PADROES_CLI: tuple[re.Pattern[str], ...] = (
    re.compile(r"^garraia-linux-[^/]+\.(deb|rpm|AppImage)$"),
    re.compile(r"^garraia-windows-[^/]+\.exe$"),
    re.compile(r"^garraia-macos-[^/]+$"),
)


def classificar(nome: str) -> tuple[str, str, str]:
    """Deriva `(plataforma, arquitetura, formato)` do nome do pacote.

    Nome desconhecido levanta `ErroManifesto`: inferir plataforma de um arquivo
    que ninguem reconhece e como inventar escopo.
    """
    for regex in _PADROES_CLI:
        if regex.search(nome):
            raise ErroManifesto(
                f"'{nome}' e um pacote da CLI, nao o Setup grafico da matriz "
                "(#2094); o portao exige o pacote do desktop"
            )
    for regex, plataforma, arquitetura, formato in _PADROES:
        if regex.search(nome):
            return plataforma, arquitetura, formato
    raise ErroManifesto(
        f"'{nome}' nao casa com nenhum formato conhecido da matriz; "
        "renomeie/adicione o padrao antes de gerar o manifesto"
    )


def _sha256(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as fh:
        for bloco in iter(lambda: fh.read(1 << 20), b""):
            h.update(bloco)
    return h.hexdigest()


def _alvos_permitidos(matriz_path: Path | str | None) -> tuple[str, ...]:
    """Alvos do updater que a matriz versionada do contrato promete.

    Sem matriz legivel nao ha escopo: recusar em vez de aceitar qualquer alvo
    que o `latest.json` traga.
    """
    caminho = Path(MATRIZ_PADRAO if matriz_path is None else matriz_path)
    try:
        dados = json.loads(caminho.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        raise ErroManifesto(f"matriz '{caminho.name}' ilegivel: {exc}") from exc
    atualizador = dados.get("atualizador") if isinstance(dados, dict) else None
    entradas = atualizador.get("entradas") if isinstance(atualizador, dict) else None
    if not isinstance(entradas, list) or not entradas:
        raise ErroManifesto(f"matriz '{caminho.name}' sem entradas do atualizador")
    return tuple(str(e) for e in entradas)


def _validar_entradas_updater(plataformas: dict) -> None:
    """Cada alvo do `latest.json` precisa de `signature` e `url` nao vazias.

    Criterio "metadados do updater" da #2096: uma entrada sem `signature`
    faz o updater baixar um pacote que ele nao consegue verificar; sem `url`
    ele nao baixa nada. O manifesto so pode registrar como coberta a
    plataforma cujo arquivo realmente entrega o que o updater consome.
    """
    for alvo in sorted(plataformas):
        entrada = plataformas[alvo]
        if not isinstance(entrada, dict):
            raise ErroManifesto(
                f"latest.json: entrada do updater '{alvo}' nao e um objeto JSON"
            )
        for campo in ("signature", "url"):
            valor = entrada.get(campo)
            if not isinstance(valor, str) or not valor.strip():
                raise ErroManifesto(
                    f"latest.json: alvo '{alvo}' sem '{campo}'; o updater nao "
                    "consegue verificar/baixar esse pacote"
                )


def _validar_commit(commit: str) -> str:
    if not COMMIT_RE.match(commit or ""):
        raise ErroManifesto(
            "commit informado nao e SHA inteiro de 40 hex minusculos; "
            "o portao exige o SHA que a tag aponta"
        )
    return commit


def _validar_promessas(promessas: dict) -> dict:
    if not isinstance(promessas, dict):
        raise ErroManifesto("promessas nao sao um objeto JSON")
    for chave in PROMESSAS_OBRIGATORIAS:
        valores = promessas.get(chave)
        if not isinstance(valores, list) or not valores:
            raise ErroManifesto(
                f"promessa '{chave}' ausente ou vazia: omitir a promessa desliga "
                "a checagem correspondente do portao"
            )
    return {c: list(promessas[c]) for c in PROMESSAS_OBRIGATORIAS}


def _validar_evidencias(
    evidencias: list, *, commit: str, hashes: dict[str, str]
) -> list[dict]:
    if not isinstance(evidencias, list):
        raise ErroManifesto("evidencias nao sao uma lista JSON")
    validas: list[dict] = []
    atuais = set(hashes.values())
    for ev in evidencias:
        if not isinstance(ev, dict) or not ev.get("tipo"):
            raise ErroManifesto("evidencia sem 'tipo'")
        ident = ev.get("id") or ev.get("tipo")
        if str(ev.get("commit", "")) != commit:
            raise ErroManifesto(
                f"evidencia '{ident}' e de outro commit; "
                "evidencia de outro SHA nao prova este candidato"
            )
        citados = ev.get("artefatos_sha256") or []
        if not isinstance(citados, list):
            raise ErroManifesto(f"evidencia '{ident}': artefatos_sha256 nao e lista")
        antigos = [h for h in citados if h not in atuais]
        if antigos:
            raise ErroManifesto(
                f"evidencia '{ident}' cita {len(antigos)} artefato(s) que nao "
                "estao no diretorio medido; regravar a evidencia com os pacotes atuais"
            )
        validas.append(dict(ev))
    return validas


def _assinatura_de(
    nome: str, assinaturas: dict[str, dict]
) -> dict:
    entrada = assinaturas.get(nome)
    if entrada is None:
        return {
            "verificada": False,
            "motivo": "sem verificacao de assinatura para este arquivo",
        }
    if not isinstance(entrada, dict):
        raise ErroManifesto(f"assinatura de '{nome}' nao e um objeto JSON")
    saida = dict(entrada)
    # `verificada` so passa com True explicito do passo que verificou.
    saida["verificada"] = entrada.get("verificada") is True
    return saida


def _proveniencia_de(
    nome: str, digest: str, proveniencia: dict[str, dict]
) -> dict:
    """Copia a prova de proveniencia medida para este pacote.

    `verificada` so passa com True explicito da verificacao real
    (`gh attestation verify`); arquivo sem entrada entra como nao verificada.
    Digest atestado diferente do sha256 medido e atestacao de outro arquivo:
    reprova aqui, e nao no portao, para o manifesto nunca carregar prova falsa.
    """
    entrada = proveniencia.get(nome)
    if entrada is None:
        return {
            "verificada": False,
            "sujeito_sha256": "",
            "workflow": "",
            "motivo": "sem verificacao de proveniencia para este arquivo",
        }
    if not isinstance(entrada, dict):
        raise ErroManifesto(f"proveniencia de '{nome}' nao e um objeto JSON")
    sujeito = str(entrada.get("sujeito_sha256", ""))
    if entrada.get("verificada") is True and sujeito != digest:
        raise ErroManifesto(
            f"proveniencia de '{nome}': digest atestado '{sujeito}' difere do "
            f"sha256 medido '{digest}'"
        )
    saida = dict(entrada)
    saida["sujeito_sha256"] = sujeito
    saida["verificada"] = entrada.get("verificada") is True
    if not saida["verificada"] and not saida.get("motivo"):
        saida["motivo"] = "proveniencia nao verificada"
    return saida


def construir(
    *,
    versao: str,
    commit: str,
    diretorio: Path | str,
    assinaturas: dict[str, dict] | None,
    evidencias: list,
    promessas: dict,
    latest: dict,
    canal: str = "stable",
    matriz_path: Path | str | None = None,
    proveniencia: dict[str, dict] | None = None,
) -> dict:
    """Mede os artefatos e devolve o manifesto; nao escreve nada."""
    versao = str(versao).lstrip("vV")
    commit = _validar_commit(str(commit))
    if canal not in ("stable", "rc"):
        raise ErroManifesto(f"canal '{canal}' nao e stable nem rc")
    if canal == "stable" and "-" in versao:
        raise ErroManifesto(f"versao pre-release '{versao}' nao entra no canal stable")

    if not isinstance(latest, dict):
        raise ErroManifesto("latest.json nao e um objeto JSON")
    if str(latest.get("version", "")) != versao:
        raise ErroManifesto(
            f"latest.json aponta '{latest.get('version')}', manifesto pede '{versao}'"
        )
    plataformas = latest.get("platforms")
    if not isinstance(plataformas, dict) or not plataformas:
        raise ErroManifesto("latest.json sem 'platforms': updater nao cobre alvo algum")
    _validar_entradas_updater(plataformas)
    permitidos = set(_alvos_permitidos(matriz_path))
    extras = sorted(set(plataformas) - permitidos)
    if extras:
        raise ErroManifesto(
            "latest.json anuncia alvo fora da matriz do contrato: "
            + ", ".join(extras)
            + "; a matriz promete "
            + ", ".join(sorted(permitidos))
        )

    dir_path = Path(diretorio)
    if not dir_path.is_dir():
        raise ErroManifesto(f"diretorio de artefatos '{dir_path.name}' nao existe")

    assinaturas = assinaturas or {}
    proveniencia = proveniencia or {}
    arquivos = sorted(p for p in dir_path.iterdir() if p.is_file())
    if not arquivos:
        raise ErroManifesto("diretorio de artefatos vazio: nada medido")

    desconhecidos = []
    hashes: dict[str, str] = {}
    artefatos: list[dict] = []
    vistos: dict[tuple[str, str, str], str] = {}
    for p in arquivos:
        try:
            plataforma, arquitetura, formato = classificar(p.name)
        except ErroManifesto:
            desconhecidos.append(p.name)
            continue
        chave = (plataforma, arquitetura, formato)
        # Dois nomes no mesmo diretorio podem cair na MESMA chave (nome estavel
        # do staging + nome versionado do bundler). Escrever as duas entradas
        # deixaria o portao conferindo so a ultima; recusar nomeando ambos.
        anterior = vistos.get(chave)
        if anterior is not None:
            raise ErroManifesto(
                f"'{anterior}' e '{p.name}' caem na mesma chave "
                f"{plataforma}/{arquitetura} {formato}; remova um dos pacotes "
                "antes de gerar o manifesto"
            )
        vistos[chave] = p.name
        digest = _sha256(p)
        hashes[p.name] = digest
        artefatos.append({
            "plataforma": plataforma,
            "arquitetura": arquitetura,
            "formato": formato,
            "nome": p.name,
            "sha256": digest,
            "assinatura": _assinatura_de(p.name, assinaturas),
            "proveniencia": _proveniencia_de(p.name, digest, proveniencia),
        })
    if desconhecidos:
        raise ErroManifesto(
            "arquivos sem formato conhecido no diretorio: "
            + ", ".join(desconhecidos)
        )

    orfas = sorted(set(assinaturas) - set(hashes))
    if orfas:
        raise ErroManifesto(
            "assinatura declarada para arquivo inexistente: " + ", ".join(orfas)
        )

    orfas_prov = sorted(set(proveniencia) - set(hashes))
    if orfas_prov:
        raise ErroManifesto(
            "proveniencia declarada para arquivo inexistente: "
            + ", ".join(orfas_prov)
        )

    return {
        "contrato": CONTRATO,
        "versao": versao,
        "commit": commit,
        "canal": canal,
        "artefatos": artefatos,
        "atualizador": {
            "nome": "latest.json",
            "entradas": sorted(plataformas),
        },
        "evidencias": _validar_evidencias(
            evidencias, commit=commit, hashes=hashes
        ),
        "promessas": _validar_promessas(promessas),
    }


def escrever(caminho: Path | str, manifesto: dict) -> None:
    destino = Path(caminho)
    destino.parent.mkdir(parents=True, exist_ok=True)
    texto = json.dumps(manifesto, ensure_ascii=False, indent=2, sort_keys=True)
    tmp = destino.with_suffix(destino.suffix + ".tmp")
    tmp.write_text(texto + "\n", encoding="utf-8")
    tmp.replace(destino)


def _ler_json(caminho: str, rotulo: str):
    try:
        return json.loads(Path(caminho).read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        raise ErroManifesto(f"{rotulo} '{Path(caminho).name}' ilegivel: {exc}") from exc


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(
        description="Gera o manifesto de release do Garra Setup v0.6.0"
    )
    ap.add_argument("--versao", required=True)
    ap.add_argument("--commit", required=True)
    ap.add_argument("--artefatos", required=True)
    ap.add_argument("--assinaturas", default=None)
    ap.add_argument("--proveniencia", default=None)
    ap.add_argument("--evidencias", required=True)
    ap.add_argument("--promessas", required=True)
    ap.add_argument("--latest-json", required=True)
    ap.add_argument("--canal", default="stable", choices=("stable", "rc"))
    ap.add_argument(
        "--matriz",
        default=None,
        help="matriz versionada do contrato (default: release-setup/matriz-v0.6.0.json)",
    )
    ap.add_argument("--saida", required=True)
    args = ap.parse_args(argv)

    try:
        assinaturas = (
            _ler_json(args.assinaturas, "assinaturas")
            if args.assinaturas
            else {}
        )
        manifesto = construir(
            versao=args.versao,
            commit=args.commit,
            diretorio=args.artefatos,
            assinaturas=assinaturas,
            proveniencia=(
                _ler_json(args.proveniencia, "proveniencia")
                if args.proveniencia
                else {}
            ),
            evidencias=_ler_json(args.evidencias, "evidencias"),
            promessas=_ler_json(args.promessas, "promessas"),
            latest=_ler_json(args.latest_json, "latest.json"),
            canal=args.canal,
            matriz_path=args.matriz,
        )
    except ErroManifesto as exc:
        print(f"manifesto RECUSADO: {exc}", file=sys.stderr)
        return 1

    escrever(args.saida, manifesto)
    print(f"manifesto escrito: {Path(args.saida).name} ({len(manifesto['artefatos'])} artefatos)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
