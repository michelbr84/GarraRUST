- **Pareamento do Telegram guiado pela tela (#2087).** A seção do bot ganhou o botão
  *Parear no Telegram*: a casca abre a sessão (`setup_canais_telegram_parear`), a tela
  mostra o link, o prazo e as tentativas que o core devolveu e consulta o Telegram no
  próprio ritmo (`setup_canais_telegram_pulsar`). O intervalo para quando o contrato diz
  `terminada` — código expirado, tentativas esgotadas ou bot já associado. Falha de
  leitura aparece por código (`rede`, `status`, `formato`, `recusado`) e não encerra o
  intervalo, porque o cursor não andou; gravação que falhou (`persistencia == "falhou"`)
  é erro acionável e nunca aparece como "associação gravada". O token digitado não volta
  para o texto da página.
