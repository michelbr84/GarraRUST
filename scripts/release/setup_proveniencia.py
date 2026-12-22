#!/usr/bin/env python3
"""Prova de proveniencia dos pacotes do Garra Setup (issue #2096, etapa S13).

O criterio do portao pede, para cada pacote prometido, "assinatura apropriada,
checksum, proveniencia e metadados do updater". Assinatura diz *quem* assinou;
checksum diz *que bytes* sao; proveniencia diz *de qual workflow/commit* esses
bytes vieram. Sem ela, um pacote com hash coerente e assinatura valida — mas
construido fora do repositorio — passaria como candidato legitimo.

Este script le a saida real de `gh attestation verify <arquivo> --format json`,
confere que o digest atestado e **o sha256 medido** do pacote encenado e que a
identidade do certificado e o workflow deste repositorio, e grava o mapa
`{nome: {verificada, sujeito_sha256, workflow, motivo}}` que o gerador do
manifesto consome em `--proveniencia`.

Regras de honestidade:

1. **Ausencia nunca vira prova**: arquivo sem saida do `gh` (ou saida ilegivel)
   entra como `verificada: false` com motivo — o portao reprova.
2. **Digest atestado != sha256 medido** tambem vira `false`: a atestacao e de
   outro arquivo, por mais valida que seja.
3. **Identidade**: so aceita certificado cujo SAN e do repositorio pedido;
   atestacao de outro repositorio nao prova este build.
4. O mapa so cobre arquivos do diretorio encenado; nome fora dele nunca e
   inventado (quem reprova nome orfao e o gerador do manifesto).

Uso:
    python3 scripts/release/setup_proveniencia.py \\
        --artefatos release-setup/artefatos \\
        --repo michelbr84/GarraRUST \\
        --saida release-setup/proveniencia-0.6.0.json \\
        --gh

Sem `--gh` (ou com `--gh-json nome=<json|@arquivo>` num ensaio offline) o mapa
sai com tudo `verificada: false` — o portao so libera quando a atestacao real
foi conferida.

Saida 0 quando o mapa foi escrito; 2 quando o ambiente de entrada nao existe.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import shutil
import subprocess
import sys
from pathlib import Path

TIPO_ESPERADO = "https://slsa.dev/provenance/v1"
# So o workflow de release constroi pacote publicavel; atestacao emitida por
# outro workflow deste mesmo repositorio nao prova o build da release.
WORKFLOW_ESPERADO = ".github/workflows/release.yml"


def _sha256(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as fh:
        for bloco in iter(lambda: fh.read(1 << 20), b""):
            h.update(bloco)
    return h.hexdigest()


def _nao_verificada(motivo: str, *, sujeito: str = "") -> dict:
    return {
        "verificada": False,
        "sujeito_sha256": sujeito,
        "workflow": "",
        "motivo": motivo,
    }


def _atestacoes(dados: object) -> list[dict]:
    """Normaliza a saida do `gh`: lista de atestacoes ou texto JSON."""
    if isinstance(dados, str):
        try:
            dados = json.loads(dados)
        except json.JSONDecodeError:
            return []
    if isinstance(dados, dict):
        # `gh attestation verify --format json` pode devolver um objeto unico.
        dados = [dados]
    if not isinstance(dados, list):
        return []
    return [d for d in dados if isinstance(d, dict)]


def classificar_atestacao(
    dados: object, *, sha_medido: str, repo: str
) -> dict:
    """Decide se a saida do `gh` prova o arquivo medido.

    Devolve `{verificada, sujeito_sha256, workflow, motivo}`. `verificada` so e
    verdadeira quando existe uma atestacao cujo subject digere exatamente
    `sha_medido` e cujo certificado pertence a `repo`.
    """
    atestacoes = _atestacoes(dados)
    if not atestacoes:
        return _nao_verificada(
            "sem atestacao legivel do gh attestation verify"
        )

    sujeito_visto = ""
    for entrada in atestacoes:
        resultado = entrada.get("verificationResult") or {}
        if not isinstance(resultado, dict):
            continue
        statement = resultado.get("statement") or {}
        if not isinstance(statement, dict):
            continue
        sujeitos = statement.get("subject") or []
        if not isinstance(sujeitos, list):
            continue
        for sujeito in sujeitos:
            digests = sujeito.get("digest") if isinstance(sujeito, dict) else None
            digest = digests.get("sha256") if isinstance(digests, dict) else None
            if not isinstance(digest, str) or not digest:
                continue
            sujeito_visto = sujeito_visto or digest
            if digest != sha_medido:
                continue
            assinatura = resultado.get("signature") or {}
            cert = assinatura.get("certificate") if isinstance(assinatura, dict) else None
            cert = cert if isinstance(cert, dict) else {}
            san = str(cert.get("subjectAlternativeName", ""))
            if not san.startswith(f"https://github.com/{repo}/"):
                return _nao_verificada(
                    f"atestacao de outro repositorio (certificado '{san or 'sem SAN'}')",
                    sujeito=digest,
                )
            # SAN: https://github.com/<repo>/<caminho do workflow>@<ref>
            workflow = san.removeprefix(f"https://github.com/{repo}/").split("@", 1)[0]
            if workflow != WORKFLOW_ESPERADO:
                return _nao_verificada(
                    f"atestacao do workflow '{workflow}', esperado "
                    f"'{WORKFLOW_ESPERADO}'",
                    sujeito=digest,
                )
            tipo = str(statement.get("predicateType", ""))
            if tipo and tipo != TIPO_ESPERADO:
                return _nao_verificada(
                    f"predicado '{tipo}', esperado '{TIPO_ESPERADO}'", sujeito=digest
                )
            return {
                "verificada": True,
                "sujeito_sha256": digest,
                "workflow": workflow,
                "motivo": "",
            }

    if sujeito_visto:
        return _nao_verificada(
            f"digest atestado '{sujeito_visto}' difere do sha256 medido",
            sujeito=sujeito_visto,
        )
    return _nao_verificada("atestacao sem subject com digest sha256")


def _rodar_gh(arquivo: Path, repo: str) -> object:
    gh = shutil.which("gh")
    if gh is None:
        print("gh nao encontrado no PATH", file=sys.stderr)
        return None
    try:
        proc = subprocess.run(
            [gh, "attestation", "verify", str(arquivo), "--repo", repo,
             "--signer-workflow", f"{repo}/{WORKFLOW_ESPERADO}",
             "--format", "json"],
            capture_output=True,
            text=True,
            timeout=120,
            check=False,
        )
    except (OSError, subprocess.SubprocessError) as exc:
        print(f"{arquivo.name}: gh nao rodou ({type(exc).__name__})", file=sys.stderr)
        return None
    if proc.returncode != 0:
        # Sem isto, "gh sem credencial" e "pacote sem atestacao" viram o mesmo
        # `verificada: false` e o log do corte nao diz qual dos dois ocorreu.
        print(
            f"{arquivo.name}: gh attestation verify saiu com {proc.returncode}: "
            f"{proc.stderr.strip()}",
            file=sys.stderr,
        )
        return None
    return proc.stdout


def _ler_gh_json(args: list[str]) -> dict[str, object]:
    mapa: dict[str, object] = {}
    for item in args:
        nome, sep, valor = item.partition("=")
        if not sep or not nome:
            continue
        if valor.startswith("@"):
            try:
                mapa[nome] = Path(valor[1:]).read_text(encoding="utf-8")
            except OSError:
                mapa[nome] = None
            continue
        mapa[nome] = valor
    return mapa


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(
        description="Prova de proveniencia dos pacotes do Garra Setup"
    )
    ap.add_argument("--artefatos", required=True)
    ap.add_argument("--saida", required=True)
    ap.add_argument("--repo", required=True)
    # Mutuamente exclusivos: `--gh-json` nao verifica assinatura nenhuma, entao
    # nunca pode sobrepor a conferencia real num run que pediu `--gh`.
    fonte = ap.add_mutually_exclusive_group()
    fonte.add_argument("--gh", action="store_true",
                       help="roda `gh attestation verify` para cada arquivo")
    fonte.add_argument("--gh-json", action="append", default=[],
                       metavar="NOME=JSON|@ARQUIVO",
                       help="saida do gh para ensaio offline (repetivel)")
    args = ap.parse_args(argv)

    diretorio = Path(args.artefatos)
    if not diretorio.is_dir():
        print(f"diretorio de artefatos '{diretorio}' nao existe", file=sys.stderr)
        return 2

    offline = _ler_gh_json(args.gh_json)
    mapa: dict[str, dict] = {}
    for arquivo in sorted(p for p in diretorio.iterdir() if p.is_file()):
        digest = _sha256(arquivo)
        if arquivo.name in offline:
            dados = offline[arquivo.name]
        elif args.gh:
            dados = _rodar_gh(arquivo, args.repo)
        else:
            dados = None
        mapa[arquivo.name] = classificar_atestacao(
            dados, sha_medido=digest, repo=args.repo
        )

    destino = Path(args.saida)
    destino.parent.mkdir(parents=True, exist_ok=True)
    tmp = destino.with_suffix(destino.suffix + ".tmp")
    tmp.write_text(
        json.dumps(mapa, ensure_ascii=False, indent=2, sort_keys=True) + "\n",
        encoding="utf-8",
    )
    tmp.replace(destino)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
