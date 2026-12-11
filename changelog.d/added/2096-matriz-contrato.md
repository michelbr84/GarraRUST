O portão de release do Garra Setup (#2096) passa a ler o escopo de uma matriz
versionada (`release-setup/matriz-v0.6.0.json`): plataformas/arquiteturas,
formatos gráficos obrigatórios, entradas do updater e evidências exigidas.
Matriz ausente, ilegível ou de outro contrato reprova a publicação de 0.6.0
com `MATRIZ_AUSENTE`/`MATRIZ_INVALIDA`, para que o escopo prometido não fique
implícito em constantes do código.
