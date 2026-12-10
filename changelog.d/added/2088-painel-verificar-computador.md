- **Garra Setup ganha a tela "Verificar meu computador" (#2088).** A janela do
  Setup (menu do tray, sem terminal) chama `setup_verificar_computador`, mostra
  CPU, GPU, disco e memoria medidos e o modelo local recomendado com nivel,
  tamanho e motivos. Sonda inconclusiva aparece como "nao foi possivel medir" —
  nunca zero nem "sem GPU" — e falha do comando vira erro acionavel com nova
  tentativa, cobertos por Playwright com `__TAURI__` falso.
