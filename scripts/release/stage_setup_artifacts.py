#!/usr/bin/env python3
"""Encena os pacotes do Garra Setup num diretorio proprio (#2096, S13).

O `release.yml` monta um `release/` misto: pacotes graficos do desktop, assets
da CLI, `SHA256SUMS`, os irmaos `<asset>.sha256`, `install.sh`/`install.ps1`,
`latest.json` e o APK. O gerador do manifesto
(`scripts/release/setup_manifest.py`) recusa, por desenho, qualquer arquivo que
nao classifique como pacote grafico da matriz — rodar sobre `release/` aborta o
corte 0.6.0.

Este script copia para um diretorio de staging apenas os arquivos que
`classificar` reconhece, preservando os bytes (o sha256 do manifesto e o do
portao saem do mesmo conteudo), e limpa o staging antes de cada rodada para
nenhum pacote de um run anterior sobreviver. Nada e ignorado em silencio: um
diretorio sem nenhum pacote do Setup recusa o staging em vez de gerar um
manifesto vazio.

Uso:
    python3 scripts/release/stage_setup_artifacts.py \
        --origem release --destino release-setup/artefatos

Saida 0 quando encenou ao menos um pacote; 1 quando nao havia nenhum pacote do
Setup na origem (candidato incompleto); 2 quando a origem nao pode ser lida.
"""

from __future__ import annotations

import argparse
import shutil
import sys
from pathlib import Path

# `classificar` e a unica fonte dos padroes de nome do Setup; importar daqui
# evita uma segunda tabela de regex que divergiria da que gera o manifesto.
sys.path.insert(0, str(Path(__file__).resolve().parent))
from setup_manifest import ErroManifesto, classificar  # noqa: E402


class ErroStaging(Exception):
    """Nao foi possivel encenar os pacotes; nada e usado rio abaixo."""


def encenar(origem: Path | str, destino: Path | str) -> list[str]:
    """Copia para `destino` so os arquivos que `classificar` aceita.

    Devolve os nomes copiados (ordenados). Levanta `ErroStaging` quando a
    origem nao existe/nao e diretorio ou quando nenhum pacote do Setup foi
    encontrado.
    """
    origem = Path(origem)
    destino = Path(destino)
    if not origem.is_dir():
        raise ErroStaging(f"diretorio de origem '{origem.name}' nao existe")

    selecionados: list[Path] = []
    for caminho in sorted(origem.iterdir()):
        if not caminho.is_file() or caminho.is_symlink():
            continue
        try:
            classificar(caminho.name)
        except ErroManifesto:
            continue
        selecionados.append(caminho)
    if not selecionados:
        raise ErroStaging(
            "nenhum pacote grafico do Setup em "
            f"'{origem.name}': candidato sem o produto que o portao promete"
        )

    # Staging de run anterior nao pode sobreviver: um RPM antigo ao lado dos
    # pacotes novos entraria no manifesto como se fosse deste candidato.
    if destino.exists():
        shutil.rmtree(destino)
    destino.mkdir(parents=True)
    copiados: list[str] = []
    for caminho in selecionados:
        shutil.copy2(caminho, destino / caminho.name)
        copiados.append(caminho.name)
    return sorted(copiados)


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(
        description="Encena os pacotes graficos do Setup para o manifesto v0.6.0"
    )
    ap.add_argument("--origem", required=True)
    ap.add_argument("--destino", required=True)
    args = ap.parse_args(argv)

    try:
        copiados = encenar(args.origem, args.destino)
    except ErroStaging as exc:
        print(f"staging RECUSADO: {exc}", file=sys.stderr)
        return 2 if "nao existe" in str(exc) else 1

    print(f"staging escrito em {Path(args.destino).name}: {len(copiados)} pacotes")
    for nome in copiados:
        print(f"  {nome}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
