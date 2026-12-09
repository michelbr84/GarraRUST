#!/usr/bin/env python3
"""Confere cada `.sig` de updater contra a pubkey que os apps instalados usam.

O bundler do Tauri assina com a chave que estiver em
`TAURI_SIGNING_PRIVATE_KEY` e, se ela nao for o par da `pubkey` do
`tauri.conf.json`, so AVISA ("does not match the public key"). Uma chave
recadastrada errada no environment `release` publicaria entao um `latest.json`
que todo app instalado recusa. Este script roda antes do `latest.json` e
recusa (exit 1) quando:

- nao existe nenhum `.sig` (nada para o updater);
- o artefato de um `.sig` nao esta ao lado dele;
- o `.sig` foi feito por outra chave (keynum diferente);
- a assinatura Ed25519 do arquivo ou a do comentario confiavel nao confere.

Formato (minisign, o que o Tauri usa): a `.sig` e o base64 de um texto de
quatro linhas -- comentario, assinatura (2 bytes de algoritmo, 8 de keynum,
64 de assinatura), comentario confiavel e assinatura global. Algoritmo `ED`
assina o BLAKE2b-512 do arquivo; `Ed` (legado) assina o arquivo. A pubkey do
`tauri.conf.json` e o base64 do texto da pubkey (comentario + `Ed` + keynum +
32 bytes). A verificacao Ed25519 e a de referencia do RFC 8032, em Python puro:
o job de publicacao nao instala dependencia.

Uso:
    python3 scripts/release/verify_updater_sig.py \\
        --config crates/garraia-desktop/src-tauri/tauri.conf.json \\
        --artifacts-dir artifacts
"""
from __future__ import annotations

import argparse
import base64
import hashlib
import json
import sys
from pathlib import Path

