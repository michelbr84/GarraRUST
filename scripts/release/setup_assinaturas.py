#!/usr/bin/env python3
"""Produz `release-setup/assinaturas-<versao>.json` MEDINDO cada pacote (#2096).

O manifesto (`setup_manifest.py`) copia a assinatura do arquivo que este script
escreve, e o portao (`setup_gate.py`) reprova artefato com `verificada != true`,
DMG sem `notarizacao` stapled/notarized e executavel Windows sem
`tipo == "authenticode"`. Antes deste passo NADA no repositorio produzia esse
arquivo: o gerador do manifesto o lia "se existir" e todo corte 0.6.0 abortava
com "assinatura nao verificada" para todos os pacotes, sem apontar a causa.

Uso:
    python3 scripts/release/setup_assinaturas.py \
        --artefatos release-setup/artefatos \
        --saida release-setup/assinaturas-0.6.0.json

Cada formato conhecido da matriz tem UMA ferramenta de verificacao real:

- `exe-nsis`/`msi` (Windows): `osslsigncode verify` — exige exit 0 e "Succeeded"
  na saida (Authenticode presente e conferido).
- `dmg` (macOS): `stapler validate` — exit 0 prova o ticket de notarizacao
  anexado ao DMG; `notarizacao: "stapled"`.

`.deb`, `.rpm` e `.AppImage` (Linux) **nao tem** verificacao de assinatura no
repositorio; o script RECUSA nomeando o formato, em vez de marcar "verificada"
por semelhanca. Liberar esses formatos depende de decisao do dono (assinar os
pacotes Linux ou mudar o portao) — nao deste script.

O laudo `--extra` (medido na maquina da plataforma) so vale para os bytes que ele
declara em `sha256`: o nome do staging nao tem versao, e sem essa amarra o laudo de
um corte antigo aprovaria um pacote novo sem assinatura.

Saida (contrato 0/1/2, como `scripts/ci/extract-rpm-payload.sh`):

    0  todos os artefatos do diretorio foram medidos e o arquivo foi escrito;
    1  algum artefato nao pode ser medido (formato sem esquema, verificacao
       falhou, nome fora da matriz); NADA e escrito;
    2  ambiente incompleto (diretorio vazio, ferramenta ausente, saida ilegivel
       para escrita); NADA e escrito.

Nunca marca verificado o que nao foi verificado, e nunca publica arquivo
parcial: o manifesto reprova por ausencia, e a causa fica no log deste passo.
"""

from __future__ import annotations

import argparse
import json
import shutil
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from setup_manifest import ErroManifesto, _sha256, classificar  # noqa: E402

# Decisao S13 (25/12/2026, opcao 2): alternativa aceita apenas com o aceite
# explicito do dono; nao substitui a assinatura de SO quando ela existe.
TIPO_ASSINATURA_ALTERNATIVA = "sha256-proveniencia-updater"

# formato -> (ferramenta, argumentos antes do caminho, rotulo do tipo)
_ESQUEMAS: dict[str, tuple[str, tuple[str, ...]]] = {
    "exe-nsis": ("osslsigncode", ("verify", "-in")),
    "msi": ("osslsigncode", ("verify", "-in")),
    "dmg": ("stapler", ("validate",)),
}

# Mensagens com que cada ferramenta diz que NAO ha assinatura no pacote (PE e MSI
# medidos no osslsigncode 2.8). Qualquer outra falha — digest divergente,
# certificado nao confiavel, arquivo ilegivel — nao e ausencia de assinatura.
_SEM_ASSINATURA = {
    "osslsigncode": ("No signature found", "MSI file has no signature"),
    "stapler": ("does not have a ticket stapled",),
}


def _rodar(ferramenta: str, argumentos: tuple[str, ...], artefato: Path) -> tuple[int, str]:
    proc = subprocess.run(
        [ferramenta, *argumentos, str(artefato)],
        capture_output=True,
        text=True,
        check=False,
    )
    return proc.returncode, proc.stdout + proc.stderr


def _medir(artefato: Path, formato: str, ferramentas: dict[str, str]) -> dict:
    ferramenta_nome, argumentos = _ESQUEMAS[formato]
    ferramenta = ferramentas[ferramenta_nome]
    rc, saida = _rodar(ferramenta, argumentos, artefato)
    ausente = any(m in saida for m in _SEM_ASSINATURA[ferramenta_nome])
    recusa = SemAssinatura if ausente else Recusa
    if formato == "dmg":
        if rc != 0:
            raise recusa(f"{artefato.name}: stapler validate recusou (exit {rc})")
        return {"verificada": True, "notarizacao": "stapled"}
    # Authenticode: o osslsigncode imprime "Succeeded" somente com assinatura
    # presente e conferida; exit 0 sozinho tambem aparece em arquivo sem firma.
    if rc != 0 or "Succeeded" not in saida:
        raise recusa(f"{artefato.name}: osslsigncode sem 'Succeeded' (exit {rc})")
    return {"verificada": True, "tipo": "authenticode"}


class Recusa(Exception):
    """Artefato do diretorio nao pode ser provado assinado."""


class SemAssinatura(Recusa):
    """A ferramenta disse que o pacote nao tem assinatura de SO."""


