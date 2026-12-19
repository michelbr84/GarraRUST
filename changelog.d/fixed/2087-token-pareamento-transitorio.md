O token transitório do pareamento do Telegram não sobrevive ao fim da sessão.

Quando o `/start` associa o bot, o token do bot deixa de ser necessário — mas
seguia em memória dentro da sessão de pareamento até o processo terminar, e
uma sessão já encerrada (sucesso ou cancelamento) ainda podia disparar um novo
`getUpdates`. Agora `SessaoDePareamento::encerrar` libera o token, `pulsar`
numa sessão encerrada devolve o código estável `encerrada` sem tocar na rede, e
o sucesso encerra a sessão na mesma passada. A associação já gravada permanece:
encerrar não revoga o dono.

Issue: #2087 (S04-t).
