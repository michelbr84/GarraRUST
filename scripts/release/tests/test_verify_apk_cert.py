"""Testes da checagem do certificado do APK (`scripts/release/verify_apk_cert.py`).

As fixtures em `fixtures/apksigner/` sao saidas reais de `apksigner verify
--verbose --print-certs`, sem as linhas `certificate DN` e `public key ...
digest` (estas o gitleaks toma por chave de API):

- `bt36-release.txt` / `bt37-release.txt`: o APK publicado na v0.5.4,
  assinado pelo certificado de release, lido pelo build-tools 36.0.0 e pelo
  37.0.0 (o do runner ubuntu-26.04 que derrubou a checagem antiga na rc1);
- `bt37-v3-other.txt`: o mesmo APK reassinado (v2+v3) por uma chave
  descartavel, gerada so para o teste;
- `bt36-two-signers.txt` / `bt37-two-signers.txt`: reassinado por duas chaves
  descartaveis.
"""

from __future__ import annotations

import importlib.util
import os
import stat
import sys
from pathlib import Path

import pytest

MODULE_PATH = Path(__file__).resolve().parents[1] / "verify_apk_cert.py"
_spec = importlib.util.spec_from_file_location("verify_apk_cert", MODULE_PATH)
assert _spec and _spec.loader
verify_apk_cert = importlib.util.module_from_spec(_spec)
sys.modules["verify_apk_cert"] = verify_apk_cert
_spec.loader.exec_module(verify_apk_cert)

FIXTURES = Path(__file__).resolve().parent / "fixtures" / "apksigner"
RELEASE = "4fdb7d4b7dbef2323d866bb925861ad0d476bae34536ee082fb103fca02fa56a"
FAKE_ONE = "84864ec7b7ed903fe8a9e3b8786c9cb2b6a2bae0607a0689c14489d6e4de7619"


def fixture(name: str) -> str:
    return (FIXTURES / name).read_text(encoding="utf-8")


@pytest.mark.parametrize("name", ["bt36-release.txt", "bt37-release.txt"])
def test_apk_de_release_passa_nos_dois_formatos(name):
    assert verify_apk_cert.problems(fixture(name), RELEASE) == []


def test_formato_37_que_a_checagem_antiga_nao_lia():
    signers, certs = verify_apk_cert.parse(fixture("bt37-release.txt"))
    assert signers == 1
    assert certs == [("V2 Signer", RELEASE)]


def test_formato_36():
    signers, certs = verify_apk_cert.parse(fixture("bt36-release.txt"))
    assert signers == 1
    assert certs == [("Signer #1", RELEASE)]


@pytest.mark.parametrize("prefix", ["V2 Signer: ", "Signer #1 "])
def test_digest_da_chave_publica_nao_conta_como_certificado(prefix):
    # As fixtures nao trazem as linhas `public key ... digest` do apksigner (o
    # gitleaks as toma por chave de API). O valor aqui e sintetico e diferente
    # do esperado: se a linha contasse, o APK seria recusado.
    out = fixture("bt37-release.txt") + f"{prefix}public key SHA-256 digest: {'ab' * 32}\n"
    assert verify_apk_cert.problems(out, RELEASE) == []


def test_outra_chave_no_esquema_v3_e_recusada():
    found = verify_apk_cert.problems(fixture("bt37-v3-other.txt"), RELEASE)
    assert found == [f"V3.0 Signer assinado por {FAKE_ONE}, nao por {RELEASE}"]


def test_esquema_v3_com_o_certificado_de_release_passa():
    out = fixture("bt37-v3-other.txt").replace(FAKE_ONE, RELEASE)
    assert verify_apk_cert.problems(out, RELEASE) == []


@pytest.mark.parametrize("name", ["bt36-two-signers.txt", "bt37-two-signers.txt"])
def test_dois_signatarios_sao_recusados(name):
    found = verify_apk_cert.problems(fixture(name), FAKE_ONE)
    assert "esperado 1 signatario, a saida diz 2" in found
    # o segundo certificado tambem aparece, mesmo com o primeiro sendo o esperado
    assert any("eb04125afc1cdc53" in p for p in found)


