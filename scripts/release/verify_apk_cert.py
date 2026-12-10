#!/usr/bin/env python3
"""Confere que o APK foi assinado so pelo certificado que os apps instalados aceitam.

Um APK assinado por outro certificado (keystore recadastrada errada no
environment `release`, ou a de debug) instala do zero, mas nao atualiza o Garra
Mobile de quem ja o tem. O job do APK chama este script antes de empacotar, e
ele recusa (exit 1) quando:

- o `apksigner verify` falha (APK sem assinatura ou com assinatura invalida);
- o APK nao tem exatamente um signatario (`Number of signers: 1`);
- a saida nao traz nenhum certificado;
- algum certificado listado nao e o esperado. Isso vale tambem para um
  certificado de source stamp ou de rotacao, que este fluxo nao usa: trocar o
  certificado so numa rotacao planejada.

O formato da linha do certificado mudou entre versoes do build-tools, e o job
usa o mais novo instalado no runner:

    Signer #1 certificate SHA-256 digest: <hex>          (apksigner <= 36)
    V2 Signer: certificate SHA-256 digest: <hex>         (37: um signatario)
    V2 Signer #1: certificate SHA-256 digest: <hex>      (37: varios)
    V3.0 Signer: certificate SHA-256 digest: <hex>       (37: esquema v3)

A v0.5.5-rc1 falhou no primeiro desses formatos: o runner ubuntu-26.04 trouxe o
build-tools 37.0.0 e a checagem antiga, que so lia `Signer #1`, achou zero
signatarios num APK assinado. Aqui conta toda linha `certificate SHA-256
digest`, de qualquer formato. A linha `public key SHA-256 digest` nao conta.

Uso:
    python3 scripts/release/verify_apk_cert.py --apksigner PATH \\
        --apk build/app/outputs/flutter-apk/app-release.apk --expected <sha256>
"""
from __future__ import annotations

import argparse
import re
import subprocess
import sys

_CERT_LINE = re.compile(r"^(?P<who>.*?)\s*certificate SHA-256 digest: (?P<hex>[0-9A-Fa-f]{64})\s*$")
_SIGNERS = re.compile(r"^Number of signers: (?P<n>\d+)\s*$")
_SHA256 = re.compile(r"^[0-9a-f]{64}$")


def parse(output: str) -> tuple[int | None, list[tuple[str, str]]]:
    """Devolve (numero de signatarios, [(quem, digest)]) da saida do apksigner."""
    signers = None
    certs: list[tuple[str, str]] = []
    for line in output.splitlines():
        m = _SIGNERS.match(line)
        if m:
            signers = int(m.group("n"))
            continue
        m = _CERT_LINE.match(line)
        if m:
            certs.append((m.group("who").rstrip(":").strip(), m.group("hex").lower()))
    return signers, certs


def problems(output: str, expected: str) -> list[str]:
    """Lista o que impede aceitar o APK. Vazia quando ele pode ser publicado."""
    signers, certs = parse(output)
    found: list[str] = []
    if signers != 1:
        found.append(f"esperado 1 signatario, a saida diz {signers if signers is not None else 'nenhum'}")
    if not certs:
        found.append("nenhuma linha 'certificate SHA-256 digest' na saida do apksigner")
    for who, digest in certs:
        if digest != expected:
            found.append(f"{who or 'signatario'} assinado por {digest}, nao por {expected}")
    return found


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--apksigner", required=True, help="caminho do apksigner")
    ap.add_argument("--apk", required=True)
    ap.add_argument("--expected", required=True, help="SHA-256 do certificado, hex minusculo")
    args = ap.parse_args(argv)

    expected = args.expected.strip().lower()
    if not _SHA256.match(expected):
        print(f"::error ::--expected nao e um SHA-256 hex: {args.expected!r}")
        return 2

    run = subprocess.run(
        [args.apksigner, "verify", "--verbose", "--print-certs", args.apk],
        capture_output=True, text=True, check=False,
    )
    # A saida so tem esquemas, contagem e digests de certificado: dado publico
    # do APK. Vai inteira para o log para o proximo formato novo ser lido no
    # primeiro run, nao adivinhado.
    sys.stdout.write(run.stdout)
    sys.stdout.write(run.stderr)
    if run.returncode != 0:
        print(f"::error ::apksigner verify falhou (exit {run.returncode}): o APK nao tem assinatura valida")
        return 1

    found = problems(run.stdout, expected)
    if found:
        for p in found:
            print(f"::error ::{p}")
        print(f"::error ::o APK nao e publicado; os apps instalados confiam so em {expected}")
        return 1
    print(f"APK assinado pelo certificado de release ({expected})")
    return 0


if __name__ == "__main__":
    sys.exit(main())
