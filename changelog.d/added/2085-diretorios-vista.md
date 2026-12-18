- **Vista dos diretorios do assistente separa programa, dados e modelos (#2085 S02).** Cada papel
  chega a tela com o seu caminho, a sua fixacao e a mensagem correspondente: pacote nativo (deb,
  rpm, MSI, NSIS) fixa programa e dados no gerenciador e libera apenas modelos; instalacao direta
  libera os tres; origem desconhecida nao promete nenhum. A validacao usa a mesma
  `validar_diretorios` do plano, com motivo estavel (`iguais`, `sobreposto`, `relativo`,
  `nao_normalizado`, `vazio`) para a tela corrigir antes de qualquer mudanca.
