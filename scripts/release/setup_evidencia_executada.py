#!/usr/bin/env python3
"""Roda a suite manual do Setup e grava a evidencia com o resultado REAL (#2096, S13).

Duas das onze evidencias do Garra Setup nao saem de um job do `desktop.yml`:
`idiomas` (suite Playwright `crates/garraia-desktop/tests/setup.spec.ts -g idioma`)
e `retomada` (suite do `garraia-desktop-core` com a feature `setup`). Ate aqui o
operador rodava o suite e depois chamava `setup_evidence_report.py --status
success` — o relatorio afirmava o resultado, mas nada no arquivo provava que a
suite tinha rodado, nem com que codigo de saida.

Este executor fecha o vinculo: roda o comando pedido, mede o codigo de saida e
grava o relatorio pelo mesmo emissor (`montar_relatorio`), com `status=failure`
quando o suite falha. JSON escrito a mao deixa de ser necessario.

Uso (o comando vai depois de `--`:):

    python3 scripts/release/setup_evidencia_executada.py \\
        --chave idiomas --commit <sha40> \\
        --matriz release-setup/matriz-v0.6.0.json \\
        --artefatos release-setup/artefatos \\
        --saida relatorios-do-setup/v0.6.0/idiomas.json \\
        --cobertura pt,en,es,fr \\
        -- npx playwright test -g idioma

Regras (nada e' gravado quando a entrada nao sustenta o relatorio):

* so as chaves `idiomas` e `retomada` — as demais saem do `desktop.yml` pelo
  emissor normal, e usar este script nelas criaria relatorio sem artefato;
* `--cobertura` nao vazia (mesma regra do gerador) e `--commit` SHA inteiro;
* `--saida` nao e' sobrescrita sem `--forcar`: uma falha ja registrada nao some;
* o `detalhe` carrega o comando, o `rc` e a ultima linha da saida, com valores
  parecidos com segredo redigidos — o relatorio e' publico no ref de evidencias.

Saida 0 = suite passou e relatorio `success` gravado; 1 = suite falhou e
relatorio `failure` gravado; 2 = recusa antes de rodar (uso/ambiente), nada
gravado.
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from setup_evidence import ErroEvidencia  # noqa: E402
from setup_evidence_report import montar_relatorio  # noqa: E402

CHAVES = ("idiomas", "retomada")

# Valores com cara de credencial nao vao para um relatorio publicado. A lista e'
# conservadora: prefere redigir demais a vazar token em ref de evidencias.
_SEGREDO = re.compile(
    r"(?i)\b(?:token|secret|password|passwd|api[_-]?key|authorization|bearer|sk-)[^\s,;]*"
)
_LIMITE_RESUMO = 300


def redigir(texto: str) -> str:
    return _SEGREDO.sub("<redigido>", texto)


def resumo_saida(stdout: str, stderr: str) -> str:
    """Ultima linha nao vazia das saidas, redigida e limitada.

    A suite imprime centenas de linhas; o relatorio guarda o bastante para
    reproduzir a leitura (contagem de passed/failed e a ultima linha), nao o log.
    """
    for bruto in (stdout, stderr):
        linhas = [ln.strip() for ln in bruto.splitlines() if ln.strip()]
        if linhas:
            return redigir(linhas[-1])[:_LIMITE_RESUMO]
    return ""


def montar_detalhe(comando: list[str], rc: int, stdout: str, stderr: str) -> str:
    return redigir(f"comando: {' '.join(comando)}; rc={rc}; {resumo_saida(stdout, stderr)}")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Roda a suite manual do Setup e grava a evidencia com o rc real."
    )
    parser.add_argument("--chave", required=True)
    parser.add_argument("--commit", required=True)
    parser.add_argument("--matriz", required=True, type=Path)
    parser.add_argument("--artefatos", required=True, type=Path)
    parser.add_argument("--saida", required=True, type=Path)
    parser.add_argument("--cobertura", required=True)
    parser.add_argument("--operador", default=None)
    parser.add_argument("--timeout", type=int, default=1800)
    parser.add_argument("--forcar", action="store_true")
    parser.add_argument("comando", nargs=argparse.REMAINDER,
                        help="comando do suite, depois de --")
    args = parser.parse_args(argv)

    if args.chave not in CHAVES:
        print(f"chave '{args.chave}' nao e' manual; use setup_evidence_report.py "
              f"(chaves manuais: {', '.join(CHAVES)})")
        return 2

    cobertura = [p.strip() for p in args.cobertura.split(",") if p.strip()]
    if not cobertura:
        print("--cobertura vazia: sem cobertura o gerador recusa e a promessa "
              "do plano nao fecha")
        return 2

    comando = [c for c in args.comando if c != "--"]
    if not comando:
        print("nenhum comando depois de --: nada foi executado")
        return 2

    if args.saida.suffix != ".json":
        print(f"--saida termina em {args.saida.suffix!r}, o gerador so le .json")
        return 2
    if args.saida.exists() and not args.forcar:
        print(f"relatorio ja existe em {args.saida}; use --forcar para substituir")
        return 2

    try:
        proc = subprocess.run(
            comando, capture_output=True, text=True, timeout=args.timeout
        )
    except FileNotFoundError as exc:
        print(f"comando nao encontrado: {exc}")
        return 2
    except subprocess.TimeoutExpired:
        print(f"suite excedeu {args.timeout}s; nenhum relatorio gravado")
        return 2

    status = "success" if proc.returncode == 0 else "failure"
    detalhe = montar_detalhe(comando, proc.returncode, proc.stdout, proc.stderr)
    try:
        relatorio = montar_relatorio(
            commit=args.commit,
            tipo=args.chave,
            plataforma=None,
            status=status,
            artefatos=[],
            cobertura=cobertura,
            detalhe=detalhe,
            matriz=args.matriz,
            diretorio_artefatos=args.artefatos,
            execucao_natureza="real",
            operador=args.operador,
        )
    except ErroEvidencia as exc:
        print(f"entrada nao sustenta o relatorio: {exc}")
        return 2

    args.saida.parent.mkdir(parents=True, exist_ok=True)
    args.saida.write_text(
        json.dumps(relatorio, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
    )
    print(f"gravado {args.saida} status={status} rc={proc.returncode}")
    return 0 if status == "success" else 1


if __name__ == "__main__":
    sys.exit(main())
