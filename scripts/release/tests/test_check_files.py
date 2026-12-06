"""Testes do checador de assets da release (`scripts/release/check_files.py`)."""

from __future__ import annotations

import importlib.util
import sys
from pathlib import Path

MODULE_PATH = Path(__file__).resolve().parents[1] / "check_files.py"
_spec = importlib.util.spec_from_file_location("check_files", MODULE_PATH)
assert _spec and _spec.loader
check_files = importlib.util.module_from_spec(_spec)
sys.modules["check_files"] = check_files
_spec.loader.exec_module(check_files)

REPO = Path(__file__).resolve().parents[3]

WORKFLOW = """
jobs:
  release:
    steps:
      - name: Stage release assets
        run: |
          cp artifacts/garraia-linux-x86_64/garraia-linux-x86_64 release/
          for pkg in garraia-linux-aarch64.deb garraia-linux-aarch64.AppImage; do
            if [ -f "artifacts/garraia-linux-packages/${pkg}" ]; then
              cp "artifacts/garraia-linux-packages/${pkg}" release/
            fi
          done
          cp install.sh release/
      - name: Create Release
        uses: softprops/action-gh-release@v3
        with:
          files: |
            release/garraia-linux-x86_64
            release/garraia-linux-aarch64.deb
            %s
            release/install.sh
            release/*.sha256
        env:
          GITHUB_TOKEN: x
"""


def test_o_release_yml_do_repo_sobe_tudo_que_copia():
    texto = (REPO / ".github" / "workflows" / "release.yml").read_text(encoding="utf-8")
    assert check_files.padroes_do_upload(texto), "a lista files: do softprops sumiu"
    assert check_files.fora_do_upload(texto) == []


def test_o_caso_da_v044_e_pego():
    """AppImage aarch64 copiado para release/ e ausente do upload."""
    texto = WORKFLOW % ""
    assert check_files.fora_do_upload(texto) == ["garraia-linux-aarch64.AppImage"]


def test_listado_passa():
    texto = WORKFLOW % "release/garraia-linux-aarch64.AppImage"
    assert check_files.fora_do_upload(texto) == []


def test_glob_do_upload_cobre_o_nome():
    texto = WORKFLOW % "release/*.AppImage"
    assert check_files.fora_do_upload(texto) == []


def test_nomes_com_variavel_nao_entram():
    texto = "cp \"$ARQ\" release/\nfor pkg in $LISTA; do\n"
    assert check_files.nomes_copiados(texto) == set()


def test_le_os_nomes_do_for_e_do_cp():
    texto = WORKFLOW % ""
    assert check_files.nomes_copiados(texto) == {
        "garraia-linux-x86_64",
        "garraia-linux-aarch64.deb",
        "garraia-linux-aarch64.AppImage",
        "install.sh",
    }


def test_sem_passo_de_upload_e_erro(tmp_path):
    arq = tmp_path / "release.yml"
    arq.write_text("jobs: {}\n", encoding="utf-8")
    assert check_files.main(["x", str(arq)]) == 1


# --- #2078: copia com aspas, com flags e com renomeio -----------------------
#
# O caso da v0.4.4 nao depende de a linha `cp` ter a forma canonica. Um
# `cp "…/bin" release/nome-novo` (aspas e destino renomeado) publicava o asset
# sem que o gate visse nome nenhum — verde falso no mesmo defeito que ele
# existe para pegar. Estes testes fixam as formas reais do `release.yml`.

UPLOAD = """
      - uses: softprops/action-gh-release@v3
        with:
          files: |
            release/garraia-linux-x86_64
            release/*.deb
            %s
"""


def _workflow(*linhas: str, upload: str = "") -> str:
    corpo = "\n".join(f"          {l}" for l in linhas)
    return f"jobs:\n  release:\n    steps:\n      - run: |\n{corpo}\n{UPLOAD % upload}"


def test_cp_com_aspas_e_destino_renomeado_e_pego():
    texto = _workflow('cp "target/release/garra" release/garraia-novo-x86_64')
    assert check_files.fora_do_upload(texto) == ["garraia-novo-x86_64"]


def test_cp_com_aspas_em_diretorio_listado_passa():
    texto = _workflow(
        'cp "artifacts/x/garraia-linux-x86_64" release/',
        upload="release/garraia-linux-x86_64",
    )
    assert check_files.fora_do_upload(texto) == []


def test_cp_com_flags_le_o_mesmo_nome():
    texto = _workflow("cp -f target/release/garra release/garraia-novo-x86_64")
    assert check_files.fora_do_upload(texto) == ["garraia-novo-x86_64"]


