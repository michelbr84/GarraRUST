- **O gate de macOS nao cancela mais o CI de um commit novo.** Quando um PR recebia push durante a
  varredura do `CI infra gate`, a nova tentativa pedida para o commit antigo entrava no mesmo grupo de
  concorrencia e cancelava o CI do head atual (visto na #2441). O gate agora confere o head do PR
  imediatamente antes de pedir a nova tentativa.
