- **Cofre de credenciais do garra setup no Windows usa o Credential Manager (#2087).**
  O adaptador grava, le e apaga credenciais pelo target name `garraia-setup/`
  (atributos escapados, sem segredo no nome) com blob UTF-16LE e o teto de
  2560 bytes do proprio servico; apagar remove so o alvo e a fabrica devolve
  cofre indisponivel quando o backend recusa, nunca texto aberto. No Linux o
  cofre segue sobre o Secret Service; macOS ainda responde cofre indisponivel.
