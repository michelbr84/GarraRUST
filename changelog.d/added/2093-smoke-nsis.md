O smoke de PR do desktop Windows agora instala de verdade o `.exe` NSIS que a
#2093 promete, em máquina limpa: confere a versão registrada contra a do
próprio pacote, prova que `node/` e `bridge-whatsapp/` vieram juntos do sidecar,
roda `garraia whatsapp self-test` sem Node global e desinstala preservando o
dado do usuário. Antes, só o `.msi` era instalado; um NSIS quebrado passava
por todos os checks e só aparecia no usuário.
