#!/usr/bin/env python3
"""TESTE: assinador minisign/Tauri com semente Ed25519 FICTICIA (nao mesclar).

Usado so pelo workflow canario da custodia de chaves. A semente vem de
`CANARY_SIGNING_KEY` (secret ficticio do environment `release-canary`).

    minisign_fake.py pubkey SEED_HEX            -> pubkey no formato do tauri.conf.json
    minisign_fake.py sign SEED_HEX ARQUIVO      -> grava ARQUIVO.sig
"""
from __future__ import annotations

import base64
import hashlib
import importlib.util
import sys
import time
from pathlib import Path

_spec = importlib.util.spec_from_file_location(
    "vus", Path(__file__).resolve().parents[1] / "scripts" / "release" / "verify_updater_sig.py"
)
vus = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(vus)
P, Q, G = vus._P, vus._Q, vus._G


def _compress(pt) -> bytes:
    zinv = pow(pt[2], P - 2, P)
    x, y = pt[0] * zinv % P, pt[1] * zinv % P
    return int.to_bytes(y | ((x & 1) << 255), 32, "little")


def _expand(seed: bytes):
    h = hashlib.sha512(seed).digest()
    a = int.from_bytes(h[:32], "little")
    a &= (1 << 254) - 8
    a |= 1 << 254
    return a, h[32:]


def public(seed: bytes) -> bytes:
    return _compress(vus._mul(_expand(seed)[0], G))


def sign(seed: bytes, msg: bytes) -> bytes:
    a, prefix = _expand(seed)
    pk = _compress(vus._mul(a, G))
    r = int.from_bytes(hashlib.sha512(prefix + msg).digest(), "little") % Q
    rs = _compress(vus._mul(r, G))
    h = int.from_bytes(hashlib.sha512(rs + pk + msg).digest(), "little") % Q
    return rs + int.to_bytes((r + h * a) % Q, 32, "little")


def keynum(seed: bytes) -> bytes:
    return hashlib.sha256(public(seed)).digest()[:8]


def pubkey_b64(seed: bytes) -> str:
    kid = keynum(seed)[::-1].hex().upper()
    raw = b"Ed" + keynum(seed) + public(seed)
    text = f"untrusted comment: minisign public key: {kid}\n{base64.b64encode(raw).decode()}\n"
    return base64.b64encode(text.encode()).decode()


def sign_file(seed: bytes, path: Path) -> Path:
    data = path.read_bytes()
    sig = sign(seed, hashlib.blake2b(data, digest_size=64).digest())
    trusted = f"timestamp:{int(time.time())}\tfile:{path.name}"
    global_sig = sign(seed, sig + trusted.encode())
    text = (
        "untrusted comment: signature from canary fake key\n"
        + base64.b64encode(b"ED" + keynum(seed) + sig).decode() + "\n"
        + f"trusted comment: {trusted}\n"
        + base64.b64encode(global_sig).decode() + "\n"
    )
    out = path.with_name(path.name + ".sig")
    out.write_text(base64.b64encode(text.encode()).decode())
    return out


if __name__ == "__main__":
    cmd, seed_hex = sys.argv[1], sys.argv[2]
    seed = bytes.fromhex(seed_hex.strip())
    assert len(seed) == 32, "semente ficticia de 32 bytes em hex"
    if cmd == "pubkey":
        print(pubkey_b64(seed))
    elif cmd == "sign":
        print(sign_file(seed, Path(sys.argv[3])))
    else:
        sys.exit(f"comando desconhecido: {cmd}")
