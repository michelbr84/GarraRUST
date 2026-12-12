- **Setup: tela em EN, PT-BR, ES e FR (#2086).** A copia inteira de
  `setup.html`/`setup.js` vem de `ui/idioma.js`, com seletor de idioma na tela.
  O idioma escolhido mora em `Escolhas.idioma` (core, #2084): a tela le por
  `setup_escolhas_ler` e grava por `setup_escolhas_gravar` (read-modify-write,
  sem tocar nos demais campos) quando as escolhas ja existem; numa instalacao
  nova, antes de alguma etapa criar as escolhas, o idioma fica so no rascunho
  local da tela. Trocar a lingua repinta o resultado ja exibido
  em vez de apaga-lo, e o `lang` do documento acompanha o idioma. Playwright
  cobre os quatro idiomas, a precedencia do core sobre o rascunho local e a
  gravacao das escolhas completas, a troca feita durante a leitura do core
  (que a resposta nao desfaz), o bloco do bot do Telegram e a paridade de
  chaves entre os quatro idiomas.
