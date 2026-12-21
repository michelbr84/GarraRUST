#!/usr/bin/env bash
# Extrai o payload de um .rpm grafico para um diretorio, SEM confiar no exit
# code do rpm2cpio e SEM root (#2094, S11).
#
# Por que existe: no ubuntu-22.04 o /usr/bin/rpm2cpio e o binario do rpm 4.17.
# Ele ESCREVE o payload inteiro e sai com codigo 1 quando o cabecalho do pacote
# nao traz ARCHIVESIZE/LONGARCHIVESIZE — e o .rpm do bundler do Tauri nao traz
# (rpm -qp --qf '%{ARCHIVESIZE} %{LONGARCHIVESIZE}' -> "(none) (none)").
# Com `set -euo pipefail`, `rpm2cpio f | cpio -idm` aborta mesmo com a extracao
# completa (run 50813789993, job "Smoke Linux ...", exit code 1 sem mensagem).
#
# O exit code do rpm2cpio nao descreve o resultado, entao o gate aqui e o
# ARTEFATO, nao o codigo: (1) payload escrito em arquivo, (2) arquivo nao vazio,
# (3) `cpio` sai 0 — o cpio so termina limpo quando o stream traz o registro
# TRAILER!!!; payload truncado sai !=0 ("premature end of file") e reprova.
#
# Uso: extract-rpm-payload.sh <arquivo.rpm> <diretorio-destino>
# Saida: 0 = payload extraido; 1 = extracao falhou; 2 = uso/ambiente incompleto.
set -euo pipefail

uso() {
  echo "uso: $0 <arquivo.rpm> <diretorio-destino>" >&2
  exit 2
}

[ "$#" -eq 2 ] || uso
rpm="$1"
dest="$2"

[ -f "$rpm" ] || { echo "erro: .rpm nao encontrado: $rpm" >&2; exit 2; }
command -v rpm2cpio >/dev/null 2>&1 || {
  echo "erro: rpm2cpio ausente (instale o pacote rpm)" >&2
  exit 2
}
command -v cpio >/dev/null 2>&1 || {
  echo "erro: cpio ausente (instale o pacote cpio)" >&2
  exit 2
}

mkdir -p "$dest"
tmpdir="$(mktemp -d)"
trap 'rm -rf "$tmpdir"' EXIT
payload="$tmpdir/payload.cpio"

# `|| true`: o exit 1 do rpm 4.17 nao significa payload incompleto — as guardas
# abaixo medem o arquivo. Uma falha real (rpm ilegivel) deixa o arquivo vazio.
rpm2cpio "$rpm" >"$payload" || true

if [ ! -s "$payload" ]; then
  echo "erro: rpm2cpio nao escreveu payload (arquivo vazio) para $rpm" >&2
  exit 1
fi

# O payload cpio termina com o registro TRAILER!!!; o proprio cpio recusa um
# stream truncado ("premature end of file", rc != 0), entao o rc do cpio e o
# gate de integridade — sem chave duplicada aqui.
if ! ( cd "$dest" && cpio -idm --quiet <"$payload" ); then
  echo "erro: cpio nao extraiu o payload de $rpm em $dest" >&2
  exit 1
fi

echo "payload extraido: $rpm -> $dest"
