#!/usr/bin/env python3
"""Emite o laudo de assinatura medido NA PLATAFORMA dona do artefato (#2096, S98).

O passo *Verificar assinaturas do Setup* roda no runner da release (`ubuntu-latest`)
e restaura `release-setup/assinaturas-plataforma/*.json` do ref `evidencias/setup`
antes do laco `--extra`. Esse laudo precisa de um produtor: `stapler` (ticket de
notarizacao de `.dmg`) e `osslsigncode verify` (Authenticode de `.exe`/`.msi`) com
o certificado de verdade nao existem no runner Linux. Quem tem a ferramenta — o
Mac que notariza, a maquina Windows que assina — roda este emissor e entrega o
JSON no ref de evidencias.

Uso (na maquina da plataforma):

    python3 scripts/release/setup_assinatura_plataforma.py \
        --artefatos release-setup/artefatos \
        --saida  release-setup/assinaturas-plataforma/macos.json

Mede todo artefato do diretorio para o qual ESTA maquina tem a ferramenta do
formato (`osslsigncode`/`stapler`); os demais ficam de fora com uma nota — o
laudo de cada formato e emitido na plataforma que consegue medir. Formato sem
esquema no repositorio (`.deb`, `.rpm`, `.AppImage`) nunca entra: esse portao
depende de decisao do dono, nao deste emissor.

Contrato 0/1/2, igual ao `setup_assinaturas.py`:

    0  pelo menos um artefato medido e o laudo escrito;
    1  nenhum artefato medivel/verificacao falhou: RECUSA, nada escrito;
    2  ambiente incompleto (diretorio vazio, saida ilegivel, ferramenta ausente
       para tudo): nada escrito.

Nunca marca verificado o que nao foi medido: sem laudo, o passo da release
recusa o pacote — fail-closed por desenho.
"""

from __future__ import annotations

import argparse
import json
import shutil
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from setup_assinaturas import _ESQUEMAS, Recusa, _medir  # noqa: E402
from setup_manifest import ErroManifesto, _sha256, classificar  # noqa: E402


class AmbienteIncompleto(Exception):
    """Falta o ambiente (diretorio/ferramenta), nao uma assinatura."""


def produzir_laudo(artefatos: Path, ferramentas: dict[str, str]) -> dict[str, dict]:
    if not artefatos.is_dir():
        raise AmbienteIncompleto(f"artefatos: '{artefatos}' nao e um diretorio")
    arquivos = sorted(p for p in artefatos.iterdir() if p.is_file())
    if not arquivos:
        raise AmbienteIncompleto(f"artefatos: '{artefatos}' esta vazio; nada medido")

    medidos: dict[str, dict] = {}
    fora: list[str] = []
    for p in arquivos:
        try:
            _, _, formato = classificar(p.name)
        except ErroManifesto:
            # A pasta pode carregar ferramentas falsas/sondas: o emissor mede
            # artefatos da matriz, não qualquer arquivo.
            fora.append(p.name)
            continue
        if formato not in _ESQUEMAS:
            fora.append(f"{p.name} ({formato})")
            continue
        ferramenta = ferramentas[_ESQUEMAS[formato][0]]
        if shutil.which(ferramenta) is None and not Path(ferramenta).is_file():
            fora.append(f"{p.name} (ferramenta {ferramenta} ausente)")
            continue
        # O consumidor recusa laudo cujo sha256 nao seja o do pacote encenado.
        medidos[p.name] = {**_medir(p, formato, ferramentas), "sha256": _sha256(p)}
    if fora:
        print("nota: fora do esquema desta maquina: " + ", ".join(fora))
    if not medidos:
        raise AmbienteIncompleto("nenhum artefato medivel nesta maquina; nada a laudar")
    return medidos


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--artefatos", required=True, help="diretorio dos pacotes a medir")
    ap.add_argument("--saida", required=True, help="arquivo JSON do laudo")
    ap.add_argument("--osslsigncode", default="osslsigncode")
    ap.add_argument("--stapler", default="stapler")
    args = ap.parse_args(argv)

    ferramentas = {"osslsigncode": args.osslsigncode, "stapler": args.stapler}
    artefatos = Path(args.artefatos)
    try:
        medidos = produzir_laudo(artefatos, ferramentas)
    except AmbienteIncompleto as exc:
        print(f"ambiente incompleto: {exc}")
        return 2
    except Recusa as exc:
        print(f"recusa: {exc}")
        return 1

    destino = Path(args.saida)
    try:
        destino.parent.mkdir(parents=True, exist_ok=True)
        destino.write_text(json.dumps(medidos, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    except OSError as exc:
        print(f"ambiente incompleto: saida '{destino}' ilegivel ({exc})")
        return 2
    print(f"{len(medidos)} laudo(s) de assinatura medidos em {destino}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
