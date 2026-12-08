- **Validação de diretórios do Setup recusa `..` e dobra a caixa no Windows (#2085).**
  `validar_diretorios` passou a rejeitar qualquer caminho com componente `..`: o
  alvo real deixava de corresponder aos componentes comparados, então
  `.../outro/../programa/dados` escapava da checagem de sobreposição e o upgrade
  apagaria a configuração junto com o programa. A comparação entre os três papéis
  (programa, dados, modelos) agora usa uma chave que, no Windows, ignora a caixa —
  `C:\Garra` e `c:\garra` são o mesmo diretório no filesystem, embora
  `Path::starts_with` os distinga. No Unix a caixa continua significativa e
  caminhos que só diferem nela seguem aceitos como distintos.
