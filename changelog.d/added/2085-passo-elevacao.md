- **Passo aprovado de elevacao do Setup (#2085).** O executor comum continua recusando
  `Acao::Rodar { eleva: true }` antes de tocar em qualquer processo; o novo modulo
  `instalacao::passo_elevacao` entrega ao mecanismo elevado do sistema o argv **identico**
  da acao autenticada, e so quando a acao declara `eleva: true` (`NaoPrecisaElevar` antes
  de chamar o elevador). Linux: `pkexec -- programa args...`. macOS: `osascript -e <script
  fixo> -- programa args...`, com os argumentos por `argv` e `quoted form of` aplicado em
  runtime (nada da acao entra no script). Windows: `powershell -NoProfile -NonInteractive
  -Command <script fixo>` com literais entre aspas simples dobradas e cada argumento
  citado pelas regras da linha de comando antes do `-ArgumentList`. Falha ou prompt
  cancelado viram `ErroElevacao::Executor`, nunca sucesso silencioso. Nao verificado:
  execucao real de `pkexec`/`osascript`/UAC (host de CI sem prompt e sem alvo Windows/macOS)
  e a ligacao na casca.
