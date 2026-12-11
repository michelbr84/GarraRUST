# #2091 — etapa de canais com picker e resumo na tela do Setup

A tela do Setup agora lista os canais que o contrato oferece (chat do
aplicativo, Telegram, WhatsApp) e mostra o resumo da etapa. O chat do
aplicativo sempre vem marcado; canal externo marcado aparece como
**Pendente** até uma conversa real aprovar a etapa — escolher não é aprovar.

Comandos IPC novos: `setup_canais_opcoes` e `setup_canais_resumo`, ambos sem
rede. Validação de token (`getMe`), associação do dono e prova de conversa
entram na fatia seguinte, sobre o mesmo contrato do core.