def test_destino_renomeado_entra_com_o_nome_do_destino():
    texto = _workflow("cp target/release/garraia release/garraia-cli-linux")
    assert check_files.nomes_copiados(texto) == {"garraia-cli-linux"}


def test_expansao_de_array_continua_opaca():
    """`cp "${bundles[@]}" release/` nao tem nome estatico: nao vira verde falso
    nem entra como nome inventado; o gate avisa que o passo e opaco."""
    texto = _workflow('cp "${bundles[@]}" release/')
    assert check_files.nomes_copiados(texto) == set()
    assert check_files.passos_opacos(texto) == 1


# --- #2078, sentido inverso: nome na lista que nenhum passo produz ----------
#
# `fail_on_unmatched_files` e `false`: uma entrada literal da lista `files:`
# que nao casa com arquivo nenhum e pulada em silencio, e a release sai sem
# aquele asset. Um nome errado na lista (um digito trocado) e indistinguivel
# disso em log nenhum — mesma classe da v0.4.4, agora no outro sentido.

REALISTA = """
jobs:
  release:
    steps:
      - name: Prepare binaries
        run: |
          cp artifacts/garraia-linux-x86_64/garraia-linux-x86_64 release/
          cp install.sh release/
      - name: Package archives
        run: |
          pack garraia-linux-x86_64 garraia-linux-x86_64 garraia tar
          pack garraia-windows-x86_64.exe garraia-windows-x86_64 garraia.exe zip
      - name: Generate checksums
        run: |
          cd release
          : > SHA256SUMS
      - name: Generate latest.json
        run: python3 scripts/release/latest-json.py --out release/latest.json
      - name: Create Release
        uses: softprops/action-gh-release@v3
        with:
          files: |
            release/garraia-linux-x86_64
            release/garraia-linux-x86_64.tar.gz
            release/garraia-windows-x86_64.zip
            release/latest.json
            release/SHA256SUMS
            release/install.sh
            %s
            # comentario do bloco, nao e padrao de upload
            release/*.dmg
        env:
          GITHUB_TOKEN: x
"""


def test_nome_na_lista_que_ninguem_produz_e_pego():
    texto = REALISTA % "release/garraia-linux-x86_64.AppImage2"
    assert check_files.literais_sem_produtor(texto) == ["garraia-linux-x86_64.AppImage2"]


def test_workflow_realista_passa_nos_dois_sentidos():
    texto = REALISTA % ""
    assert check_files.fora_do_upload(texto) == []
    assert check_files.literais_sem_produtor(texto) == []


def test_pack_latest_json_e_sha256sums_contam_como_produzidos():
    produzidos = check_files.nomes_produzidos(REALISTA % "")
    assert {
        "garraia-linux-x86_64.tar.gz",
        "garraia-windows-x86_64.zip",
        "latest.json",
        "SHA256SUMS",
    } <= produzidos


def test_glob_e_comentario_da_lista_nao_entram_no_sentido_inverso():
    texto = REALISTA % ""
    assert "# comentario do bloco, nao e padrao de upload" not in check_files.padroes_do_upload(texto)
    assert all("*" not in nome for nome in check_files.literais_sem_produtor(texto))


def test_main_falha_com_nome_sem_produtor(tmp_path):
    arq = tmp_path / "release.yml"
    arq.write_text(REALISTA % "release/garraia-linux-x86_64.AppImage2", encoding="utf-8")
    assert check_files.main(["x", str(arq)]) == 1


def test_o_release_yml_do_repo_nao_tem_nome_sem_produtor():
    texto = (REPO / ".github" / "workflows" / "release.yml").read_text(encoding="utf-8")
    assert check_files.literais_sem_produtor(texto) == []


def test_nome_encenado_em_outro_job_nao_conta():
    """Cada job tem o seu `release/`: o do build sobe artefato, nao vira asset.

    O job `release` recopia de `artifacts/`. Um nome que existe apenas no
    staging do job de build nao chega ao upload, entao o sentido inverso so
    pode considerar as linhas do job do softprops.
    """
    texto = """jobs:
  build-android-apk:
    steps:
      - run: cp build/app/outputs/flutter-apk/app-release.apk release/garraia-mobile-android.apk
  release:
    needs: build-android-apk
    steps:
      - run: cp artifacts/x/garraia-linux-x86_64 release/
      - uses: softprops/action-gh-release@v3
        with:
          files: |
            release/garraia-linux-x86_64
            release/garraia-mobile-android.apk
"""
    assert check_files.literais_sem_produtor(texto) == ["garraia-mobile-android.apk"]