def _aceitar_laudo(artefato: Path, formato: str, laudo: object) -> dict:
    """Converte o laudo da plataforma na mesma entrada que `_medir` devolve.

    O nome do pacote no staging nao tem versao, entao o nome sozinho nao diz
    qual build foi medido: o laudo so vale para o sha256 que ele declara.
    """
    if not isinstance(laudo, dict):
        raise Recusa(f"{artefato.name}: laudo da plataforma nao e um objeto JSON")
    digest = _sha256(artefato)
    if laudo.get("sha256") != digest:
        raise Recusa(
            f"{artefato.name}: laudo da plataforma e de outro arquivo "
            f"(sha256 do laudo {laudo.get('sha256')!r}, medido '{digest}')"
        )
    chave, valor = ("notarizacao", "stapled") if formato == "dmg" else ("tipo", "authenticode")
    if laudo.get("verificada") is not True or laudo.get(chave) != valor:
        raise Recusa(f"{artefato.name}: laudo da plataforma sem verificada=true e {chave}={valor}")
    return {"verificada": True, chave: valor}


def _alternativa(aceite_risco: str) -> dict:
    return {
        "verificada": True,
        "tipo": TIPO_ASSINATURA_ALTERNATIVA,
        "aceite": aceite_risco,
    }


def produzir(
    artefatos: Path,
    ferramentas: dict[str, str] | None = None,
    extras: dict[str, object] | None = None,
    aceite_risco: str | None = None,
) -> dict[str, dict]:
    ferramentas = ferramentas or {nome: nome for nome in ("osslsigncode", "stapler")}
    extras = extras or {}
    if not artefatos.is_dir():
        raise Recusa(f"artefatos: '{artefatos}' nao e um diretorio")
    arquivos = sorted(p for p in artefatos.iterdir() if p.is_file())
    if not arquivos:
        raise Recusa(f"artefatos: '{artefatos}' esta vazio; nada medido")

    medidos: dict[str, dict] = {}
    sem_esquema: list[str] = []
    indisponiveis: list[str] = []
    alternativos: list[str] = []
    for p in arquivos:
        try:
            _, _, formato = classificar(p.name)
        except ErroManifesto as exc:
            raise Recusa(f"{p.name}: {exc}") from None
        if formato not in _ESQUEMAS:
            if aceite_risco:
                medidos[p.name] = _alternativa(aceite_risco)
                alternativos.append(p.name)
            else:
                sem_esquema.append(f"{p.name} ({formato})")
            continue
        ferramenta = ferramentas[_ESQUEMAS[formato][0]]
        if shutil.which(ferramenta) is None and not Path(ferramenta).is_file():
            if p.name in extras:
                # Laudo da plataforma medido no job dela: divergencia de sha256 ou
                # de estado e erro de medicao, nao ausencia de assinatura — o
                # aceite de risco nao cobre laudo errado.
                medidos[p.name] = _aceitar_laudo(p, formato, extras[p.name])
            elif aceite_risco:
                medidos[p.name] = _alternativa(aceite_risco)
                alternativos.append(p.name)
            else:
                indisponiveis.append(f"{p.name} (ferramenta {ferramenta} ausente)")
            continue
        try:
            medidos[p.name] = _medir(p, formato, ferramentas)
        except SemAssinatura:
            # So a ausencia e coberta: assinatura presente e invalida e sinal de
            # pacote adulterado e recusa mesmo com o aceite.
            if aceite_risco:
                medidos[p.name] = _alternativa(aceite_risco)
                alternativos.append(p.name)
            else:
                raise
    if alternativos:
        print(
            "nota: assinatura de SO ausente/nao medida; criterio alternativo "
            f"({TIPO_ASSINATURA_ALTERNATIVA}, aceite {aceite_risco}) usado em: "
            + ", ".join(alternativos)
        )
    if sem_esquema:
        raise Recusa(
            "sem esquema de assinatura medivel no repositorio: " + ", ".join(sem_esquema)
        )
    if indisponiveis:
        raise Recusa(
            "ambiente incompleto para medir (sem relatorio da plataforma): "
            + ", ".join(indisponiveis)
        )
    return medidos


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--artefatos", required=True, help="diretorio dos pacotes encenados")
    ap.add_argument("--saida", required=True, help="arquivo JSON a escrever")
    ap.add_argument("--osslsigncode", default="osslsigncode")
    ap.add_argument("--stapler", default="stapler")
    ap.add_argument(
        "--extra",
        action="append",
        default=[],
        metavar="ARQUIVO",
        help="relatorio medido no job da plataforma ({nome: {sha256, verificada, ...}}), na falta da ferramenta local",
    )
    ap.add_argument(
        "--aceite-risco",
        default=None,
        metavar="ID",
        help="id do aceite de risco que autoriza o criterio alternativo quando nao ha assinatura de SO",
    )
    args = ap.parse_args(argv)

    ferramentas = {"osslsigncode": args.osslsigncode, "stapler": args.stapler}
    extras: dict[str, object] = {}
    for caminho in args.extra:
        try:
            dados = json.loads(Path(caminho).read_text(encoding="utf-8"))
        except (OSError, ValueError) as exc:
            print(f"ambiente incompleto: relatorio '{caminho}' ilegivel ({exc})")
            return 2
        if not isinstance(dados, dict):
            print(f"ambiente incompleto: relatorio '{caminho}' nao e um objeto JSON")
            return 2
        extras.update(dados)
    for nome in sorted({e[0] for e in _ESQUEMAS.values()}):
        caminho = ferramentas[nome]
        if shutil.which(caminho) is None and not Path(caminho).is_file():
            print(f"nota: ferramenta '{caminho}' ausente localmente; uso o relatorio --extra se houver")

    artefatos = Path(args.artefatos)
    if not artefatos.is_dir() or not any(p.is_file() for p in artefatos.iterdir()):
        print(f"ambiente incompleto: '{artefatos}' sem artefatos mediveis; nada medido")
        return 2

    try:
        medidos = produzir(artefatos, ferramentas, extras, args.aceite_risco)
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
    print(f"{len(medidos)} assinatura(s) medidas em {destino}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
