#!/usr/bin/env bash
# Prova real do chaveiro Linux no CI (#2087 / S04, criterio "testes por SO").
#
# O backend Linux do cofre e Secret Service por D-Bus. Ate esta fatia o job
# `cofre-real` cobria so Windows e macOS porque "o runner nao tem sessao D-Bus
# com o servico" — a prova real do chaveiro Linux nunca rodava em CI.
#
# Este script abre um barramento de sessao PRIVADO (`dbus-run-session`) com
# `XDG_DATA_HOME` e `XDG_RUNTIME_DIR` temporarios e um `gnome-keyring-daemon`
# proprio. Isso o torna descartavel e seguro em qualquer host:
#   - o chaveiro criado mora no diretorio temporario e some com ele;
#   - nada le, escreve ou desbloqueia o chaveiro de quem roda o script;
#   - nao exige sessao grafica nem servico de sistema.
#
# Contrato de saida: 0 = teste real passou; 1 = teste real falhou ou nao
# executou; 2 = ambiente incompleto (falta uma ferramenta), sem mascara.
set -euo pipefail

for cmd in dbus-run-session gnome-keyring-daemon cargo; do
    if ! command -v "$cmd" >/dev/null 2>&1; then
        echo "ambiente incompleto: $cmd nao encontrado" >&2
        exit 2
    fi
done

# Sem barramento de sessao PRIVADO nao se usa cofre: um
# `DBUS_SESSION_BUS_ADDRESS` herdado aponta para o barramento de quem roda (com
# o chaveiro real dessa pessoa), entao a marca e explicita e o proprio script
# abre o barramento quando ela falta.
if [ "${GARRA_COFRE_SESSAO_PRIVADA:-}" != "1" ]; then
    exec dbus-run-session -- env GARRA_COFRE_SESSAO_PRIVADA=1 bash "$0" "$@"
fi

raiz=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
cd "$raiz"

export GARRA_COFRE_INTEGRACAO=1
XDG_DATA_HOME=$(mktemp -d)
XDG_RUNTIME_DIR=$(mktemp -d)
export XDG_DATA_HOME XDG_RUNTIME_DIR
chmod 700 "$XDG_RUNTIME_DIR"
trap 'rm -rf "$XDG_DATA_HOME" "$XDG_RUNTIME_DIR"' EXIT

printf %s "senha-descartavel-do-ci" \
    | gnome-keyring-daemon --daemonize --components=secrets --unlock >/dev/null
# O daemon registra `org.freedesktop.secrets` no barramento de forma assincrona;
# sem esta espera o cofre responde `Ausente` e o teste reprova por ambiente.
sleep 2

# Denominador conferido: um `--ignored` que nao roda nada tambem sai 0, entao
# "1 passed" + "0 ignored" e a prova de que o teste real foi executado. Sem
# essas linhas o job ficaria verde mesmo se o filtro deixasse de casar.
rc=0
saida=$(cargo test -p garraia-desktop-core --lib integracao_chaveiro_real \
    -- --ignored --nocapture --test-threads=1 2>&1) || rc=$?
printf "%s\n" "$saida"

if [ "$rc" -ne 0 ]; then
    exit 1
fi
resumo=$(grep "test result:" <<<"$saida" || true)
if ! grep -q "1 passed" <<<"$resumo"; then
    echo "gate: o teste real do chaveiro nao executou (resumo: ${resumo:-vazio})" >&2
    exit 1
fi
if ! grep -q "0 ignored" <<<"$resumo"; then
    echo "gate: o teste real do chaveiro foi pulado como ignored (resumo: $resumo)" >&2
    exit 1
fi
