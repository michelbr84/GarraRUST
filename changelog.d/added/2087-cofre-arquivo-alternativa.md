- **Alternativa criptografada propria quando o SO nao oferece chaveiro (#2087).**
  O `Setup` nao fica sem cofre: um adaptador `CofreArquivo` implementa o mesmo
  contrato (`ler`/`gravar`/`apagar`) sobre o cofre **AES-256-GCM com PBKDF2** ja
  existente em `garraia-security`, guardado em arquivo cifrado e aberto por
  senha do usuario (desbloqueio guiado). Regras: sem desbloqueio o estado e
  `Bloqueado` e nada e lido/gravado; senha errada devolve `SenhaIncorreta` e
  **nao recria** o arquivo (a unica copia valida fica intacta); arquivo
  ilegivel nao e sobrescrito; no Unix o arquivo nasce e permanece `0600`; e
  diagnostico (Debug/erros) nunca repete a senha nem o valor guardado.