def test_dois_signatarios_mesmo_que_ambos_fossem_o_de_release():
    out = fixture("bt37-two-signers.txt").replace(FAKE_ONE, RELEASE)
    out = out.replace("eb04125afc1cdc53d9f86cd319f55427f0455d4d2b4d41d0b9e470f028184485", RELEASE)
    assert verify_apk_cert.problems(out, RELEASE) == ["esperado 1 signatario, a saida diz 2"]


def test_source_stamp_com_outro_certificado_e_recusado():
    out = fixture("bt37-release.txt") + f"Source Stamp Signer certificate SHA-256 digest: {FAKE_ONE}\n"
    found = verify_apk_cert.problems(out, RELEASE)
    assert found == [f"Source Stamp Signer assinado por {FAKE_ONE}, nao por {RELEASE}"]


def test_saida_sem_certificado_e_recusada():
    out = "Verifies\nNumber of signers: 1\n"
    assert verify_apk_cert.problems(out, RELEASE) == [
        "nenhuma linha 'certificate SHA-256 digest' na saida do apksigner"
    ]


def test_saida_sem_contagem_de_signatarios_e_recusada():
    out = "\n".join(l for l in fixture("bt37-release.txt").splitlines() if not l.startswith("Number of signers"))
    assert verify_apk_cert.problems(out, RELEASE) == ["esperado 1 signatario, a saida diz nenhum"]


def test_digest_em_maiusculas_e_normalizado():
    out = fixture("bt36-release.txt").replace(RELEASE, RELEASE.upper())
    assert verify_apk_cert.problems(out, RELEASE) == []


# --- main(), com um apksigner falso ------------------------------------------

def fake_apksigner(tmp_path: Path, output: str, code: int) -> str:
    out_file = tmp_path / "out.txt"
    out_file.write_text(output, encoding="utf-8")
    exe = tmp_path / "apksigner"
    exe.write_text(
        "#!/usr/bin/env python3\n"
        "import sys\n"
        f"assert sys.argv[1:4] == ['verify', '--verbose', '--print-certs'], sys.argv\n"
        f"sys.stdout.write(open({str(out_file)!r}, encoding='utf-8').read())\n"
        f"sys.exit({code})\n",
        encoding="utf-8",
    )
    exe.chmod(exe.stat().st_mode | stat.S_IXUSR)
    return str(exe)


def run_main(tmp_path, output, code, expected=RELEASE):
    exe = fake_apksigner(tmp_path, output, code)
    return verify_apk_cert.main(["--apksigner", exe, "--apk", "app.apk", "--expected", expected])


@pytest.mark.skipif(os.name == "nt", reason="apksigner falso e um script com shebang")
def test_main_aceita_o_apk_de_release_no_formato_37(tmp_path, capsys):
    assert run_main(tmp_path, fixture("bt37-release.txt"), 0) == 0
    assert f"APK assinado pelo certificado de release ({RELEASE})" in capsys.readouterr().out


@pytest.mark.skipif(os.name == "nt", reason="apksigner falso e um script com shebang")
def test_main_recusa_outra_chave(tmp_path, capsys):
    assert run_main(tmp_path, fixture("bt37-v3-other.txt"), 0) == 1
    assert "o APK nao e publicado" in capsys.readouterr().out


@pytest.mark.skipif(os.name == "nt", reason="apksigner falso e um script com shebang")
def test_main_recusa_quando_o_apksigner_falha(tmp_path, capsys):
    # APK sem assinatura: o apksigner sai 1, e a saida nem importa.
    assert run_main(tmp_path, fixture("bt37-release.txt"), 1) == 1
    assert "apksigner verify falhou (exit 1)" in capsys.readouterr().out


@pytest.mark.skipif(os.name == "nt", reason="apksigner falso e um script com shebang")
def test_main_recusa_expected_invalido(tmp_path):
    assert run_main(tmp_path, fixture("bt37-release.txt"), 0, expected="nao-e-hex") == 2