# --- Ed25519 (RFC 8032, secao 6, verificacao) --------------------------------
_P = 2**255 - 19
_Q = 2**252 + 27742317777372353535851937790883648493
_D = -121665 * pow(121666, _P - 2, _P) % _P
_SQRT_M1 = pow(2, (_P - 1) // 4, _P)


def _add(a, b):
    x1 = (a[1] - a[0]) * (b[1] - b[0]) % _P
    x2 = (a[1] + a[0]) * (b[1] + b[0]) % _P
    c = 2 * a[3] * b[3] * _D % _P
    d = 2 * a[2] * b[2] % _P
    e, f, g, h = x2 - x1, d - c, d + c, x2 + x1
    return (e * f, g * h, f * g, e * h)


def _mul(s, pt):
    acc = (0, 1, 1, 0)
    while s > 0:
        if s & 1:
            acc = _add(acc, pt)
        pt = _add(pt, pt)
        s >>= 1
    return acc


def _equal(a, b):
    return (a[0] * b[2] - b[0] * a[2]) % _P == 0 and (a[1] * b[2] - b[1] * a[2]) % _P == 0


def _recover_x(y, sign):
    if y >= _P:
        return None
    x2 = (y * y - 1) * pow(_D * y * y + 1, _P - 2, _P)
    if x2 == 0:
        return None if sign else 0
    x = pow(x2, (_P + 3) // 8, _P)
    if (x * x - x2) % _P:
        x = x * _SQRT_M1 % _P
    if (x * x - x2) % _P:
        return None
    if (x & 1) != sign:
        x = _P - x
    return x


def _decompress(s: bytes):
    if len(s) != 32:
        return None
    y = int.from_bytes(s, "little")
    sign = y >> 255
    y &= (1 << 255) - 1
    x = _recover_x(y, sign)
    return None if x is None else (x, y, 1, x * y % _P)


_GY = 4 * pow(5, _P - 2, _P) % _P
_GX = _recover_x(_GY, 0)
_G = (_GX, _GY, 1, _GX * _GY % _P)


def ed25519_verify(public: bytes, msg: bytes, sig: bytes) -> bool:
    if len(public) != 32 or len(sig) != 64:
        return False
    a = _decompress(public)
    r = _decompress(sig[:32])
    if a is None or r is None:
        return False
    s = int.from_bytes(sig[32:], "little")
    if s >= _Q:
        return False
    h = int.from_bytes(hashlib.sha512(sig[:32] + public + msg).digest(), "little") % _Q
    return _equal(_mul(s, _G), _add(r, _mul(h, a)))


# --- minisign ----------------------------------------------------------------
class Recusa(Exception):
    pass


def _texto(b64: str, o_que: str) -> list[str]:
    try:
        return base64.b64decode(b64.strip(), validate=True).decode("utf-8").splitlines()
    except Exception as e:  # noqa: BLE001 - qualquer falha de decodificacao e recusa
        raise Recusa(f"{o_que}: nao e base64 de texto minisign ({e.__class__.__name__})") from None


def pubkey_from(b64_pubkey: str) -> tuple[bytes, bytes]:
    """(keynum, chave Ed25519 de 32 bytes) da pubkey no formato do tauri.conf.json."""
    linhas = _texto(b64_pubkey, "pubkey")
    if len(linhas) < 2:
        raise Recusa("pubkey: esperava comentario + chave")
    raw = base64.b64decode(linhas[1])
    if len(raw) != 42 or raw[:2] != b"Ed":
        raise Recusa("pubkey: nao e uma chave minisign Ed25519")
    return raw[2:10], raw[10:]


def verify_sig(sig_path: Path, keynum: bytes, public: bytes) -> None:
    artefato = sig_path.with_suffix("")
    if not artefato.is_file():
        raise Recusa(f"{sig_path.name}: artefato {artefato.name} ausente")
    linhas = _texto(sig_path.read_text(encoding="utf-8"), sig_path.name)
    if len(linhas) < 4 or not linhas[2].startswith("trusted comment: "):
        raise Recusa(f"{sig_path.name}: assinatura minisign incompleta")
    raw = base64.b64decode(linhas[1])
    if len(raw) != 74 or raw[:2] not in (b"ED", b"Ed"):
        raise Recusa(f"{sig_path.name}: algoritmo de assinatura desconhecido")
    if raw[2:10] != keynum:
        raise Recusa(
            f"{sig_path.name}: assinada pela chave {raw[2:10][::-1].hex().upper()}, "
            f"mas o app confia na {keynum[::-1].hex().upper()}"
        )
    dados = artefato.read_bytes()
    msg = hashlib.blake2b(dados, digest_size=64).digest() if raw[:2] == b"ED" else dados
    if not ed25519_verify(public, msg, raw[10:]):
        raise Recusa(f"{sig_path.name}: assinatura nao confere com o arquivo")
    confiavel = linhas[2][len("trusted comment: "):].encode("utf-8")
    global_sig = base64.b64decode(linhas[3])
    if not ed25519_verify(public, raw[10:] + confiavel, global_sig):
        raise Recusa(f"{sig_path.name}: comentario confiavel adulterado")


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--config", required=True, help="tauri.conf.json com plugins.updater.pubkey")
    ap.add_argument("--artifacts-dir", required=True)
    args = ap.parse_args(argv)
    try:
        conf = json.loads(Path(args.config).read_text(encoding="utf-8"))
        b64 = conf["plugins"]["updater"]["pubkey"]
        keynum, public = pubkey_from(b64)
        sigs = sorted(Path(args.artifacts_dir).rglob("*.sig"))
        if not sigs:
            raise Recusa(f"nenhum .sig em {args.artifacts_dir}: o updater ficaria sem artefato")
        for s in sigs:
            verify_sig(s, keynum, public)
            print(f"ok: {s.relative_to(args.artifacts_dir)}")
    except (Recusa, KeyError, OSError, json.JSONDecodeError) as e:
        print(f"::error ::assinatura de updater recusada: {e}")
        return 1
    print(f"{len(sigs)} assinatura(s) de updater conferem com a chave {keynum[::-1].hex().upper()} do app")
    return 0


if __name__ == "__main__":
    sys.exit(main())
