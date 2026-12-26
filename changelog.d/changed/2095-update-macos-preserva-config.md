O job `Update/Uninstall macOS` passa a provar que a **configuração** do usuário
sobrevive ao upgrade, não só a sessão: semeia `~/.garraia/config.yml`
(`agent.system_prompt`, `channels`, `mobile.persona`), mede o sha256 antes do
update, exige o mesmo valor depois e consulta o binário instalado
(`garra config check --json`) exigindo o arquivo semeado como `file_used` e
`channels_count` do config. Um upgrade que regravasse os defaults por cima
passaria no marcador de sessão antigo e agora reprova.
