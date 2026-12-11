- **Setup: tela em EN, PT-BR, ES e FR (#2086).** A copia inteira de
  `setup.html`/`setup.js` vem de `ui/idioma.js`, com seletor de idioma na tela.
  O idioma escolhido mora em `Escolhas.idioma` (core, #2084): a tela le por
  `setup_escolhas_ler` e grava por `setup_escolhas_gravar` (read-modify-write,
  sem tocar nos demais campos). Trocar a lingua repinta o resultado ja exibido
  em vez de apaga-lo, e o `lang` do documento acompanha o idioma. Playwright
  cobre os quatro idiomas, a precedencia do core sobre o rascunho local e a
  gravacao das escolhas completas (5 testes novos, 20/20 na suite da tela).
